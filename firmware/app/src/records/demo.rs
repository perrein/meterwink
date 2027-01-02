//! A made-up use of the meter, to see the pages as they are after a month of readings.

use serde::Serialize;
use serde_json::Value;

use crate::fields::{Read, maybe, need};
use crate::{Needle, Rect};

/// Where to read the photo of the demonstration.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Places {
    pub rotation: f32,
    pub digits: Vec<Rect>,
    pub needles: Vec<Needle>,
    pub decimal_shift: i8,
}

impl Read for Places {
    fn read(json: &Value) -> Result<Self, String> {
        Ok(Self {
            rotation: maybe(json, "rotation")?,
            digits: need(json, "digits")?,
            needles: need(json, "needles")?,
            decimal_shift: need(json, "decimal_shift")?,
        })
    }
}

/// Hours in a week.
const WEEK: usize = 168;

#[derive(Debug, PartialEq)]
pub struct Demo {
    /// What each hour of a week uses, in thousandths of the unit. The first one is on Thursday at
    /// midnight, as in 1970. The page chooses them: only it knows the local time.
    week: [u16; WEEK],
    /// What the meter shows at `time`.
    value: f64,
    /// In seconds since 1970.
    time: i64,
    /// Whether its values also go to the MQTT server.
    pub sent: bool,
}

impl Demo {
    /// `week`: two bytes for each hour, the lowest first.
    pub fn new(week: &[u8], value: f64, time: i64) -> Option<Self> {
        let (hours, []) = week.as_chunks() else { return None };
        let hours: &[_; WEEK] = hours.try_into().ok()?;
        Some(Self { week: hours.map(u16::from_le_bytes), value, time, sent: false })
    }

    /// What is stored, for after a restart.
    pub fn stored(&self) -> Vec<u8> {
        let week = self.week.iter().flat_map(|used| used.to_le_bytes());
        self.value
            .to_le_bytes()
            .into_iter()
            .chain(self.time.to_le_bytes())
            .chain(week)
            .chain([self.sent.into()])
            .collect()
    }

    pub fn load(stored: &[u8]) -> Option<Self> {
        let (value, rest) = stored.split_first_chunk()?;
        let (time, rest) = rest.split_first_chunk()?;
        // The first versions did not store whether it is sent.
        let (week, sent) = rest.split_at_checked(2 * WEEK)?;
        let demo = Self::new(week, f64::from_le_bytes(*value), i64::from_le_bytes(*time))?;
        Some(Self { sent: sent == [1], ..demo })
    }

    /// All that was used before now leads to this value.
    pub fn lead_to(&mut self, value: f64, time: i64) {
        (self.value, self.time) = (value, time);
    }

    /// What an hour uses. No two weeks are the same.
    fn used(&self, hour: i64) -> f64 {
        let usual = self.week[hour.rem_euclid(WEEK as i64) as usize];
        let chance = (hour as u32).wrapping_mul(2_654_435_761) >> 16;
        f64::from(usual) / 1000.0 * (0.6 + 0.8 * f64::from(chance) / 65536.0)
    }

    /// What was used from the start of an hour to a time in it.
    fn part(&self, time: i64) -> f64 {
        self.used(time.div_euclid(3600)) * time.rem_euclid(3600) as f64 / 3600.0
    }

    /// What the meter shows, never less than nothing.
    pub fn at(&self, time: i64) -> f64 {
        let (from, to) = (self.time.min(time), self.time.max(time));
        let hours: f64 = (from.div_euclid(3600)..to.div_euclid(3600)).map(|hour| self.used(hour)).sum();
        let between = hours + self.part(to) - self.part(from);
        (self.value + if time < self.time { -between } else { between }).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_on_hour_after_hour() {
        let week: Vec<u8> = (0..WEEK).flat_map(|hour| [if hour % 24 < 6 { 0 } else { 10 }, 0]).collect();
        let mut demo = Demo::new(&week, 100.0, 1_000_000).unwrap();
        assert_eq!(demo.at(1_000_000), 100.0);
        let values: Vec<_> = (0..500).map(|i| demo.at(1_000_000 + (i - 250) * 1700)).collect();
        assert!(values.is_sorted());
        // 18 hours a day with 10 thousandths, more or less.
        let days = demo.at(1_000_000 + 864_000) - 100.0;
        assert!((1.5..2.1).contains(&days), "{days}");
        assert_eq!(demo.at(-1_000_000_000), 0.0);
        // Nothing at night.
        assert_eq!(demo.at(864_000), demo.at(864_000 + 6 * 3600));
        let stored = demo.stored();
        assert_eq!(Demo::load(&stored[..stored.len() - 1]).as_ref(), Some(&demo), "of an older version");
        demo.sent = true;
        assert_eq!(Demo::load(&demo.stored()), Some(demo));
    }

    #[test]
    fn refuses_other_weeks() {
        assert_eq!(Demo::new(&[1; 24], 0.0, 0), None);
        assert_eq!(Demo::new(&[1; 2 * WEEK + 1], 0.0, 0), None);
        assert_eq!(Demo::load(b"nonsense"), None);
    }
}
