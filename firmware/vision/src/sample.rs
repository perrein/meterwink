//! Reads a region of the photo at the size a model expects.

use crate::{Image, Region, Transform};

/// Colour of what is outside of the photo.
const OUTSIDE: [u16; 3] = [250; 3];

/// Positions are in 1/65536 of a pixel, which is exact enough and fast to step through.
const ONE: i32 = 1 << 16;

pub(crate) fn fixed((x, y): (f32, f32)) -> (i32, i32) {
    ((x * ONE as f32) as i32, (y * ONE as f32) as i32)
}

/// Colour at a position, blended from the four nearest pixels.
#[inline]
pub(crate) fn blend(photo: &Image, (x, y): (i32, i32)) -> [u16; 3] {
    let (right, bottom) = (photo.width as i32 * ONE, photo.height as i32 * ONE);
    if !(0..right).contains(&x) || !(0..bottom).contains(&y) {
        return OUTSIDE;
    }
    // From the edges of the pixels to their centres. Up to half a pixel from the border of
    // the photo, the nearest pixel is used alone.
    let x = (x - ONE / 2).clamp(0, right - ONE);
    let y = (y - ONE / 2).clamp(0, bottom - ONE);
    let (column, row) = ((x / ONE) as usize, (y / ONE) as usize);
    // Weights out of 256.
    let (fx, fy) = ((x % ONE) as u32 >> 8, (y % ONE) as u32 >> 8);

    let first = (row * photo.width + column) * 3;
    let next_column = if fx > 0 { 3 } else { 0 };
    let next_row = if fy > 0 { photo.width * 3 } else { 0 };
    let Some(pixels) = photo.pixels.get(first..first + next_row + next_column + 3) else {
        return OUTSIDE;
    };
    core::array::from_fn(|c| {
        let at = |offset: usize| u32::from(pixels[offset + c]);
        let top = at(0) * (256 - fx) + at(next_column) * fx;
        let bottom = at(next_row) * (256 - fx) + at(next_row + next_column) * fx;
        ((top * (256 - fy) + bottom * fy + (1 << 15)) >> 16) as u16
    })
}

/// Fills `output` with a region of the reference photo, scaled to `width` x `height` RGB
/// pixels. `transform` goes from the reference to the photo.
///
/// Each output pixel is the average of the part of the photo it covers.
pub fn extract(
    photo: &Image,
    transform: &Transform,
    region: Region,
    (width, height): (usize, usize),
    output: &mut [u8],
) {
    if width == 0 || height == 0 {
        return;
    }
    // Enough samples in each output pixel to use every pixel of the photo.
    let samples = |size: u16, pixels: usize| usize::from(size).div_ceil(pixels).clamp(1, 16);
    let (columns, rows) = (samples(region.width, width), samples(region.height, height));
    let count = (columns * rows) as u32;
    let step_x = f32::from(region.width) / (width * columns) as f32;
    let step_y = f32::from(region.height) / (height * rows) as f32;
    let right = fixed((transform.cos * step_x, transform.sin * step_x));

    for (y, line) in output.chunks_exact_mut(width * 3).take(height).enumerate() {
        // Start of each line of samples.
        let mut starts = [(0, 0); 16];
        for (row, start) in starts[..rows].iter_mut().enumerate() {
            let y = f32::from(region.y) + ((y * rows + row) as f32 + 0.5) * step_y;
            *start = fixed(transform.apply((f32::from(region.x) + 0.5 * step_x, y)));
        }
        for pixel in line.as_chunks_mut::<3>().0 {
            let mut sum = [0u32; 3];
            for position in &mut starts[..rows] {
                for _ in 0..columns {
                    let colour = blend(photo, *position);
                    for (sum, value) in sum.iter_mut().zip(colour) {
                        *sum += u32::from(value);
                    }
                    position.0 = position.0.saturating_add(right.0);
                    position.1 = position.1.saturating_add(right.1);
                }
            }
            *pixel = sum.map(|sum| ((sum + count / 2) / count) as u8);
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use super::*;

    /// Red grows with x, green with y.
    fn ramp(width: usize, height: usize) -> Vec<u8> {
        (0..width * height).flat_map(|i| [(i % width) as u8, (i / width) as u8, 7]).collect()
    }

    fn read(transform: &Transform, region: Region, width: usize, height: usize) -> Vec<u8> {
        let pixels = ramp(100, 80);
        let mut output = vec![0; width * height * 3];
        extract(&Image::new(&pixels, 100, 80).unwrap(), transform, region, (width, height), &mut output);
        output
    }

    #[test]
    fn same_size_is_a_copy() {
        let region = Region { x: 98, y: 77, width: 2, height: 3 };
        let expected = [98, 77, 7, 99, 77, 7, 98, 78, 7, 99, 78, 7, 98, 79, 7, 99, 79, 7];
        assert_eq!(read(&Transform::IDENTITY, region, 2, 3), expected);
    }

    #[test]
    fn smaller_is_an_average() {
        // Pixels 10 to 14 and 20 to 22.
        let region = Region { x: 10, y: 20, width: 10, height: 6 };
        assert_eq!(read(&Transform::IDENTITY, region, 2, 2)[..6], [12, 21, 7, 17, 21, 7]);
    }

    #[test]
    fn turned() {
        // The straight picture shows the left of the photo at the top.
        let transform = Transform::straighten(90.0, 100, 80);
        let output = read(&transform, Region { x: 50, y: 10, width: 1, height: 1 }, 1, 1);
        assert_eq!(output, [20, 40, 7]);
    }

    #[test]
    fn outside_has_one_colour() {
        let region = Region { x: 99, y: 0, width: 2, height: 1 };
        assert_eq!(read(&Transform::IDENTITY, region, 2, 1), [99, 0, 7, 250, 250, 250]);
    }
}
