//! The lamp that lights the meter during photos.
#![allow(unsafe_code)]

use esp_idf_svc::hal::gpio::AnyIOPin;
use esp_idf_svc::hal::ledc::config::TimerConfig;
use esp_idf_svc::hal::ledc::{CHANNEL1, LedcDriver, LedcTimerDriver, TIMER1};
use esp_idf_svc::hal::units::Hertz;
use esp_idf_svc::sys::EspError;
pub use strip::Strip;

use crate::boards::LampPin;

/// Addressable lights (WS2812).
mod strip {
    use esp_idf_svc::hal::gpio::OutputPin;
    use esp_idf_svc::hal::rmt::config::{TransmitConfig, TxChannelConfig};
    use esp_idf_svc::hal::rmt::encoder::{BytesEncoder, BytesEncoderConfig};
    use esp_idf_svc::hal::rmt::{PinState, Pulse, PulseTicks, Symbol, TxChannelDriver};
    use esp_idf_svc::hal::units::Hertz;

    use super::EspError;

    pub struct Strip {
        channel: TxChannelDriver<'static>,
        lights: usize,
    }

    impl Strip {
        pub fn new(pin: impl OutputPin + 'static, lights: usize) -> Result<Self, EspError> {
            let config = TxChannelConfig { resolution: Hertz(10_000_000), ..Default::default() };
            Ok(Self { channel: TxChannelDriver::new(pin, &config)?, lights })
        }

        /// Red, green and blue.
        pub fn set(&mut self, [red, green, blue]: [u8; 3]) -> Result<(), EspError> {
            // A bit is a pulse of 0.4 or 0.8 µs in a period of 1.2 µs.
            let bit = |high, low| -> Result<Symbol, EspError> {
                Ok(Symbol::new(
                    Pulse::new(PinState::High, PulseTicks::new(high)?),
                    Pulse::new(PinState::Low, PulseTicks::new(low)?),
                ))
            };
            let config = BytesEncoderConfig {
                bit0: bit(4, 8)?,
                bit1: bit(8, 4)?,
                msb_first: true,
                ..Default::default()
            };
            let colors = [green, red, blue].repeat(self.lights);
            let encoder = BytesEncoder::with_config(&config)?;
            self.channel.send_and_wait(encoder, &colors, &TransmitConfig::default())
        }
    }
}

/// The one of the board, if there is one.
pub enum Lamp {
    None,
    Dimmed(LedcDriver<'static>),
    #[cfg(esp32s3)]
    Colored(Strip),
}

impl Lamp {
    /// The camera uses timer 0 and channel 0.
    pub fn new(
        place: Option<LampPin>,
        timer: TIMER1<'static>,
        channel: CHANNEL1<'static>,
    ) -> Result<Self, EspError> {
        // SAFETY: nothing else uses the pin of the lamp of this board.
        let pin = |number| unsafe { AnyIOPin::steal(number) };
        Ok(match place {
            None => Self::None,
            Some(LampPin::Dimmed(number)) => {
                let timer = LedcTimerDriver::new(timer, &TimerConfig::new().frequency(Hertz(5000)))?;
                Self::Dimmed(LedcDriver::new(channel, timer, pin(number))?)
            }
            #[cfg(esp32s3)]
            Some(LampPin::Colored(number)) => Self::Colored(Strip::new(pin(number), 1)?),
        })
    }

    pub fn set(&mut self, percent: u8) -> Result<(), EspError> {
        let percent = percent.min(100);
        match self {
            Self::None => Ok(()),
            Self::Dimmed(pin) => pin.set_duty(pin.get_max_duty() * u32::from(percent) / 100),
            #[cfg(esp32s3)]
            Self::Colored(light) => light.set([(u16::from(percent) * 255 / 100) as u8; 3]),
        }
    }
}
