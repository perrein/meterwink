//! Fixed-point arithmetic, bit-exact with TensorFlow Lite.

/// A positive real factor stored as `value * 2^(shift - 31)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Multiplier {
    value: i32,
    shift: i32,
}

impl Multiplier {
    pub fn new(real: f64) -> Self {
        let (fraction, mut shift) = libm::frexp(real);
        let mut value = libm::round(fraction * (1i64 << 31) as f64) as i64;
        if value == 1 << 31 {
            value /= 2;
            shift += 1;
        }
        if shift < -31 {
            return Self { value: 0, shift: 0 };
        }
        // A factor this large only comes from a corrupt model.
        Self { value: value as i32, shift: shift.min(30) }
    }

    /// `self / count`, cut and scaled as TensorFlow Lite does it for an average.
    pub fn over(self, count: usize) -> Self {
        let count = count.max(1) as u64;
        let shift = count.ilog2().min(32).min((31 + self.shift).max(0) as u32);
        let value = (i64::from(self.value) << shift) / count as i64;
        Self { value: value as i32, shift: self.shift - shift as i32 }
    }

    /// `x * self`, rounded in two steps. TensorFlow Lite does this for every
    /// operation except dense layers.
    #[inline(always)]
    pub fn apply(self, x: i32) -> i32 {
        let left = self.shift.max(0) as u32;
        let right = (-self.shift).max(0) as u32;
        let product = i64::from(x.wrapping_shl(left)) * i64::from(self.value);
        let nudge = if product >= 0 { 1i64 << 30 } else { 1 - (1i64 << 30) };
        let high = ((product + nudge) / (1i64 << 31)) as i32;

        let mask = ((1i64 << right) - 1) as i32;
        let threshold = (mask >> 1) + i32::from(high < 0);
        (high >> right) + i32::from((high & mask) > threshold)
    }

    /// `x * self`, rounded once.
    #[inline(always)]
    pub fn apply_once(self, x: i32) -> i32 {
        let shift = 31 - self.shift;
        ((i64::from(x) * i64::from(self.value) + (1i64 << (shift - 1))) >> shift) as i32
    }
}

/// Converts a real number to int8 with the given scale and zero point.
pub fn quantize(real: f32, scale: f32, zero_point: i32) -> i8 {
    let steps = libm::roundf(real / scale) as i32;
    steps.saturating_add(zero_point).clamp(-128, 127) as i8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplies_and_rounds() {
        assert_eq!(Multiplier::new(0.5).apply(100), 50);
        assert_eq!(Multiplier::new(0.25).apply(-100), -25);
        assert_eq!(Multiplier::new(3.0).apply(7), 21);
        assert_eq!(Multiplier::new(1.0).apply(-128), -128);
        assert_eq!(Multiplier::new(0.0).apply(1000), 0);
        assert_eq!(Multiplier::new(1e-12).apply(1000), 0);
        assert_eq!(Multiplier::new(4.0).over(40).apply(100), 10);
        // Within one unit of the real product everywhere.
        for real in [0.0007, 0.013, 0.37, 0.99, 1.7] {
            let m = Multiplier::new(real);
            for x in (-100_000..100_000).step_by(77) {
                assert!((f64::from(m.apply(x)) - f64::from(x) * real).abs() <= 1.0);
                assert!((f64::from(m.apply_once(x)) - f64::from(x) * real).abs() <= 0.51);
            }
        }
    }

    #[test]
    fn quantizes_and_saturates() {
        assert_eq!(quantize(0.0, 1.0, -128), -128);
        assert_eq!(quantize(255.0, 1.0, -128), 127);
        assert_eq!(quantize(1e12, 1.0, 5), 127);
    }
}
