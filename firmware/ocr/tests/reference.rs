//! The engine must give the same outputs as TensorFlow Lite, on every model.
//!
//! The recorded answers come from `tools/reference/generate.py`. Set `GOLDEN_DIR` to
//! compare with a larger set.

use std::path::{Path, PathBuf};

use meter_ocr::{Engine, Error};

fn models() -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models");
    let mut models: Vec<_> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).collect();
    models.retain(|p| p.extension().is_some_and(|e| e == "tflite"));
    models.sort();
    assert!(!models.is_empty());
    // It has the operations that the others do not have. From `tools/reference/operations.py`.
    models.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/operations.tflite"));
    models
}

#[test]
fn same_outputs_as_tensorflow_lite() {
    let golden = std::env::var_os("GOLDEN_DIR")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden"), PathBuf::from);
    let mut failed = false;
    for path in models() {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let model = std::fs::read(&path).unwrap();
        let mut engine = Engine::new(&model).unwrap();

        let data = std::fs::read(golden.join(format!("{name}.golden"))).unwrap();
        let word = |i: usize| u32::from_le_bytes(data[4 * i..4 * i + 4].try_into().unwrap()) as usize;
        let (count, image_len, output_len) = (word(0), word(1), word(2));
        let (images, outputs) = data[12..].split_at(count * image_len);
        assert_eq!(outputs.len(), count * output_len * 4);
        assert_eq!(engine.output_len(), output_len);

        let mut different = 0;
        let mut largest = 0f32;
        for (image, expected) in images.chunks(image_len).zip(outputs.chunks(output_len * 4)) {
            let actual = engine.run(image).unwrap();
            for (a, e) in actual.iter().zip(expected.chunks(4)) {
                let e = f32::from_le_bytes(e.try_into().unwrap());
                different += usize::from(*a != e);
                largest = largest.max((a - e).abs());
            }
        }
        let total = count * output_len;
        println!("{name}: {count} images, {different} of {total} values differ, by {largest} at most");
        failed |= different > 0;
    }
    assert!(!failed, "the engine differs from TensorFlow Lite");
}

#[test]
fn refuses_wrong_image_size() {
    let model = std::fs::read(&models()[0]).unwrap();
    let mut engine = Engine::new(&model).unwrap();
    assert!(matches!(engine.run(&[0; 10]), Err(Error::InputSize { got: 10, .. })));
}

/// A damaged file (bad SD card, interrupted upload) must give an error or odd results,
/// never a crash.
#[test]
fn survives_damaged_files() {
    assert_eq!(Engine::new(&[]).err(), Some(Error::Malformed));
    std::thread::scope(|threads| {
        for path in models() {
            threads.spawn(move || damage(&std::fs::read(&path).unwrap()));
        }
    });
}

fn damage(model: &[u8]) {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    for _ in 0..100 {
        let _ = Engine::new(&model[..random() % model.len()]);
    }
    // The structure of the file is mostly at its end, the rest is weights.
    for round in 0..2000 {
        let mut damaged = model.to_vec();
        for _ in 0..1 + random() % 4 {
            let near = random() % model.len().min(12_000);
            let at = if round % 4 == 0 { near } else { model.len() - 1 - near };
            damaged[at] = random() as u8;
        }
        if let Ok(mut engine) = Engine::new(&damaged)
            && round % 16 == 0
        {
            let shape = engine.input_shape();
            let _ = engine.run(&vec![128; shape.height * shape.width * shape.channels]);
        }
    }
}
