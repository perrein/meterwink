//! The settings, as stored and as exchanged with the web interface.

use log::warn;
use meter_core::{Kind, Settings};
use meter_vision::Region;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::board::pins::{self, PinConfig};
use crate::board::power::Power;
use crate::checks::{line, require, slug};
use crate::fields::{self, Read, fields, maybe, need, words};
use crate::journal::Detail;
use crate::mqtt::{self, Mqtt};
use crate::release::Updates;
use crate::services::{Influx, Webhook};
use crate::{AccessConfig, ArchiveConfig, recognition::models};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Config {
    /// On the network: `http://<name>.local`.
    pub name: String,
    /// Of the pages, such as `fr`. Empty for the one of the browser: only the pages know which ones there are.
    pub language: String,
    /// Gives the time. Empty for a public one.
    pub time_server: String,
    pub camera: Camera,
    /// Clockwise, in degrees, to make the photos straight. All places are in the straight photo.
    pub rotation: f32,
    /// Two details used to find the meter when it moves in the photo, or none.
    pub markers: Vec<Rect>,
    /// How far around their place they are searched, in pixels. The further, the slower.
    pub reach: u8,
    /// The numbers to read, all in the same photo.
    pub values: Vec<ValueConfig>,
    pub digit_model: String,
    /// These read the digits too, to vote with the first one. Empty for none.
    pub second_digit_model: String,
    pub third_digit_model: String,
    pub needle_model: String,
    /// Minutes between two readings, or 0 to read only on demand.
    pub interval: u16,
    /// Photos taken at most for one reading: another one is taken when it is refused.
    pub attempts: u8,
    pub night: Night,
    pub mqtt: Mqtt,
    pub influx: Influx,
    pub webhook: Webhook,
    pub archive: ArchiveConfig,
    pub pins: Vec<PinConfig>,
    pub power: Power,
    pub access: AccessConfig,
    pub updates: Updates,
    pub log: Detail,
}

fields!(Config {
    name,
    language,
    time_server,
    camera,
    rotation,
    markers,
    reach,
    values,
    digit_model,
    second_digit_model,
    third_digit_model,
    needle_model,
    interval,
    attempts,
    night,
    mqtt,
    influx,
    webhook,
    archive,
    pins,
    power,
    access,
    updates,
    log
});

/// When nobody uses anything, in hours of the clock. It ends the day after when `to` is not after `from`.
/// Only the pages use it: they know the local time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Night {
    pub from: u8,
    pub to: u8,
}

fields!(Night { from, to });

/// One of the numbers that the meter shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ValueConfig {
    /// Never changes, whatever its name becomes: it is in the topics and in what is stored.
    pub id: String,
    /// For people. Only needed when there are several values.
    pub name: String,
    pub kind: mqtt::Kind,
    /// From most to least significant.
    pub digits: Vec<Rect>,
    pub needles: Vec<Needle>,
    /// Shown after the value.
    pub unit: String,
    pub meter: MeterConfig,
}

fields!(ValueConfig { id, name, kind, digits, needles, unit, meter });

/// The `id` of the first value. Alone, a value needs none: topics and names leave this one out.
pub const MAIN: &str = "main";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Camera {
    /// Brightness of the lamp during photos, in percent.
    pub lamp: u8,
    /// Whether the lamp of the board is used, next to those connected to its pins.
    pub board_lamp: bool,
    /// Tenths of a second between the lamp and the photo. The camera needs some to adapt to the light.
    pub warm_up: u8,
    /// Correction of the exposure chosen by the camera, from -2 to 2.
    pub exposure: i8,
    /// These three from -2 to 2. A camera may lack some of them.
    pub contrast: i8,
    pub saturation: i8,
    pub sharpness: i8,
    /// The same for each photo, from 1 to 1200, or 0 to let the camera adapt to the light.
    pub fixed_exposure: u16,
    /// Amplification that goes with it, from 0 to 30. More of it also adds noise.
    pub fixed_gain: u8,
    pub mirror: bool,
    pub flip: bool,
    /// Whether the photo is higher than wide, 480 x 640: for a camera on its side, so that the photo fills the picture
    /// once it is turned.
    pub portrait: bool,
    /// In percent: 200 shows half of the width. Limited by what the sensor can show.
    pub zoom: u16,
    /// Center of what is shown, in thousandths of the whole picture.
    pub zoom_x: u16,
    pub zoom_y: u16,
}

fields!(Camera {
    lamp,
    board_lamp,
    warm_up,
    exposure,
    contrast,
    saturation,
    sharpness,
    fixed_exposure,
    fixed_gain,
    mirror,
    flip,
    portrait,
    zoom,
    zoom_x,
    zoom_y
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Read for Rect {
    fn read(json: &Value) -> Result<Self, String> {
        Ok(Self {
            x: need(json, "x")?,
            y: need(json, "y")?,
            width: need(json, "width")?,
            height: need(json, "height")?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Needle {
    #[serde(flatten)]
    pub area: Rect,
    /// Turns counterclockwise.
    pub reversed: bool,
}

impl Read for Needle {
    fn read(json: &Value) -> Result<Self, String> {
        Ok(Self { area: Rect::read(json)?, reversed: maybe(json, "reversed")? })
    }
}

/// See `meter_core::Settings`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MeterConfig {
    pub decimal_shift: i8,
    pub extended_resolution: bool,
    pub drum_change_start: u8,
    pub ignore_leading_unreadable: bool,
    pub unreadable: Unreadable,
    /// When the value makes no sense, the last known digits replace those that the models hesitate on.
    pub repair_doubtful: bool,
    pub check_digit_changes: bool,
    pub use_previous: bool,
    pub allow_decrease: bool,
    pub rate_limit: RateLimit,
}

fields!(MeterConfig {
    decimal_shift,
    extended_resolution,
    drum_change_start,
    ignore_leading_unreadable,
    unreadable,
    repair_doubtful,
    check_digit_changes,
    use_previous,
    allow_decrease,
    rate_limit
});

/// See `meter_core::Unreadable`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unreadable {
    Refuse,
    ReplaceStart,
    ReplaceAll,
}

words!(Unreadable { "refuse" => Refuse, "replace_start" => ReplaceStart, "replace_all" => ReplaceAll });

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RateLimit {
    Off,
    PerMinute(f64),
    PerReading(f64),
}

impl Read for RateLimit {
    fn read(json: &Value) -> Result<Self, String> {
        if json == "off" {
            return Ok(Self::Off);
        }
        let map = json
            .as_object()
            .filter(|map| map.len() == 1)
            .ok_or(": must be off, per_minute or per_reading")?;
        if map.contains_key("per_minute") {
            need(json, "per_minute").map(Self::PerMinute)
        } else {
            need(json, "per_reading").map(Self::PerReading)
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "meter".into(),
            language: String::new(),
            time_server: String::new(),
            camera: Camera::default(),
            rotation: 0.0,
            markers: Vec::new(),
            reach: 20,
            values: vec![ValueConfig::default()],
            digit_model: models::VOTING_DIGITS[0].into(),
            second_digit_model: models::VOTING_DIGITS[1].into(),
            third_digit_model: models::VOTING_DIGITS[2].into(),
            needle_model: models::DEFAULT_NEEDLES.into(),
            interval: 5,
            attempts: 3,
            night: Night::default(),
            mqtt: Mqtt::default(),
            influx: Influx::default(),
            webhook: Webhook::default(),
            archive: ArchiveConfig::default(),
            pins: Vec::new(),
            power: Power::default(),
            access: AccessConfig::default(),
            updates: Updates::default(),
            log: Detail::default(),
        }
    }
}

impl Default for Night {
    fn default() -> Self {
        Self { from: 1, to: 5 }
    }
}

impl Default for ValueConfig {
    fn default() -> Self {
        Self {
            id: MAIN.into(),
            name: String::new(),
            kind: mqtt::Kind::Water,
            digits: Vec::new(),
            needles: Vec::new(),
            unit: "m³".into(),
            meter: MeterConfig::default(),
        }
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            lamp: 50,
            board_lamp: true,
            warm_up: 15,
            exposure: 0,
            contrast: 0,
            saturation: 0,
            sharpness: 0,
            fixed_exposure: 0,
            fixed_gain: 8,
            mirror: false,
            flip: false,
            portrait: false,
            zoom: 100,
            zoom_x: 500,
            zoom_y: 500,
        }
    }
}

impl Camera {
    pub(crate) fn check(&self) -> Result<(), String> {
        require(self.lamp <= 100, "camera.lamp: from 0 to 100")?;
        require((15..=100).contains(&self.warm_up), "camera.warm_up: from 15 to 100")?;
        for (name, value) in [
            ("exposure", self.exposure),
            ("contrast", self.contrast),
            ("saturation", self.saturation),
            ("sharpness", self.sharpness),
        ] {
            require((-2..=2).contains(&value), &format!("camera.{name}: from -2 to 2"))?;
        }
        require(self.fixed_exposure <= 1200, "camera.fixed_exposure: from 0 to 1200")?;
        require(self.fixed_gain <= 30, "camera.fixed_gain: from 0 to 30")?;
        require((100..=400).contains(&self.zoom), "camera.zoom: from 100 to 400")?;
        let inside = self.zoom_x <= 1000 && self.zoom_y <= 1000;
        require(inside, "camera.zoom_x or zoom_y: from 0 to 1000")
    }

    /// What to read of a sensor of this size, for the zoom.
    pub fn window(&self, width: u16, height: u16, most: u16) -> Rect {
        // A standing photo uses the whole height of the sensor, and less of its width: its pixels are smaller.
        let (wide, most) = if self.portrait { (height / 4 * 3, most / 4 * 3) } else { (width, most) };
        let zoom = u32::from(self.zoom.clamp(100, most.max(100)));
        // Along one side: the sensor sees the other way round when the photo is reversed.
        let side = |size: u16, shown: u16, center: u16, reversed: bool| {
            let part = (u32::from(shown) * 100 / zoom) as u16 / 4 * 4;
            let center = u32::from(if reversed { 1000 - center.min(1000) } else { center });
            let start = (center * u32::from(size) / 1000).saturating_sub(u32::from(part / 2));
            // Sensors read their colours two by two.
            (start.min(u32::from(size - part)) as u16 / 2 * 2, part)
        };
        let (x, width) = side(width, wide, self.zoom_x, self.mirror);
        let (y, height) = side(height, height, self.zoom_y, self.flip);
        Rect { x, y, width, height }
    }
}

impl Default for MeterConfig {
    fn default() -> Self {
        let settings = Settings::default();
        Self {
            decimal_shift: 0,
            extended_resolution: settings.extended_resolution,
            drum_change_start: settings.drum_change_start,
            ignore_leading_unreadable: settings.ignore_leading_unreadable,
            unreadable: Unreadable::ReplaceStart,
            repair_doubtful: true,
            check_digit_changes: settings.check_digit_changes,
            use_previous: settings.use_previous,
            allow_decrease: settings.allow_decrease,
            rate_limit: match settings.rate_limit {
                meter_core::RateLimit::Off => RateLimit::Off,
                meter_core::RateLimit::PerMinute(limit) => RateLimit::PerMinute(limit),
                meter_core::RateLimit::PerReading(limit) => RateLimit::PerReading(limit),
            },
        }
    }
}

impl MeterConfig {
    pub fn settings(&self) -> Settings {
        Settings {
            decimal_shift: self.decimal_shift.into(),
            extended_resolution: self.extended_resolution,
            drum_change_start: self.drum_change_start,
            ignore_leading_unreadable: self.ignore_leading_unreadable,
            unreadable: match self.unreadable {
                Unreadable::Refuse => meter_core::Unreadable::Refuse,
                Unreadable::ReplaceStart => meter_core::Unreadable::ReplaceStart,
                Unreadable::ReplaceAll => meter_core::Unreadable::ReplaceAll,
            },
            check_digit_changes: self.check_digit_changes,
            use_previous: self.use_previous,
            allow_decrease: self.allow_decrease,
            rate_limit: match self.rate_limit {
                RateLimit::Off => meter_core::RateLimit::Off,
                RateLimit::PerMinute(limit) => meter_core::RateLimit::PerMinute(limit),
                RateLimit::PerReading(limit) => meter_core::RateLimit::PerReading(limit),
            },
        }
    }
}

impl From<Rect> for Region {
    fn from(Rect { x, y, width, height }: Rect) -> Self {
        Region { x, y, width, height }
    }
}

impl Needle {
    pub fn kind(&self) -> Kind {
        Kind::Needle { reversed: self.reversed }
    }
}

/// Size of the photos.
pub const WIDTH: usize = 640;
pub const HEIGHT: usize = 480;

/// Of digits, and of needles, for each value.
const MAX_REGIONS: usize = 12;
/// Few enough to be read in a few seconds.
const MAX_VALUES: usize = 4;
/// Parts of the topics that already have a meaning.
const RESERVED: [&str; 4] = ["pin", "read", "state", "status"];
/// The search of a larger marker would take too long.
const MAX_MARKER: u16 = 160;

fn check_area(name: &str, max: u16, area: &Rect) -> Result<(), String> {
    let fits = |start: u16, size: u16, end: usize| {
        (8..=max).contains(&size) && usize::from(start) + usize::from(size) <= end
    };
    let valid = fits(area.x, area.width, WIDTH) && fits(area.y, area.height, HEIGHT);
    require(valid, &format!("{name}: outside of the photo, or wrong size"))
}

impl ValueConfig {
    fn check(&self) -> Result<(), String> {
        let id = slug(&self.id, 24);
        require(id && !RESERVED.contains(&&*self.id), "values.id: lowercase letters, digits and dashes")?;
        let name = self.name.chars().count() <= 24 && !self.name.chars().any(char::is_control);
        require(name, "values.name: too long, or on several lines")?;
        require(self.digits.len() <= MAX_REGIONS, "values.digits: too many")?;
        self.digits.iter().try_for_each(|area| check_area("values.digits", u16::MAX, area))?;
        require(self.needles.len() <= MAX_REGIONS, "values.needles: too many")?;
        self.needles.iter().try_for_each(|needle| check_area("values.needles", u16::MAX, &needle.area))?;
        require(self.unit.len() <= 12 && line(&self.unit), "values.unit: too long, or on several lines")?;
        require((-9..=9).contains(&self.meter.decimal_shift), "meter.decimal_shift: from -9 to 9")?;
        require(self.meter.drum_change_start <= 99, "meter.drum_change_start: from 0 to 99")?;
        if let RateLimit::PerMinute(limit) | RateLimit::PerReading(limit) = self.meter.rate_limit {
            require(limit.is_finite() && limit > 0.0, "meter.rate_limit: must be positive")?;
        }
        Ok(())
    }
}

/// Removes a field wherever it is. Returns whether it was somewhere.
fn remove(json: &mut Value, field: &str) -> bool {
    let (mut found, inside): (bool, Vec<_>) = match json {
        Value::Object(fields) => (fields.remove(field).is_some(), fields.values_mut().collect()),
        Value::Array(list) => (false, list.iter_mut().collect()),
        _ => return false,
    };
    for value in inside {
        found |= remove(value, field);
    }
    found
}

impl Config {
    /// As the API gives them. They are not checked.
    pub fn from_json(json: &[u8]) -> Result<Self, String> {
        fields::parse(json)
    }

    /// From what was stored, maybe by another version of the firmware: what this one does not know or
    /// does not accept is left out, and all the rest stays.
    pub(crate) fn recover(json: &[u8]) -> Self {
        let read = |config: Result<Self, String>| {
            let config = config?;
            config.check().map(|()| config)
        };
        if let Ok(config) = read(Self::from_json(json)) {
            return config;
        }
        let stored: Value = serde_json::from_slice(json).unwrap_or_default();
        let (mut config, mut kept) = (Self::default(), Map::new());
        let Value::Object(stored) = stored else {
            warn!("the settings cannot be read, starting without");
            return config;
        };
        for (name, mut part) in stored {
            loop {
                let mut more = kept.clone();
                more.insert(name.clone(), part.clone());
                match read(Self::read(&Value::Object(more.clone()))) {
                    Ok(better) => (config, kept) = (better, more),
                    Err(e) => {
                        warn!("settings: {name}: {e}");
                        // Without this field, the others may be right.
                        let unknown = e.strip_prefix("unknown field `").and_then(|rest| rest.split_once('`'));
                        if unknown.is_some_and(|(field, _)| remove(&mut part, field)) {
                            continue;
                        }
                    }
                }
                break;
            }
        }
        config
    }

    pub(crate) fn value(&self, id: &str) -> Option<&ValueConfig> {
        self.values.iter().find(|value| value.id == id)
    }

    /// Refuses what would make a reading impossible. The texts name the field at fault. The models
    /// are checked elsewhere, because they depend on the files of the device.
    pub fn check(&self) -> Result<(), String> {
        require(matches!(self.markers.len(), 0 | 2), "markers: two are needed, or none")?;
        self.markers.iter().try_for_each(|area| check_area("markers", MAX_MARKER, area))?;
        if let [a, b] = &self.markers[..] {
            let far = a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) >= 40;
            require(far, "markers: too close to each other")?;
        }
        require((10..=80).contains(&self.reach), "reach: from 10 to 80")?;
        require((1..=MAX_VALUES).contains(&self.values.len()), "values: from 1 to 4")?;
        for (i, value) in self.values.iter().enumerate() {
            value.check()?;
            let others = &self.values[..i];
            require(others.iter().all(|other| other.id != value.id), "values.id: used twice")?;
            require(others.iter().all(|other| other.name != value.name), "values.name: used twice")?;
            require(self.values.len() == 1 || !value.name.is_empty(), "values.name: missing")?;
        }

        require((-180.0..=180.0).contains(&self.rotation), "rotation: from -180 to 180")?;
        require(self.interval <= 1440, "interval: from 0 to 1440 minutes")?;
        require((1..=5).contains(&self.attempts), "attempts: from 1 to 5")?;
        let Night { from, to } = self.night;
        require(from < 24 && to < 24 && from != to, "night: two different hours, from 0 to 23")?;
        self.camera.check()?;
        let name = slug(&self.name, 32) && !self.name.starts_with('-') && !self.name.ends_with('-');
        require(name, "name: lowercase letters, digits and dashes")?;
        require(self.language.is_empty() || slug(&self.language, 8), "language: two letters, or empty")?;
        let host = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
        let server = self.time_server.len() <= 64 && self.time_server.chars().all(host);
        require(server, "time_server: a name or an address")?;
        self.mqtt.check()?;
        self.influx.check()?;
        self.webhook.check()?;
        self.archive.check()?;
        pins::check(&self.pins)?;
        self.power.check()?;
        self.access.check()
    }

    /// The API never gives the secrets.
    pub(crate) fn without_secrets(&self) -> Self {
        let mut config = self.clone();
        config.mqtt.password = None;
        config.mqtt.certificate_key = None;
        config.influx.secret = None;
        config.influx.certificate_key = None;
        config.webhook.certificate_key = None;
        config.webhook.key = None;
        config.webhook.password = None;
        config.access.password = None;
        config
    }

    /// Takes the secrets that are missing from `old`, except those that would then go to another
    /// server or user.
    pub(crate) fn keep_secrets(&mut self, old: &Self) {
        let keep = |new: &mut Option<String>, old: &Option<String>, same: bool| {
            if new.is_none() && same {
                new.clone_from(old);
            }
        };
        let same = self.mqtt.server == old.mqtt.server && self.mqtt.user == old.mqtt.user;
        keep(&mut self.mqtt.password, &old.mqtt.password, same);
        let same = self.mqtt.server == old.mqtt.server && !self.mqtt.certificate.is_empty();
        keep(&mut self.mqtt.certificate_key, &old.mqtt.certificate_key, same);
        let same = self.influx.server == old.influx.server && self.influx.user == old.influx.user;
        keep(&mut self.influx.secret, &old.influx.secret, same);
        let same = self.influx.server == old.influx.server && !self.influx.certificate.is_empty();
        keep(&mut self.influx.certificate_key, &old.influx.certificate_key, same);
        let same = self.webhook.url == old.webhook.url;
        keep(&mut self.webhook.key, &old.webhook.key, same);
        let shown = !self.webhook.certificate.is_empty();
        keep(&mut self.webhook.certificate_key, &old.webhook.certificate_key, same && shown);
        let same = same && self.webhook.user == old.webhook.user;
        keep(&mut self.webhook.password, &old.webhook.password, same);
        keep(&mut self.access.password, &old.access.password, self.access.user == old.access.user);
    }

    /// Those that vote.
    pub fn digit_models(&self) -> impl Iterator<Item = &String> {
        let names = [&self.digit_model, &self.second_digit_model, &self.third_digit_model];
        names.into_iter().filter(|name| !name.is_empty())
    }

    /// Leaves the models that the device does not have, as after a change of firmware. `known`: those for
    /// the digits, and for the needles.
    pub(crate) fn repair_models(&mut self, [digits, needles]: &[Vec<String>; 2]) {
        // An older version of ours becomes the one of this firmware. The models chosen beside it stay.
        for name in [&mut self.digit_model, &mut self.second_digit_model, &mut self.third_digit_model] {
            if let Some(newer) = models::newer(name).filter(|_| !digits.contains(name)) {
                *name = newer.into();
            }
        }
        // They were chosen to vote together: when another one is missing, all those of the firmware replace them.
        if self.digit_model.is_empty() || self.digit_models().any(|name| !digits.contains(name)) {
            [self.digit_model, self.second_digit_model, self.third_digit_model] =
                models::VOTING_DIGITS.map(String::from);
        }
        if self.second_digit_model == self.digit_model {
            self.second_digit_model.clear();
        }
        let others = [&self.digit_model, &self.second_digit_model];
        if others.contains(&&self.third_digit_model) {
            self.third_digit_model.clear();
        }
        if !needles.contains(&self.needle_model) {
            self.needle_model = models::DEFAULT_NEEDLES.into();
        }
    }

    pub(crate) fn uses_model(&self, name: &str) -> bool {
        self.needle_model == name || self.digit_models().any(|used| used == name)
    }

    pub fn has_regions(&self) -> bool {
        self.values.iter().any(|value| !value.digits.is_empty() || !value.needles.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_another_version() {
        let json = br#"{"name": "gas", "future": 1, "interval": 9999,
            "camera": {"lamp": 30, "colour": true},
            "values": [{"digits": [{"x": 0, "y": 0, "width": 20, "height": 32}], "meter": {"new": {"a": 1}}}],
            "mqtt": {"server": "ha", "topic": "home", "path": "x"}}"#;
        let config = Config::recover(json);
        assert_eq!((config.name.as_str(), config.interval, config.camera.lamp), ("gas", 5, 30));
        assert_eq!((config.values[0].digits.len(), config.mqtt.topic.as_str()), (1, "home"));
        assert_eq!(Config::recover(b"nonsense"), Config::default());
        assert_eq!(Config::recover(&serde_json::to_vec(&config).unwrap()), config);
    }

    #[test]
    fn models_of_another_version() {
        let known = |added: &[&str]| {
            let digits = models::VOTING_DIGITS[..2].iter().chain(added).map(ToString::to_string).collect();
            [digits, vec![models::DEFAULT_NEEDLES.to_string()]]
        };
        let repaired = |names: [&str; 3], added: &[&str]| {
            let [digit_model, second_digit_model, third_digit_model] = names.map(String::from);
            let mut config =
                Config { digit_model, second_digit_model, third_digit_model, ..Config::default() };
            config.repair_models(&known(added));
            [config.digit_model, config.second_digit_model, config.third_digit_model]
        };
        let [small, large, _] = models::VOTING_DIGITS;
        // Nothing was changed: the default ones of this version.
        assert_eq!(repaired(["dig-wink_v1_2", large, ""], &[]), models::VOTING_DIGITS);
        // What was chosen beside ours, or alone, stays.
        assert_eq!(repaired(["dig-wink_v1_2", "dig-other", ""], &["dig-other"]), [small, "dig-other", ""]);
        assert_eq!(
            repaired(["dig-other", "dig-wink_v1_1", large], &["dig-other"]),
            ["dig-other", small, large]
        );
        assert_eq!(repaired(["dig-wink_v1_2", "", ""], &[]), [small, "", ""]);
        assert_eq!(repaired(["dig-other", large, ""], &["dig-other"]), ["dig-other", large, ""]);
        // Never the same twice, and a file of the user is not ours to replace.
        assert_eq!(repaired(["dig-wink_v1_2", small, ""], &[]), [small, "", ""]);
        assert_eq!(repaired(["dig-wink_v1_2", large, ""], &["dig-wink_v1_2"]), ["dig-wink_v1_2", large, ""]);
        // Another one is missing.
        assert_eq!(repaired(["dig-gone", "dig-wink_v1_2", ""], &[]), models::VOTING_DIGITS);
    }

    #[test]
    fn hours_of_the_night() {
        assert_eq!(Config::recover(b"{}").night, Night { from: 1, to: 5 }, "of an older version");
        let check = |from, to| Config { night: Night { from, to }, ..Config::default() }.check();
        assert_eq!((check(0, 23), check(23, 6), check(22, 0)), (Ok(()), Ok(()), Ok(())));
        assert!(check(5, 5).is_err() && check(24, 5).is_err() && check(1, 24).is_err());
    }

    #[test]
    fn zoom_windows() {
        let camera = Camera { zoom: 200, zoom_x: 250, zoom_y: 1000, ..Camera::default() };
        let window = |camera: &Camera| {
            let Rect { x, y, width, height } = camera.window(2048, 1536, 320);
            (x, y, width, height)
        };
        assert_eq!(window(&Camera::default()), (0, 0, 2048, 1536));
        assert_eq!(window(&camera), (0, 768, 1024, 768));
        assert_eq!(window(&Camera { mirror: true, flip: true, ..camera }), (1024, 0, 1024, 768));
        // No further than the sensor allows.
        let far = Camera { zoom: 400, zoom_x: 500, zoom_y: 500, ..camera };
        assert_eq!(window(&far), (704, 528, 640, 480));
        let standing = Camera { portrait: true, ..Camera::default() };
        assert_eq!(window(&standing), (448, 0, 1152, 1536));
        assert_eq!(window(&Camera { zoom_x: 1000, ..standing }), (896, 0, 1152, 1536));
        assert_eq!(window(&Camera { zoom: 400, ..standing }), (784, 448, 480, 640));
    }
}
