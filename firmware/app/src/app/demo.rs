//! Starts and ends the demonstration, and gives back what was there before.

use std::collections::VecDeque;

use log::warn;
use meter_core::{Meter, Previous, Status};

use super::reading::{Stored, load_previous, meters, prepare};
use super::{App, DEMO, DEMO_PLACES, HISTORY, Last};
use crate::mqtt::Link;
use crate::records::demo::{Demo, Places};
use crate::records::history::{HOURS_KEPT, History, READINGS_KEPT, Reading};
use crate::{Board, Config, MeterConfig, RateLimit, ValueConfig};

/// What the demonstration replaces.
const HISTORY_BEFORE: &str = "history-before-demo.json";
const PREVIOUS_BEFORE: &str = "previous-before-demo.json";

/// The photo of the pages, `web/src/base/demo.webp`, as the device can read it.
const PHOTO: &[u8] = include_bytes!("demo.jpg");
/// What the meter shows on it. That photo never changes: each reading gives this value, and all that was used before
/// leads to it. Once someone has placed frames on it, it is read for real.
pub(super) const SHOWN: f64 = 15.668;
const DECIMALS: usize = 3;

/// The frames that someone placed on the photo of the demonstration. Those on the own meter stay as they are.
pub(crate) struct Example {
    pub(crate) places: Places,
    /// What they show, and its value if it is valid. Read again after a change, as the photo is always the same.
    seen: Option<(Last, Option<f64>)>,
}

impl Example {
    pub(super) fn new(places: Places) -> Self {
        Self { places, seen: None }
    }

    /// The settings may change how it is read.
    pub(super) fn forget(&mut self) {
        self.seen = None;
    }
}

/// The settings of the device, for the meter of the demonstration.
fn on_example(config: &Config, places: &Places) -> Result<Config, String> {
    let own = config.values.first().ok_or("no value")?;
    // Frames that are moved may show less than before.
    let meter = MeterConfig {
        decimal_shift: places.decimal_shift,
        allow_decrease: true,
        rate_limit: RateLimit::Off,
        ..own.meter.clone()
    };
    let value =
        ValueConfig { digits: places.digits.clone(), needles: places.needles.clone(), meter, ..own.clone() };
    Ok(Config { rotation: places.rotation, markers: Vec::new(), values: vec![value], ..config.clone() })
}

/// What each hour ended with, until now.
fn hours(demo: &Demo, now: i64) -> VecDeque<(i64, f64)> {
    let hour = now.div_euclid(3600);
    (hour + 1 - HOURS_KEPT as i64..=hour).map(|h| (h, demo.at(now.min((h + 1) * 3600)))).collect()
}

/// Those that a page shows, until the one of now.
fn recent(demo: &Demo, now: i64, interval: u16, decimals: usize) -> VecDeque<Reading> {
    let step = i64::from(interval.max(1)) * 60;
    let reading = |back: i64| {
        let time = now - back * step;
        let value = demo.at(time);
        Reading {
            time: Some(time),
            status: Status::Valid.name(),
            value: Some(format!("{value:.decimals$}")),
            change: value - demo.at(time - step),
        }
    };
    (1..READINGS_KEPT as i64).rev().map(reading).collect()
}

impl<B: Board> App<B> {
    /// Starts it, for the first value.
    pub(crate) fn start_demo(&mut self, week: &[u8]) -> Result<(), String> {
        let now = self.board.time().ok_or("the clock is not set yet")?;
        let id = self.config.values.first().ok_or("no value")?.id.clone();
        let demo = Demo::new(week, SHOWN, now).ok_or("week: two bytes for each of its 168 hours")?;
        if self.demo.is_none() {
            self.board.store(HISTORY_BEFORE, &self.history.stored())?;
            let previous = self.stored_previous()?;
            self.board.store(PREVIOUS_BEFORE, &previous)?;
        }
        self.board.store(DEMO, &demo.stored())?;
        self.forget_example()?;
        let past = self.history.of(&id);
        past.hours = hours(&demo, now);
        past.readings = recent(&demo, now, self.config.interval, DECIMALS);
        self.demo = Some(demo);
        self.board.store(HISTORY, &self.history.stored())?;
        self.tell_state();
        Ok(())
    }

    /// Whether the server gets its values too. It is not so at the start: they would stay in the
    /// history of Home Assistant.
    pub(crate) fn send_demo(&mut self, sent: bool) -> Result<(), String> {
        let demo = self.demo.as_mut().ok_or("there is no demonstration")?;
        demo.sent = sent;
        self.board.store(DEMO, &demo.stored())?;
        if self.link == Link::Connected {
            self.publish_readings();
        }
        self.tell_state();
        Ok(())
    }

    /// The values and the history come back, and the camera with them.
    pub(crate) fn stop_demo(&mut self) -> Result<(), String> {
        if self.demo.take().is_none() {
            return Ok(());
        }
        self.history = self.board.load(HISTORY_BEFORE).map(|json| History::load(&json)).unwrap_or_default();
        let previous = load_previous(self.board.load(PREVIOUS_BEFORE));
        self.meters = meters(&self.config, |id| Stored::find(&previous, id));
        self.last.clear();
        self.store_previous()?;
        self.board.store(HISTORY, &self.history.stored())?;
        self.forget_example()?;
        // Only now: if the power fails before, the demonstration goes on, and can be stopped again.
        self.board.remove(DEMO)?;
        self.board.remove(HISTORY_BEFORE)?;
        self.board.remove(PREVIOUS_BEFORE)?;
        // Nothing stays that is not real: the camera is used again, and this tells the state.
        self.set_test_photo(None)
    }

    /// From now on, the photo of the demonstration is read at these places.
    pub(crate) fn set_example(&mut self, places: Places) -> Result<(), String> {
        on_example(&self.config, &places)?.check()?;
        if self.example.as_ref().is_some_and(|example| example.places == places) {
            return Ok(());
        }
        let json = serde_json::to_vec(&places).map_err(|e| e.to_string())?;
        self.board.store(DEMO_PLACES, &json)?;
        self.example = Some(Example::new(places));
        // What was seen belongs to other frames.
        if let Some(last) = self.last.first_mut() {
            last.seen = None;
        }
        self.tell_state();
        Ok(())
    }

    fn forget_example(&mut self) -> Result<(), String> {
        if self.example.take().is_some() { self.board.remove(DEMO_PLACES) } else { Ok(()) }
    }

    /// What the photo of the demonstration shows at the places that someone chose, if there are some.
    fn read_example(&mut self, time: i64) -> Option<(Last, Option<f64>)> {
        let example = self.example.as_ref()?;
        if let Some(seen) = &example.seen {
            return Some(seen.clone());
        }
        let config = on_example(&self.config, &example.places).ok()?;
        let value = config.values.first()?;
        // Both would not always fit in the memory.
        self.pipeline = None;
        let seen = prepare(&mut self.board, &config).and_then(|mut ready| ready.read(&config, PHOTO));
        let seen = match seen {
            Ok(seen) => seen.into_iter().next()?,
            Err(e) => {
                warn!("demonstration: {e}");
                return None;
            }
        };
        let mut meter = Meter::new(value.meter.settings());
        meter.set_previous(Previous::new(SHOWN, time));
        let reading = meter.read(&seen.digits, &seen.needles, time);
        let last = Last {
            id: value.id.clone(),
            time: None,
            status: reading.status.name(),
            detail: None,
            value: reading.text(),
            raw: reading.raw,
            guessed: reading.guessed,
            change: 0.0,
            rate_per_minute: 0.0,
            seen: Some(seen.report),
        };
        let seen = (last, reading.value.filter(|_| reading.status == Status::Valid));
        self.example.as_mut()?.seen = Some(seen.clone());
        Some(seen)
    }

    /// Replaces what was read of the first value by what the demonstration shows.
    pub(super) fn pretend(&mut self, readings: &mut [Last]) {
        let Some(time) = self.board.time().filter(|_| self.demo.is_some()) else { return };
        let example = self.read_example(time);
        let Some(demo) = &mut self.demo else { return };
        let (Some(last), Some(meter)) = (readings.first_mut(), self.meters.first_mut()) else { return };
        let found = example.as_ref().and_then(|(last, value)| last.value.clone().zip(*value));
        // What the setup of someone does not show is known anyway.
        let (text, value) = found.unwrap_or_else(|| (format!("{SHOWN:.DECIMALS$}"), SHOWN));
        let decimals = text.split_once('.').map_or(0, |(_, decimals)| decimals.len());
        demo.lead_to(value, time);
        // The readings of before end with this one: a real one does not fit between them.
        let past = self.history.of(&last.id);
        past.hours = hours(demo, time);
        past.readings = recent(demo, time, self.config.interval, decimals);
        let minutes = f64::from(self.config.interval.max(1));
        last.change = value - demo.at(time - minutes as i64 * 60);
        last.rate_per_minute = last.change / minutes;
        last.status = Status::Valid.name();
        last.detail = None;
        last.value = Some(text);
        meter.set_previous(Previous::new(value, time));
        if let Some((Last { status, raw, guessed, seen, .. }, _)) = example {
            (last.status, last.raw, last.guessed, last.seen) = (status, raw, guessed, seen);
        }
    }
}
