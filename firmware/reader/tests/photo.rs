//! Reads a real water meter, from the photo to the value.

mod sample;

use std::path::Path;

use meter_core::{Kind, Meter, Position, Settings, Status};
use meter_reader::Reader;
use meter_vision::{AlignError, Alignment, Image, Transform, extract};
use sample::{DIGITS, HEIGHT, NEEDLES, WIDTH, region};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;

fn photo() -> Vec<u8> {
    let mut decoder = JpegDecoder::new(ZCursor::new(sample::PHOTO));
    let pixels = decoder.decode().unwrap();
    assert_eq!(decoder.dimensions(), Some((WIDTH, HEIGHT)));
    pixels
}

fn image(pixels: &[u8]) -> Image<'_> {
    Image::new(pixels, WIDTH, HEIGHT).unwrap()
}

fn model(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models");
    std::fs::read(folder.join(format!("{name}.tflite"))).unwrap()
}

/// Reads the meter and returns its value.
fn read(photo: &Image, alignment: &Alignment, digits: &mut Reader, needles: &mut Reader) -> String {
    let needle = Kind::Needle { reversed: false };
    let digits: Vec<Position> =
        DIGITS.iter().map(|r| digits.read(photo, alignment, *r, Kind::Digit).unwrap()).collect();
    let needles: Vec<Position> =
        NEEDLES.iter().map(|r| needles.read(photo, alignment, *r, needle).unwrap()).collect();
    let settings = Settings { decimal_shift: -1, extended_resolution: false, ..Settings::default() };
    let reading = Meter::new(settings).read(&digits, &needles, 0);
    assert_eq!(reading.status, Status::Valid);
    reading.text().unwrap()
}

/// The photo as if the camera had moved: turned, shifted and with another light.
fn moved(pixels: &[u8], degrees: f32, (x, y): (f32, f32), light: f32) -> Vec<u8> {
    let shift = Transform::between([(0.0, 0.0), (1.0, 0.0)], [(-x, -y), (1.0 - x, -y)]).unwrap();
    let transform = shift.then(&Transform::straighten(degrees, WIDTH, HEIGHT));
    let mut output = vec![0; pixels.len()];
    let whole = region(0, 0, WIDTH as u16, HEIGHT as u16);
    extract(&image(pixels), &transform, whole, (WIDTH, HEIGHT), &mut output);
    output.iter().map(|v| (f32::from(*v) * light) as u8).collect()
}

#[test]
fn every_model() {
    let pixels = photo();
    for digits in [
        "dig-wink_v1_2",
        "dig-wink-large_v1_3",
        "dig-mobile_16_s1_q",
        "dig-residual_15_s1_q",
        "dig-mini_23_s1_q",
    ] {
        let models = (model(digits), model("ana-wink_v1_0"));
        let mut digit_reader = Reader::new(&models.0, 0.5).unwrap();
        let mut needle_reader = Reader::new(&models.1, 0.5).unwrap();
        let value = read(
            &image(&pixels),
            &Alignment::unmoved(Transform::IDENTITY),
            &mut digit_reader,
            &mut needle_reader,
        );
        assert_eq!(value, sample::VALUE, "{digits}");
    }
}

/// Movements stay within the reach of the search. Without correction of the light, the
/// darkest photos are misread.
#[test]
fn moved_photos() {
    let reference = photo();
    let mut aligner = sample::aligner(&image(&reference));
    let models = (model("dig-wink-large_v1_3"), model("ana-wink_v1_0"));
    let mut digits = Reader::new(&models.0, 0.5).unwrap();
    let mut needles = Reader::new(&models.1, 0.8).unwrap();
    for degrees in [-3.0, -1.5, 0.0, 0.7, 3.0] {
        for shift in [(0.0, 0.0), (6.0, -5.0), (-5.5, 3.3)] {
            for light in [0.4, 0.7, 1.0] {
                let case = format!("{degrees} degrees, {shift:?}, light {light}");
                let pixels = moved(&reference, degrees, shift, light);
                let photo = image(&pixels);
                let found = aligner.align(&photo).expect(&case);
                assert!((found.transform.degrees() - degrees).abs() < 0.3, "{case}: {found:?}");
                assert!((found.light - light).abs() < 0.05, "{case}: {found:?}");
                assert_eq!(read(&photo, &found, &mut digits, &mut needles), sample::VALUE, "{case}");
            }
        }
    }
}

#[test]
fn moved_too_far() {
    let reference = photo();
    let mut aligner = sample::aligner(&image(&reference));
    for (degrees, shift) in [(0.0, (60.0, 0.0)), (0.0, (0.0, -35.0)), (20.0, (0.0, 0.0))] {
        let pixels = moved(&reference, degrees, shift, 1.0);
        let result = aligner.align(&image(&pixels)).map(|a| a.offsets);
        assert!(matches!(result, Err(AlignError::MarkerNotFound(_) | AlignError::MarkersDisagree)));
    }
}

#[test]
fn a_larger_search_finds_it() {
    let reference = photo();
    let mut aligner = sample::aligner_within(&image(&reference), 80);
    for shift in [(45.0, 0.0), (0.0, -35.0), (-70.0, 40.0), (2.0, 1.0)] {
        for light in [0.5, 1.0] {
            let pixels = moved(&reference, 0.0, shift, light);
            let found = aligner.align(&image(&pixels)).expect("within reach");
            let near =
                |(x, y): (i32, i32)| (x as f32 - shift.0).abs() < 2.0 && (y as f32 - shift.1).abs() < 2.0;
            assert!(found.offsets.into_iter().all(near), "{shift:?}: {found:?}");
        }
    }
}

/// One marker moved but not the other, as when it is mistaken for something else.
#[test]
fn markers_that_disagree() {
    let reference = photo();
    let mut aligner = sample::aligner(&image(&reference));
    let mut pixels = moved(&reference, 0.0, (10.0, 0.0), 1.0);
    for (line, original) in pixels.chunks_mut(WIDTH * 3).zip(reference.chunks(WIDTH * 3)) {
        line[..WIDTH / 2 * 3].copy_from_slice(&original[..WIDTH / 2 * 3]);
    }
    assert_eq!(aligner.align(&image(&pixels)), Err(AlignError::MarkersDisagree));
}

#[test]
fn nothing_to_see() {
    let reference = photo();
    let mut aligner = sample::aligner(&image(&reference));
    let result = aligner.align(&image(&vec![0; reference.len()]));
    assert_eq!(result, Err(AlignError::MarkerNotFound(0)));
}

#[test]
fn wrong_model_for_the_region() {
    let pixels = photo();
    let model = model("dig-mini_23_s1_q");
    let mut reader = Reader::new(&model, 0.8).unwrap();
    assert!(
        reader
            .read(
                &image(&pixels),
                &Alignment::unmoved(Transform::IDENTITY),
                NEEDLES[0],
                Kind::Needle { reversed: false }
            )
            .is_err()
    );
}
