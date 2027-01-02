//! What was read before: the value at the end of each hour, and the last readings.
//!
//! Hours rather than days, so that the browser can group them into days of its own time zone.

use std::collections::VecDeque;

use meter_core::Status;
use serde::{Deserialize, Serialize};

use crate::checks::decimal;
use crate::fields::check_pieces;

/// Five weeks: enough for a month next to the one before.
pub const HOURS_KEPT: usize = 35 * 24;
pub const READINGS_KEPT: usize = 24;
/// Of the JSON of a history that is restored: several times what four values have.
const MOST_PIECES: usize = 32_768;

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    pub values: Vec<Past>,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Past {
    /// Of the value.
    pub id: String,
    /// Hour since 1970 and the last valid value read during it, oldest first.
    pub hours: VecDeque<(i64, f64)>,
    /// The last readings, valid or not, oldest first. Never stored.
    #[serde(skip_deserializing)]
    pub readings: VecDeque<Reading>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reading {
    pub time: Option<i64>,
    pub status: &'static str,
    pub value: Option<String>,
    pub change: f64,
}

impl History {
    pub fn load(json: &[u8]) -> Self {
        Self::from_json(json).unwrap_or_default()
    }

    /// With `serde`, unlike the settings: a `Value` of thousands of numbers would take too much memory.
    pub fn from_json(json: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(json).map_err(|e| e.to_string())
    }

    /// The same, from someone who may send anything.
    pub fn received(json: &[u8]) -> Result<Self, String> {
        check_pieces(json, MOST_PIECES)?;
        Self::from_json(json)
    }

    /// Whether a restored history can be used: in order, not too long, and with real values.
    pub fn is_sound(&self) -> bool {
        self.values.iter().all(|Past { hours, .. }| {
            let ordered = hours.iter().zip(hours.iter().skip(1)).all(|(a, b)| a.0 < b.0);
            ordered && hours.len() <= HOURS_KEPT && hours.iter().all(|(_, value)| *value >= 0.0)
        })
    }

    /// What to store: the hours only, the readings are only of interest while the device runs.
    pub fn stored(&self) -> Vec<u8> {
        // Not with `json!`, which would first make thousands of small pieces in the memory inside the chip.
        #[derive(Serialize)]
        struct Hours<'a> {
            id: &'a str,
            hours: &'a VecDeque<(i64, f64)>,
        }
        #[derive(Serialize)]
        struct Stored<'a> {
            values: Vec<Hours<'a>>,
        }
        let values = self.values.iter().map(|Past { id, hours, .. }| Hours { id, hours }).collect();
        serde_json::to_vec(&Stored { values }).unwrap_or_default()
    }

    /// Starts one if needed.
    pub fn of(&mut self, id: &str) -> &mut Past {
        let known = self.values.iter().position(|past| past.id == id);
        let place = known.unwrap_or_else(|| {
            self.values.push(Past { id: id.into(), ..Past::default() });
            self.values.len() - 1
        });
        &mut self.values[place]
    }

    /// Completes the hours after a restart: they are only stored when one starts, but the last value is stored
    /// with each reading that changes it. Otherwise what was used since would count for the hour of the restart.
    pub fn complete(&mut self, id: &str, time: i64, value: f64) {
        self.of(id).set(time.div_euclid(3600), value);
    }

    /// Returns whether a new hour started, which is when the hours are worth storing.
    pub fn add(&mut self, id: &str, reading: Reading) -> bool {
        self.of(id).add(reading)
    }
}

impl Past {
    fn add(&mut self, reading: Reading) -> bool {
        let value = reading.value.as_ref().filter(|_| reading.status == Status::Valid.name());
        let value = value.and_then(|value| decimal(value));
        let hour = reading.time.map(|time| time.div_euclid(3600));
        if self.readings.len() == READINGS_KEPT {
            self.readings.pop_front();
        }
        self.readings.push_back(reading);
        hour.zip(value).is_some_and(|(hour, value)| self.set(hour, value))
    }

    /// Returns whether this hour is a new one.
    fn set(&mut self, hour: i64, value: f64) -> bool {
        match self.hours.back_mut() {
            Some(last) if last.0 == hour => {
                last.1 = value;
                false
            }
            // A clock set backwards: the hours must stay in order.
            Some(last) if last.0 > hour => false,
            _ => {
                if self.hours.len() == HOURS_KEPT {
                    self.hours.pop_front();
                }
                self.hours.push_back((hour, value));
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(time: i64, status: &'static str, value: &str) -> Reading {
        Reading { time: Some(time), status, value: Some(value.into()), change: 0.0 }
    }

    #[test]
    fn one_value_per_hour() {
        let mut history = History::default();
        assert!(history.add("main", reading(7200, "valid", "1.5")));
        assert!(!history.add("main", reading(7300, "valid", "1.6")));
        assert!(!history.add("main", reading(7400, "decreased", "1.6")));
        assert!(!history.add("main", reading(3600, "valid", "1.0")));
        assert!(history.add("main", reading(10_800, "valid", "1.7")));
        assert_eq!(history.values[0].hours, [(2, 1.6), (3, 1.7)]);
        assert_eq!(history.values[0].readings.len(), 5);

        history.add("other", reading(10_800, "valid", "7"));
        let again = History::load(&history.stored());
        assert_eq!(again.values[0].hours, history.values[0].hours);
        assert_eq!((again.values[0].readings.len(), again.values[1].hours[0]), (0, (3, 7.0)));
        assert!(History::load(b"nonsense").values.is_empty());
    }

    #[test]
    fn completes_the_hour_of_a_restart() {
        let mut history = History::default();
        history.add("main", reading(7200, "valid", "1.5"));
        let mut again = History::load(&history.stored());
        // Read later in the same hour, and in the next one.
        again.complete("main", 10_700, 1.8);
        assert_eq!(again.values[0].hours, [(2, 1.8)]);
        again.complete("main", 10_900, 1.9);
        // Older than what is known.
        again.complete("main", 7300, 1.0);
        assert_eq!(again.values[0].hours, [(2, 1.8), (3, 1.9)]);
    }

    #[test]
    fn keeps_five_weeks() {
        let mut history = History::default();
        for hour in 0..HOURS_KEPT as i64 + 10 {
            history.add("main", reading(hour * 3600, "valid", "2"));
        }
        assert_eq!((history.values[0].hours.len(), history.values[0].hours[0].0), (HOURS_KEPT, 10));
        assert_eq!(history.values[0].readings.len(), READINGS_KEPT);
    }
}
