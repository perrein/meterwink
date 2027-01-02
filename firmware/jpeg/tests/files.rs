//! Compared with another decoder: the photos of cameras must give exactly the same pixels.

use meter_jpeg::{Error, decode, decode_if};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

const PHOTO: &[u8] = include_bytes!("../../reader/tests/sample/watermeter.jpg");
/// As the cameras of the boards make them: half as many columns for the colours.
const CAMERA: &[u8] = include_bytes!("files/camera.jpg");
const FILES: [(&str, &[u8], i32); 5] = [
    ("photo", PHOTO, 0),
    ("camera", CAMERA, 0),
    ("restart marks, odd size", include_bytes!("files/restart.jpg"), 0),
    ("grey", include_bytes!("files/grey.jpg"), 0),
    // The other decoder mixes the rows of the colours too.
    ("half the rows", include_bytes!("files/half.jpg"), 20),
];

#[test]
fn same_pixels_as_another_decoder() {
    for (name, file, most) in FILES {
        let photo = decode(file).unwrap();
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
        let mut other = JpegDecoder::new_with_options(ZCursor::new(file), options);
        let expected = other.decode().unwrap();
        assert_eq!(other.dimensions(), Some((photo.width, photo.height)), "{name}");
        assert_eq!(photo.pixels.len(), expected.len(), "{name}");
        let differences =
            photo.pixels.iter().zip(&expected).map(|(a, b)| (i32::from(*a) - i32::from(*b)).abs());
        let (worst, total) =
            differences.fold((0, 0), |(worst, total), d| (worst.max(d), total + i64::from(d)));
        let mean = total as f64 / expected.len() as f64;
        println!("{name}: worst {worst}, mean {mean:.3}");
        assert!(worst <= most && mean < 1.0, "{name}: worst {worst}, mean {mean:.3}");
    }
}

#[test]
fn damaged_files() {
    assert_eq!(decode(b"").err(), Some(Error::Malformed));
    assert_eq!(decode(b"PNG").err(), Some(Error::Malformed));
    assert_eq!(
        decode(include_bytes!("files/progressive.jpg")).err(),
        Some(Error::Unsupported("not baseline"))
    );
    for length in [2, 100, 600, 5000, CAMERA.len() / 2, CAMERA.len() - 100] {
        assert_eq!(decode(&CAMERA[..length]).err(), Some(Error::Incomplete), "{length}");
    }
    // Any change may give wrong pixels, but never more.
    let mut random = 1_u32;
    for _ in 0..3000 {
        let mut file = FILES[2].1.to_vec();
        for _ in 0..3 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let place = (random >> 8) as usize % file.len();
            file[place] = random as u8;
        }
        let _ = decode(&file);
    }
}

#[test]
fn asks_for_the_size_first() {
    let size = decode(CAMERA).map(|photo| (photo.width, photo.height)).unwrap();
    assert!(decode_if(CAMERA, |width, height| (width, height) == size).is_ok());
    assert_eq!(decode_if(CAMERA, |_, _| false).err(), Some(Error::Size));
}

/// The tables and the sizes are at the start of a file: damage there reaches every part of the decoder.
#[test]
fn damaged_starts() {
    let mut random = 7_u32;
    let mut next = move || {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (random >> 8) as usize
    };
    for (name, file, _) in FILES {
        // Cut anywhere in its first half, it is not a photo.
        for length in (0..file.len().min(1500)).chain((1500..file.len()).step_by(997)) {
            let cut = decode(&file[..length]);
            assert!(cut.is_err() || length > file.len() / 2, "{name} cut at {length}");
        }
        for _ in 0..2000 {
            let mut damaged = file.to_vec();
            for _ in 0..1 + next() % 3 {
                let place = next() % file.len().min(700);
                damaged[place] = next() as u8;
            }
            let _ = decode(&damaged);
        }
    }
}
