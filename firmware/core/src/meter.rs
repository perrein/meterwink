//! Builds the number shown by the meter and checks that it makes sense.

use alloc::string::String;
use alloc::vec::Vec;

use crate::decode::Position;
use crate::transition::{self, Neighbour};

/// Highest increase or decrease accepted between two readings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RateLimit {
    Off,
    PerMinute(f64),
    PerReading(f64),
}

/// What to do with a digit or a needle that cannot be read. The last one known stands for it, or 0 if
/// it was never read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// Refuses the reading.
    Refuse,
    /// Replaces those at the start of the number, which hardly ever change, and refuses the others.
    ReplaceStart,
    ReplaceAll,
}

/// How to interpret one meter.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Moves the decimal point to the right (or to the left if negative).
    pub decimal_shift: i32,
    /// Adds the tenths of the last digit or needle to the result.
    pub extended_resolution: bool,
    /// Needle position (tenths) from which the last drum starts to move.
    pub drum_change_start: u8,
    /// Drops unreadable digits at the start of the number, for blank display positions.
    pub ignore_leading_unreadable: bool,
    pub unreadable: Unreadable,
    /// Corrects digits that changed while the one after them did not go through zero.
    /// Only for models without tenths.
    pub check_digit_changes: bool,
    /// Compares with the previous value. Without it, nothing below applies.
    pub use_previous: bool,
    pub allow_decrease: bool,
    pub rate_limit: RateLimit,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            decimal_shift: 0,
            extended_resolution: true,
            drum_change_start: 92,
            ignore_leading_unreadable: false,
            unreadable: Unreadable::ReplaceStart,
            check_digit_changes: false,
            use_previous: true,
            allow_decrease: false,
            rate_limit: RateLimit::PerMinute(0.15),
        }
    }
}

/// Outcome of a reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Valid,
    /// No digit and no needle.
    Empty,
    /// Too many digits are not readable, or one that must be.
    Unreadable,
    Decreased,
    DecreasedTooFast,
    IncreasedTooFast,
    /// More digits than can be handled exactly.
    TooLong,
}

impl Status {
    /// For programs.
    pub fn name(self) -> &'static str {
        match self {
            Status::Valid => "valid",
            Status::Empty => "empty",
            Status::Unreadable => "unreadable",
            Status::Decreased => "decreased",
            Status::DecreasedTooFast => "decreased_too_fast",
            Status::IncreasedTooFast => "increased_too_fast",
            Status::TooLong => "too_long",
        }
    }
}

/// Last accepted value. To be stored by the caller to survive a restart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Previous {
    pub value: f64,
    /// Seconds since 1970.
    pub time: i64,
    /// The digits that were never read, and count as 0. See `place_bit`.
    pub guessed: u64,
}

impl Previous {
    /// All its digits are known.
    pub fn new(value: f64, time: i64) -> Self {
        Self { value, time, guessed: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub status: Status,
    /// What the image shows. The digits that it does not show are the last ones known, or 0.
    pub raw: String,
    /// Whether some digits were never read, and count as 0.
    pub guessed: bool,
    /// Value to publish: the one read if it is valid, else the previous one if there is one.
    pub value: Option<f64>,
    pub rate_per_minute: f64,
    pub change: f64,
    /// Number of decimals of the value.
    pub decimals: usize,
}

impl Reading {
    /// The value with all its decimals.
    pub fn text(&self) -> Option<String> {
        self.value.map(|value| alloc::format!("{value:.*}", self.decimals))
    }
}

/// One meter: its settings and its last accepted value.
#[derive(Clone, Debug)]
pub struct Meter {
    settings: Settings,
    previous: Option<Previous>,
    /// Of the last photo that showed a digit.
    decimals: usize,
}

/// More digits than this do not fit exactly in an `f64`.
const MAX_DIGITS: usize = 15;

impl Meter {
    pub fn new(settings: Settings) -> Self {
        Self { settings, previous: None, decimals: 0 }
    }

    pub fn previous(&self) -> Option<Previous> {
        self.previous
    }

    /// Replaces the previous value, for example when the user corrects it.
    pub fn set_previous(&mut self, previous: Previous) {
        self.previous = Some(previous);
    }

    /// Computes the meter value. Digits and needles go from most to least significant,
    /// `now` is the time of the photo in seconds since 1970.
    pub fn read(&mut self, digits: &[Position], needles: &[Position], now: i64) -> Reading {
        self.read_with(self.settings.unreadable, digits, needles, now)
    }

    /// The same, with another rule for what cannot be read.
    pub fn read_with(
        &mut self,
        unreadable: Unreadable,
        digits: &[Position],
        needles: &[Position],
        now: i64,
    ) -> Reading {
        let mut number = Number::assemble(digits, needles, &self.settings);
        // The needles alone, or a few digits, say nothing of the value.
        let blank =
            if number.blank { digits.iter().take_while(|d| **d == Position::Unreadable).count() } else { 0 };
        let shown = &digits[blank..];
        let is_lost = |position: &&Position| **position == Position::Unreadable;
        let lost = shown.iter().filter(is_lost).count();
        let mut all = shown.iter().chain(needles);
        let accepted = match unreadable {
            Unreadable::Refuse => !all.any(|position| is_lost(&position)),
            Unreadable::ReplaceStart => !all.skip_while(is_lost).any(|position| is_lost(&position)),
            Unreadable::ReplaceAll => true,
        };
        let blind = number.is_lost();
        let enough = accepted && lost * 2 <= shown.len() && !blind;
        let seen = if enough { Ok(()) } else { Err(Status::Unreadable) };
        let filled = number.fill(self.previous);
        let mut reading = Reading {
            status: Status::Valid,
            raw: number.to_text(),
            guessed: filled.guessed != 0,
            value: None,
            rate_per_minute: 0.0,
            change: 0.0,
            decimals: usize::try_from(number.decimals).unwrap_or(0),
        };
        if !blind {
            self.decimals = reading.decimals;
        }
        let previous = self.previous.filter(|_| self.settings.use_previous);

        let resolved = if digits.is_empty() && needles.is_empty() { Err(Status::Empty) } else { seen };
        let checked = resolved.and_then(|()| number.resolve()).and_then(|mut units| {
            // A digit read for the first time may be far from the 0 that stood for it.
            let Some(previous) = previous.filter(|_| !filled.learned) else {
                return Ok(number.to_value(units));
            };
            let whole = digits.iter().any(|d| matches!(d, Position::Whole(_)));
            if self.settings.check_digit_changes && whole {
                // The last drum has no reference unless needles follow it.
                let first = number.last_drum + usize::from(needles.is_empty());
                units = correct_changes(units, number.to_units(previous.value), first);
            }
            let value = number.to_value(units);
            self.check(value, previous, now, &mut reading)?;
            Ok(value)
        });

        match checked {
            Ok(value) => {
                reading.value = Some(value);
                self.previous = Some(Previous { value, time: now, guessed: filled.guessed });
            }
            Err(status) => {
                reading.status = status;
                reading.rate_per_minute = 0.0;
                reading.change = 0.0;
                reading.value = previous.map(|p| p.value);
                // A photo that shows no digit at all does not tell how many decimals they give: the one before does.
                // Right after a start there is none, and the value must not be rounded up, as if the meter had moved.
                reading.decimals = reading.decimals.max(self.decimals);
                let enough = |decimals: &usize| previous.is_none_or(|p| has_decimals(p.value, *decimals));
                let most = reading.decimals + 2;
                reading.decimals = (reading.decimals..most).find(enough).unwrap_or(most);
                if matches!(status, Status::Decreased | Status::DecreasedTooFast)
                    && let Some(previous) = &mut self.previous
                {
                    // The rate of the next reading is counted from now on.
                    previous.time = now;
                }
            }
        }
        reading
    }

    /// Compares with the previous value and fills in the rates.
    fn check(&self, value: f64, previous: Previous, now: i64, reading: &mut Reading) -> Result<(), Status> {
        let minutes = now.abs_diff(previous.time) as f64 / 60.0;
        reading.change = value - previous.value;
        if minutes > 0.0 {
            reading.rate_per_minute = reading.change / minutes;
        }
        let (rate, limit) = match self.settings.rate_limit {
            RateLimit::Off => (0.0, f64::INFINITY),
            RateLimit::PerMinute(limit) => (reading.rate_per_minute, limit),
            RateLimit::PerReading(limit) => (reading.change, limit),
        };
        if rate.abs() > limit.abs() {
            return Err(if rate < 0.0 { Status::DecreasedTooFast } else { Status::IncreasedTooFast });
        }
        if reading.change < 0.0 && !self.settings.allow_decrease {
            return Err(Status::Decreased);
        }
        Ok(())
    }
}

/// The number shown, before any check. Its value is `digits / 10^decimals`.
struct Number {
    /// Most significant first, `None` when unreadable.
    digits: Vec<Option<u8>>,
    decimals: i32,
    /// Place of the last drum, 0 being the last digit.
    last_drum: usize,
    /// Whether the unreadable digits at the start were dropped.
    blank: bool,
}

/// What `Number::fill` did.
struct Filled {
    /// The digits that were never read.
    guessed: u64,
    /// A digit is read for the first time.
    learned: bool,
}

/// Tells apart the digits of a value in `Previous::guessed`, by their power of ten: it stays the same when
/// the number of decimals changes.
fn place_bit(power: i32) -> u64 {
    u32::try_from(power.saturating_add(32)).ok().and_then(|bit| 1u64.checked_shl(bit)).unwrap_or(0)
}

impl Number {
    fn assemble(drums: &[Position], needles: &[Position], settings: &Settings) -> Self {
        // Built from the least significant digit, because each digit depends on the next.
        let mut digits = Vec::with_capacity(drums.len() + needles.len() + 1);
        let mut neighbour: Option<Neighbour> = None;
        let mut lost = false;
        let mut decimals = 0;
        let mut push =
            |position: Position, settle: &dyn Fn(u8, Neighbour) -> u8, extended: bool, is_drum: bool| {
                let (seen, digit) = match position {
                    Position::Tenths(seen) => {
                        let digit = match neighbour {
                            Some(neighbour) => settle(seen, neighbour),
                            None if lost && is_drum => transition::drum_alone(seen),
                            None => seen / 10,
                        };
                        (seen, digit)
                    }
                    Position::Whole(digit) => (digit * 10, digit),
                    Position::Unreadable => {
                        if extended {
                            digits.push(None);
                        }
                        digits.push(None);
                        neighbour = None;
                        lost = true;
                        return extended;
                    }
                };
                let extended = extended && matches!(position, Position::Tenths(_));
                if extended {
                    digits.push(Some(seen % 10));
                }
                digits.push(Some(digit));
                neighbour = Some(Neighbour { seen, digit });
                lost = false;
                extended
            };

        for (i, position) in needles.iter().rev().enumerate() {
            let extended = settings.extended_resolution && i == 0;
            decimals += i32::from(push(*position, &|p, n| transition::needle(p, n.digit), extended, false));
        }
        let last_drum = needles.len() + decimals as usize;
        // An unreadable digit only has tenths if the model of the other digits gives some.
        let tenths = drums.iter().any(|d| matches!(d, Position::Tenths(_)));
        for (i, position) in drums.iter().rev().enumerate() {
            let last = i == 0;
            let extended = settings.extended_resolution && tenths && last && needles.is_empty();
            let added = if last && !needles.is_empty() {
                let start = settings.drum_change_start;
                push(*position, &|p, n| transition::drum_before_needle(p, n, start), extended, true)
            } else {
                push(*position, &transition::drum, extended, true)
            };
            decimals += i32::from(added);
        }
        digits.reverse();

        if !drums.is_empty() {
            decimals += needles.len() as i32;
        }
        let blank = settings.ignore_leading_unreadable;
        if blank {
            let blank = digits.iter().take_while(|d| d.is_none()).count();
            digits.drain(..blank.min(digits.len().saturating_sub(1)));
        }
        Self { digits, decimals: decimals.saturating_sub(settings.decimal_shift), last_drum, blank }
    }

    /// Nothing at all could be read.
    fn is_lost(&self) -> bool {
        self.digits.iter().all(Option::is_none)
    }

    /// Replaces each unreadable digit by the last one known, or by 0 if it was never read.
    fn fill(&mut self, previous: Option<Previous>) -> Filled {
        let mut filled = Filled { guessed: 0, learned: false };
        // Out of this range, `resolve` refuses the number.
        let previous = previous.filter(|_| (-MAX_SHIFT..=MAX_SHIFT).contains(&self.decimals));
        let (old, never) = previous.map_or((0, u64::MAX), |old| (self.to_units(old.value), old.guessed));
        let count = self.digits.len();
        for (i, digit) in self.digits.iter_mut().enumerate() {
            let place = count - 1 - i;
            let bit = place_bit((place as i32).saturating_sub(self.decimals));
            if digit.is_some() {
                filled.learned |= previous.is_some() && never & bit != 0;
            } else if never & bit != 0 {
                *digit = Some(0);
                filled.guessed |= bit;
            } else {
                *digit = Some(digit_at(old, place) as u8);
            }
        }
        filled
    }

    fn to_text(&self) -> String {
        let digit = |d: &Option<u8>| char::from(b'0' + d.unwrap_or(0));
        let count = self.digits.len() as i32;
        let mut text = String::new();
        if count == 0 {
            return text;
        }
        // Zeros are added on either side when the decimal point is outside of the digits.
        let point = count.saturating_sub(self.decimals).clamp(-MAX_SHIFT, count + MAX_SHIFT);
        for position in point.min(1) - 1..count.max(point) {
            if position == point {
                text.push('.');
            }
            let index = usize::try_from(position).ok();
            text.push(index.and_then(|i| self.digits.get(i)).map_or('0', digit));
        }
        text
    }

    /// The count of the last decimal, once filled.
    fn resolve(&self) -> Result<u64, Status> {
        let leading_zeros = self.digits.iter().take_while(|d| **d == Some(0)).count();
        if self.digits.len() - leading_zeros > MAX_DIGITS || self.decimals.abs() > MAX_SHIFT {
            return Err(Status::TooLong);
        }
        Ok(self.digits.iter().fold(0, |units, digit| units * 10 + u64::from(digit.unwrap_or(0))))
    }

    /// From a count of the last decimal to the value.
    fn to_value(&self, units: u64) -> f64 {
        let scale = 10u64.pow(self.decimals.unsigned_abs()) as f64;
        if self.decimals >= 0 { units as f64 / scale } else { units as f64 * scale }
    }

    fn to_units(&self, value: f64) -> u64 {
        let scale = 10u64.pow(self.decimals.unsigned_abs()) as f64;
        let units = if self.decimals >= 0 { value * scale } else { value / scale };
        // 16.98 * 100 is slightly less than 1698 in binary.
        (units + 1e-3) as u64
    }
}

/// Whether a value can be written with this many decimals.
fn has_decimals(value: f64, decimals: usize) -> bool {
    let units = value * 10u64.pow(decimals.min(MAX_DIGITS) as u32) as f64;
    (units - libm::round(units)).abs() < 1e-3
}

/// Largest distance between the decimal point and the last digit.
const MAX_SHIFT: i32 = 15;

fn digit_at(units: u64, place: usize) -> u64 {
    10u64.checked_pow(place as u32).map_or(0, |scale| units / scale % 10)
}

/// Compares each digit, from place `first` up, with the previous value: it must change if
/// and only if the digit after it went through zero.
fn correct_changes(mut units: u64, previous: u64, first: usize) -> u64 {
    let mut place = first.max(1);
    while place <= MAX_DIGITS && 10u64.pow(place as u32 - 1) <= units {
        let scale = 10u64.pow(place as u32);
        let (new, old) = (digit_at(units, place), digit_at(previous, place));
        let through_zero = digit_at(units, place - 1) < digit_at(previous, place - 1);
        if through_zero && new == old {
            units += scale;
        } else if !through_zero {
            units = units - new * scale + old * scale;
        }
        place += 1;
    }
    units
}
