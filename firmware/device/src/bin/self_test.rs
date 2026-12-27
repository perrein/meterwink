//! Self-test: checks the models and the camera on the board, and measures them.

#[path = "../boards.rs"]
#[allow(dead_code)]
mod boards;
#[path = "../camera.rs"]
#[allow(dead_code)]
mod camera;
#[path = "../memory.rs"]
#[allow(dead_code)]
mod memory;
#[path = "../../../reader/tests/sample/mod.rs"]
mod sample;

use std::hint::black_box;
use std::time::{Duration, Instant};

use esp_idf_svc::log::EspIdfLogger;
use log::{LevelFilter, error, info};
use meter_core::{Kind, Meter, Position, Settings};
use meter_ocr::Engine;
use meter_reader::Reader;
use meter_vision::{Image, Region};

/// Name, model, images with the outputs of TensorFlow Lite (see `tools/reference`).
type Model = (&'static str, &'static [u8], &'static [u8]);

macro_rules! model {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../../models/", $name, ".tflite")),
            include_bytes!(concat!("../../../ocr/tests/golden/", $name, ".golden")),
        )
    };
}

const MODELS: [Model; 3] = [model!("dig-wink_v1_2"), model!("dig-wink-large_v1_3"), model!("ana-wink_v1_0")];

fn main() {
    esp_idf_svc::sys::link_patches();
    // Not `EspLogger`: on the ESP32, the settings of ESP-IDF silence it.
    log::set_boxed_logger(Box::new(EspIdfLogger::new(()))).expect("the only logger");
    log::set_max_level(LevelFilter::Info);

    memory::log("start");
    for model in MODELS {
        if let Err(e) = test_model(model) {
            error!("{}: {e}", model.0);
        }
    }
    if let Err(e) = test_reading() {
        error!("reading: {e}");
    }
    if let Err(e) = test_camera() {
        error!("camera: {e}");
    }
    info!("self-test finished");
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn test_model((name, model, golden): Model) -> Result<(), meter_ocr::Error> {
    let start = Instant::now();
    let mut engine = Engine::new(model)?;
    let loading = start.elapsed();
    memory::log(name);

    let word = |i: usize| golden[4 * i..][..4].iter().rev().fold(0, |n, b| n << 8 | usize::from(*b));
    let (count, image_len, output_len) = (word(0), word(1), word(2));
    let (images, outputs) = golden[12..].split_at(count * image_len);

    let mut different = 0;
    let mut time = Duration::ZERO;
    for (image, expected) in images.chunks(image_len).zip(outputs.as_chunks::<4>().0.chunks(output_len)) {
        let start = Instant::now();
        let actual = black_box(engine.run(black_box(image))?);
        time += start.elapsed();
        different += actual.iter().zip(expected).filter(|(a, e)| **a != f32::from_le_bytes(**e)).count();
    }
    info!(
        "{name}: {} ms per image, loaded in {} ms, {different} of {} values differ",
        time.as_millis() / count as u128,
        loading.as_millis(),
        count * output_len,
    );
    Ok(())
}

/// Everything from a JPEG photo to the value, on a photo whose value is known.
fn test_reading() -> Result<(), Box<dyn std::error::Error>> {
    let [(_, digit_model, _), .., (_, needle_model, _)] = MODELS;
    let mut digit_reader = Reader::new(digit_model, 0.8)?;
    let mut needle_reader = Reader::new(needle_model, 0.8)?;
    memory::log("reading");

    let start = Instant::now();
    let pixels = meter_jpeg::decode(sample::PHOTO)?.pixels;
    let photo = Image::new(&pixels, sample::WIDTH, sample::HEIGHT).ok_or("wrong photo size")?;
    let decoding = start.elapsed();

    let mut aligner = sample::aligner(&photo);
    let start = Instant::now();
    let alignment = aligner.align(&photo)?;
    let aligning = start.elapsed();

    let start = Instant::now();
    let read = |reader: &mut Reader, regions: &[Region], kind| {
        regions
            .iter()
            .map(|r| reader.read(&photo, &alignment, *r, kind))
            .collect::<Result<Vec<Position>, _>>()
    };
    let digits = read(&mut digit_reader, &sample::DIGITS, Kind::Digit)?;
    let needles = read(&mut needle_reader, &sample::NEEDLES, Kind::Needle { reversed: false })?;
    let models = start.elapsed();

    memory::log("after reading");

    let mut meter =
        Meter::new(Settings { decimal_shift: -1, extended_resolution: false, ..Settings::default() });
    let value = meter.read(&digits, &needles, 0).text().unwrap_or_default();
    info!(
        "reading: {value} (expected {}), photo decoded in {} ms, aligned in {} ms, read in {} ms",
        sample::VALUE,
        decoding.as_millis(),
        aligning.as_millis(),
        models.as_millis()
    );
    Ok(())
}

fn test_camera() -> Result<(), Box<dyn std::error::Error>> {
    let boards: Vec<_> = boards::BOARDS.iter().collect();
    let (board, mut camera) = camera::Camera::find(&boards)?;
    memory::log("camera");
    info!("{} with the camera {}", board.name, camera.name().unwrap_or("?"));
    for _ in 0..3 {
        let start = Instant::now();
        let photo = camera.capture()?;
        let time = start.elapsed();
        let pixels = meter_jpeg::decode(&photo)?.pixels;
        let light = pixels.iter().map(|p| u32::from(*p)).sum::<u32>() / pixels.len().max(1) as u32;
        info!(
            "photo: {} bytes of JPEG in {} ms, {} values, mean {light} of 255",
            photo.len(),
            time.as_millis(),
            pixels.len()
        );
    }
    Ok(())
}
