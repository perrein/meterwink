//! Decodes the JPEG files of cameras: baseline, eight bits, in colour or in grey.
//!
//! General decoders also know the other formats of the web, and are much larger.

#![no_std]

extern crate alloc;

mod bits;
mod dct;

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use bits::{Bits, Huffman};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Damaged, or not a JPEG file.
    Malformed,
    /// The end of the file is missing.
    Incomplete,
    /// Valid, but not as cameras make them.
    Unsupported(&'static str),
    /// Of another width or height than those asked for, or too large.
    Size,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("damaged JPEG file"),
            Self::Incomplete => f.write_str("incomplete JPEG file"),
            Self::Unsupported(what) => write!(f, "unsupported JPEG file: {what}"),
            Self::Size => f.write_str("unsupported JPEG file: size"),
        }
    }
}

impl core::error::Error for Error {}

pub struct Photo {
    pub width: usize,
    pub height: usize,
    /// Rows of RGB bytes.
    pub pixels: Vec<u8>,
}

/// Larger ones would not fit in the memory of the boards.
const MOST_PIXELS: usize = 2_000_000;

/// The order of the 64 numbers of a block in the file.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7,
    14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39,
    46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// One of the three colours, or the grey.
struct Component {
    id: u8,
    /// Blocks in each group, horizontally and vertically.
    across: usize,
    down: usize,
    quantization: usize,
    /// Tables of the first number of a block and of the others.
    tables: (usize, usize),
    previous: i32,
    /// The current row of groups.
    strip: Vec<u8>,
    stride: usize,
}

/// Width, height and colours.
type Frame = (usize, usize, Vec<Component>);

#[derive(Default)]
struct Tables {
    quantization: [Option<[u16; 64]>; 4],
    first: [Option<Huffman>; 4],
    others: [Option<Huffman>; 4],
    /// Groups between two marks where the decoding can start again, or 0.
    restart: usize,
}

fn word(bytes: &[u8]) -> Option<usize> {
    Some(usize::from(*bytes.first()?) << 8 | usize::from(*bytes.get(1)?))
}

pub fn decode(file: &[u8]) -> Result<Photo, Error> {
    decode_if(file, |_, _| true)
}

/// The same, if `fits` takes its width and its height. Nothing large is put in memory before.
pub fn decode_if(file: &[u8], fits: impl Fn(usize, usize) -> bool) -> Result<Photo, Error> {
    if !file.starts_with(&[0xFF, 0xD8]) {
        return Err(Error::Malformed);
    }
    let mut tables = Tables::default();
    let mut frame: Option<Frame> = None;
    let mut rest = &file[2..];
    loop {
        // Marks may be preceded by any number of 0xFF.
        let start = rest.iter().position(|byte| *byte != 0xFF).ok_or(Error::Incomplete)?;
        if start == 0 {
            return Err(Error::Malformed);
        }
        let mark = rest[start];
        rest = &rest[start + 1..];
        let length = word(rest).ok_or(Error::Incomplete)?;
        if length < 2 {
            return Err(Error::Malformed);
        }
        let segment = rest.get(2..length).ok_or(Error::Incomplete)?;
        rest = &rest[length..];
        match mark {
            0xC0 | 0xC1 => frame = Some(read_frame(segment).ok_or(Error::Malformed)??),
            0xC2..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Err(Error::Unsupported("not baseline"));
            }
            0xC4 => read_huffman(segment, &mut tables).ok_or(Error::Malformed)?,
            0xDB => read_quantization(segment, &mut tables).ok_or(Error::Malformed)?,
            0xDD => tables.restart = word(segment).ok_or(Error::Malformed)?,
            0xDA => {
                let (width, height, mut components) = frame.ok_or(Error::Malformed)?;
                if !fits(width, height) {
                    return Err(Error::Size);
                }
                read_scan(segment, &mut components).ok_or(Error::Malformed)??;
                let pixels = read_pixels(rest, width, height, &mut components, &tables)?;
                return Ok(Photo { width, height, pixels });
            }
            _ => {}
        }
    }
}

/// `None` when the segment is too short, as in the next functions.
fn read_frame(segment: &[u8]) -> Option<Result<Frame, Error>> {
    let (height, width) = (word(&segment[1.min(segment.len())..])?, word(segment.get(3..)?)?);
    let count = usize::from(*segment.get(5)?);
    if segment[0] != 8 || !matches!(count, 1 | 3) {
        return Some(Err(Error::Unsupported("number of colours or bits")));
    }
    if width == 0 || height == 0 || width * height > MOST_PIXELS {
        return Some(Err(Error::Size));
    }
    let mut components = Vec::new();
    for description in segment.get(6..6 + 3 * count)?.as_chunks::<3>().0 {
        let (across, down) = (usize::from(description[1] >> 4), usize::from(description[1] & 15));
        // The brightness has as many blocks as the colours, or twice as many.
        let allowed = if components.is_empty() { 1..=2 } else { 1..=1 };
        if !allowed.contains(&across) || !allowed.contains(&down) || description[2] > 3 {
            return Some(Err(Error::Unsupported("layout of the colours")));
        }
        // Alone, its blocks simply follow each other.
        let (across, down) = if count == 1 { (1, 1) } else { (across, down) };
        components.push(Component {
            id: description[0],
            across,
            down,
            quantization: description[2].into(),
            tables: (0, 0),
            previous: 0,
            strip: Vec::new(),
            stride: 0,
        });
    }
    Some(Ok((width, height, components)))
}

fn read_huffman(mut segment: &[u8], tables: &mut Tables) -> Option<()> {
    while let Some((&place, rest)) = segment.split_first() {
        let counts = rest.get(..16)?;
        let total = counts.iter().map(|count| usize::from(*count)).sum();
        let values = rest.get(16..)?.get(..total)?;
        let kind = if place >> 4 == 0 { &mut tables.first } else { &mut tables.others };
        *kind.get_mut(usize::from(place & 15))? = Some(Huffman::new(counts, values)?);
        segment = &rest[16 + total..];
    }
    Some(())
}

fn read_quantization(mut segment: &[u8], tables: &mut Tables) -> Option<()> {
    while let Some((&place, rest)) = segment.split_first() {
        let size = if place >> 4 == 0 { 1 } else { 2 };
        let values = rest.get(..64 * size)?;
        let mut table = [0; 64];
        for (value, bytes) in table.iter_mut().zip(values.chunks_exact(size)) {
            *value = bytes.iter().fold(0, |value, byte| (value << 8) | u16::from(*byte));
        }
        *tables.quantization.get_mut(usize::from(place & 15))? = Some(table);
        segment = &rest[64 * size..];
    }
    Some(())
}

fn read_scan(segment: &[u8], components: &mut [Component]) -> Option<Result<(), Error>> {
    if usize::from(*segment.first()?) != components.len() {
        return Some(Err(Error::Unsupported("colours one after the other")));
    }
    for (component, description) in components.iter_mut().zip(segment.get(1..)?.as_chunks::<2>().0) {
        if component.id != description[0] {
            return None;
        }
        component.tables = (usize::from(description[1] >> 4), usize::from(description[1] & 15));
    }
    Some(Ok(()))
}

fn read_pixels(
    data: &[u8],
    width: usize,
    height: usize,
    components: &mut [Component],
    tables: &Tables,
) -> Result<Vec<u8>, Error> {
    let (across, down) = (components[0].across, components[0].down);
    let columns = width.div_ceil(8 * across);
    for component in components.iter_mut() {
        component.stride = columns * component.across * 8;
        component.strip = vec![0; component.stride * component.down * 8];
    }
    let mut pixels = vec![0; width * height * 3];
    let mut colours = [vec![0; columns * across * 8], vec![0; columns * across * 8]];
    let mut bits = Bits::new(data);
    let mut left = tables.restart;
    for rows in pixels.chunks_mut(width * 3 * 8 * down) {
        for column in 0..columns {
            if tables.restart > 0 {
                if left == 0 {
                    bits.restart()?;
                    components.iter_mut().for_each(|component| component.previous = 0);
                    left = tables.restart;
                }
                left -= 1;
            }
            for component in components.iter_mut() {
                read_group(&mut bits, component, column, tables)?;
            }
        }
        if bits.exhausted() {
            return Err(Error::Incomplete);
        }
        for (y, row) in rows.chunks_exact_mut(width * 3).enumerate() {
            let line = |component: &Component, y: usize| {
                let start = y * component.stride;
                start..start + component.stride
            };
            let light = &components[0].strip[line(&components[0], y)];
            let [_, blue, red] = &*components else {
                for (pixel, light) in row.as_chunks_mut::<3>().0.iter_mut().zip(light) {
                    pixel.fill(*light);
                }
                continue;
            };
            for (wide, component) in colours.iter_mut().zip([blue, red]) {
                let narrow = &component.strip[line(component, y / down)];
                if across == 1 { wide.copy_from_slice(narrow) } else { widen(narrow, wide) }
            }
            colour(row, light, &colours[0], &colours[1]);
        }
    }
    Ok(pixels)
}

/// A table that the file must have given before.
fn table<T>(tables: &[Option<T>], place: usize) -> Result<&T, Error> {
    tables.get(place).and_then(Option::as_ref).ok_or(Error::Malformed)
}

/// The blocks of a colour in a group.
fn read_group(
    bits: &mut Bits,
    component: &mut Component,
    column: usize,
    tables: &Tables,
) -> Result<(), Error> {
    let first = table(&tables.first, component.tables.0)?;
    let others = table(&tables.others, component.tables.1)?;
    let quantization = table(&tables.quantization, component.quantization)?;
    for y in 0..component.down {
        for x in 0..component.across {
            let mut block = [0; 64];
            let size = bits.symbol(first).ok_or(Error::Malformed)?;
            if size > 11 {
                return Err(Error::Malformed);
            }
            component.previous += bits.number(size);
            block[0] = dequantized(component.previous, quantization[0]);
            let mut place = 1;
            let mut last = 0;
            while place < 64 {
                let symbol = bits.symbol(others).ok_or(Error::Malformed)?;
                let (zeros, size) = (usize::from(symbol >> 4), symbol & 15);
                if size == 0 {
                    // Sixteen zeros, or zeros to the end.
                    if zeros < 15 {
                        break;
                    }
                    place += 16;
                    continue;
                }
                place += zeros;
                if place > 63 {
                    return Err(Error::Malformed);
                }
                block[usize::from(ZIGZAG[place])] = dequantized(bits.number(size), quantization[place]);
                last = place;
                place += 1;
            }
            let start = (y * component.stride + column * component.across + x) * 8;
            dct::inverse(&block, last == 0, &mut component.strip[start..], component.stride);
        }
    }
    Ok(())
}

/// More than the largest number of a valid file would only be noise.
fn dequantized(value: i32, by: u16) -> i32 {
    value.clamp(-2048, 2047) * i32::from(by).min(4096)
}

/// Doubles the width. Each new pixel is three quarters of the nearest one and one quarter of the next.
fn widen(narrow: &[u8], wide: &mut [u8]) {
    let at = |i: usize| u16::from(narrow[i]);
    let end = narrow.len() - 1;
    for (i, pair) in wide.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let here = 3 * at(i);
        pair[0] = ((here + at(i.saturating_sub(1)) + 1) / 4) as u8;
        pair[1] = ((here + at((i + 1).min(end)) + 2) / 4) as u8;
    }
}

fn colour(row: &mut [u8], light: &[u8], blue: &[u8], red: &[u8]) {
    // Out of 65536.
    const HALF: i32 = 1 << 15;
    for (((pixel, light), blue), red) in row.as_chunks_mut::<3>().0.iter_mut().zip(light).zip(blue).zip(red) {
        let light = (i32::from(*light) << 16) + HALF;
        let (blue, red) = (i32::from(*blue) - 128, i32::from(*red) - 128);
        let byte = |value: i32| (value >> 16).clamp(0, 255) as u8;
        pixel[0] = byte(light + 91_881 * red);
        pixel[1] = byte(light - 22_554 * blue - 46_802 * red);
        pixel[2] = byte(light + 116_130 * blue);
    }
}
