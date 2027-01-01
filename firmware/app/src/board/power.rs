//! How fast the chip works, and what it saves when it has nothing to do.

use serde::Serialize;

use crate::checks::require;
use crate::fields::fields;

/// In MHz. Slower, the chip would also slow the camera and the Wi-Fi down.
const SPEEDS: [u16; 3] = [80, 160, 240];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Power {
    /// In MHz, while there is work.
    pub speed: u16,
    /// Slows the chip down as soon as there is none.
    pub rest: bool,
    /// The Wi-Fi sleeps between two messages of the router while nobody looks at the pages: only the first answer comes a
    /// little later. It listens all the time otherwise, which takes more than all the rest.
    pub wifi_rest: bool,
    /// What the board takes besides the chip and the Wi-Fi, in mA at 5 V, worked out from what a USB meter showed.
    /// 0 when nobody measured it. Only for the estimate of the pages.
    pub board: u16,
}

fields!(Power { speed, rest, wifi_rest, board });

impl Default for Power {
    fn default() -> Self {
        // Many ESP32-CAM lack power at the full speed.
        Self { speed: if cfg!(small) { 160 } else { 240 }, rest: !cfg!(small), wifi_rest: true, board: 0 }
    }
}

impl Power {
    /// The slowest speed, at rest.
    pub const LEAST: u16 = SPEEDS[0];
    /// Enough for a weak power supply.
    pub const SAFE: u16 = SPEEDS[1];

    pub(crate) fn check(&self) -> Result<(), String> {
        require(SPEEDS.contains(&self.speed), "power.speed: 80, 160 or 240")?;
        require(self.board <= 1000, "power.board: at most 1000 mA")
    }
}
