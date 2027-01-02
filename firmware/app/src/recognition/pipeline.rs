//! From a JPEG photo to the positions of the digits and needles.

use std::fmt::{self, Display, Formatter};
use std::slice::from_ref;
use std::time::Instant;

use meter_core::{Kind, Position, Vote, unanimous, vote};
use meter_reader::{FEW_LOOKS, Look, MANY_LOOKS, Reader};
use meter_vision::{Aligner, Alignment, Image, Marker, Transform, extract};
use serde::Serialize;

use crate::config::{HEIGHT, WIDTH};
use crate::recognition::parallel::both;
use crate::{Config, Rect, ValueConfig};

#[derive(Debug, PartialEq)]
pub enum Error {
    Photo(String),
    /// The meter is not where it was in the reference photo.
    Alignment(String),
    Model(String),
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        let (Self::Photo(detail) | Self::Alignment(detail) | Self::Model(detail)) = self;
        f.write_str(detail)
    }
}

/// What was seen in a photo.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// Tenths, 0 to 99, or `None` when unreadable.
    pub digits: Vec<Option<u8>>,
    pub needles: Vec<Option<u8>>,
    /// Movement of the markers since the reference, in pixels.
    pub offsets: [(i32, i32); 2],
    /// Light compared to the reference.
    pub light: f32,
    /// From the reference to the photo, as `[a, b, c, d, e, f]` of an HTML canvas.
    pub transform: [f32; 6],
}

pub struct Seen {
    pub digits: Vec<Position>,
    /// The same digits, but the first half of them only when their vote was clear. These hardly ever
    /// change, so the previous value can replace them. The last ones must be seen.
    pub sure_digits: Vec<Position>,
    pub needles: Vec<Position>,
    pub report: Report,
}

/// A model ready to be prepared.
pub struct ModelFile {
    content: Vec<u8>,
    /// Lowest score at which it is believed, for the models that give one.
    min_score: f32,
    /// Those to try, when the first ones do not agree.
    looks: &'static [Look],
}

impl ModelFile {
    pub fn new(name: &str, content: Vec<u8>) -> Self {
        // Most are often still right when they hesitate, but not these, above all under a reflection.
        // `dig-cont` is one that users may add.
        let (min_score, looks) = match name {
            _ if name.starts_with("dig-cont") => (0.8, FEW_LOOKS),
            _ if name.starts_with("dig-residual") => (0.8, MANY_LOOKS),
            _ if name.starts_with("dig-wink") => (0.7, MANY_LOOKS),
            _ => (0.5, MANY_LOOKS),
        };
        Self { content, min_score, looks }
    }

    fn reader(&self) -> Result<Reader<'_>, meter_ocr::Error> {
        Reader::new(&self.content, self.min_score)
    }
}

pub struct Models {
    /// They vote. The first one gives the tenths.
    pub digits: Vec<ModelFile>,
    pub needles: ModelFile,
}

/// The settings prepared to read photos.
pub struct Pipeline {
    aligner: Aligner,
    models: Models,
    /// How long each step of the last photo took, in milliseconds.
    pub steps: Vec<(&'static str, u32)>,
}

/// Measures steps that follow each other.
pub(crate) struct Clock(Instant);

impl Clock {
    pub fn start() -> Self {
        Self(Instant::now())
    }

    /// The end of a step, and the start of the next one.
    pub fn step(&mut self, name: &'static str) -> (&'static str, u32) {
        let time = self.0.elapsed().as_millis() as u32;
        self.0 = Instant::now();
        (name, time)
    }
}

impl Pipeline {
    /// `reference` is the photo on which the settings were made. Without markers it is not used.
    pub fn new(config: &Config, models: Models, reference: &[u8]) -> Result<Self, Error> {
        let [first, second] = config.markers[..] else {
            return Ok(Self { aligner: Aligner::fixed(config.rotation), models, steps: Vec::new() });
        };
        let decoded = decode(reference)?;
        let photo = image(&decoded)?;
        let straighten = Transform::straighten(config.rotation, decoded.width, decoded.height);
        let detail = |area: Rect| {
            let size = (usize::from(area.width), usize::from(area.height));
            let mut detail = vec![0; size.0 * size.1 * 3];
            extract(&photo, &straighten, area.into(), size, &mut detail);
            detail
        };
        let details = (detail(first), detail(second));
        let marker = |area: Rect, detail| {
            let image = Image::new(detail, area.width.into(), area.height.into())?;
            Some(Marker { image, x: area.x, y: area.y })
        };
        let aligner = marker(first, &details.0)
            .zip(marker(second, &details.1))
            .and_then(|(a, b)| Aligner::new(config.rotation, [a, b], (config.reach, config.reach)));
        let aligner = aligner.ok_or_else(|| Error::Alignment("unusable markers".into()))?;
        Ok(Self { aligner, models, steps: Vec::new() })
    }

    /// What was seen of each value.
    pub fn read(&mut self, config: &Config, photo: &[u8]) -> Result<Vec<Seen>, Error> {
        self.look(config, photo, None)
    }

    /// The same, and shows each region as its model sees it: rows of RGB bytes, their width and
    /// height. All the digits of all values come first, then all the needles.
    pub fn watch(
        &mut self,
        config: &Config,
        photo: &[u8],
        mut each: impl FnMut(&Position, &[u8], (usize, usize)),
    ) -> Result<Vec<Seen>, Error> {
        self.look(config, photo, Some(&mut each))
    }

    fn look(
        &mut self,
        config: &Config,
        photo: &[u8],
        mut each: Option<&mut Each>,
    ) -> Result<Vec<Seen>, Error> {
        self.steps.clear();
        let mut clock = Clock::start();
        let decoded = decode(photo)?;
        let photo = image(&decoded)?;
        self.steps.push(clock.step("decode"));
        let alignment = self.aligner.align_with(&photo, &both);
        self.steps.push(clock.step("align"));
        let alignment = alignment.map_err(|e| Error::Alignment(e.to_string()))?;

        // A model is prepared once for all values.
        let digits = config.values.iter().flat_map(|value| &value.digits);
        let digits: Vec<_> = digits.map(|area| (*area, Kind::Digit)).collect();
        let votes = read_voting(&self.models.digits, &digits, &photo, &alignment)?;
        let found: Vec<_> = votes.iter().map(|vote| vote.position).collect();
        if let Some(each) = &mut each {
            show_all(&self.models.digits[0], &digits, &found, &photo, &alignment, each)?;
        }
        let mut votes = votes.into_iter();
        self.steps.push(clock.step("digits"));
        let needles = config.values.iter().flat_map(|value| &value.needles);
        let needles: Vec<_> = needles.map(|needle| (needle.area, needle.kind())).collect();
        let found = read_voting(from_ref(&self.models.needles), &needles, &photo, &alignment)?;
        let found: Vec<_> = found.iter().map(|vote| vote.position).collect();
        if let Some(each) = &mut each {
            show_all(&self.models.needles, &needles, &found, &photo, &alignment, each)?;
        }
        let mut needles = found.into_iter();
        self.steps.push(clock.step("needles"));

        let seen = |value: &ValueConfig| {
            let votes: Vec<_> = votes.by_ref().take(value.digits.len()).collect();
            let digits: Vec<_> = votes.iter().map(|vote| vote.position).collect();
            let sure = |(i, vote): (usize, &Vote)| {
                if vote.sure || i >= votes.len() / 2 { vote.position } else { Position::Unreadable }
            };
            let needles: Vec<_> = needles.by_ref().take(value.needles.len()).collect();
            let report = Report {
                digits: digits.iter().map(|digit| digit.tenths()).collect(),
                needles: needles.iter().map(|needle| needle.tenths()).collect(),
                offsets: alignment.offsets,
                light: alignment.light,
                transform: coefficients(&alignment.transform),
            };
            Seen { sure_digits: votes.iter().enumerate().map(sure).collect(), digits, needles, report }
        };
        Ok(config.values.iter().map(seen).collect())
    }
}

/// One look with each model settles most digits and needles. The others get more looks, and a vote.
fn read_voting(
    models: &[ModelFile],
    regions: &[(Rect, Kind)],
    photo: &Image,
    alignment: &Alignment,
) -> Result<Vec<Vote>, Error> {
    // A model that is alone needs a few looks to doubt.
    let first = if models.len() > 1 { 1 } else { 3 };
    // With two others, they need fewer looks than the first one, which is the fastest and gives the tenths.
    let most = |m: usize| if m > 0 && models.len() > 2 { FEW_LOOKS.len() } else { usize::MAX };
    let looks = |(m, model): (usize, &ModelFile)| &model.looks[..model.looks.len().min(most(m))];
    let models: Vec<_> =
        models.iter().enumerate().map(|(m, model)| (model, looks((m, model)).split_at(first))).collect();
    // For each region, what each model found.
    let mut found = vec![vec![Vec::new(); models.len()]; regions.len()];
    let mut left: Vec<usize> = (0..regions.len()).collect();
    for round in 0..2 {
        let places: Vec<_> = left.iter().map(|i| regions[*i]).collect();
        for (m, (model, (first, others))) in models.iter().enumerate() {
            let looks = if round == 0 { first } else { others };
            let positions = read_all(model, &places, looks, photo, alignment)?;
            left.iter().zip(positions).for_each(|(i, more)| found[*i][m].extend(more));
        }
        left.retain(|i| !unanimous(&found[*i].concat()));
    }
    Ok(found.iter().map(|found| vote(&found.concat(), found[0].len())).collect())
}

/// Called with each position, the region as its model saw it, and the size of this one.
type Each<'a> = dyn FnMut(&Position, &[u8], (usize, usize)) + 'a;

/// What was found in each region at each look.
///
/// The working memory of the model only exists during the call: it is large.
fn read_all(
    model: &ModelFile,
    regions: &[(Rect, Kind)],
    looks: &[Look],
    photo: &Image,
    alignment: &Alignment,
) -> Result<Vec<Vec<Position>>, Error> {
    let read = |regions: &[(Rect, Kind)]| {
        if regions.is_empty() {
            return Ok(Vec::new());
        }
        let mut reader = model.reader()?;
        let one = |(area, kind): &(Rect, Kind)| {
            let mut found = Vec::new();
            reader.read_often(photo, alignment, (*area).into(), *kind, looks, &mut found)?;
            Ok(found)
        };
        regions.iter().map(one).collect::<Result<Vec<_>, meter_ocr::Error>>()
    };
    let (first, second) = regions.split_at(regions.len().div_ceil(2));
    let (mut one, mut other) = (Ok(Vec::new()), Ok(Vec::new()));
    both(&mut || one = read(first), &mut || other = read(second));
    let found = one.and_then(|mut one| {
        one.extend(other?);
        Ok(one)
    });
    found.map_err(|e| Error::Model(e.to_string()))
}

/// Calls `each` with the regions as the settings frame them.
fn show_all(
    model: &ModelFile,
    regions: &[(Rect, Kind)],
    found: &[Position],
    photo: &Image,
    alignment: &Alignment,
    each: &mut Each,
) -> Result<(), Error> {
    let mut reader = model.reader().map_err(|e| Error::Model(e.to_string()))?;
    let size = reader.size();
    for ((area, _), position) in regions.iter().zip(found) {
        each(position, reader.show(photo, alignment, (*area).into()), size);
    }
    Ok(())
}

/// Whether a file can be the reference photo.
pub(crate) fn check_photo(photo: &[u8]) -> Result<(), String> {
    let checked = decode(photo).and_then(|photo| image(&photo).map(drop));
    checked.map_err(|e| e.to_string())
}

/// A photo lies or stands.
fn decode(photo: &[u8]) -> Result<meter_jpeg::Photo, Error> {
    let right = |width, height| matches!((width, height), (WIDTH, HEIGHT) | (HEIGHT, WIDTH));
    meter_jpeg::decode_if(photo, right).map_err(|e| {
        Error::Photo(match e {
            meter_jpeg::Error::Size => format!("not {WIDTH}x{HEIGHT}"),
            e => e.to_string(),
        })
    })
}

fn image(photo: &meter_jpeg::Photo) -> Result<Image<'_>, Error> {
    Image::new(&photo.pixels, photo.width, photo.height)
        .ok_or_else(|| Error::Photo(format!("not {WIDTH}x{HEIGHT} in colour")))
}

fn coefficients(transform: &Transform) -> [f32; 6] {
    let (e, f) = transform.apply((0.0, 0.0));
    let (ax, ay) = transform.apply((1.0, 0.0));
    let (cx, cy) = transform.apply((0.0, 1.0));
    [ax - e, ay - f, cx - e, cy - f, e, f]
}
