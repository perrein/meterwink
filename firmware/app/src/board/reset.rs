//! The way back into a device whose pages cannot be opened any more: its button, or its power.

/// How many times in a row the power has to come back, for boards without a button that can be used.
pub const STARTS: u8 = 5;

/// How long the button is held for each, in milliseconds.
const ACCESS: u64 = 5_000;
const EVERYTHING: u64 = 15_000;
/// Nobody presses for so long: the button is stuck, or wet.
const STUCK: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reset {
    /// Only what can keep someone out: the passwords and the fixed address.
    Access,
    /// All that the device was told and has measured.
    Everything,
}

/// What the button does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Held {
    #[default]
    No,
    /// Letting it go now would ask for this.
    For(Reset),
    Released(Reset),
}

/// Follows the button. A pin that is down from the start is not a press: something else holds it.
#[derive(Default)]
pub struct Hold {
    seen_up: bool,
    /// When it went down.
    since: Option<u64>,
}

impl Hold {
    /// To be called several times per second. `now` is in milliseconds.
    pub fn look(&mut self, down: bool, now: u64) -> Held {
        self.seen_up |= !down;
        if !self.seen_up {
            return Held::No;
        }
        let since = if down { *self.since.get_or_insert(now) } else { self.since.take().unwrap_or(now) };
        let asked = match now - since {
            0..ACCESS | STUCK.. => return Held::No,
            ..EVERYTHING => Reset::Access,
            _ => Reset::Everything,
        };
        if down { Held::For(asked) } else { Held::Released(asked) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Holds the button for this time, and tells what comes of it.
    fn after(time: u64) -> Held {
        let mut hold = Hold::default();
        assert_eq!(hold.look(false, 900), Held::No);
        assert_eq!(hold.look(true, 1_000), Held::No);
        hold.look(true, 900 + time);
        let result = hold.look(false, 1_000 + time);
        // Only once.
        assert_eq!(hold.look(false, 1_100 + time), Held::No);
        result
    }

    #[test]
    fn the_time_tells_what_is_asked() {
        assert_eq!(after(300), Held::No);
        assert_eq!(after(4_900), Held::No);
        assert_eq!(after(5_000), Held::Released(Reset::Access));
        assert_eq!(after(14_900), Held::Released(Reset::Access));
        assert_eq!(after(15_000), Held::Released(Reset::Everything));
        assert_eq!(after(60_000), Held::No);
    }

    #[test]
    fn shows_what_letting_go_would_do() {
        let mut hold = Hold::default();
        hold.look(false, 0);
        let mut seen = |now| hold.look(true, now);
        assert_eq!([seen(0), seen(4_000)], [Held::No; 2]);
        assert_eq!(seen(6_000), Held::For(Reset::Access));
        assert_eq!(seen(16_000), Held::For(Reset::Everything));
        assert_eq!(seen(61_000), Held::No);
    }

    #[test]
    fn a_pin_that_was_never_up_asks_for_nothing() {
        let mut hold = Hold::default();
        assert_eq!(hold.look(true, 0), Held::No);
        assert_eq!(hold.look(true, 20_000), Held::No);
        assert_eq!(hold.look(false, 20_100), Held::No);
        hold.look(true, 20_200);
        assert_eq!(hold.look(false, 26_000), Held::Released(Reset::Access));
    }
}
