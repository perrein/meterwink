//! The speed of the chip.
#![allow(unsafe_code)]

use esp_idf_svc::sys::{EspError, esp, esp_pm_config_t, esp_pm_configure};
use meter_app::Power;

/// Any thread with work brings the full speed back, within some microseconds. Returns this speed.
pub fn set(power: &Power, weak: bool) -> Result<u16, EspError> {
    // The full speed may be what the power supply could not stand.
    let speed = if weak { power.speed.min(Power::SAFE) } else { power.speed };
    let config = esp_pm_config_t {
        max_freq_mhz: speed.into(),
        min_freq_mhz: if power.rest { Power::LEAST } else { speed }.into(),
        light_sleep_enable: false,
    };
    // SAFETY: the function copies the settings.
    esp!(unsafe { esp_pm_configure((&raw const config).cast()) })?;
    Ok(speed)
}
