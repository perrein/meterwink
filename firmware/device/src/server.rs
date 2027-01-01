//! Receives the requests of browsers, and hands those of the API to the main thread.
#![allow(unsafe_code)]

use std::ffi::c_int;
use std::sync::mpsc::{RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::http::Method;
use esp_idf_svc::http::server::{Configuration, EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::io::{EspIOError, Write};
use esp_idf_svc::sys;
use meter_app::{Access, Answer, Gate, Response, Shown, web};

use crate::{portal, restart_soon, update};

/// What the main thread has to do.
pub enum Work {
    Call(Call),
    /// Someone wants a reading, and does not wait for its result.
    Read,
    /// Something happened on the pins.
    Wake,
}

/// A request for the API.
pub struct Call {
    pub method: &'static str,
    pub path: String,
    pub body: Vec<u8>,
    pub answer: SyncSender<Response>,
}

/// Larger than any settings, photo or model.
const MAX_BODY: usize = 512 * 1024;
/// Longer than any reading.
const PATIENCE: Duration = Duration::from_secs(60);
/// How often a request that waits for the main thread looks whether a reading started before it.
const LOOK_EVERY: Duration = Duration::from_millis(30);

pub fn start(
    access: &Access,
    shown: &Shown,
    calls: SyncSender<Work>,
) -> Result<EspHttpServer<'static>, EspIOError> {
    let mut server = EspHttpServer::new(&Configuration {
        stack_size: 8 * 1024,
        uri_match_wildcard: true,
        // Browsers open up to 6 connections.
        max_open_sockets: 9,
        ..Default::default()
    })?;
    for file in web::FILES {
        let access = access.clone();
        server.fn_handler(file.path, Method::Get, move |mut request| {
            hurry(&mut request);
            if let Some(gate) = closed(&access, &request) {
                return refuse(request, gate);
            }
            let headers = [
                ("Content-Type", file.content_type),
                ("Content-Encoding", "gzip"),
                // The names of the others change with their content.
                ("Cache-Control", if file.fixed { "max-age=31536000, immutable" } else { "no-cache" }),
                ("ETag", web::TAG),
            ];
            if request.header("If-None-Match") == Some(web::TAG) {
                request.into_response(304, None, &headers[2..])?;
                return Ok(());
            }
            request.into_response(200, None, &with_safe(&headers))?.write_all(file.gzip)
        })?;
    }
    let api = |method, name| ("/api/*", method, name);
    for (path, method, name) in [
        ("/metrics", Method::Get, "GET"),
        api(Method::Get, "GET"),
        api(Method::Put, "PUT"),
        api(Method::Post, "POST"),
        api(Method::Delete, "DELETE"),
    ] {
        let (access, shown, calls) = (access.clone(), shown.clone(), calls.clone());
        server.fn_handler(path, method, move |mut request| {
            hurry(&mut request);
            if let Some(gate) = closed(&access, &request) {
                return refuse(request, gate);
            }
            // Also here: some requests never reach the application.
            if access.is_locked() && !web::open_when_locked(name, request.uri()) {
                let locked = Response::error(403, "locked", "the device is not on a network of its owner");
                let headers = [("Content-Type", locked.content_type), ("Cache-Control", "no-store")];
                return request.into_response(403, None, &with_safe(&headers))?.write_all(&locked.body);
            }
            // The main thread is busy with a reading.
            if name == "GET"
                && let Some(answer) = shown.get(request.uri())
            {
                let headers = [("Content-Type", answer.content_type), ("Cache-Control", "no-store")];
                return request.into_response(200, None, &with_safe(&headers))?.write_all(&answer.body);
            }
            let response = answer(&mut request, name, &shown, &calls)?;
            let keeping = web::keeping(request.uri(), response.status);
            let headers = [("Content-Type", response.content_type), ("Cache-Control", keeping)];
            request.into_response(response.status, None, &with_safe(&headers))?.write_all(&response.body)
        })?;
    }
    // After all others. A phone that joins the network of the device looks for a page of the Internet, and
    // shows what it gets instead.
    server.fn_handler("/*", Method::Get, |request| {
        if portal::is_open() {
            let headers = [("Location", portal::PAGE), ("Cache-Control", "no-store")];
            request.into_response(302, None, &headers)?;
        } else {
            request.into_status_response(404)?.write_all(b"not found")?;
        }
        Ok::<(), EspIOError>(())
    })?;
    Ok(server)
}

/// Why the request may not pass, if so.
fn closed(access: &Access, request: &Request<&mut EspHttpConnection>) -> Option<Gate> {
    let gate = access.gate(request.header("Authorization"), request.header("Host"));
    (gate != Gate::Open).then_some(gate)
}

fn refuse(request: Request<&mut EspHttpConnection>, gate: Gate) -> Result<(), EspIOError> {
    let Some((status, header, words)) = web::refusal(gate) else { return Ok(()) };
    request.into_response(status, None, &with_safe(&[header]))?.write_all(words.as_bytes())
}

/// `headers`, and those that every answer has.
fn with_safe<'a>(headers: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    headers.iter().chain(&web::SAFE).copied().collect()
}

/// Sends each part of the answer at once. Otherwise the second part waits until the browser
/// confirms the first, which it only does after some 50 ms.
fn hurry(request: &mut Request<&mut EspHttpConnection>) {
    let yes: c_int = 1;
    let size = size_of_val(&yes) as sys::socklen_t;
    // SAFETY: the request is valid during its handler, and `yes` during the call. A failure
    // only makes the answer slower.
    unsafe {
        let socket = sys::httpd_req_to_sockfd(request.connection().handle());
        sys::lwip_setsockopt(
            socket,
            sys::IPPROTO_TCP as _,
            sys::TCP_NODELAY as _,
            (&raw const yes).cast(),
            size,
        );
    }
}

fn answer(
    request: &mut Request<&mut EspHttpConnection>,
    method: &'static str,
    shown: &Shown,
    calls: &SyncSender<Work>,
) -> Result<Response, EspIOError> {
    if method != "GET" && request.header(web::GUARD).is_none() {
        return Ok(Response::error(403, "guard", web::GUARD));
    }
    // This thread is then free to open other pages during the reading.
    if (method, request.uri()) == ("POST", web::READ_LATER) {
        return Ok(match calls.try_send(Work::Read) {
            // Something else already waits: the device is busy.
            Err(TrySendError::Full(_)) => Response::error(503, "busy", "already busy"),
            _ => Response { status: 202, content_type: "application/json", body: b"{}".into() },
        });
    }
    let length = request.header("Content-Length").and_then(|length| length.parse().ok()).unwrap_or(0);
    if (method, request.uri()) == ("POST", "/api/update") {
        // Too large to be kept in memory for the main thread.
        let installed = update::install(length, None, |part| request.read(part).map_err(|e| e.to_string()));
        return Ok(match installed {
            Ok(()) => {
                restart_soon();
                Response { status: 200, content_type: "application/json", body: b"{}".into() }
            }
            Err(e) => Response::error(400, "firmware", &e),
        });
    }
    if length > MAX_BODY {
        return Ok(Response::error(413, "too_large", "request too large"));
    }
    let mut body = vec![0; length];
    let mut read = 0;
    let start = Instant::now();
    while read < length {
        // All other pages wait meanwhile.
        if start.elapsed() > PATIENCE {
            return Ok(Response::error(408, "invalid", "the request takes too long"));
        }
        match request.read(&mut body[read..])? {
            0 => return Ok(Response::error(400, "invalid", "incomplete request")),
            count => read += count,
        }
    }
    let path = request.uri().split('?').next().unwrap_or_default().into();
    let (answer, response) = sync_channel(1);
    let mut work = Some(Work::Call(Call { method, path, body, answer }));
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        match work.take().map(|work| calls.try_send(work)) {
            Some(Err(TrySendError::Full(refused))) => {
                work = Some(refused);
                thread::sleep(LOOK_EVERY);
            }
            Some(Err(TrySendError::Disconnected(_))) => break,
            // Sent, now or before.
            _ => match response.recv_timeout(LOOK_EVERY) {
                Ok(response) => return Ok(response),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            },
        }
        // A reading came first. All other requests would wait for its end with this one.
        if method == "GET"
            && let Some(answer) = shown.get(request.uri())
        {
            let Answer { content_type, ref body } = *answer;
            return Ok(Response { status: 200, content_type, body: body.clone() });
        }
    }
    Ok(Response::error(503, "busy", "no answer in time"))
}
