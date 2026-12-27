//! One position from several looks at the same digit.

use crate::Position;

/// Two looks agree up to this distance, in tenths. More would join neighbouring digits.
const NEAR: i32 = 6;

fn tenths(look: &Position) -> Option<i32> {
    look.tenths().map(i32::from)
}

/// From -50 to 49: 9.9 is just before 0.
fn distance(from: i32, to: i32) -> i32 {
    (to - from + 50).rem_euclid(100) - 50
}

/// Whether all looks agree, so that more of them would most likely change nothing.
pub fn unanimous(looks: &[Position]) -> bool {
    let near = |a, b| tenths(a).zip(tenths(b)).is_some_and(|(a, b)| distance(a, b).abs() <= NEAR);
    looks.iter().all(|a| looks.iter().all(|b| near(a, b)))
}

/// The result of a vote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vote {
    pub position: Position,
    /// Whether at least three looks out of four agree.
    pub sure: bool,
}

/// What most looks agree on, or `Unreadable` when less than half of them do. The first `precise` ones
/// come from the model that tells the tenths best: the others only help to choose the digit.
///
/// A model that is wrong is mostly wrong in another way when the frame moves a little, while the
/// right answer comes back.
pub fn vote(looks: &[Position], precise: usize) -> Vote {
    // How many looks are near this one, and how far they are in all.
    let near = |looks: &[Position], center: i32| {
        let distances = looks.iter().filter_map(tenths).map(|other| distance(center, other));
        distances.filter(|by| by.abs() <= NEAR).fold((0, 0), |(count, sum), by| (count + 1, sum + by))
    };
    let mut best = (0, 0);
    for center in looks.iter().filter_map(tenths) {
        let (count, _) = near(looks, center);
        if count > best.0 {
            best = (count, center);
        }
    }
    let (count, center) = best;
    let sure = count as usize * 4 >= looks.len() * 3;
    if count == 0 || (count as usize) * 2 < looks.len() {
        return Vote { position: Position::Unreadable, sure: false };
    }
    let (count, sum) = match near(&looks[..precise.min(looks.len())], center) {
        (0, _) => near(looks, center),
        found => found,
    };
    let middle = (center + libm::roundf(sum as f32 / count as f32) as i32).rem_euclid(100) as u8;
    let whole = looks.iter().all(|look| !matches!(look, Position::Tenths(_)));
    let position = if whole { Position::Whole(middle / 10) } else { Position::Tenths(middle) };
    Vote { position, sure }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Position::{Tenths, Unreadable, Whole};

    fn vote(looks: &[Position], precise: usize) -> Position {
        super::vote(looks, precise).position
    }

    #[test]
    fn a_narrow_vote_is_not_sure() {
        let sure = |looks: &[Position]| super::vote(looks, 9).sure;
        assert!(sure(&[Tenths(30), Tenths(31), Tenths(30), Tenths(80)]));
        assert!(!sure(&[Tenths(30), Tenths(31), Tenths(70), Tenths(80)]));
        assert!(!sure(&[Unreadable]));
    }

    #[test]
    fn most_win() {
        assert_eq!(vote(&[Tenths(32), Tenths(80), Tenths(30), Tenths(31), Tenths(10)], 9), Tenths(31));
        assert_eq!(vote(&[Tenths(47)], 9), Tenths(47));
    }

    #[test]
    fn around_zero() {
        assert_eq!(vote(&[Tenths(98), Tenths(1), Tenths(0), Tenths(1)], 9), Tenths(0));
        assert_eq!(vote(&[Tenths(97), Tenths(98), Tenths(0)], 9), Tenths(98));
    }

    #[test]
    fn all_agree() {
        assert!(unanimous(&[Tenths(98), Tenths(1), Whole(0)]));
        assert!(!unanimous(&[Tenths(30), Tenths(36), Tenths(42)]));
        assert!(!unanimous(&[Tenths(30), Unreadable]));
    }

    #[test]
    fn no_agreement() {
        assert_eq!(vote(&[], 9), Unreadable);
        assert_eq!(vote(&[Unreadable], 9), Unreadable);
        assert_eq!(vote(&[Tenths(10), Tenths(30), Tenths(50)], 9), Unreadable);
        assert_eq!(vote(&[Tenths(10), Tenths(11), Unreadable, Unreadable, Unreadable], 9), Unreadable);
    }

    #[test]
    fn whole_digits() {
        assert_eq!(vote(&[Whole(3), Whole(3), Whole(4)], 9), Whole(3));
        assert_eq!(vote(&[Whole(3), Tenths(32), Tenths(34)], 9), Tenths(32));
    }

    #[test]
    fn tenths_of_the_first_model() {
        assert_eq!(vote(&[Tenths(1), Tenths(1), Tenths(97), Tenths(97), Tenths(97)], 2), Tenths(1));
        // Which was alone to see something else.
        assert_eq!(vote(&[Tenths(50), Tenths(97), Tenths(99), Tenths(98)], 1), Tenths(98));
    }
}
