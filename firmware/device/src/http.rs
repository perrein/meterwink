//! Sends requests to other services, in a thread of its own: they can take long to answer.

use std::ffi::CString;
use std::sync::mpsc::{Receiver, Sender, SyncSender, TrySendError, channel, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use esp_idf_svc::http::Method;
use esp_idf_svc::http::client::{Configuration, EspHttpConnection};
use esp_idf_svc::sys::{EspError, esp_crt_bundle_attach};
use esp_idf_svc::tls::X509;
use meter_app::Trust;
use meter_app::services::{Request, Service};

type Answer = (Service, Result<(), String>);

/// The thread only starts with the first request: many devices never send any.
#[derive(Default)]
pub struct Sending(Option<Channels>);

type Channels = (SyncSender<Request>, Receiver<Answer>);

/// Of a reading for each service, and as many for the one after.
const WAITING: usize = 6;
const PATIENCE: Duration = Duration::from_secs(10);

impl Sending {
    pub fn request(&mut self, request: Request) -> Result<(), String> {
        let (requests, _) = match &mut self.0 {
            Some(started) => started,
            none => none.insert(start()?),
        };
        requests.try_send(request).map_err(|e| match e {
            TrySendError::Full(_) => "earlier requests are still waiting".into(),
            TrySendError::Disconnected(_) => "stopped".into(),
        })
    }

    pub fn answer(&mut self) -> Option<Answer> {
        self.0.as_ref()?.1.try_recv().ok()
    }
}

fn start() -> Result<Channels, String> {
    let (requests, received) = sync_channel(WAITING);
    let (answers, answered) = channel();
    // The handshake of TLS needs most of the stack.
    crate::spawn(c"sending", 10 * 1024, move || run(&received, &answers)).map_err(|e| e.to_string())?;
    Ok((requests, answered))
}

fn run(requests: &Receiver<Request>, answers: &Sender<Answer>) {
    let mut failed = false;
    for request in requests {
        // A photo follows its reading: without it, it is of no use.
        if request.method == "PUT" && failed {
            continue;
        }
        let result = send(&request);
        failed = result.is_err();
        if answers.send((request.service, result)).is_err() {
            return;
        }
    }
}

/// Asks for a file, wherever it moved to, and returns the answer and its length.
pub fn get(url: &str) -> Result<(EspHttpConnection, usize), String> {
    let settings = Configuration {
        timeout: Some(PATIENCE),
        buffer_size: Some(4096),
        // GitHub sends to addresses of a thousand letters.
        buffer_size_tx: Some(4096),
        crt_bundle_attach: Some(esp_crt_bundle_attach),
        ..Default::default()
    };
    let unanswered = |e: EspError| format!("no connection: {e}");
    let mut connection = EspHttpConnection::new(&settings).map_err(unanswered)?;
    connection.initiate_request(Method::Get, url, &[("User-Agent", "meter")]).map_err(unanswered)?;
    connection.initiate_response().map_err(unanswered)?;
    let status = connection.status();
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }
    let length = connection.header("Content-Length").and_then(|length| length.parse().ok()).unwrap_or(0);
    Ok((connection, length))
}

fn send(request: &Request) -> Result<(), String> {
    let Certificates { authority, own, key } = certificates(&request.trust)?;
    let settings = Configuration {
        timeout: Some(PATIENCE),
        buffer_size_tx: Some(1024),
        crt_bundle_attach: authority.is_none().then_some(esp_crt_bundle_attach),
        server_certificate: authority,
        client_certificate: own,
        private_key: key,
        ..Default::default()
    };
    let unanswered = |e: EspError| format!("no connection: {e}");
    let mut connection = EspHttpConnection::new(&settings).map_err(unanswered)?;
    let length = request.body.len().to_string();
    let mut headers = vec![("Content-Length", length.as_str())];
    headers.extend(request.headers.iter().map(|(name, value)| (*name, value.as_str())));
    let method = if request.method == "PUT" { Method::Put } else { Method::Post };
    connection.initiate_request(method, &request.url, &headers).map_err(unanswered)?;
    connection.write_all(&request.body).map_err(unanswered)?;
    connection.initiate_response().map_err(unanswered)?;
    let status = connection.status();
    if (200..300).contains(&status) {
        return Ok(());
    }
    // The start of the answer often says why.
    let mut start = [0; 160];
    let count = connection.read(&mut start).unwrap_or(0);
    Err(format!("HTTP {status} {}", String::from_utf8_lossy(&start[..count])))
}

/// Those of a connection, for ESP-IDF.
pub struct Certificates {
    pub authority: Option<X509<'static>>,
    pub own: Option<X509<'static>>,
    pub key: Option<X509<'static>>,
}

pub fn certificates(trust: &Trust) -> Result<Certificates, String> {
    let given = |pem: &str| if pem.is_empty() { Ok(None) } else { certificate(pem).map(Some) };
    // The key is of no use alone.
    let key = if trust.certificate.is_empty() { "" } else { &trust.key };
    Ok(Certificates {
        authority: given(&trust.authority)?,
        own: given(&trust.certificate)?,
        key: given(key)?,
    })
}

/// ESP-IDF only takes certificates that last forever. The few used stay in memory until the next
/// restart, each once.
fn certificate(pem: &str) -> Result<X509<'static>, String> {
    static USED: Mutex<Vec<&'static CString>> = Mutex::new(Vec::new());
    let mut used = USED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = used.iter().find(|known| known.as_bytes() == pem.as_bytes()) {
        return Ok(X509::pem(known));
    }
    let new: &'static CString = Box::leak(Box::new(CString::new(pem).map_err(|e| e.to_string())?));
    used.push(new);
    Ok(X509::pem(new))
}
