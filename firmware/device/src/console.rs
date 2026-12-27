//! Answers the installation page through the USB cable, so that a new device gets its Wi-Fi without
//! joining its own network first.
//!
//! A request is a line `<method> <path> <body>`, as for the web API. The answer is a line
//! `@<status> <path> <body>`, among those of the log.
//!
//! A board can have two USB connectors: one goes to the serial port of the chip through another chip, and the
//! one of an ESP32-S3 goes straight into it. Some boards only have the second. The log goes out on both, so
//! requests are read on both.
#![allow(unsafe_code)]

use std::io::{self, Write};
use std::ptr;

use esp_idf_svc::sys::{esp, uart_driver_install, uart_read_bytes};
#[cfg(esp32s3)]
use esp_idf_svc::sys::{
    usb_serial_jtag_driver_config_t, usb_serial_jtag_driver_install, usb_serial_jtag_read_bytes,
};
use log::warn;
use meter_app::Response;

/// Of the USB connector, which also carries the log.
const PORT: u32 = 0;
/// Longer than any request.
const LONGEST: usize = 512;
/// Who has the cable can also read and replace all the flash. This is only what the page needs.
const ALLOWED: [(&str, &str); 4] =
    [("GET", "/api/state"), ("GET", "/api/networks"), ("PUT", "/api/network"), ("PUT", "/api/language")];

pub struct Console {
    line: Vec<u8>,
}

/// What the page asks for.
pub struct Asked {
    pub method: &'static str,
    pub path: &'static str,
    pub body: String,
}

impl Console {
    pub fn start() -> Self {
        // SAFETY: nothing else installs a driver on this port, and no queue is asked for.
        let installed =
            esp!(unsafe { uart_driver_install(PORT as _, LONGEST as _, 0, 0, ptr::null_mut(), 0) });
        if let Err(e) = installed {
            warn!("console: {e}");
        }
        #[cfg(esp32s3)]
        {
            let mut sizes =
                usb_serial_jtag_driver_config_t { tx_buffer_size: 256, rx_buffer_size: LONGEST as _ };
            // SAFETY: nothing else installs this driver, and the sizes are only read.
            if let Err(e) = esp!(unsafe { usb_serial_jtag_driver_install(&raw mut sizes) }) {
                warn!("console, USB of the chip: {e}");
            }
        }
        Self { line: Vec::new() }
    }

    /// The next byte, from either connector. This does not wait.
    fn byte() -> Option<u8> {
        let mut byte = 0_u8;
        // SAFETY: there is room for the byte asked for.
        if unsafe { uart_read_bytes(PORT as _, (&raw mut byte).cast(), 1, 0) } == 1 {
            return Some(byte);
        }
        // SAFETY: the same.
        #[cfg(esp32s3)]
        if unsafe { usb_serial_jtag_read_bytes((&raw mut byte).cast(), 1, 0) } == 1 {
            return Some(byte);
        }
        None
    }

    /// The next request, if a whole one came.
    pub fn asked(&mut self) -> Option<Asked> {
        loop {
            let byte = Self::byte()?;
            match byte {
                b'\n' => {
                    let line = std::mem::take(&mut self.line);
                    if let Some(asked) = parse(&line) {
                        return Some(asked);
                    }
                }
                _ if self.line.len() < LONGEST => self.line.push(byte),
                _ => {}
            }
        }
    }

    pub fn answer(&self, path: &str, Response { status, body, .. }: &Response) {
        // In one piece, or lines of the log could come in between.
        let line = [format!("\n@{status} {path} ").as_bytes(), body, b"\n"].concat();
        let _ = io::stdout().write_all(&line);
        let _ = io::stdout().flush();
    }
}

fn parse(line: &[u8]) -> Option<Asked> {
    let line = std::str::from_utf8(line).ok()?.trim();
    let mut parts = line.splitn(3, ' ');
    let (method, path) = (parts.next()?, parts.next()?);
    let &(method, path) = ALLOWED.iter().find(|allowed| **allowed == (method, path))?;
    Some(Asked { method, path, body: parts.next().unwrap_or_default().into() })
}
