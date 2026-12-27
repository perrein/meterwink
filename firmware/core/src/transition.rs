//! Settles digits and needles that are between two values.
//!
//! A drum or a needle moves on when the next one (its less significant neighbour) goes
//! through zero. Parts are never perfectly aligned, so near a change the neighbour decides
//! which of the two values is the right one.
//!
//! Positions are in tenths (0 to 99). The rules and limits were tuned on many real meters.

/// Needle misalignment tolerated around a digit change.
const NEEDLE_TOLERANCE: u8 = 3;
/// Drum misalignment tolerated around a digit change, when the neighbour is a needle.
const DRUM_NEEDLE_TOLERANCE: u8 = 2;
/// A neighbour at least this far from zero, on both sides, is not going through it.
const FAR_FROM_ZERO: u8 = 7;
/// From here on, a drum may already have pulled the one before it.
const EARLY_CHANGE: u8 = 97;

/// The less significant neighbour of the digit being settled.
#[derive(Clone, Copy, Debug)]
pub struct Neighbour {
    /// Position seen by the model, in tenths.
    pub seen: u8,
    /// Digit it was settled to.
    pub digit: u8,
}

fn next(digit: u8) -> u8 {
    (digit + 1) % 10
}

fn previous(digit: u8) -> u8 {
    (digit + 9) % 10
}

fn round(position: u8) -> u8 {
    if position % 10 >= 5 { next(position / 10) } else { position / 10 }
}

/// Digit shown by a drum followed by something unreadable: most of the time, it is not changing.
pub fn drum_alone(position: u8) -> u8 {
    round(position)
}

/// Digit shown by a needle. `neighbour` is the digit of the next needle.
pub fn needle(position: u8, neighbour: u8) -> u8 {
    let low = (position + 100 - NEEDLE_TOLERANCE) % 100 / 10;
    let high = (position + NEEDLE_TOLERANCE) % 100 / 10;
    if low != high && neighbour <= NEEDLE_TOLERANCE {
        high
    } else if low != high && neighbour >= 10 - NEEDLE_TOLERANCE {
        low
    } else {
        position / 10
    }
}

/// Digit shown by a drum followed by another drum.
pub fn drum(position: u8, neighbour: Neighbour) -> u8 {
    if (FAR_FROM_ZERO..=100 - FAR_FROM_ZERO).contains(&neighbour.seen) {
        // No change going on: the drum is only a little off, unless it turns all the time with its
        // neighbour, as 4.6 before 6.2.
        let (digit, tenth) = (position / 10, position % 10);
        let turning = tenth == 6 && neighbour.seen / 10 == 6;
        return if tenth >= 6 && !turning { next(digit) } else { digit };
    }
    if neighbour.digit <= 1 {
        // The neighbour has gone through zero, so this drum has changed or is about to.
        return round(position);
    }
    // The neighbour is about to go through zero: this drum must not have changed yet.
    let (digit, tenth) = (position / 10, position % 10);
    let not_early = neighbour.seen <= EARLY_CHANGE && neighbour.digit == neighbour.seen / 10;
    if not_early || tenth >= 4 { digit } else { previous(digit) }
}

/// Digit shown by a drum followed by a needle. `change_start` is the needle position from
/// which the drum starts to move.
pub fn drum_before_needle(position: u8, needle: Neighbour, change_start: u8) -> u8 {
    let (digit, tenth) = (position / 10, position % 10);
    let almost_next = tenth >= 10 - DRUM_NEEDLE_TOLERANCE;
    let late = needle.digit <= 4 && tenth >= 6;
    if !almost_next && !late {
        return digit;
    }
    let changing = needle.digit >= 6 && (needle.seen > change_start || needle.seen <= 2);
    if changing { digit } else { next(digit) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(seen: u8, digit: u8) -> Neighbour {
        Neighbour { seen, digit }
    }

    #[test]
    fn needles() {
        assert_eq!(needle(52, 3), 5);
        assert_eq!(needle(52, 9), 4);
        assert_eq!(needle(44, 9), 4);
        assert_eq!(needle(45, 9), 4);
        assert_eq!(needle(1, 9), 9);
        assert_eq!(needle(99, 0), 0);
    }

    #[test]
    fn drums() {
        assert_eq!(drum(58, after(80, 8)), 6);
        assert_eq!(drum(57, after(4, 0)), 6);
        assert_eq!(drum(53, after(7, 0)), 5);
        assert_eq!(drum(53, after(1, 0)), 5);
        assert_eq!(drum(52, after(98, 9)), 4);
        assert_eq!(drum(57, after(98, 9)), 5);
        assert_eq!(drum(45, after(98, 9)), 4);
        assert_eq!(drum(45, after(7, 0)), 4);
        assert_eq!(drum(45, after(95, 9)), 4);
        assert_eq!(drum(86, after(98, 9)), 8);
        assert_eq!(drum(18, after(90, 9)), 2);
        assert_eq!(drum(46, after(62, 6)), 4);
        assert_eq!(drum(46, after(19, 1)), 5);
        assert_eq!(drum(45, after(19, 1)), 4);
        assert_eq!(drum(1, after(99, 9)), 9);
    }

    #[test]
    fn drums_before_a_needle() {
        assert_eq!(drum_before_needle(48, after(80, 8), 92), 5);
        assert_eq!(drum_before_needle(96, after(68, 6), 92), 9);
        assert_eq!(drum_before_needle(46, after(62, 6), 92), 4);
        assert_eq!(drum_before_needle(68, after(86, 6), 92), 7);
        assert_eq!(drum_before_needle(68, after(10, 1), 92), 7);

        assert_eq!(drum_before_needle(39, after(97, 9), 92), 3);
        assert_eq!(drum_before_needle(40, after(91, 9), 92), 4);
        assert_eq!(drum_before_needle(98, after(1, 9), 92), 9);
        assert_eq!(drum_before_needle(59, after(94, 9), 92), 5);
        assert_eq!(drum_before_needle(18, after(78, 7), 7), 1);
    }
}
