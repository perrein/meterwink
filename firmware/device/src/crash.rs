//! What is left of a crash after the restart: its reason, and on boards with enough room a report
//! for a debugger, which ESP-IDF writes in a partition of the flash.
#![allow(unsafe_code)]

use std::cell::UnsafeCell;
use std::panic;
use std::sync::atomic::{AtomicBool, Ordering};

use esp_idf_svc::hal::reset::ResetReason;
use log::warn;
use meter_app::Crash;

const LONGEST: usize = 200;
/// The memory has random content after a power cut.
const MARK: u32 = 0x4D45_5445;

/// The message of a panic, in memory that a restart does not erase.
struct Kept(UnsafeCell<Message>);

#[derive(Clone, Copy)]
#[repr(C)]
struct Message {
    mark: u32,
    length: u32,
    text: [u8; LONGEST],
}

// SAFETY: only written during a panic, which ends in a restart, and only read at start.
unsafe impl Sync for Kept {}

#[unsafe(link_section = ".rtc_noinit")]
static KEPT: Kept = Kept(UnsafeCell::new(Message { mark: 0, length: 0, text: [0; LONGEST] }));

/// Room for the last lines of the log, about fifty. A restart does not erase it either.
const LOG: usize = 4096;

struct Log(UnsafeCell<[u8; LOG]>);

// SAFETY: only `memory` uses it, once.
unsafe impl Sync for Log {}

#[unsafe(link_section = ".rtc_noinit")]
static LINES: Log = Log(UnsafeCell::new([0; LOG]));

/// The memory for the log, the first time only.
pub fn memory() -> Option<&'static mut [u8]> {
    static TAKEN: AtomicBool = AtomicBool::new(false);
    let first = !TAKEN.swap(true, Ordering::Relaxed);
    // SAFETY: nobody else has it, and any content is valid.
    first.then(|| unsafe { LINES.0.get().as_mut() }).flatten().map(|lines| &mut lines[..])
}

/// What the next start finds.
fn keep(text: &str) {
    let mut message = Message { mark: MARK, length: 0, text: [0; LONGEST] };
    let length = text.len().min(LONGEST);
    message.text[..length].copy_from_slice(&text.as_bytes()[..length]);
    message.length = length as u32;
    // SAFETY: see `Kept`.
    unsafe { KEPT.0.get().write_volatile(message) };
}

/// Restarts the device as after a crash, with a report about all threads.
pub fn stop(why: &str) -> ! {
    keep(why);
    std::process::abort()
}

/// Whether the device restarted because its power supply was too weak.
pub fn is_weak() -> bool {
    matches!(ResetReason::get(), ResetReason::Brownout)
}

/// For the log, and for the pages, which explain the word "Brownout".
pub fn name(reason: ResetReason) -> &'static str {
    match reason {
        ResetReason::Software => "Software",
        ResetReason::ExternalPin => "ExternalPin",
        ResetReason::Watchdog => "Watchdog",
        ResetReason::Sdio => "Sdio",
        ResetReason::Panic => "Panic",
        ResetReason::InterruptWatchdog => "InterruptWatchdog",
        ResetReason::PowerOn => "PowerOn",
        ResetReason::Brownout => "Brownout",
        ResetReason::TaskWatchdog => "TaskWatchdog",
        ResetReason::DeepSleep => "DeepSleep",
        ResetReason::USBPeripheral => "USBPeripheral",
        ResetReason::JTAG => "JTAG",
        ResetReason::EfuseError => "EfuseError",
        ResetReason::PowerGlitch => "PowerGlitch",
        ResetReason::CPULockup => "CPULockup",
        _ => "Unknown",
    }
}

/// Returns why the device restarted, if it was a crash. Keeps the message of the next one.
pub fn start() -> Option<Crash> {
    // SAFETY: nothing else uses it yet. Any content is a valid `Message`.
    let kept = unsafe { KEPT.0.get().read_volatile() };
    // SAFETY: as above.
    unsafe { (&raw mut (*KEPT.0.get()).mark).write_volatile(0) };
    let print = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        keep(info.payload_as_str().unwrap_or("panic"));
        print(info);
    }));

    let reason = ResetReason::get();
    let crashed = matches!(
        reason,
        ResetReason::Panic
            | ResetReason::Watchdog
            | ResetReason::InterruptWatchdog
            | ResetReason::TaskWatchdog
            | ResetReason::Brownout
    );
    let report = report::exists();
    if !crashed && !report {
        return None;
    }
    let text = kept.text.get(..kept.length as usize).filter(|_| crashed && kept.mark == MARK);
    let reason = match text {
        Some(text) => String::from_utf8_lossy(text).replace('\n', " "),
        None if crashed => name(reason).into(),
        None => "an earlier crash".into(),
    };
    warn!("the device crashed: {reason}");
    Some(Crash { reason, report })
}

pub use report::{forget, read};

/// Written by ESP-IDF, see `CONFIG_ESP_COREDUMP_ENABLE_TO_FLASH`.
#[cfg(esp32s3)]
mod report {
    use esp_idf_svc::sys::{
        self, ESP_OK, esp_err_t, esp_partition_find_first, esp_partition_read,
        esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_DATA_COREDUMP,
        esp_partition_type_t_ESP_PARTITION_TYPE_DATA,
    };

    // `esp_core_dump.h`, which esp-idf-sys leaves out.
    unsafe extern "C" {
        fn esp_core_dump_image_get(address: *mut usize, size: *mut usize) -> esp_err_t;
        fn esp_core_dump_image_erase() -> esp_err_t;
    }

    fn size() -> Option<usize> {
        let (mut address, mut size) = (0, 0);
        // SAFETY: both are valid during the call. Fails when there is no complete report.
        let result = unsafe { esp_core_dump_image_get(&mut address, &mut size) };
        (result == ESP_OK).then_some(size)
    }

    pub fn exists() -> bool {
        size().is_some()
    }

    pub fn read() -> Option<Vec<u8>> {
        let mut content = vec![0; size()?];
        // SAFETY: partitions exist forever, and the length is that of the buffer.
        let result = unsafe {
            let partition = esp_partition_find_first(
                esp_partition_type_t_ESP_PARTITION_TYPE_DATA,
                esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_DATA_COREDUMP,
                std::ptr::null(),
            );
            if partition.is_null() {
                return None;
            }
            esp_partition_read(partition, 0, content.as_mut_ptr().cast(), content.len())
        };
        (result == sys::ESP_OK).then_some(content)
    }

    pub fn forget() {
        // SAFETY: has no condition. A failure only shows the report again.
        unsafe { esp_core_dump_image_erase() };
    }
}

/// The flash of the ESP32-CAM has no room for it.
#[cfg(esp32)]
mod report {
    pub fn exists() -> bool {
        false
    }

    pub fn read() -> Option<Vec<u8>> {
        None
    }

    pub fn forget() {}
}
