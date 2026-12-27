//! How the parts of each known board are connected. The camera tells which board it is: it only answers on
//! its own pins.

use esp_idf_svc::nvs::{EspDefaultNvs, EspDefaultNvsPartition};
use esp_idf_svc::sys::EspError;
use log::info;
use meter_app::{FreePin, OnBoard};

pub struct Wiring {
    /// Shown to the user, and remembered: must not change.
    pub name: &'static str,
    pub camera: CameraPins,
    /// The one that lights the meter.
    pub lamp: Option<LampPin>,
    pub card: Option<CardPins>,
    /// What the user can connect something to.
    pub free: &'static [FreePin],
}

pub struct CameraPins {
    pub power_down: Option<u8>,
    pub reset: Option<u8>,
    pub clock: u8,
    /// To talk to the sensor: data, then clock.
    pub talk: [u8; 2],
    /// From the highest bit to the lowest: Y9 to Y2 in most documents.
    pub data: [u8; 8],
    /// VSYNC, HREF and PCLK.
    pub sync: [u8; 3],
}

#[derive(Clone, Copy)]
pub enum LampPin {
    /// A simple LED.
    Dimmed(u8),
    /// A coloured one (WS2812).
    #[cfg(esp32s3)]
    Colored(u8),
}

/// With one data line. On the ESP32, the chip decides where these are.
#[derive(Clone, Copy)]
pub struct CardPins {
    #[cfg(esp32s3)]
    pub clock: u8,
    #[cfg(esp32s3)]
    pub command: u8,
    #[cfg(esp32s3)]
    pub data: u8,
    /// Another data line, not used. When it is low the card starts in another mode.
    pub select: Option<u8>,
}

const fn free(number: u8) -> FreePin {
    FreePin { number, input_only: false, on_board: None }
}

const fn light(number: u8) -> FreePin {
    FreePin { on_board: Some(OnBoard::Light), ..free(number) }
}

/// On when the pin is low.
const fn low_light(number: u8) -> FreePin {
    FreePin { on_board: Some(OnBoard::LowLight), ..free(number) }
}

#[cfg(esp32s3)]
const fn button(number: u8) -> FreePin {
    FreePin { number, input_only: true, on_board: Some(OnBoard::Button) }
}

/// The most usual first. Boards with the same camera pins must be chosen by the user, except the first of them.
#[cfg(esp32s3)]
pub const BOARDS: &[Wiring] = &[
    // The Freenove ESP32-S3-WROOM CAM, and the many boards that copy it. The camera of the ESP32-S3-EYE too.
    Wiring {
        name: "ESP32-S3 CAM",
        camera: FREENOVE,
        lamp: Some(LampPin::Colored(48)),
        card: Some(CardPins { clock: 39, command: 38, data: 40, select: None }),
        free: &[button(0), free(1), light(2), free(14), free(21), free(41), free(42), free(47)],
    },
    Wiring {
        name: "XIAO ESP32S3 Sense",
        camera: CameraPins {
            power_down: None,
            reset: None,
            clock: 10,
            talk: [40, 39],
            data: [48, 11, 12, 14, 16, 18, 17, 15],
            sync: [38, 47, 13],
        },
        lamp: None,
        card: Some(CardPins { clock: 7, command: 9, data: 8, select: Some(21) }),
        free: &[button(0), free(1), free(2), free(3), free(4), free(5), free(6), low_light(21)],
    },
    // Its connector only has the USB.
    Wiring {
        name: "M5Stack Unit CamS3",
        camera: CameraPins {
            power_down: None,
            reset: Some(21),
            clock: 11,
            talk: [17, 41],
            data: [13, 4, 10, 5, 7, 16, 15, 6],
            sync: [42, 18, 12],
        },
        lamp: None,
        card: Some(CardPins { clock: 39, command: 38, data: 40, select: None }),
        free: &[light(14)],
    },
    // The lamp is infrared.
    Wiring {
        name: "DFRobot ESP32-S3 AI CAM",
        camera: CameraPins {
            power_down: None,
            reset: None,
            clock: 5,
            talk: [8, 9],
            data: [4, 6, 7, 14, 17, 21, 18, 16],
            sync: [1, 2, 15],
        },
        lamp: Some(LampPin::Dimmed(47)),
        card: Some(CardPins { clock: 12, command: 13, data: 11, select: None }),
        free: &[button(0), light(3)],
    },
    // Without its Ethernet. 21 is a coloured light.
    Wiring {
        name: "Waveshare ESP32-S3-ETH",
        camera: CameraPins {
            power_down: Some(8),
            reset: None,
            clock: 3,
            talk: [48, 47],
            data: [18, 15, 38, 40, 42, 46, 45, 41],
            sync: [1, 2, 39],
        },
        lamp: None,
        card: Some(CardPins { clock: 7, command: 6, data: 5, select: Some(4) }),
        free: &[button(0), free(17), free(21)],
    },
    Wiring {
        name: "NULLLAB ESP32-S3 CAM",
        camera: FREENOVE,
        lamp: Some(LampPin::Dimmed(3)),
        card: Some(CardPins { clock: 39, command: 38, data: 40, select: None }),
        free: &[button(0), light(2), free(14), free(41), free(42), free(47), free(48)],
    },
];

#[cfg(esp32s3)]
const FREENOVE: CameraPins = CameraPins {
    power_down: None,
    reset: None,
    clock: 15,
    talk: [4, 5],
    data: [16, 17, 18, 12, 10, 8, 9, 11],
    sync: [6, 7, 13],
};

/// Only those with PSRAM: the models need it.
#[cfg(esp32)]
pub const BOARDS: &[Wiring] = &[
    // By AI-Thinker, and copied by many.
    Wiring {
        name: "ESP32-CAM",
        camera: CameraPins {
            power_down: Some(32),
            reset: None,
            clock: 0,
            talk: [26, 27],
            data: [35, 34, 39, 36, 21, 19, 18, 5],
            sync: [25, 23, 22],
        },
        lamp: Some(LampPin::Dimmed(4)),
        card: Some(CardPins { select: Some(13) }),
        free: &[free(12), free(13), low_light(33)],
    },
    // By Freenove, and the ESP-WROVER-KIT.
    Wiring {
        name: "ESP32-WROVER CAM",
        camera: CameraPins {
            power_down: None,
            reset: None,
            clock: 21,
            talk: [26, 27],
            data: [35, 34, 39, 36, 19, 18, 5, 4],
            sync: [25, 23, 22],
        },
        lamp: None,
        card: Some(CardPins { select: Some(13) }),
        free: &[free(13), free(32), free(33)],
    },
    Wiring {
        name: "ESP-EYE",
        camera: CameraPins {
            power_down: None,
            reset: None,
            clock: 4,
            talk: [18, 23],
            data: [36, 37, 38, 39, 35, 14, 13, 34],
            sync: [5, 27, 25],
        },
        lamp: None,
        card: None,
        free: &[light(21), light(22)],
    },
    Wiring {
        name: "M5Stack Camera",
        camera: CameraPins {
            power_down: None,
            reset: Some(15),
            clock: 27,
            talk: [25, 23],
            data: [19, 36, 18, 39, 5, 34, 35, 32],
            sync: [22, 26, 21],
        },
        lamp: None,
        card: None,
        free: &[free(4), free(13)],
    },
    // The Timer Camera too.
    Wiring {
        name: "M5Stack Camera V2",
        camera: CameraPins {
            power_down: None,
            reset: Some(15),
            clock: 27,
            talk: [22, 23],
            data: [19, 36, 18, 39, 5, 34, 35, 32],
            sync: [25, 26, 21],
        },
        lamp: None,
        card: None,
        free: &[light(2), free(4), free(13)],
    },
];

/// Which board this is: chosen by the user, or found at the first start.
pub struct Choice(EspDefaultNvs);

const CHOSEN: &str = "chosen";
const FOUND: &str = "found";

impl Choice {
    pub fn open(storage: EspDefaultNvsPartition) -> Result<Self, EspError> {
        EspDefaultNvs::new(storage, "board", true).map(Self)
    }

    fn read(&self, key: &str) -> Option<&'static Wiring> {
        let mut text = [0; 48];
        let name = self.0.get_str(key, &mut text).ok()??;
        BOARDS.iter().find(|board| board.name == name)
    }

    pub fn is_chosen(&self) -> bool {
        self.read(CHOSEN).is_some()
    }

    /// Where the camera can be. Once it is known, the pins of the others are left alone, even when it does not
    /// answer: something else may be connected to them.
    pub fn candidates(&self) -> Vec<&'static Wiring> {
        let known = self.read(CHOSEN).or_else(|| self.read(FOUND));
        known.map_or_else(|| BOARDS.iter().collect(), |board| vec![board])
    }

    pub fn remember(&self, board: &Wiring) -> Result<(), EspError> {
        if self.is_chosen() || self.read(FOUND).is_some_and(|found| found.name == board.name) {
            return Ok(());
        }
        info!("board: {}", board.name);
        self.0.set_str(FOUND, board.name)
    }

    /// From the next start. `None` looks for it again.
    pub fn choose(&self, name: Option<&str>) -> Result<(), EspError> {
        self.0.remove(FOUND)?;
        match name {
            Some(name) => self.0.set_str(CHOSEN, name),
            None => self.0.remove(CHOSEN).map(drop),
        }
    }
}
