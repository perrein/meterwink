//! Lets someone back in who cannot open the pages any more: with the button of the board held for some
//! seconds, or with its power, coming back several times in a row.

use std::time::{Duration, Instant};

use esp_idf_svc::hal::reset::ResetReason;
use esp_idf_svc::nvs::{EspDefaultNvs, EspDefaultNvsPartition};
use esp_idf_svc::sys::EspError;
use log::{info, warn};
use meter_app::{Reset, STARTS};

#[cfg(esp32s3)]
pub use button::Button;

/// A device that runs for so long was not switched off again at once.
const STEADY: Duration = Duration::from_secs(10);
const COUNT: &str = "starts";

/// Counts how often the power came back, each time only for some seconds.
pub struct Starts {
    settings: EspDefaultNvs,
    start: Instant,
    counted: bool,
    asked: bool,
}

impl Starts {
    pub fn count(storage: EspDefaultNvsPartition) -> Result<Self, EspError> {
        let settings = EspDefaultNvs::new(storage, "rescue", true)?;
        let before = settings.get_u8(COUNT)?.unwrap_or(0);
        // A device that stops by itself again and again must not lose its password.
        let count = if ResetReason::get() == ResetReason::PowerOn { before + 1 } else { 0 };
        let asked = count >= STARTS;
        let kept = if asked { 0 } else { count };
        if kept != before {
            settings.set_u8(COUNT, kept)?;
        }
        if count > 1 {
            info!("started {count} times in a row");
        }
        Ok(Self { settings, start: Instant::now(), counted: kept > 0, asked })
    }

    /// Whether someone asks for help.
    pub fn is_asked(&self) -> bool {
        self.asked
    }

    /// To be called regularly.
    pub fn asked(&mut self) -> Option<Reset> {
        if self.counted && self.start.elapsed() > STEADY {
            self.counted = false;
            if let Err(e) = self.settings.set_u8(COUNT, 0) {
                warn!("starts: {e}");
            }
        }
        std::mem::take(&mut self.asked).then_some(Reset::Access)
    }
}

/// The BOOT button. The one of the ESP32-CAM is on the clock of the camera, and cannot be read.
#[cfg(esp32s3)]
mod button {
    #![allow(unsafe_code)]

    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::SyncSender;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use esp_idf_svc::sys::{EspError, gpio_get_level, gpio_input_enable};
    use esp_idf_svc::timer::{EspTaskTimerService, EspTimer};
    use meter_app::{Held, Hold, PinConfig, Reset, Role};

    use crate::server::Work;

    const PIN: u8 = 0;
    const LOOK_EVERY: Duration = Duration::from_millis(100);

    pub struct Button {
        held: Arc<Mutex<Held>>,
        /// Whether the pin is still the one of the button.
        free: Arc<AtomicBool>,
        _timer: EspTimer<'static>,
    }

    impl Button {
        /// Looks at it from a timer: the main thread can be busy with a reading.
        pub fn new(wake: SyncSender<Work>) -> Result<Self, EspError> {
            let (held, free) = (Arc::new(Mutex::new(Held::No)), Arc::new(AtomicBool::new(true)));
            let (shared, usable) = (held.clone(), free.clone());
            let (start, mut hold) = (Instant::now(), Hold::default());
            let timer = EspTaskTimerService::new()?.timer(move || {
                if !usable.load(Ordering::Relaxed) {
                    hold = Hold::default();
                    return;
                }
                let now = hold.look(is_down(), start.elapsed().as_millis() as u64);
                let mut held = shared.lock().unwrap_or_else(PoisonError::into_inner);
                // What was asked stays until the main thread has seen it.
                if !matches!(*held, Held::Released(_)) {
                    *held = now;
                }
                if *held != Held::No {
                    // When it is full, the main thread is awake already.
                    let _ = wake.try_send(Work::Wake);
                }
            })?;
            timer.every(LOOK_EVERY)?;
            Ok(Self { held, free, _timer: timer })
        }

        /// The user can connect something else to its pin, that may hold it down for as long as it wants.
        pub fn share(&self, pins: &[PinConfig]) {
            let free = pins.iter().all(|pin| pin.number != PIN || pin.role == Role::Button);
            self.free.store(free, Ordering::Relaxed);
        }

        /// What letting it go would ask for, while it is held.
        pub fn held(&self) -> Option<Reset> {
            match *self.held.lock().unwrap_or_else(PoisonError::into_inner) {
                Held::For(reset) => Some(reset),
                _ => None,
            }
        }

        pub fn asked(&self) -> Option<Reset> {
            let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            let Held::Released(reset) = *held else { return None };
            *held = Held::No;
            Some(reset)
        }
    }

    fn is_down() -> bool {
        // SAFETY: only reads the pin. It has a resistor on the board that keeps it up, and leaving it after
        // it was used for something of the user switches its input off.
        unsafe {
            gpio_input_enable(i32::from(PIN));
            gpio_get_level(i32::from(PIN)) == 0
        }
    }
}
