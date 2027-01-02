//! Sum of products, where nearly all the time of a reading is spent.
//!
//! Both sides are first copied to blocks: aligned, complete, and with values of the size the
//! instructions of the chip want. `build.rs` chooses the version.
//!
//! | `kernel` | Chip | Products per loop turn |
//! |---|---|---|
//! | `pie` | ESP32-S3 | 16, in 2 instructions |
//! | `mac16` | ESP32, ESP32-S3 | 8, in 8 instructions |
//! | `portable` | all others | left to the compiler |
//!
//! QEMU (seen with version 9) multiplies old values in `mula.dd` after several `ldinc`, so the
//! `mac16` version gives wrong results there, and right ones on a chip. Build for the emulator
//! with `METER_KERNEL=portable`.
#![allow(unsafe_code)]

#[cfg(not(kernel = "portable"))]
use core::mem::offset_of;

use crate::kernels::{Neuron, Output};

#[cfg(kernel = "mac16")]
pub type Value = i16;
#[cfg(not(kernel = "mac16"))]
pub type Value = i8;

/// Values in a block.
pub const LEN: usize = 16 / size_of::<Value>();

#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub struct Block([Value; LEN]);

impl Block {
    pub const ZERO: Self = Self([0; LEN]);

    pub fn values_mut(blocks: &mut [Self]) -> &mut [Value] {
        // SAFETY: a block is exactly an array of `LEN` values (16 bytes, no padding).
        unsafe { core::slice::from_raw_parts_mut(blocks.as_mut_ptr().cast(), blocks.len() * LEN) }
    }
}

#[cfg(kernel = "pie")]
core::arch::global_asm!(include_str!("dot/pie.S"));
#[cfg(kernel = "mac16")]
core::arch::global_asm!(include_str!("dot/mac16.S"));

#[cfg(any(kernel = "pie", kernel = "mac16"))]
unsafe extern "C" {
    /// Reads `count` blocks on each side; `count` is at least 1.
    fn meter_dot(a: *const Block, b: *const Block, count: usize) -> i32;
}
#[cfg(kernel = "mac16")]
unsafe extern "C" {
    /// Copies `count` values.
    fn meter_widen(from: *const i8, to: *mut i16, count: usize);
}

#[cfg(not(kernel = "portable"))]
unsafe extern "C" {
    /// Reads `patch`, as many weights for each neuron, and writes one value for each.
    fn meter_pixel(job: &Job, weights: *const Block, patch: *const Block, to: *mut i8);
}

/// What `meter_pixel` needs to know of a layer.
#[cfg(not(kernel = "portable"))]
#[repr(C)]
struct Job {
    /// Without the last one of each neuron.
    blocks: usize,
    /// The first `Neuron`.
    neurons: *const u8,
    count: usize,
    zero_point: i32,
    min: i32,
    max: i32,
}

/// All neurons of a layer on one patch, with their weights one after the other, for multipliers that reduce. The same
/// as a `dot` for each, but between two sums a compiler stores and loads again most of what it needs: this takes a
/// third off the time of a whole model with `pie`, and a tenth with `mac16`.
///
/// It returns whether it did it. What it cannot do, and other chips, go through `dot`.
#[inline]
pub fn pixel(neurons: &[Neuron], out: Output, weights: &[Block], patch: &[Block], to: &mut [i8]) -> bool {
    #[cfg(not(kernel = "portable"))]
    {
        const {
            assert!(size_of::<Neuron>() == 20 && offset_of!(Neuron, bias) == 0);
            assert!(offset_of!(Neuron, multiplier) == 4);
        };
        let fits = weights.len() >= neurons.len() * patch.len() && to.len() >= neurons.len();
        if neurons.is_empty() || patch.is_empty() || !fits {
            return false;
        }
        let job = Job {
            blocks: patch.len() - 1,
            neurons: neurons.as_ptr().cast(),
            count: neurons.len(),
            zero_point: out.zero_point,
            min: out.min.into(),
            max: out.max.into(),
        };
        // SAFETY: the lengths were checked, the blocks are aligned, and `job` lives until the end.
        unsafe { meter_pixel(&job, weights.as_ptr(), patch.as_ptr(), to.as_mut_ptr()) };
        true
    }
    #[cfg(kernel = "portable")]
    {
        let _ = (neurons, out, weights, patch, to);
        false
    }
}

/// The sum wraps around, as in TensorFlow Lite.
#[inline]
pub fn dot(a: &[Block], b: &[Block]) -> i32 {
    let count = a.len().min(b.len());
    if count == 0 {
        return 0;
    }
    #[cfg(any(kernel = "pie", kernel = "mac16"))]
    // SAFETY: both slices hold `count` blocks, which are aligned.
    return unsafe { meter_dot(a.as_ptr(), b.as_ptr(), count) };
    #[cfg(kernel = "portable")]
    a.iter()
        .zip(b)
        .map(|(a, b)| a.0.iter().zip(&b.0).map(|(a, b)| i32::from(*a) * i32::from(*b)).sum::<i32>())
        .fold(0, i32::wrapping_add)
}

/// Copies as many values as both sides hold.
#[inline]
pub fn copy(from: &[i8], to: &mut [Value]) {
    let count = from.len().min(to.len());
    #[cfg(kernel = "mac16")]
    // SAFETY: both slices hold `count` values and cannot overlap.
    unsafe {
        meter_widen(from.as_ptr(), to.as_mut_ptr(), count)
    };
    #[cfg(not(kernel = "mac16"))]
    to[..count].copy_from_slice(&from[..count]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_as_the_definition() {
        let value = |i: usize| (i.wrapping_mul(2_654_435_761) >> 13) as u8 as i8;
        for count in 0..100 {
            let a: [i8; 100] = core::array::from_fn(value);
            let b: [i8; 100] = core::array::from_fn(|i| value(i + 1000));
            let (mut x, mut y) = ([Block::ZERO; 16], [Block::ZERO; 16]);
            copy(&a[..count], Block::values_mut(&mut x));
            copy(&b[..count], Block::values_mut(&mut y));
            let expected = (0..count).map(|i| i32::from(a[i]) * i32::from(b[i])).sum::<i32>();
            assert_eq!(dot(&x, &y), expected);
        }
        let lowest = [Block([-128; LEN]); 4];
        assert_eq!(dot(&lowest, &lowest), 4 * LEN as i32 * 128 * 128);
    }
}
