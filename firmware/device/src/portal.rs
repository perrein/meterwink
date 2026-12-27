//! Opens the pages by themselves on a phone that joins the network of the device.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use log::warn;
use meter_app::portal;

/// The device on its own network. Its pages know this address too.
pub const HERE: Ipv4Addr = Ipv4Addr::new(192, 168, 71, 1);
pub const PAGE: &str = "http://192.168.71.1/";

static OPEN: AtomicBool = AtomicBool::new(false);

/// Whether the network of the device is there. It then stays until the next start.
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Answers all questions for names from now on.
pub fn open() {
    if OPEN.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Err(e) = crate::spawn(c"portal", 4096, || {
        if let Err(e) = answer() {
            warn!("names: {e}");
        }
    }) {
        warn!("names: {e}");
    }
}

fn answer() -> std::io::Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 53))?;
    let mut question = [0; 512];
    loop {
        let Ok((length, from)) = socket.recv_from(&mut question) else {
            thread::sleep(Duration::from_secs(1));
            continue;
        };
        // On another network, these names are the business of its router.
        let near = matches!(from, SocketAddr::V4(from) if from.ip().octets()[..3] == HERE.octets()[..3]);
        if near && let Some(answer) = portal::answer(&question[..length], HERE) {
            let _ = socket.send_to(&answer, from);
        }
    }
}
