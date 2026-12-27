//! Compares models on images whose names start with what they show, as `7.3_....jpg` or `NaN_....jpg`.
//! Models for digits are tried alone, then all together as the device uses them.
//!
//!     cargo run --release -p meter-reader --example labels -- <folder> <model.tflite>...

use std::error::Error;
use std::fs;
use std::path::Path;

use meter_core::{Kind, Position, vote};
use meter_jpeg::Photo;
use meter_reader::{FEW_LOOKS, MANY_LOOKS, Reader};
use meter_vision::{Alignment, Image, Region, Transform};

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, models @ ..] = &arguments[..] else { return Err("give a folder and models".into()) };
    let mut images = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let label = name.split(['_', '-']).next().unwrap_or_default().trim();
        let truth = match label.parse::<f32>() {
            Ok(value) if (0.0..10.0).contains(&value) => Some(value),
            _ if label == "NaN" => None,
            _ => continue,
        };
        if let Ok(photo) = meter_jpeg::decode(&fs::read(&path)?) {
            images.push((name, truth, photo));
        }
    }
    println!("{} images", images.len());
    let mut looks = vec![Vec::new(); images.len()];
    let mut precise = 0;
    for path in models {
        let name = Path::new(path).file_stem().unwrap_or_default().to_string_lossy();
        let digits = !name.starts_with("ana");
        let kind = if digits { Kind::Digit } else { Kind::Needle { reversed: false } };
        let model = fs::read(path)?;
        let mut reader = Reader::new(&model, 0.8)?;
        let mut found = Vec::new();
        let few = if name.starts_with("dig-cont") { FEW_LOOKS } else { MANY_LOOKS };
        for ((_, _, photo), looks) in images.iter().zip(&mut looks) {
            let image = Image::new(&photo.pixels, photo.width, photo.height).ok_or("size")?;
            let whole = Region { x: 0, y: 0, width: photo.width as u16, height: photo.height as u16 };
            let still = Alignment::unmoved(Transform::IDENTITY);
            found.push(reader.read(&image, &still, whole, kind)?);
            if digits && models.len() > 1 {
                reader.read_often(&image, &still, whole, kind, few, looks)?;
            }
        }
        if precise == 0 {
            precise = looks[0].len();
        }
        compare(&name, &images, &found);
    }
    if precise > 0 {
        let found: Vec<_> = looks.iter().map(|looks| vote(looks, precise).position).collect();
        compare("together", &images, &found);
    }
    Ok(())
}

fn compare(name: &str, images: &[(String, Option<f32>, Photo)], found: &[Position]) {
    let (mut readable, mut unread, mut wrong, mut error, mut ghosts, mut empty) = (0, 0, 0, 0.0, 0, 0);
    for ((_, truth, _), position) in images.iter().zip(found) {
        let value = position.tenths().map(|tenths| f32::from(tenths) / 10.0);
        match (truth, value) {
            (Some(truth), Some(value)) => {
                let distance = (value - truth).abs() % 10.0;
                let distance = distance.min(10.0 - distance);
                readable += 1;
                error += distance;
                wrong += u32::from(distance > 0.5);
            }
            (Some(_), None) => unread += 1,
            (None, Some(_)) => ghosts += 1,
            (None, None) => empty += 1,
        }
    }
    println!(
        "{name}: {readable} read, {wrong} wrong by more than 0.5 ({:.1} %), mean error {:.3}, {unread} not read; \
         of the unreadable {ghosts} read anyway, {empty} refused",
        100.0 * wrong as f32 / readable as f32,
        error / readable as f32
    );
}
