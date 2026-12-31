//! Restarts the device when its main thread is stuck: nobody may be there to switch it off and on.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use esp_idf_svc::sys::EspError;
use esp_idf_svc::timer::{EspTaskTimerService, EspTimer};

use crate::crash;

/// Longer than anything it does, even with a slow network or a large memory card.
const LONGEST: u32 = 300;
const LOOK_EVERY: u32 = 10;

/// Seconds since the main thread last told that it runs.
static SILENCE: AtomicU32 = AtomicU32::new(0);

pub struct Guard {
    /// Stops when it is dropped.
    _timer: EspTimer<'static>,
}

impl Guard {
    pub fn start() -> Result<Self, EspError> {
        let timer = EspTaskTimerService::new()?.timer(|| {
            if SILENCE.fetch_add(LOOK_EVERY, Ordering::Relaxed) >= LONGEST {
                crash::stop("the main thread was stuck");
            }
        })?;
        timer.every(Duration::from_secs(LOOK_EVERY.into()))?;
        Ok(Self { _timer: timer })
    }
}

/// The main thread runs. What takes it long tells it in between.
pub fn is_well() {
    SILENCE.store(0, Ordering::Relaxed);
}
