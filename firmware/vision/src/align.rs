//! Finds how much a photo has moved, from two markers.
//!
//! A marker is a small part of the reference photo with a clear shape. Each one is searched
//! around its expected place; their two positions give the shift and the rotation.

use alloc::vec;
use alloc::vec::Vec;

use crate::sample::{blend, fixed};
use crate::{Image, Transform};

/// How much the distance between the markers may differ from the reference, in pixels.
const MAX_STRETCH: f32 = 4.0;

/// Part of the reference photo, after its initial rotation.
#[derive(Clone, Copy)]
pub struct Marker<'a> {
    pub image: Image<'a>,
    /// Position of its top left corner in the reference photo.
    pub x: u16,
    pub y: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignError {
    /// Marker 0 or 1 is not in the search area.
    MarkerNotFound(usize),
    /// The markers were found at places that do not fit together: one of them is wrong.
    MarkersDisagree,
}

impl core::fmt::Display for AlignError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            AlignError::MarkerNotFound(index) => write!(f, "alignment marker {} not found", index + 1),
            AlignError::MarkersDisagree => f.write_str("alignment markers found at inconsistent places"),
        }
    }
}

impl core::error::Error for AlignError {}

/// Where a photo is compared to the reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alignment {
    /// From the reference to the photo.
    pub transform: Transform,
    /// Light on the markers compared to the reference: 0.5 when the photo is twice as dark.
    pub light: f32,
    /// Movement of each marker in pixels, for diagnosis.
    pub offsets: [(i32, i32); 2],
}

impl Alignment {
    /// For a photo that has not moved from the reference.
    pub fn unmoved(transform: Transform) -> Self {
        Self { transform, light: 1.0, offsets: [(0, 0); 2] }
    }
}

/// Runs two parts of the work, at the same time where possible.
pub type Join<'a> = &'a dyn Fn(&mut (dyn FnMut() + Send), &mut (dyn FnMut() + Send));

/// A marker ready to be searched.
struct Target {
    grey: Vec<u8>,
    width: usize,
    height: usize,
    x: f32,
    y: f32,
    /// Grey copy of the search area.
    area: Vec<u8>,
    columns: Vec<u32>,
}

impl Target {
    /// Sum of the pixels.
    fn brightness(&self) -> i32 {
        self.grey.iter().map(|v| i32::from(*v)).sum()
    }

    fn find(&mut self, photo: &Image, straighten: &Transform, reach: (usize, usize)) -> Option<Found> {
        let width = self.width + 2 * reach.0;
        let corner = (self.x - reach.0 as f32, self.y - reach.1 as f32);
        let (mut area, mut columns) = (core::mem::take(&mut self.area), core::mem::take(&mut self.columns));
        copy_grey(photo, straighten, corner, width, &mut area);
        let found = search(self, &area, width, reach, &mut columns);
        (self.area, self.columns) = (area, columns);
        found
    }
}

/// Result of the search of a target.
#[derive(Clone, Copy)]
struct Found {
    offset: (i32, i32),
    brightness: i32,
}

pub struct Aligner {
    rotation: f32,
    targets: Option<[Target; 2]>,
    /// Largest movement searched, in pixels.
    reach: (usize, usize),
}

/// Room for a search area. The usual ones fit in the fast memory of the chip. Others would take too much
/// of it: asking for more than 64 KB puts them beside the chip.
fn buffer(size: usize) -> Vec<u8> {
    let mut buffer = Vec::with_capacity(if size > 16 * 1024 { size.max(64 * 1024 + 1) } else { size });
    buffer.resize(size, 0);
    buffer
}

fn grey([r, g, b]: [u16; 3]) -> u8 {
    ((r + 2 * g + b + 2) / 4).min(255) as u8
}

impl Aligner {
    /// Only turns the photos clockwise by `rotation` degrees, without looking for markers.
    pub fn fixed(rotation: f32) -> Self {
        Self { rotation, targets: None, reach: (0, 0) }
    }

    /// Searches the markers up to `reach` pixels (horizontally, vertically) around their
    /// place, after the initial rotation. Returns `None` if the markers are at the same place.
    pub fn new(rotation: f32, markers: [Marker; 2], reach: (u8, u8)) -> Option<Self> {
        if (markers[0].x, markers[0].y) == (markers[1].x, markers[1].y) {
            return None;
        }
        // The best place must not be on the edge of the area, so look one pixel further.
        let reach = (usize::from(reach.0) + 1, usize::from(reach.1) + 1);
        let width = |marker: &Marker| marker.image.width + 2 * reach.0;
        let targets = markers.map(|marker| Target {
            grey: marker.image.pixels.as_chunks::<3>().0.iter().map(|p| grey(p.map(u16::from))).collect(),
            width: marker.image.width,
            height: marker.image.height,
            x: marker.x.into(),
            y: marker.y.into(),
            area: buffer(width(&marker) * (marker.image.height + 2 * reach.1)),
            columns: vec![0; width(&marker)],
        });
        Some(Self { rotation, targets: Some(targets), reach })
    }

    pub fn align(&mut self, photo: &Image) -> Result<Alignment, AlignError> {
        self.align_with(photo, &|one, other| {
            one();
            other();
        })
    }

    /// The same, with the search of both markers given to `join`.
    pub fn align_with(&mut self, photo: &Image, join: Join) -> Result<Alignment, AlignError> {
        let straighten = Transform::straighten(self.rotation, photo.width, photo.height);
        let Some(targets) = &mut self.targets else {
            return Ok(Alignment::unmoved(straighten));
        };

        let reach = self.reach;
        let mut found = [None; 2];
        let ([one, other], [first, second]) = (&mut *targets, &mut found);
        join(&mut || *first = one.find(photo, &straighten, reach), &mut || {
            *second = other.find(photo, &straighten, reach)
        });
        let found =
            [found[0].ok_or(AlignError::MarkerNotFound(0))?, found[1].ok_or(AlignError::MarkerNotFound(1))?];
        let offsets = found.map(|found| found.offset);
        let light: i32 = found.iter().map(|found| found.brightness).sum();
        let reference_light: i32 = targets.iter().map(Target::brightness).sum();

        let centres = targets
            .each_ref()
            .map(|target| (target.x + target.width as f32 / 2.0, target.y + target.height as f32 / 2.0));
        let found: [_; 2] = core::array::from_fn(|i| {
            (centres[i].0 + offsets[i].0 as f32, centres[i].1 + offsets[i].1 as f32)
        });
        let distance = |[a, b]: [(f32, f32); 2]| libm::hypotf(b.0 - a.0, b.1 - a.1);
        if libm::fabsf(distance(found) - distance(centres)) > MAX_STRETCH {
            return Err(AlignError::MarkersDisagree);
        }
        let moved = Transform::between(centres, found).ok_or(AlignError::MarkersDisagree)?;
        let light = light.max(1) as f32 / reference_light.max(1) as f32;
        Ok(Alignment { transform: moved.then(&straighten), light, offsets })
    }
}

/// Copies an area of the straightened photo, starting at `corner`, in grey.
fn copy_grey(photo: &Image, transform: &Transform, corner: (f32, f32), width: usize, area: &mut [u8]) {
    let right = fixed((transform.cos, transform.sin));
    for (y, line) in area.chunks_exact_mut(width).enumerate() {
        let mut position = fixed(transform.apply((corner.0 + 0.5, corner.1 + y as f32 + 0.5)));
        for pixel in line {
            *pixel = grey(blend(photo, position));
            position.0 = position.0.saturating_add(right.0);
            position.1 = position.1.saturating_add(right.1);
        }
    }
}

/// Distance between the places compared first, in the middle and around it.
const SPREAD: usize = 4;

/// Place where the area looks most like the target, or `None` if it is on the edge.
///
/// Compares differences to the average brightness, so that a change of light does not matter.
fn search(
    target: &Target,
    area: &[u8],
    width: usize,
    reach: (usize, usize),
    columns: &mut [u32],
) -> Option<Found> {
    let count = target.grey.len() as i32;
    let brightness = target.brightness();
    // Sum of the differences at a place. Stops above `most`.
    let compare = |x: usize, y: usize, sum: i32, most: u32| {
        let shift = (sum - brightness) / count;
        let mut difference = 0;
        for (row, line) in target.grey.chunks_exact(target.width).enumerate() {
            let pixels = &area[(y + row) * width + x..][..target.width];
            let compare = |(a, b): (&u8, &u8)| (i32::from(*a) - i32::from(*b) - shift).unsigned_abs();
            difference += pixels.iter().zip(line).map(compare).sum::<u32>();
            if difference >= most {
                break;
            }
        }
        difference
    };
    // The best of some places spread over the area is close to the best of all: knowing it rules most
    // places out after a few rows.
    let mut bound = u32::MAX;
    let spread =
        |reach: usize| (0..=reach / SPREAD).flat_map(move |i| [reach + i * SPREAD, reach - i * SPREAD]);
    for y in spread(reach.1) {
        for x in spread(reach.0) {
            let rows = area.chunks_exact(width).skip(y).take(target.height);
            let sum = rows.flat_map(|row| &row[x..][..target.width]).map(|v| i32::from(*v)).sum();
            bound = bound.min(compare(x, y, sum, bound));
        }
    }
    // The places are still compared in the same order: on a photo without detail all are equal, and the
    // first one is on the edge.
    let mut best = (bound.saturating_add(1), 0, 0, 0);

    // Sum of each column over the height of the target, kept up to date from row to row.
    columns.fill(0);
    let add = |columns: &mut [u32], row: usize| {
        columns.iter_mut().zip(&area[row * width..]).for_each(|(c, v)| *c += u32::from(*v));
    };
    for row in 0..target.height {
        add(columns, row);
    }
    for y in 0..=2 * reach.1 {
        let mut sum = columns[..target.width].iter().sum::<u32>() as i32;
        for x in 0..=2 * reach.0 {
            let difference = compare(x, y, sum, best.0);
            if difference < best.0 {
                best = (difference, x, y, sum);
            }
            if x < 2 * reach.0 {
                sum += columns[x + target.width] as i32 - columns[x] as i32;
            }
        }
        if y < 2 * reach.1 {
            add(columns, y + target.height);
            columns.iter_mut().zip(&area[y * width..]).for_each(|(c, v)| *c -= u32::from(*v));
        }
    }

    let (_, x, y, brightness) = best;
    let inside = (1..2 * reach.0).contains(&x) && (1..2 * reach.1).contains(&y);
    let offset = (x as i32 - reach.0 as i32, y as i32 - reach.1 as i32);
    inside.then_some(Found { offset, brightness })
}
