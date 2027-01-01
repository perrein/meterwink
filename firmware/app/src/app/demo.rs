//! Starts and ends the demonstration, and gives back what was there before.

use std::collections::VecDeque;

use meter_core::{Previous, Status};

use super::reading::{Stored, load_previous, meters};
use super::{App, DEMO, HISTORY, Last};
use crate::Board;
use crate::mqtt::Link;
use crate::records::demo::Demo;
use crate::records::history::{HOURS_KEPT, History, READINGS_KEPT, Reading};

/// What the demonstration replaces.
const HISTORY_BEFORE: &str = "history-before-demo.json";
const PREVIOUS_BEFORE: &str = "previous-before-demo.json";

/// What the meter shows on the photo of the pages, `web/src/base/demo.webp`. That photo never changes:
/// each reading gives this value, and all that was used before leads to it.
pub(super) const SHOWN: f64 = 15.668;
const DECIMALS: usize = 3;

/// What each hour ended with, until now.
fn hours(demo: &Demo, now: i64) -> VecDeque<(i64, f64)> {
    let hour = now.div_euclid(3600);
    (hour + 1 - HOURS_KEPT as i64..=hour).map(|h| (h, demo.at(now.min((h + 1) * 3600)))).collect()
}

/// Those that a page shows, until the one of now.
fn recent(demo: &Demo, now: i64, interval: u16) -> VecDeque<Reading> {
    let step = i64::from(interval.max(1)) * 60;
    let reading = |back: i64| {
        let time = now - back * step;
        let value = demo.at(time);
        Reading {
            time: Some(time),
            status: Status::Valid.name(),
            value: Some(format!("{value:.DECIMALS$}")),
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
        let past = self.history.of(&id);
        past.hours = hours(&demo, now);
        past.readings = recent(&demo, now, self.config.interval);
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
        // Only now: if the power fails before, the demonstration goes on, and can be stopped again.
        self.board.remove(DEMO)?;
        self.board.remove(HISTORY_BEFORE)?;
        self.board.remove(PREVIOUS_BEFORE)?;
        // Nothing stays that is not real: the camera is used again, and this tells the state.
        self.set_test_photo(None)
    }

    /// Replaces what was read of the first value by what the demonstration shows.
    pub(super) fn pretend(&mut self, readings: &mut [Last]) {
        let (Some(demo), Some(time)) = (&mut self.demo, self.board.time()) else { return };
        let (Some(last), Some(meter)) = (readings.first_mut(), self.meters.first_mut()) else { return };
        demo.lead_to(SHOWN, time);
        // The readings of before end with this one: a real one does not fit between them.
        let past = self.history.of(&last.id);
        past.hours = hours(demo, time);
        past.readings = recent(demo, time, self.config.interval);
        let minutes = f64::from(self.config.interval.max(1));
        last.change = SHOWN - demo.at(time - minutes as i64 * 60);
        last.rate_per_minute = last.change / minutes;
        last.status = Status::Valid.name();
        last.detail = None;
        last.value = Some(format!("{SHOWN:.DECIMALS$}"));
        meter.set_previous(Previous::new(SHOWN, time));
    }
}
