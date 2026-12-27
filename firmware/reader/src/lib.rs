//! From a photo to the meter value: alignment, then models, then number.

#![no_std]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use meter_core::{Decoder, Kind, Position};
use meter_ocr::{Engine, Error};
use meter_vision::{Alignment, Image, Region, extract};

/// Small moves of the frame, in 1/80 of its width and height, that show the model the same digit in
/// slightly different ways.
pub type Look = (i32, i32);
pub const MANY_LOOKS: &[Look] =
    &[(0, 0), (-5, 0), (5, 0), (0, -3), (0, 3), (-5, -3), (5, -3), (-5, 3), (5, 3)];
/// Enough for a model that is not alone.
pub const FEW_LOOKS: &[Look] = MANY_LOOKS.split_at(5).0;

/// A model with the working memory to read regions of a photo.
pub struct Reader<'m> {
    engine: Engine<'m>,
    /// Score below which a digit is unreadable, for models that give one.
    min_score: f32,
    region: Vec<u8>,
}

impl<'m> Reader<'m> {
    pub fn new(model: &'m [u8], min_score: f32) -> Result<Self, Error> {
        let engine = Engine::new(model)?;
        let shape = engine.input_shape();
        if shape.channels != 3 {
            return Err(Error::Unsupported("image without three colours"));
        }
        Ok(Self { engine, min_score, region: vec![0; shape.width * shape.height * 3] })
    }

    /// Whether the model is made for this kind of region.
    pub fn reads(&self, kind: Kind) -> bool {
        Decoder::new(kind, self.engine.output_len(), self.min_score).is_some()
    }

    /// Reads one digit or needle, at its place in the reference photo.
    ///
    /// The models make mistakes on photos darker than those they were trained on. So digits always get
    /// the same contrast, and the light of dials is brought back to that of the reference.
    pub fn read(
        &mut self,
        photo: &Image,
        alignment: &Alignment,
        region: Region,
        kind: Kind,
    ) -> Result<Position, Error> {
        let decoder = Decoder::new(kind, self.engine.output_len(), self.min_score)
            .ok_or(Error::Unsupported("not a model for this kind of region"))?;
        if kind == Kind::Digit {
            self.cut(photo, alignment, region);
            stretch(&mut self.region);
        } else {
            self.show(photo, alignment, region);
        }
        Ok(decoder.decode(self.engine.run(&self.region)?))
    }

    /// Reads a digit or a needle once for each look, and adds the positions to `found`.
    pub fn read_often(
        &mut self,
        photo: &Image,
        alignment: &Alignment,
        region: Region,
        kind: Kind,
        looks: &[Look],
        found: &mut Vec<Position>,
    ) -> Result<(), Error> {
        let region = if kind == Kind::Digit { natural(region) } else { region };
        let (width, height) = (i32::from(region.width), i32::from(region.height));
        // To the nearest pixel.
        let part = |of: i32, parts: i32| (of * parts + 40).div_euclid(80);
        for (x, y) in looks {
            let at = |start: u16, by: i32| u16::try_from(i32::from(start) + by).unwrap_or(0);
            let region =
                Region { x: at(region.x, part(width, *x)), y: at(region.y, part(height, *y)), ..region };
            found.push(self.read(photo, alignment, region, kind)?);
        }
        Ok(())
    }

    /// A region as the model sees it (rows of RGB bytes), without reading it.
    pub fn show(&mut self, photo: &Image, alignment: &Alignment, region: Region) -> &[u8] {
        self.cut(photo, alignment, region);
        if alignment.light != 1.0 {
            // Out of 256. More than this would mostly amplify noise.
            let gain = (256.0 / alignment.light).clamp(64.0, 1024.0) as u32;
            for value in &mut self.region {
                *value = ((u32::from(*value) * gain + 128) >> 8).min(255) as u8;
            }
        }
        &self.region
    }

    fn cut(&mut self, photo: &Image, alignment: &Alignment, region: Region) {
        let size = self.size();
        extract(photo, &alignment.transform, region, size, &mut self.region);
    }

    /// Width and height of what the model sees.
    pub fn size(&self) -> (usize, usize) {
        let shape = self.engine.input_shape();
        (shape.width, shape.height)
    }
}

/// What to look at in the frame of a digit, so that the model sees it with its natural proportions.
///
/// The models stretch all frames to 20 x 32 pixels. In a frame that is high for its width, as with the
/// wide digits of some meters, a round 0 becomes a narrow one, which they take for a 6. So the width
/// is kept between 0.56 and 0.65 of the height, when the neighbours and the height of the digit allow it.
fn natural(region: Region) -> Region {
    let (width, height) = (u32::from(region.width), u32::from(region.height));
    // Frames mostly touch those of their neighbours, which must not be seen.
    let new_width = (width * 9 / 10).min(height * 65 / 100).max(1);
    // The digit fills most of the height.
    let new_height = height.min((new_width * 100 / 56).max(height * 85 / 100)).max(1);
    Region {
        x: region.x + ((width + 1).saturating_sub(new_width) / 2) as u16,
        y: region.y + ((height + 1).saturating_sub(new_height) / 2) as u16,
        width: new_width as u16,
        height: new_height as u16,
    }
}

/// Gives a picture (RGB) the contrast of a good photo: its darkest parts at 30, its lightest at 215.
fn stretch(pixels: &mut [u8]) {
    let mut counts = [0usize; 256];
    let colours = pixels.as_chunks::<3>().0;
    for [red, green, blue] in colours {
        let light = (u32::from(*red) * 77 + u32::from(*green) * 150 + u32::from(*blue) * 29) >> 8;
        counts[light as usize] += 1;
    }
    // A few pixels, such as a small reflection, do not count.
    let few = colours.len() * 3 / 100;
    let dark = past(counts.iter().enumerate(), few);
    let light = past(counts.iter().enumerate().rev(), few);
    // Without any detail, only the noise would grow.
    let range = (light - dark).max(20);
    for value in pixels {
        *value = ((i32::from(*value) - dark) * 185 / range + 30).clamp(0, 255) as u8;
    }
}

/// The first light found in more than `few` pixels, all counted from the start.
fn past<'a>(lights: impl Iterator<Item = (usize, &'a usize)>, few: usize) -> i32 {
    let mut seen = 0;
    for (light, count) in lights {
        seen += count;
        if seen > few {
            return light as i32;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u16, height: u16) -> (u16, u16) {
        let Region { x, y, width: new_width, height: new_height } =
            natural(Region { x: 100, y: 50, width, height });
        // Still around the same center.
        assert!((x + new_width / 2).abs_diff(100 + width / 2) <= 1);
        assert!((y + new_height / 2).abs_diff(50 + height / 2) <= 1);
        (new_width, new_height)
    }

    #[test]
    fn natural_proportions() {
        // Good as it is, but for the neighbours.
        assert_eq!(size(40, 60), (36, 60));
        // Too wide, then too high.
        assert_eq!(size(60, 50), (32, 50));
        assert_eq!(size(32, 56), (28, 50));
        // Never much lower: the digit must stay whole.
        assert_eq!(size(20, 80), (18, 68));
        assert_eq!(size(0, 0), (1, 1));
    }
}
