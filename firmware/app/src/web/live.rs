//! Tells open pages what changes, as it happens: server-sent events, on a port of their own
//! because the main web server handles one request at a time.
//!
//! Browsers only let a page read them when the `Origin` is allowed: here, the pages that come
//! from the device itself. The page must also give the key it found in the state, which itself
//! asks for the password of the device.
//!
//! Pages can also ask here how busy the device is: the main web server would only answer once the work
//! to be seen is over.

use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::Monitor;

pub const PORT: u16 = 81;
/// Each takes a socket, and there are few. The oldest leaves first; its page then asks for the
/// state from time to time instead.
const MAX_PAGES: usize = 4;
/// A page that does not take a message within this time is gone.
const PATIENCE: Duration = Duration::from_millis(300);
/// A page says who it is at once. Others wait behind one that takes its time.
const GREETING: Duration = Duration::from_secs(2);
const MAX_REQUEST: usize = 4096;

#[derive(Clone)]
pub struct Live {
    pages: Arc<Mutex<Vec<TcpStream>>>,
    /// Different at each start.
    pub(crate) key: String,
}

impl Live {
    /// Starts to accept pages. `look` measures the device.
    pub fn start(look: impl Fn() -> Monitor + Send + 'static) -> io::Result<Self> {
        // The only part of the standard library that gives random numbers of the system.
        let random = || RandomState::new().hash_one(0);
        let live = Self { pages: Arc::default(), key: format!("{:016x}{:016x}", random(), random()) };
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))?;
        let (pages, key) = (live.pages.clone(), live.key.clone());
        let run = move || {
            for page in listener.incoming() {
                // Without a network or a free socket, asking again at once would only keep the chip busy.
                let Ok(mut page) = page else {
                    thread::sleep(PATIENCE);
                    continue;
                };
                if let Ok(true) = greet(&mut page, &key, &look) {
                    let mut pages = pages.lock().unwrap_or_else(PoisonError::into_inner);
                    if pages.len() == MAX_PAGES {
                        pages.remove(0);
                    }
                    pages.push(page);
                }
            }
        };
        thread::Builder::new().name("live".into()).stack_size(8 * 1024).spawn(run)?;
        Ok(live)
    }

    /// Whether anyone is there to be told. Forgets the pages that were closed.
    pub fn watched(&self) -> bool {
        let mut pages = self.pages.lock().unwrap_or_else(PoisonError::into_inner);
        pages.retain(is_open);
        !pages.is_empty()
    }

    /// `data` must be on one line.
    pub fn send(&self, event: &str, data: &str) {
        let message = format!("event: {event}\ndata: {data}\n\n");
        let mut pages = self.pages.lock().unwrap_or_else(PoisonError::into_inner);
        pages.retain_mut(|page| page.write_all(message.as_bytes()).is_ok());
    }
}

/// A browser says nothing more on this connection, until it closes it.
fn is_open(page: &TcpStream) -> bool {
    let heard = page.set_nonblocking(true).and_then(|()| page.peek(&mut [0]));
    let open = match heard {
        Ok(count) => count > 0,
        Err(e) => e.kind() == io::ErrorKind::WouldBlock,
    };
    open && page.set_nonblocking(false).is_ok()
}

/// Returns whether the page wants to follow what happens.
fn greet(page: &mut TcpStream, key: &str, look: &impl Fn() -> Monitor) -> io::Result<bool> {
    page.set_read_timeout(Some(PATIENCE))?;
    page.set_write_timeout(Some(PATIENCE))?;
    page.set_nodelay(true)?;
    let mut request = Vec::new();
    let mut part = [0; 512];
    let start = Instant::now();
    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
        let count = page.read(&mut part)?;
        if count == 0 || request.len() > MAX_REQUEST || start.elapsed() > GREETING {
            return Err(io::ErrorKind::InvalidData.into());
        }
        request.extend_from_slice(&part[..count]);
    }
    let request = String::from_utf8_lossy(&request);
    let Some((wanted, origin)) = allowed(&request, key) else {
        page.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Err(io::ErrorKind::PermissionDenied.into());
    };
    let common = format!(
        "HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: {origin}\r\n\
         Connection: close\r\n"
    );
    match wanted {
        Wanted::Events => {
            let head = format!("{common}Content-Type: text/event-stream\r\n\r\nretry: 2000\n\n");
            page.write_all(head.as_bytes()).map(|()| true)
        }
        Wanted::Monitor => {
            let body = serde_json::to_string(&look())?;
            let length = body.len();
            let answer =
                format!("{common}Content-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}");
            page.write_all(answer.as_bytes()).map(|()| false)
        }
    }
}

#[derive(Debug, PartialEq)]
enum Wanted {
    Events,
    Monitor,
}

/// What the request asks for, and its `Origin`, if its page has the key, and comes from the same host, whatever
/// the port.
fn allowed<'a>(request: &'a str, key: &str) -> Option<(Wanted, &'a str)> {
    let (path, given) = request.split_whitespace().nth(1)?.split_once('?')?;
    let wanted = match path {
        "/" => Wanted::Events,
        "/monitor" => Wanted::Monitor,
        _ => return None,
    };
    if given != key {
        return None;
    }
    let header = |wanted: &str| {
        let mut lines = request.lines().skip(1).filter_map(|line| line.split_once(':'));
        lines.find(|(name, _)| name.eq_ignore_ascii_case(wanted)).map(|(_, value)| value.trim())
    };
    let origin = header("Origin")?;
    let name = |host: &str| host.rsplit_once(':').map_or(host, |(name, _)| name).to_ascii_lowercase();
    let from = origin.strip_prefix("http://")?;
    (name(from) == name(header("Host")?)).then_some((wanted, origin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Memory, Space};

    #[test]
    fn only_for_its_own_pages() {
        let request =
            |origin: &str| format!("GET /?key HTTP/1.1\r\nHost: Meter.local:81\r\nOrigin: {origin}\r\n\r\n");
        assert_eq!(
            allowed(&request("http://meter.local"), "key"),
            Some((Wanted::Events, "http://meter.local"))
        );
        assert_eq!(
            allowed(&request("http://meter.local:5173"), "key"),
            Some((Wanted::Events, "http://meter.local:5173"))
        );
        for origin in
            ["http://evil.example", "http://meter.local.evil.example", "null", "https://meter.local"]
        {
            assert_eq!(allowed(&request(origin), "key"), None, "{origin}");
        }
        assert_eq!(allowed(&request("http://meter.local"), "other"), None);
        let monitor = request("http://meter.local").replace("/?", "/monitor?");
        assert_eq!(allowed(&monitor, "key"), Some((Wanted::Monitor, "http://meter.local")));
        assert_eq!(allowed(&monitor, "other"), None);
        assert_eq!(allowed("GET /?key HTTP/1.1\r\nHost: meter.local:81\r\n\r\n", "key"), None);
    }

    #[test]
    fn pages_receive_events() {
        let look = || Monitor {
            time: 5,
            cores: 2,
            tasks: Vec::new(),
            internal: Memory::default(),
            external: Memory::default(),
            storage: Space::default(),
            firmware: Space::default(),
            temperature: None,
        };
        let live = Live::start(look).unwrap();
        let ask = |path: &str| {
            let mut page = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
            let rest = "HTTP/1.1\r\nHost: localhost:81\r\nOrigin: http://localhost\r\n\r\n";
            page.write_all(format!("GET {path} {rest}").as_bytes()).unwrap();
            let mut answer = String::new();
            page.read_to_string(&mut answer).unwrap();
            answer
        };
        assert!(ask(&format!("/monitor?{}", live.key)).contains("\"time\":5,"));
        // One that takes its time to say who it is does not keep the others waiting for long.
        let slow = thread::spawn(|| {
            let mut page = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
            for _ in 0..40 {
                if page.write_all(b"G").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
        thread::sleep(Duration::from_millis(50));
        let start = Instant::now();
        assert!(ask(&format!("/monitor?{}", live.key)).contains("\"time\":5,"));
        assert!(start.elapsed() < GREETING + Duration::from_secs(1), "{:?}", start.elapsed());
        slow.join().unwrap();
        assert!(ask("/monitor?x").starts_with("HTTP/1.1 403"));
        let mut page = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
        let rest = "HTTP/1.1\r\nHost: localhost:81\r\nOrigin: http://localhost\r\n\r\n";
        page.write_all(format!("GET /?{} {rest}", live.key).as_bytes()).unwrap();
        while !live.watched() {
            thread::sleep(Duration::from_millis(5));
        }
        live.send("step", "\"photo\"");
        page.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut received = String::new();
        while !received.ends_with("event: step\ndata: \"photo\"\n\n") {
            let mut part = [0; 256];
            let count = page.read(&mut part).unwrap();
            received.push_str(core::str::from_utf8(&part[..count]).unwrap());
        }
        assert!(received.starts_with("HTTP/1.1 200"));
        assert!(live.watched());
        drop(page);
        while live.watched() {
            thread::sleep(Duration::from_millis(5));
        }
    }
}
