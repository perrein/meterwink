//! The settings and the reference photo, in a partition of the flash.
#![allow(unsafe_code)]

use std::{fs, io};

use esp_idf_svc::fs::littlefs::Littlefs;
use esp_idf_svc::io::vfs::MountedLittlefs;
use esp_idf_svc::sys::EspError;
use log::warn;

const PARTITION: &str = "storage";
const FOLDER: &str = "/storage";

/// Only models are large enough to fill it. This stays free for the rest, each written next to its old version: the
/// settings, the history and a new reference photo.
const RESERVE: usize = 48 << 10;

pub struct Storage(#[allow(dead_code)] MountedLittlefs<Littlefs<()>>);

impl Storage {
    pub fn open() -> Result<Self, EspError> {
        // SAFETY: only this function uses the partition, and it is called once.
        let partition = || unsafe { Littlefs::new_partition(PARTITION) };
        let mount = || MountedLittlefs::mount(partition()?, FOLDER);
        // All is lost when it is formatted: a failure that a second look does not find again is no reason for it.
        let mounted = mount().or_else(|_| mount()).or_else(|e| {
            warn!("storage: {e}, formatting it. This is normal on a new device.");
            let mut partition = partition()?;
            partition.format()?;
            MountedLittlefs::mount(partition, FOLDER)
        });
        mounted.map(Self)
    }

    pub fn load(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(format!("{FOLDER}/{name}")).ok()
    }

    /// The old content is replaced at once, when the new one is complete.
    pub fn store(&self, name: &str, content: &[u8]) -> io::Result<()> {
        if name.ends_with(".tflite") {
            let space = crate::monitor::storage();
            if space.used + content.len() + RESERVE > space.size {
                return Err(io::ErrorKind::StorageFull.into());
            }
        }
        let new = format!("{FOLDER}/new");
        let result = fs::write(&new, content).and_then(|()| fs::rename(&new, format!("{FOLDER}/{name}")));
        if result.is_err() {
            // What was written of it takes the place that was missing.
            let _ = fs::remove_file(&new);
        }
        result
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        fs::remove_file(format!("{FOLDER}/{name}"))
    }

    pub fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(FOLDER).into_iter().flatten().flatten();
        entries.filter_map(|entry| entry.file_name().into_string().ok()).collect()
    }
}
