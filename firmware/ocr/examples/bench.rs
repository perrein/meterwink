//! Memory and time of the models given on the command line, on this computer.

use std::hint::black_box;
use std::time::Instant;

use meter_ocr::Engine;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        let model = std::fs::read(&path)?;
        let mut engine = Engine::new(&model)?;
        let shape = engine.input_shape();
        let image = vec![128; shape.height * shape.width * shape.channels];
        let runs = 200;
        let start = Instant::now();
        for _ in 0..runs {
            black_box(engine.run(black_box(&image))?);
        }
        let time = start.elapsed() / runs;
        println!("{path}: {}x{}, {} KB, {time:?}", shape.width, shape.height, engine.memory().div_ceil(1024));
    }
    Ok(())
}
