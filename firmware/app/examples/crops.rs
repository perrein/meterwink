//! Reads photos again on a computer, and cuts the digits and needles out of them, to train a model
//! or to try another one on the photos of a meter.
//!
//!     cargo run --release -p meter-app --example crops -- <backup.json> <photos> <images> [models]
//!
//! `backup.json` comes from the System page, `photos` is a folder of the memory card (all those in it
//! are read too). `models` are the names of one for the digits, one for the needles, or both, from
//! the folder `models` of this project; without them, those of the backup are used.
//!
//! The name of an image starts with what the model read, `N` for nothing. Correct it where the model
//! was wrong: the wrong ones are the most useful.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::{env, fs};

use meter_app::{Config, ModelFile, Models, Pipeline};
use meter_core::Position;
use serde::Deserialize;

/// Other fields are not needed here.
#[derive(Deserialize)]
struct Backup {
    config: Config,
    /// As a `data:` address.
    photo: Option<String>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let [backup, photos, images, names @ ..] = &arguments[..] else {
        return Err("give the backup, the folder of the photos, and one for the images".into());
    };
    let Backup { mut config, photo } = serde_json::from_slice(&fs::read(backup)?)?;
    for name in names {
        if name.starts_with("ana-") {
            config.needle_model.clone_from(name);
        } else {
            // Alone.
            config.digit_model.clone_from(name);
            config.second_digit_model.clear();
            config.third_digit_model.clear();
        }
    }
    let model = |name: &str| {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models");
        let content = fs::read(folder.join(format!("{name}.tflite")));
        content.map(|content| ModelFile::new(name, content)).map_err(|e| format!("{name}: {e}"))
    };
    let digits = config.digit_models().map(|name| model(name)).collect::<Result<_, _>>()?;
    let models = Models { digits, needles: model(&config.needle_model)? };
    let reference = photo.as_deref().and_then(|photo| photo.split_once("base64,"));
    let reference = decode(reference.map(|(_, data)| data).unwrap_or_default());
    let mut pipeline = Pipeline::new(&config, models, &reference).map_err(|e| format!("{e:?}"))?;

    // In the order of `Pipeline::watch`.
    let mut places = Vec::new();
    for value in &config.values {
        places.extend((1..=value.digits.len()).map(|i| format!("{}-digit-{i}", value.id)));
    }
    for value in &config.values {
        places.extend((1..=value.needles.len()).map(|i| format!("{}-needle-{i}", value.id)));
    }
    fs::create_dir_all(images)?;
    let mut files = Vec::new();
    find(Path::new(photos), &mut files)?;
    let (mut read, mut cut) = (0, 0);
    for file in &files {
        let mut found = Vec::new();
        let each = |position: &Position, pixels: &[u8], size| {
            let label = match position {
                Position::Tenths(tenths) => format!("{}.{}", tenths / 10, tenths % 10),
                Position::Whole(digit) => digit.to_string(),
                Position::Unreadable => "N".into(),
            };
            found.push((label, bitmap(pixels, size)));
        };
        if let Err(e) = pipeline.watch(&config, &fs::read(file)?, each) {
            println!("{}: {e:?}", file.display());
            continue;
        }
        read += 1;
        // The folder of the card is the day.
        let day = file.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
        let time = file.file_stem().unwrap_or_default().to_string_lossy();
        for ((label, image), place) in found.iter().zip(&places) {
            fs::write(Path::new(images).join(format!("{label}_{place}_{day}-{time}.bmp")), image)?;
            cut += 1;
        }
        let labels: Vec<_> = found.iter().map(|(label, _)| label.as_str()).collect();
        println!("{day} {time}: {}", labels.join(" "));
    }
    println!("{read} of {} photos read, {cut} images in {images}", files.len());
    Ok(())
}

fn find(folder: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(folder)?.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            find(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "jpg") {
            files.push(path);
        }
    }
    Ok(())
}

/// A BMP file, which needs no compression. Its rows go from the bottom to the top, in blue, green
/// and red, each padded to four bytes.
fn bitmap(pixels: &[u8], (width, height): (usize, usize)) -> Vec<u8> {
    let row = (width * 3).next_multiple_of(4);
    let mut file = Vec::from(*b"BM");
    let mut number = |value: usize| file.extend((value as u32).to_le_bytes());
    for value in [54 + row * height, 0, 54, 40, width, height, 1 | 24 << 16, 0, row * height, 0, 0, 0, 0] {
        number(value);
    }
    for line in pixels.chunks_exact(width * 3).rev() {
        let start = file.len();
        file.extend(line.as_chunks::<3>().0.iter().flat_map(|[red, green, blue]| [*blue, *green, *red]));
        file.resize(start + row, 0);
    }
    file
}

fn decode(base64: &str) -> Vec<u8> {
    let digit = |byte: u8| match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let digits: Vec<_> = base64.bytes().filter_map(digit).collect();
    let group = |group: &[u8]| {
        let bits =
            group.iter().fold(0, |bits, digit| bits << 6 | u32::from(*digit)) << (6 * (4 - group.len()));
        bits.to_be_bytes()[1..group.len()].to_vec()
    };
    digits.chunks(4).flat_map(group).collect()
}
