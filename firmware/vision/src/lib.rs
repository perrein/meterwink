//! Finds the digits and needles in a photo.
//!
//! The regions to read are defined once, on a reference photo. Later photos are slightly
//! moved or turned. Instead of straightening the whole photo, [`Aligner`] computes where
//! each point of the reference is now, and [`extract`] reads only the pixels of a region.

#![no_std]

extern crate alloc;

mod align;
mod sample;
mod transform;

pub use align::{AlignError, Aligner, Alignment, Join, Marker};
pub use sample::extract;
pub use transform::Transform;

/// A picture: rows of RGB bytes.
#[derive(Clone, Copy)]
pub struct Image<'a> {
    pixels: &'a [u8],
    width: usize,
    height: usize,
}

impl<'a> Image<'a> {
    /// Largest width and height, so that positions fit in fixed-point numbers.
    const MAX_SIZE: usize = 8192;

    /// Returns `None` if the size is out of range or does not match the number of bytes.
    pub fn new(pixels: &'a [u8], width: usize, height: usize) -> Option<Self> {
        let sizes = 1..=Self::MAX_SIZE;
        let valid = sizes.contains(&width) && sizes.contains(&height) && pixels.len() == width * height * 3;
        valid.then_some(Self { pixels, width, height })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }
}

/// A rectangle, in pixels of the reference photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}
