//! From the raw outputs of a model to the position of a digit or a needle.

use core::f32::consts::TAU;

/// What a region of the image shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A digit on a rolling drum or a display.
    Digit,
    /// A needle on a dial. `reversed` when it turns counterclockwise.
    Needle { reversed: bool },
}

/// Position of a digit or needle, as seen by the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    /// Tenths, 0 to 99: 47 is 4.7, a drum between 4 and 5.
    Tenths(u8),
    /// A digit from a model that does not see the space between digits.
    Whole(u8),
    /// The model could not tell.
    Unreadable,
}

impl Position {
    /// In tenths, if it is readable.
    pub fn tenths(self) -> Option<u8> {
        match self {
            Position::Tenths(tenths) => Some(tenths),
            Position::Whole(digit) => Some(digit * 10),
            Position::Unreadable => None,
        }
    }

    fn from_tenths(value: f32) -> Self {
        // The cast rounds down, and turns invalid numbers into 0.
        Position::Tenths((value as u8).min(99))
    }
}

/// The families of models, told apart by their number of outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// 100 outputs, one per tenth.
    Class100,
    /// 10 outputs, one per digit. Two neighbours share the score between two digits.
    Interpolated,
    /// 11 outputs: the digits, then "unreadable".
    Class11,
    /// 2 outputs: sine and cosine of the needle angle.
    Angle,
}

/// Reads the outputs of one model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decoder {
    family: Family,
    kind: Kind,
    /// Lowest score accepted, for models that give one.
    min_score: f32,
}

impl Decoder {
    /// Returns `None` when no known model of this kind has `outputs` outputs.
    pub fn new(kind: Kind, outputs: usize, min_score: f32) -> Option<Self> {
        let family = match (kind, outputs) {
            (_, 100) => Family::Class100,
            (Kind::Digit, 10) => Family::Interpolated,
            (Kind::Digit, 11) => Family::Class11,
            (Kind::Needle { .. }, 2) => Family::Angle,
            _ => return None,
        };
        Some(Self { family, kind, min_score })
    }

    pub fn decode(&self, outputs: &[f32]) -> Position {
        let reversed = self.kind == Kind::Needle { reversed: true };
        match (self.family, outputs) {
            (Family::Class100, _) if outputs.len() == 100 => {
                let best = largest(outputs);
                if self.kind == Kind::Digit && !self.believes(outputs, best) {
                    return Position::Unreadable;
                }
                let tenths = best as u8;
                Position::Tenths(if reversed { (100 - tenths) % 100 } else { tenths })
            }
            (Family::Interpolated, _) if outputs.len() == 10 => self.interpolate(outputs),
            (Family::Class11, _) if outputs.len() == 11 => match largest(outputs) as u8 {
                10 => Position::Unreadable,
                digit => Position::Whole(digit),
            },
            (Family::Angle, &[sin, cos]) => {
                let turn = libm::atan2f(sin, cos) / TAU;
                let turn = if turn < 0.0 { turn + 1.0 } else { turn };
                Position::from_tenths(100.0 * if reversed && turn > 0.0 { 1.0 - turn } else { turn })
            }
            _ => Position::Unreadable,
        }
    }

    /// Whether enough of the outputs is around the largest one. Some models give scores that are not shares
    /// of 1: nothing tells when these hesitate.
    fn believes(&self, outputs: &[f32], best: usize) -> bool {
        let shares = outputs.iter().all(|v| *v >= 0.0) && (outputs.iter().sum::<f32>() - 1.0).abs() < 0.1;
        !shares || (96..=104).map(|i| outputs[(best + i) % 100]).sum::<f32>() >= self.min_score
    }

    fn interpolate(&self, outputs: &[f32]) -> Position {
        let digit = largest(outputs);
        let score = outputs[digit];
        let after = outputs[(digit + 1) % 10];
        let before = outputs[(digit + 9) % 10];
        let neighbour = after.max(before);
        // Also refuses scores that are not numbers.
        if !(score + neighbour >= self.min_score && score > 0.0) {
            return Position::Unreadable;
        }
        let shift = neighbour / (score + neighbour);
        let value = digit as f32 + if after > before { shift } else { -shift };
        Position::from_tenths(10.0 * if value < 0.0 { value + 10.0 } else { value })
    }
}

/// Index of the largest value, the first one if there are several.
fn largest(values: &[f32]) -> usize {
    let mut best = 0;
    for (i, value) in values.iter().enumerate() {
        if *value > values[best] {
            best = i;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEEDLE: Kind = Kind::Needle { reversed: false };
    const REVERSED: Kind = Kind::Needle { reversed: true };

    fn decode(kind: Kind, outputs: &[f32]) -> Position {
        Decoder::new(kind, outputs.len(), 0.8).unwrap().decode(outputs)
    }

    #[test]
    fn hundred_classes() {
        let mut outputs = [0.0; 100];
        outputs[47] = 3.0;
        assert_eq!(decode(Kind::Digit, &outputs), Position::Tenths(47));
        assert_eq!(decode(REVERSED, &outputs), Position::Tenths(53));
        outputs[0] = 5.0;
        assert_eq!(decode(REVERSED, &outputs), Position::Tenths(0));
    }

    #[test]
    fn hundred_shares() {
        // A hill across 9.9 and 0.0.
        let mut outputs = [0.0; 100];
        (outputs[98], outputs[0], outputs[2]) = (0.25, 0.5, 0.25);
        assert_eq!(decode(Kind::Digit, &outputs), Position::Tenths(0));
        // Two places as likely. A needle is always somewhere.
        let mut outputs = [0.0; 100];
        (outputs[30], outputs[80]) = (0.55, 0.45);
        assert_eq!(decode(Kind::Digit, &outputs), Position::Unreadable);
        assert_eq!(decode(NEEDLE, &outputs), Position::Tenths(30));
    }

    #[test]
    fn eleven_classes() {
        let mut outputs = [0.0; 11];
        outputs[7] = 0.5;
        assert_eq!(decode(Kind::Digit, &outputs), Position::Whole(7));
        outputs[10] = 0.6;
        assert_eq!(decode(Kind::Digit, &outputs), Position::Unreadable);
    }

    #[test]
    fn interpolated_digits() {
        let mut outputs = [0.0; 10];
        outputs[4] = 0.75;
        outputs[5] = 0.25;
        assert_eq!(decode(Kind::Digit, &outputs), Position::Tenths(42));
        // Between 9 and 0.
        let mut outputs = [0.0; 10];
        outputs[0] = 0.75;
        outputs[9] = 0.25;
        assert_eq!(decode(Kind::Digit, &outputs), Position::Tenths(97));
        // Score spread over digits that are not neighbours.
        assert_eq!(decode(Kind::Digit, &[0.1; 10]), Position::Unreadable);
        assert_eq!(decode(Kind::Digit, &[f32::NAN; 10]), Position::Unreadable);
    }

    #[test]
    fn needle_angle() {
        assert_eq!(decode(NEEDLE, &[0.0, 1.0]), Position::Tenths(0));
        assert_eq!(decode(NEEDLE, &[1.0, 0.0]), Position::Tenths(25));
        assert_eq!(decode(NEEDLE, &[-1.0, 0.0]), Position::Tenths(75));
        assert_eq!(decode(REVERSED, &[1.0, 0.0]), Position::Tenths(75));
        assert_eq!(decode(REVERSED, &[0.0, 1.0]), Position::Tenths(0));
    }

    #[test]
    fn unknown_models() {
        assert_eq!(Decoder::new(NEEDLE, 11, 0.8), None);
        assert_eq!(Decoder::new(Kind::Digit, 2, 0.8), None);
    }
}
