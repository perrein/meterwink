//! From the frequencies of a block to its pixels: the exact integer method of libjpeg
//! (`jidctint.c`), by Loeffler, Ligtenberg and Moschytz.

use core::num::Wrapping;

/// Overflows only happen in damaged files, where any result will do.
type Int = Wrapping<i32>;

/// Bits after the point: of the constants, and kept between the two passes.
const CONSTANT: usize = 13;
const KEPT: usize = 2;

const fn constant(value: i32) -> Int {
    Wrapping(value)
}

/// Writes 8 x 8 pixels at the start of `to`. `flat`: all but the first number are zero.
pub fn inverse(block: &[i32; 64], flat: bool, to: &mut [u8], stride: usize) {
    if flat {
        let level = pixel(Wrapping(block[0]), 3);
        for row in to.chunks_mut(stride).take(8) {
            row[..8].fill(level);
        }
        return;
    }
    let mut middle = [Wrapping(0); 64];
    for x in 0..8 {
        let column = [0, 1, 2, 3, 4, 5, 6, 7].map(|y| Wrapping(block[y * 8 + x]));
        if column[1..].iter().all(|value| value.0 == 0) {
            for y in 0..8 {
                middle[y * 8 + x] = column[0] << KEPT;
            }
            continue;
        }
        let half = Wrapping(1 << (CONSTANT - KEPT - 1));
        for (y, value) in transform(column).into_iter().enumerate() {
            middle[y * 8 + x] = (value + half) >> (CONSTANT - KEPT);
        }
    }
    for (row, values) in to.chunks_mut(stride).zip(middle.as_chunks().0) {
        for (to, value) in row.iter_mut().zip(transform(*values)) {
            *to = pixel(value, CONSTANT + KEPT + 3);
        }
    }
}

fn pixel(value: Int, shift: usize) -> u8 {
    (((value + Wrapping(1 << (shift - 1))) >> shift).0.saturating_add(128)).clamp(0, 255) as u8
}

/// Eight numbers, multiplied by `1 << CONSTANT`.
fn transform(v: [Int; 8]) -> [Int; 8] {
    let common = (v[2] + v[6]) * constant(4433);
    let (c, d) = (common - v[6] * constant(15137), common + v[2] * constant(6270));
    let (a, b) = ((v[0] + v[4]) << CONSTANT, (v[0] - v[4]) << CONSTANT);
    let even = [a + d, b + c, b - c, a - d];

    let common = (v[7] + v[3] + v[5] + v[1]) * constant(9633);
    let (outer, inner) = ((v[7] + v[1]) * constant(-7373), (v[5] + v[3]) * constant(-20995));
    let left = (v[7] + v[3]) * constant(-16069) + common;
    let right = (v[5] + v[1]) * constant(-3196) + common;
    let odd = [
        v[1] * constant(12299) + outer + right,
        v[3] * constant(25172) + inner + left,
        v[5] * constant(16819) + inner + right,
        v[7] * constant(2446) + outer + left,
    ];
    [
        even[0] + odd[0],
        even[1] + odd[1],
        even[2] + odd[2],
        even[3] + odd[3],
        even[3] - odd[3],
        even[2] - odd[2],
        even[1] - odd[1],
        even[0] - odd[0],
    ]
}
