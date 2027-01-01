//! Replaces the firmware with one received over the network, from a browser or from GitHub.
//!
//! It goes to the other of two places in the flash. If it stops before being confirmed, the next
//! start is with the old one again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use esp_idf_svc::ota::{EspOta, SlotState};
use esp_idf_svc::sys::{EspError, OTA_WITH_SEQUENTIAL_WRITES};
use log::{info, warn};
use meter_app::{Fetched, web};

use crate::http;
use crate::signature::{Digest, is_signed};

#[cfg(esp32)]
pub const CHIP: &str = "esp32";
#[cfg(esp32s3)]
pub const CHIP: &str = "esp32s3";

/// Whether a firmware is being received: the network must then stay.
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn is_running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

/// Smaller files cannot be a firmware.
const SMALLEST: usize = 256 * 1024;
/// No reading starts meanwhile, nor does any page open: a network this slow must wait for a better day.
const LONGEST: Duration = Duration::from_secs(900);

/// Writes `length` bytes given by `read`, which returns how many it put in its argument. A firmware that the
/// device fetched by itself must have the `signature` of the project. One that its owner gave in the pages has
/// none: they chose the file.
pub fn install(
    length: usize,
    signature: Option<&[u8]>,
    read: impl FnMut(&mut [u8]) -> Result<usize, String>,
) -> Result<(), String> {
    RUNNING.store(true, Ordering::Relaxed);
    let result = write(length, signature, read);
    RUNNING.store(false, Ordering::Relaxed);
    result
}

fn write(
    length: usize,
    signature: Option<&[u8]>,
    mut read: impl FnMut(&mut [u8]) -> Result<usize, String>,
) -> Result<(), String> {
    let text = |e: EspError| e.to_string();
    if length < SMALLEST {
        return Err("not a firmware file".into());
    }
    let mut ota = EspOta::new().map_err(|_| "another update is in progress")?;
    // Erases the flash as it goes, instead of keeping the browser waiting at the start.
    let mut update =
        ota.initiate_update_with_known_size(OTA_WITH_SEQUENTIAL_WRITES as usize).map_err(text)?;
    let mut part = vec![0; 4096];
    let mut done = 0;
    let mut digest = Digest::new();
    let start = Instant::now();
    while done < length {
        if start.elapsed() > LONGEST {
            return Err("the network is too slow".into());
        }
        let wanted = part.len().min(length - done);
        let count = read(&mut part[..wanted])?;
        if count == 0 {
            return Err("incomplete file".into());
        }
        if done == 0 {
            web::check_firmware(&part[..count])?;
        }
        digest.add(&part[..count]);
        update.write(&part[..count]).map_err(text)?;
        done += count;
    }
    // Before it can ever start. Dropped, what was written is never used.
    if let Some(signature) = signature
        && !is_signed(&digest.finish(), signature)
    {
        return Err("this firmware is not signed by the project: it was not installed".into());
    }
    // Checks the whole file, and that it is for this chip.
    update.complete().map_err(|e| format!("the file is damaged, or for another board ({e})"))?;
    info!("new firmware installed");
    Ok(())
}

/// Downloads, each in a thread of its own that ends with it.
#[derive(Default)]
pub struct Fetching(Option<Receiver<Fetched>>);

/// Larger answers cannot be a `release.json`.
const LARGEST_RELEASE: usize = 16 * 1024;
/// Most of it is for the handshake of TLS.
const STACK: usize = 12 * 1024;

impl Fetching {
    pub fn release(&mut self, url: &str) -> Result<(), String> {
        self.start(url, |url, news| {
            let _ = news.send(Fetched::Release(fetch(url)));
        })
    }

    pub fn firmware(&mut self, url: &str, signature: &[u8]) -> Result<(), String> {
        let signature = signature.to_owned();
        self.start(url, move |url, news| {
            let done = fetch_firmware(url, &signature, news);
            let _ = news.send(Fetched::Installed(done));
        })
    }

    fn start(
        &mut self,
        url: &str,
        work: impl FnOnce(&str, &Sender<Fetched>) + Send + 'static,
    ) -> Result<(), String> {
        let (news, received) = channel();
        let url = url.to_owned();
        crate::spawn(c"update", STACK, move || work(&url, &news)).map_err(|e| e.to_string())?;
        self.0 = Some(received);
        Ok(())
    }

    pub fn news(&self) -> Option<Fetched> {
        self.0.as_ref()?.try_recv().ok()
    }
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let (mut answer, _) = http::get(url)?;
    let (mut content, mut part) = (Vec::new(), [0; 512]);
    loop {
        match answer.read(&mut part).map_err(|e| e.to_string())? {
            0 => return Ok(content),
            _ if content.len() > LARGEST_RELEASE => return Err("not a release".into()),
            count => content.extend(&part[..count]),
        }
    }
}

fn fetch_firmware(url: &str, signature: &[u8], news: &Sender<Fetched>) -> Result<(), String> {
    let (mut answer, length) = http::get(url)?;
    let (mut done, mut told) = (0, 0);
    install(length, Some(signature), |part| {
        let count = answer.read(part).map_err(|e| e.to_string())?;
        done += count;
        let percent = (done * 100 / length) as u8;
        // Pages receive the whole state each time.
        if percent >= told + 5 {
            told = percent;
            let _ = news.send(Fetched::Part(percent));
        }
        Ok(count)
    })
}

/// Whether this firmware is new, and not kept yet.
pub fn is_on_trial() -> bool {
    let state = EspOta::new().and_then(|ota| Ok(ota.get_running_slot()?.state));
    state.is_ok_and(|state| state == SlotState::Unverified)
}

/// To be called once the device works: a new firmware then stays.
pub fn confirm() {
    let confirmed = EspOta::new().and_then(|mut ota| {
        let new = ota.get_running_slot()?.state == SlotState::Unverified;
        if new {
            ota.mark_running_slot_valid()?;
            info!("the new firmware works, it is kept");
        }
        Ok(())
    });
    if let Err(e) = confirmed {
        warn!("update: {e}");
    }
}
