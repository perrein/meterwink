//! Everything the device does, except what depends on the board: that part is behind the
//! [`Board`] trait, so the same code runs in the simulator (`examples/simulator.rs`).

mod app;
mod board;
mod checks;
mod config;
mod fields;
mod network;
mod recognition;
mod records;
mod release;
mod sending;
mod time;
pub mod web;

pub use app::App;
pub use board::monitor::{Memory, Monitor, Space, Task};
pub use board::pins::{FreePin, Light, OnBoard, PinConfig, Pull, Role};
pub use board::power::Power;
pub use board::reset::{Held, Hold, Reset, STARTS};
pub use board::{Board, Crash, Fetched, Network, State};
pub use config::{Camera, Config, MeterConfig, Needle, RateLimit, Rect, ValueConfig};
pub use network::access::{Access, AccessConfig, Gate};
pub use network::addressing::Addressing;
pub use network::health;
pub use network::plan;
pub use network::portal;
pub use network::trust::Trust;
pub use network::wifi::{Known, WifiConfig, WifiState};
pub use recognition::pipeline::{ModelFile, Models, Pipeline};
pub use records::archive::{ArchiveConfig, Card};
pub use records::journal;
pub use records::kept::Kept;
pub use release::{SIGNING_KEY, VERSION};
pub use sending::{mqtt, services};
pub use web::api::Response;
pub use web::live::Live;
pub use web::shown::{Answer, Shown};
