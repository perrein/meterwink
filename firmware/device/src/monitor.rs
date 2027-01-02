//! Measures the load of the chip. Runs in the thread of the live events, so that it also answers
//! while the others work.
#![allow(unsafe_code)]

use std::ffi::CStr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

#[cfg(esp32s3)]
use esp_idf_svc::hal::temp_sensor::{TempSensor, TempSensorConfig, TempSensorDriver};
use esp_idf_svc::sys::{
    self, ESP_OK, MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM, heap_caps_get_free_size,
    heap_caps_get_largest_free_block, heap_caps_get_minimum_free_size, heap_caps_get_total_size,
};
use meter_app::{Memory, Monitor, Space, Task};

/// Counting the used blocks reads through the whole storage, which a page that asks each second would
/// make a chip at rest do all the time.
const STORAGE_EVERY: Duration = Duration::from_secs(60);

/// The one inside the chip, some degrees warmer than the air around. The ESP32 has none that works.
#[derive(Default)]
pub struct Thermometer(#[cfg(esp32s3)] Mutex<Option<TempSensorDriver<'static>>>);

impl Thermometer {
    #[cfg(esp32s3)]
    pub fn new(sensor: TempSensor<'static>) -> Self {
        let sensor = TempSensorDriver::new(&TempSensorConfig::default(), sensor)
            .and_then(|mut sensor| sensor.enable().map(|()| sensor))
            .inspect_err(|e| log::warn!("temperature: {e}"));
        Self(Mutex::new(sensor.ok()))
    }

    #[cfg(esp32s3)]
    pub fn celsius(&self) -> Option<f32> {
        self.0.lock().ok()?.as_ref()?.get_celsius().ok()
    }

    #[cfg(esp32)]
    pub fn celsius(&self) -> Option<f32> {
        None
    }
}

pub struct Meter {
    firmware: Space,
    storage: Mutex<Option<(Instant, Space)>>,
    thermometer: Arc<Thermometer>,
}

impl Meter {
    pub fn new(thermometer: Arc<Thermometer>) -> Self {
        Self { firmware: firmware(), storage: Mutex::default(), thermometer }
    }

    pub fn look(&self) -> Monitor {
        // SAFETY: only reads a clock.
        let time = unsafe { sys::esp_timer_get_time() } as u64;
        Monitor {
            time,
            cores: 2,
            tasks: tasks(),
            internal: memory(MALLOC_CAP_INTERNAL),
            external: memory(MALLOC_CAP_SPIRAM),
            storage: self.storage(),
            firmware: self.firmware,
            temperature: self.thermometer.celsius(),
        }
    }

    fn storage(&self) -> Space {
        let mut last = self.storage.lock().unwrap_or_else(PoisonError::into_inner);
        match *last {
            Some((when, space)) if when.elapsed() < STORAGE_EVERY => space,
            _ => last.insert((Instant::now(), storage())).1,
        }
    }
}

fn tasks() -> Vec<Task> {
    // Some may start in the meantime.
    // SAFETY: only reads a counter.
    let most = unsafe { sys::uxTaskGetNumberOfTasks() } as usize + 4;
    let mut found = vec![sys::TaskStatus_t::default(); most];
    // SAFETY: writes at most `most` entries, and returns how many.
    let count =
        unsafe { sys::uxTaskGetSystemState(found.as_mut_ptr(), most as u32, std::ptr::null_mut()) } as usize;
    let task = |status: &sys::TaskStatus_t| Task {
        id: status.xTaskNumber,
        // SAFETY: the name belongs to the task. Those of this firmware live as long as it, except
        // when the settings change at this very moment; the memory then still has some text.
        name: unsafe { CStr::from_ptr(status.pcTaskName) }.to_string_lossy().into_owned(),
        core: u8::try_from(status.xCoreID).ok().filter(|core| *core < 2),
        priority: status.uxCurrentPriority,
        state: match status.eCurrentState {
            sys::eTaskState_eRunning => "running",
            sys::eTaskState_eReady => "ready",
            _ => "waiting",
        },
        busy: status.ulRunTimeCounter,
        stack: status.usStackHighWaterMark,
    };
    found[..count.min(most)].iter().map(task).collect()
}

fn memory(kind: u32) -> Memory {
    // SAFETY: these only read the state of the heap.
    unsafe {
        Memory {
            size: heap_caps_get_total_size(kind),
            free: heap_caps_get_free_size(kind),
            lowest: heap_caps_get_minimum_free_size(kind),
            largest: heap_caps_get_largest_free_block(kind),
        }
    }
}

pub fn storage() -> Space {
    let (mut size, mut used) = (0, 0);
    // SAFETY: the name ends with a zero, and both numbers are valid during the call.
    let result = unsafe { sys::esp_littlefs_info(c"storage".as_ptr(), &mut size, &mut used) };
    if result == ESP_OK { Space { size, used } } else { Space::default() }
}

fn firmware() -> Space {
    // SAFETY: the partition that runs exists forever, and the others are valid during the call.
    unsafe {
        let Some(running) = sys::esp_ota_get_running_partition().as_ref() else { return Space::default() };
        let place = sys::esp_partition_pos_t { offset: running.address, size: running.size };
        let mut image = sys::esp_image_metadata_t::default();
        let result = sys::esp_image_get_metadata(&place, &mut image);
        let used = if result == ESP_OK { image.image_len as usize } else { 0 };
        Space { size: running.size as usize, used }
    }
}
