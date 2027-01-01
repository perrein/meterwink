//! Real meters that the models were not trained on, as far as known. See `meters/README.md`.

use std::fs;
use std::path::Path;

use meter_app::{Config, ModelFile, Models, Pipeline};
use meter_core::{Meter, Settings};
use serde_json::{Value, json};

#[test]
fn real_meters() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let meters = fs::read(folder.join("tests/meters/meters.json")).unwrap();
    let meters: Vec<Value> = serde_json::from_slice(&meters).unwrap();
    for meter in &meters {
        let name = meter["photo"].as_str().unwrap();
        let value = json!({"digits": meter["digits"], "needles": meter["needles"]});
        let config = Config::from_json(json!({"values": [value]}).to_string().as_bytes()).unwrap();
        let model = |name: &str| {
            let content = fs::read(folder.join(format!("../../models/{name}.tflite"))).unwrap();
            ModelFile::new(name, content)
        };
        let models = Models {
            digits: config.digit_models().map(|name| model(name)).collect(),
            needles: model(&config.needle_model),
        };
        let photo = fs::read(folder.join("tests/meters").join(name)).unwrap();
        let seen = Pipeline::new(&config, models, &[]).unwrap().read(&config, &photo).unwrap();
        let settings = Settings { extended_resolution: false, ..Settings::default() };
        let reading = Meter::new(settings).read(&seen[0].digits, &seen[0].needles, 0);
        assert_eq!(reading.raw, meter["read"].as_str().unwrap(), "{name}");
    }
}
