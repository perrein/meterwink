//! What the user connects to the free pins of the board: a lamp, a button, a relay, a contact.

use serde::Serialize;

use crate::checks::{require, slug};
use crate::fields::{fields, words};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PinConfig {
    /// Of the chip (GPIO).
    pub number: u8,
    /// In the topics, the addresses and Home Assistant.
    pub name: String,
    pub role: Role,
    /// On when the pin is at 0 V, as with a button to the ground and many relays.
    pub inverted: bool,
    /// For a button or an input: what the pin reads when nothing drives it.
    pub pull: Pull,
    /// For a strip of lights.
    pub lights: u8,
    pub color: [u8; 3],
}

impl PinConfig {
    fn blank() -> Self {
        let (number, name) = (0, String::new());
        Self { number, name, role: Role::Input, inverted: false, pull: Pull::Up, lights: 1, color: [255; 3] }
    }
}

fields!(PinConfig { number, name, role, inverted, pull, lights, color } from PinConfig::blank(), needs [number, name, role]);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Lights the meter during the photos, with the brightness of the settings of the camera.
    Lamp,
    /// The same with addressable lights (WS2812).
    Strip,
    /// The same with a lamp that is only on or off, as behind a relay: on unless the brightness is 0.
    SwitchedLamp,
    /// Shows how the device is, see [`Light`].
    Status,
    /// Reads the meter when pressed.
    Button,
    /// Only shows its state.
    Input,
    /// On or off.
    Switch,
    /// From 0 to 100 %.
    Dimmer,
}

words!(Role { "lamp" => Lamp, "strip" => Strip, "switched_lamp" => SwitchedLamp, "status" => Status, "button" => Button, "input" => Input, "switch" => Switch, "dimmer" => Dimmer });

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Pull {
    #[default]
    Up,
    Down,
    None,
}

words!(Pull { "up" => Up, "down" => Down, "none" => None });

/// What a status light shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// All is well: off.
    Off,
    /// On during a reading.
    Busy,
    /// The last reading failed, or a server does not take the values: slow.
    Problem,
    /// No network: fast.
    Offline,
}

/// A pin that the board does not need.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct FreePin {
    pub number: u8,
    /// Something of the board is on it, so it must not be driven.
    pub input_only: bool,
    /// What the board has on it, that the user may use.
    pub on_board: Option<OnBoard>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OnBoard {
    /// The one that is held at the start to write the flash: BOOT.
    Button,
    /// A small one.
    Light,
    /// The same, on when the pin is low.
    LowLight,
}

impl Role {
    pub fn is_input(self) -> bool {
        matches!(self, Self::Button | Self::Input)
    }

    /// Whether the user turns it on and off.
    pub fn is_controlled(self) -> bool {
        matches!(self, Self::Switch | Self::Dimmer)
    }

    /// Whether its state is worth telling. A button only acts, and the lamps follow the camera.
    pub(crate) fn is_shown(self) -> bool {
        self.is_controlled() || self == Self::Input
    }
}

pub(crate) fn check(pins: &[PinConfig]) -> Result<(), String> {
    for (i, pin) in pins.iter().enumerate() {
        require(slug(&pin.name, 24), "pins.name: lowercase letters, digits and dashes")?;
        let others = &pins[..i];
        require(others.iter().all(|other| other.name != pin.name), "pins.name: used twice")?;
        require(others.iter().all(|other| other.number != pin.number), "pins.number: used twice")?;
        require((1..=64).contains(&pin.lights), "pins.lights: from 1 to 64")?;
    }
    Ok(())
}

pub(crate) fn check_board(pins: &[PinConfig], free: &[FreePin]) -> Result<(), String> {
    pins.iter().try_for_each(|pin| {
        let place = free.iter().find(|place| place.number == pin.number);
        require(place.is_some(), "pins.number: not a free pin of this board")?;
        let allowed = pin.role.is_input() || place.is_some_and(|place| !place.input_only);
        require(allowed, "pins.role: this pin can only be an input")
    })
}

/// `ON`, `OFF`, or a number of percents.
pub(crate) fn level(text: &str) -> Option<u8> {
    match text.trim() {
        "ON" => Some(100),
        "OFF" => Some(0),
        number => number.parse().ok().filter(|level| *level <= 100),
    }
}
