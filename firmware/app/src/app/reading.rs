//! Takes photos, reads the meter, and compares it to what it showed before.

use std::time::{Duration, Instant};

use log::{debug, info, warn};
use meter_core::{Meter, Previous, Status, Unreadable};
use serde::Serialize;
use serde_json::{Map, Value};

use super::{App, HISTORY, Last, PREVIOUS, REFERENCE, TEST_PHOTO, mark};
use crate::board::memory::outside;
use crate::board::pins::Light;
use crate::fields::{self, Read, maybe, need};
use crate::mqtt::Link;
use crate::recognition::pipeline::{Clock, Error, ModelFile, Models, Pipeline, Report, Seen};
use crate::records::history::{History, Reading};
use crate::{Board, Camera, Config, ValueConfig, recognition::models};

/// A value that is kept for after a restart.
#[derive(Serialize)]
pub(super) struct Stored {
    /// Of the value.
    pub(super) id: String,
    pub(super) value: f64,
    pub(super) time: i64,
    /// See `Previous`.
    guessed: u64,
}

impl Read for Stored {
    fn read(json: &Value) -> Result<Self, String> {
        Ok(Self {
            id: need(json, "id")?,
            value: need(json, "value")?,
            time: need(json, "time")?,
            guessed: maybe(json, "guessed")?,
        })
    }
}

impl Stored {
    pub(super) fn find(all: &[Self], id: &str) -> Option<Previous> {
        let stored = all.iter().find(|stored| stored.id == id);
        stored.map(|&Self { value, time, guessed, .. }| Previous { value, time, guessed })
    }
}

pub(super) fn load_previous(json: Option<Vec<u8>>) -> Vec<Stored> {
    json.and_then(|json| fields::parse(&json).ok()).unwrap_or_default()
}

/// The meters of the settings, with what they showed before.
pub(super) fn meters(config: &Config, previous: impl Fn(&str) -> Option<Previous>) -> Vec<Meter> {
    let meter = |value: &ValueConfig| {
        let mut meter = Meter::new(value.meter.settings());
        if let Some(previous) = previous(&value.id) {
            meter.set_previous(previous);
        }
        meter
    };
    config.values.iter().map(meter).collect()
}

const JSON: &str = "application/json";
const JPEG: &str = "image/jpeg";
/// Seconds between two times that the same previous value is stored, to spare the flash.
const STORE_EVERY: u64 = 600;
/// No other photo is taken after this time, once the lamp is ready: a reading this slow has nearly no digit that the models agree
/// on, and the web pages wait for its end.
const PATIENCE: Duration = Duration::from_secs(8);
/// What the digits that the models disagree on may explain.
const IMPLAUSIBLE: [Status; 3] = [Status::Decreased, Status::DecreasedTooFast, Status::IncreasedTooFast];
/// What another photo may correct.
const DOUBTFUL: [Status; 4] =
    [Status::Unreadable, Status::Decreased, Status::DecreasedTooFast, Status::IncreasedTooFast];

/// For the log.
fn describe(Report { digits, needles, offsets: [(x1, y1), (x2, y2)], light, .. }: &Report) -> String {
    let list = |places: &[Option<u8>]| {
        let place = |tenths: &Option<u8>| match tenths {
            Some(tenths) => format!("{}.{}", tenths / 10, tenths % 10),
            None => "?".into(),
        };
        places.iter().map(place).collect::<Vec<_>>().join(" ")
    };
    let (digits, needles) = (list(digits), list(needles));
    format!(
        "digits {digits}, needles {needles}, markers moved by ({x1}, {y1}) and ({x2}, {y2}), light x{light:.2}"
    )
}

/// Loads what the readings need.
pub(super) fn prepare(board: &mut impl Board, config: &Config) -> Result<Pipeline, Error> {
    let reference = board.load(REFERENCE).unwrap_or_default();
    let mut model = |name: &str| {
        let content = models::load(board, name);
        let content = content.ok_or_else(|| Error::Model(format!("{name} is missing")))?;
        Ok(ModelFile::new(name, content))
    };
    let models = Models {
        digits: config.digit_models().map(|name| model(name)).collect::<Result<_, _>>()?,
        needles: model(&config.needle_model)?,
    };
    Pipeline::new(config, models, &reference)
}

impl<B: Board> App<B> {
    pub(crate) fn read(&mut self) -> &[Last] {
        self.schedule();
        self.show_meanwhile(true);
        self.board.show(Light::Busy);
        self.steps.clear();
        self.steps_speed = self.board.state().speed;
        self.last = self.look().unwrap_or_else(|error| self.failed(error));
        let mut clock = Clock::start();
        let mut hour = false;
        for last in &self.last {
            let Last { id, time, status, detail, value, change, .. } = last;
            let shown = value.as_deref().unwrap_or("no value");
            info!("reading: {id} {status} {shown} {}", detail.as_deref().unwrap_or_default());
            let reading = Reading { time: *time, status, value: value.clone(), change: *change };
            hour |= self.history.add(id, reading);
        }
        if hour && let Err(e) = self.board.store(HISTORY, &self.history.stored()) {
            // A restart would lose it.
            warn!("history: {e}");
        }
        if self.link == Link::Connected {
            self.publish_readings();
        }
        self.send_to_influx();
        self.send_to_webhook();
        // Made-up values stay here.
        if self.demo.is_none() {
            self.keep();
        }
        self.steps.push(clock.step("send"));
        self.shown.clear();
        self.tell_step(None);
        self.tell_state();
        &self.last
    }

    /// Lets pages open while the device is busy, with what it knew before.
    pub(super) fn show_meanwhile(&self, reading: bool) {
        let mut state = self.state(self.locked());
        state["reading"] = reading.into();
        self.shown.clear();
        self.shown.set("/api/state", JSON, state.to_string().as_bytes());
        for (path, body) in [
            ("/api/config", serde_json::to_vec(&self.config.without_secrets())),
            ("/api/history", serde_json::to_vec(&self.history)),
        ] {
            if let Ok(body) = body {
                self.shown.set(path, JSON, &body);
            }
        }
        if !self.last_photo.is_empty() {
            self.shown.set("/api/last.jpg", JPEG, &self.last_photo);
        }
    }

    /// The same failure for all values. They keep what they showed.
    fn failed(&self, error: Error) -> Vec<Last> {
        let (status, detail) = match error {
            Error::Photo(detail) => ("photo", detail),
            Error::Alignment(detail) => ("alignment", detail),
            Error::Model(detail) => ("model", detail),
        };
        let time = self.board.time();
        let failed = |ValueConfig { id, .. }: &ValueConfig| Last {
            id: id.clone(),
            time,
            status,
            detail: Some(detail.clone()),
            value: self.last.iter().find(|last| last.id == *id).and_then(|last| last.value.clone()),
            raw: String::new(),
            guessed: false,
            change: 0.0,
            rate_per_minute: 0.0,
            seen: None,
        };
        self.config.values.iter().map(failed).collect()
    }

    /// Reads the meter. A reflection or a digit about to turn is often gone a second later, so a
    /// doubtful reading is only believed when it happens again.
    fn look(&mut self) -> Result<Vec<Last>, Error> {
        // Each photo is compared to the values of before: a wrong reading must not count as the previous one.
        let before = self.meters.clone();
        let mut readings = Vec::new();
        let mut failure = None;
        // A test photo is always the same.
        let attempts = if self.testing || self.demo.is_some() { 1 } else { self.config.attempts };
        let patience = PATIENCE + Duration::from_millis(u64::from(self.config.camera.warm_up) * 100);
        let start = Instant::now();
        for attempt in 1..=attempts {
            match self.see() {
                Ok(seen) => {
                    failure = None;
                    let times = self.steps.iter().map(|(name, time)| format!("{name} {time} ms"));
                    debug!("{}", times.collect::<Vec<_>>().join(", "));
                    self.judge(seen, &before, &mut readings);
                }
                // Another photo would change nothing.
                Err(e @ Error::Model(_)) => return Err(e),
                Err(e) => failure = Some(e),
            }
            // A digit never read may be on the next photo. Later, nobody waits for it any more.
            let first = |last: &Last| {
                last.guessed && self.place(&last.id).is_none_or(|place| before[place].previous().is_none())
            };
            let doubtful = readings
                .iter()
                .find(|last| DOUBTFUL.iter().any(|status| status.name() == last.status) || first(last));
            let reason = match (&failure, doubtful) {
                (Some(e), _) => e.to_string(),
                (None, Some(last)) => format!("{} {} {}", last.id, last.status, last.raw),
                (None, None) => break,
            };
            if attempt == attempts || start.elapsed() > patience {
                break;
            }
            info!("trying again: {reason}");
        }
        // What was read before a failure is still good.
        match failure {
            // The demonstration goes on without the meter: its value is made up anyway.
            Some(e) if readings.is_empty() && self.demo.is_some() => {
                let mut readings = self.failed(e);
                self.pretend(&mut readings);
                Ok(readings)
            }
            Some(e) if readings.is_empty() => Err(e),
            _ => {
                self.pretend(&mut readings);
                Ok(readings)
            }
        }
    }

    /// What the camera sees, or the test photo.
    pub(crate) fn photo(&mut self, camera: &Camera) -> Result<Vec<u8>, String> {
        if self.testing {
            return self.board.load(TEST_PHOTO).ok_or_else(|| "the test photo is missing".into());
        }
        self.board.photo(camera)
    }

    /// Uses a photo instead of the camera, or `None` to use the camera again.
    pub(crate) fn set_test_photo(&mut self, photo: Option<&[u8]>) -> Result<(), String> {
        match photo {
            Some(photo) => self.board.store(TEST_PHOTO, photo)?,
            None if self.testing => self.board.remove(TEST_PHOTO)?,
            None => {}
        }
        self.testing = photo.is_some();
        self.tell_state();
        Ok(())
    }

    /// Takes a photo and reads what it shows.
    fn see(&mut self) -> Result<Vec<Seen>, Error> {
        self.tell_step(Some("photo"));
        let mut clock = Clock::start();
        let photo = self.photo(&self.config.camera.clone());
        self.board.rest();
        self.last_photo = outside(&photo.map_err(Error::Photo)?);
        self.steps.push(clock.step("photo"));
        self.tell_step(Some("read"));
        let pipeline = match &mut self.pipeline {
            Some(ready) => ready,
            none => {
                let ready = none.insert(prepare(&mut self.board, &self.config)?);
                self.steps.push(clock.step("prepare"));
                ready
            }
        };
        let seen = pipeline.read(&self.config, &self.last_photo);
        self.steps.append(&mut pipeline.steps);
        seen
    }

    /// Compares what was seen to the previous values, those of `before`. Readings that are valid already
    /// stay.
    fn judge(&mut self, seen: Vec<Seen>, before: &[Meter], readings: &mut Vec<Last>) {
        let known = self.previous();
        let (time, now) = (self.board.time(), self.now());
        let values = self.config.values.iter().zip(before).zip(&mut self.meters);
        for (i, (((value, before), meter), seen)) in values.zip(seen).enumerate() {
            let valid = readings.get(i).filter(|last| last.is_valid()).map(|last| last.guessed);
            if valid == Some(false) {
                continue;
            }
            debug!("{}: {}", value.id, describe(&seen.report));
            let mut after = before.clone();
            let mut reading = after.read(&seen.digits, &seen.needles, now);
            let repaired = value.meter.repair_doubtful && seen.sure_digits != seen.digits;
            if repaired && IMPLAUSIBLE.contains(&reading.status) {
                // Without the first digits, if the models did not agree on them.
                let mut other = before.clone();
                let second = other.read_with(Unreadable::ReplaceAll, &seen.sure_digits, &seen.needles, now);
                if second.status == Status::Valid {
                    info!("{}: {} makes no sense, {} does", value.id, reading.raw, second.raw);
                    (after, reading) = (other, second);
                }
            }
            // Nothing better than what an earlier photo gave.
            if valid.is_some() && (reading.status != Status::Valid || reading.guessed) {
                continue;
            }
            *meter = after;
            let last = Last {
                id: value.id.clone(),
                time,
                status: reading.status.name(),
                detail: None,
                value: reading.text(),
                raw: reading.raw,
                guessed: reading.guessed,
                change: reading.change,
                rate_per_minute: reading.rate_per_minute,
                seen: Some(seen.report),
            };
            match readings.get_mut(i) {
                Some(doubtful) => *doubtful = last,
                None => readings.push(last),
            }
        }
        // The time also matters after a restart: the older it is, the larger the change that is accepted.
        if self.previous() != known || now.abs_diff(self.stored) >= STORE_EVERY {
            // Failing to store it only matters after a restart.
            let _ = self.store_previous();
        }
    }

    /// Until the clock is set, as if the device had started again at once: a change is then only
    /// accepted if it is possible since the start.
    fn now(&self) -> i64 {
        self.board.time().unwrap_or_else(|| self.started.saturating_add(self.board.uptime() as i64))
    }

    /// What the next readings are compared to. A value has none before its first valid reading.
    pub(super) fn previous_values(&self) -> Vec<Stored> {
        let stored = |(value, meter): (&ValueConfig, &Meter)| {
            let Previous { value: number, time, guessed } = meter.previous()?;
            Some(Stored { id: value.id.clone(), value: number, time, guessed })
        };
        self.config.values.iter().zip(&self.meters).filter_map(stored).collect()
    }

    pub(super) fn store_previous(&mut self) -> Result<(), String> {
        self.stored = self.now();
        let json = self.stored_previous()?;
        self.board.store(PREVIOUS, &json)
    }

    pub(super) fn stored_previous(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&self.previous_values()).map_err(|e| e.to_string())
    }

    /// By `id`.
    pub(crate) fn previous(&self) -> Map<String, Value> {
        self.previous_values().into_iter().map(|previous| (previous.id, previous.value.into())).collect()
    }

    /// Of a value, among those of the settings.
    fn place(&self, id: &str) -> Option<usize> {
        self.config.values.iter().position(|value| value.id == id)
    }

    /// Corrects the value the next readings are compared to. `None` if there is no such value.
    pub(crate) fn set_previous(&mut self, id: &str, value: f64) -> Option<Result<(), String>> {
        let place = self.place(id)?;
        let time = self.now();
        self.meters.get_mut(place)?.set_previous(Previous::new(value, time));
        Some(self.store_previous())
    }

    pub(crate) fn reference(&mut self) -> Option<Vec<u8>> {
        self.board.load(REFERENCE)
    }

    pub(crate) fn set_reference(&mut self, photo: &[u8]) -> Result<(), String> {
        self.board.store(REFERENCE, photo)?;
        self.reference = Some(mark(photo));
        self.pipeline = None;
        Ok(())
    }

    /// Replaces the hours.
    pub(crate) fn set_history(&mut self, history: History) -> Result<(), String> {
        for past in history.values {
            if self.config.value(&past.id).is_some() {
                self.history.of(&past.id).hours = past.hours;
            }
        }
        self.board.store(HISTORY, &self.history.stored())
    }

    /// Takes the photo on which the settings will be made.
    pub(crate) fn take_reference(&mut self) -> Result<Vec<u8>, String> {
        let photo = self.photo(&self.config.camera.clone())?;
        self.set_reference(&photo)?;
        Ok(photo)
    }
}
