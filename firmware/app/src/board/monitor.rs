//! What the device is busy with, for the page that shows it.

use serde::Serialize;

/// The counters grow since the start: a page compares two of these to know the load between them.
#[derive(Clone, Debug, Serialize)]
pub struct Monitor {
    /// Microseconds since the start.
    pub time: u64,
    pub cores: u8,
    pub tasks: Vec<Task>,
    /// Inside the chip, where it is fast and scarce.
    pub internal: Memory,
    /// In the PSRAM.
    pub external: Memory,
    /// For the settings, the reference photo and the models.
    pub storage: Space,
    /// The place of the firmware.
    pub firmware: Space,
    /// Of the chip, in degrees Celsius.
    pub temperature: Option<f32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Task {
    /// Different for each, unlike the name.
    pub id: u32,
    pub name: String,
    /// The core it always runs on, if any.
    pub core: Option<u8>,
    pub priority: u32,
    /// `running`, `ready` or `waiting`.
    pub state: &'static str,
    /// Microseconds of work. Starts again from 0 after 2^32.
    pub busy: u32,
    /// Bytes of its stack that were never used.
    pub stack: u32,
}

/// In bytes.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Memory {
    pub size: usize,
    pub free: usize,
    /// The least that was ever free.
    pub lowest: usize,
    /// The largest block that can be given at once.
    pub largest: usize,
}

/// In bytes.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Space {
    pub size: usize,
    pub used: usize,
}
