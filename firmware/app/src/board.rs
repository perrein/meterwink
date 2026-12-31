pub(crate) mod memory;
pub(crate) mod monitor;
pub(crate) mod pins;
pub(crate) mod power;
pub(crate) mod report;
pub(crate) mod reset;
use serde::Serialize;

use crate::health::Trouble;
use crate::mqtt::{Connection, Event, Message};
use crate::services::{Request, Service};
use crate::{Addressing, Camera, Card, FreePin, Light, PinConfig, Power, Reset, WifiConfig, WifiState};

/// What the application needs from the board. Errors are texts for the log and for experts.
pub trait Board {
    /// Takes a photo now, as a JPEG file.
    fn photo(&mut self, camera: &Camera) -> Result<Vec<u8>, String>;
    /// No other photo comes soon: the lamps can go off.
    fn rest(&mut self);

    fn load(&mut self, name: &str) -> Option<Vec<u8>>;
    /// Must keep either the old or the new content if the power fails.
    fn store(&mut self, name: &str, content: &[u8]) -> Result<(), String>;

    fn remove(&mut self, name: &str) -> Result<(), String>;
    /// The names of all that was stored.
    fn files(&self) -> Vec<String>;
    /// The memory card, if there is one.
    fn card(&self) -> Option<Card>;
    /// Erases the whole card, and makes it ready to use.
    fn format_card(&mut self) -> Result<(), String>;

    /// Seconds since 1970, once the clock is set.
    fn time(&self) -> Option<i64>;
    fn set_time(&mut self, time: i64) -> Result<(), String>;
    /// Seconds since the start.
    fn uptime(&self) -> u64;
    fn state(&self) -> State;

    /// The Wi-Fi networks in reach.
    fn networks(&mut self) -> Result<Vec<Network>, String>;
    fn wifi(&self) -> WifiConfig;
    /// The last troubles of the network.
    fn troubles(&self) -> Vec<Trouble>;
    /// Remembers it. Some of it only counts from the next start.
    fn set_wifi(&mut self, config: &WifiConfig) -> Result<(), String>;
    /// Uses a fixed address, or `None` to ask the router for one, and restarts. If nobody opens the
    /// web interface at the new address, the device goes back to the one of the router.
    fn set_address(&mut self, fixed: Option<Addressing>) -> Result<(), String>;
    /// Its name on the network, and where to ask for the time. Called at start, and when they
    /// change.
    fn identify(&mut self, name: &str, time_server: &str);
    /// Connects to an MQTT server, and again each time the connection is lost. Leaves the one
    /// before; `None` only leaves it.
    fn connect(&mut self, connection: Option<&Connection>) -> Result<(), String>;
    /// Sends a message to the server.
    fn publish(&mut self, message: &Message) -> Result<(), String>;
    /// What happened since the last call, one event at a time.
    fn event(&mut self) -> Option<Event>;

    /// Sends a request, without waiting for its answer.
    fn request(&mut self, request: Request) -> Result<(), String>;
    /// How the requests went, one at a time.
    fn answer(&mut self) -> Option<(Service, Result<(), String>)>;

    /// Downloads a small file, in the background.
    fn fetch_release(&mut self, url: &str) -> Result<(), String>;
    /// Downloads a firmware and installs it for the next start, in the background, if it has this signature of
    /// the project.
    fn fetch_firmware(&mut self, url: &str, signature: &[u8]) -> Result<(), String>;
    /// How these go, one step at a time.
    fn fetched(&mut self) -> Option<Fetched>;

    /// Called at start, and when it changes.
    fn set_power(&mut self, power: &Power);

    /// The pins that the user can connect something to.
    fn free_pins(&self) -> &'static [FreePin];
    /// The names of the boards that this firmware knows.
    fn boards(&self) -> Vec<&'static str>;
    /// Uses the pins of this one from the next start, or finds out by itself which one it is.
    fn set_board(&mut self, name: Option<&str>) -> Result<(), String>;
    /// Uses these pins and leaves those before. All outputs are then off. Returns those that failed,
    /// and why.
    fn set_pins(&mut self, pins: &[PinConfig]) -> Vec<(u8, String)>;
    /// Sets an output, from 0 to 100 %.
    fn write_pin(&mut self, number: u8, level: u8) -> Result<(), String>;
    /// Which input was turned on or off since the last call, one at a time. Also tells the first
    /// state of each.
    fn pin_change(&mut self) -> Option<(u8, bool)>;

    /// Changes the status lights, if there are any.
    fn show(&mut self, light: Light);

    /// The technical report of the last crash, for a debugger.
    fn crash_report(&mut self) -> Option<Vec<u8>>;
    fn forget_crash(&mut self);

    /// What someone asked for with the button of the board, or with its power.
    fn asked_reset(&mut self) -> Option<Reset>;
    /// Makes itself easy to find from the next start, for a while: with its own network next to the one it
    /// joins, and an address from the router.
    fn welcome(&mut self) -> Result<(), String>;
    /// Restarts, once the answer in progress has been sent.
    fn restart(&mut self);
}

/// News of a download.
#[derive(Clone, Debug)]
pub enum Fetched {
    Release(Result<Vec<u8>, String>),
    /// How much of the firmware is installed, in percent.
    Part(u8),
    Installed(Result<(), String>),
}

#[derive(Clone, Debug, Serialize)]
pub struct State {
    pub board: &'static str,
    /// By the user. Found by itself otherwise.
    pub board_chosen: bool,
    /// Its sensor, such as `OV2640`. `None` when it does not answer.
    pub camera: Option<&'static str>,
    /// Whether the board has one that lights the meter.
    pub lamp: bool,
    /// As in the names of the firmware files: `esp32` or `esp32s3`.
    pub chip: &'static str,
    /// Different for each device: letters, digits and `-`.
    pub id: String,
    /// Seconds since the start.
    pub uptime: u64,
    pub free_memory: usize,
    /// In MHz, while there is work. Less than the setting after the power was too weak.
    pub speed: u16,
    /// Of the chip, in degrees Celsius, if it can tell.
    pub temperature: Option<i8>,
    /// The network joined. `None` when there is only the one of the device.
    pub network: Option<Network>,
    pub wifi: WifiState,
    pub address: String,
    /// All about this address, once a network is joined.
    pub addressing: Option<Addressing>,
    /// Whether the user chose the address.
    pub fixed_address: bool,
    /// How far the camera can zoom, in percent. 100 if it cannot.
    pub most_zoom: u16,
    /// Why the device stopped by itself, until the user has seen it.
    pub crash: Option<Crash>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Crash {
    pub reason: String,
    /// Whether there is a report.
    pub report: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Network {
    pub name: String,
    /// In dBm, from about -90 (weak) to -30.
    pub signal: i8,
    pub secured: bool,
}
