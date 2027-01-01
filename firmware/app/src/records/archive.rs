//! Keeps each reading and its photo on a memory card, one folder per day:
//! `meter/2026-12-22/readings.csv`, `log.txt` and `053728-valid.jpg`. Times are in UTC.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use log::warn;
use serde::Serialize;
use serde_json::{Value, json};

use crate::app::Last;
use crate::checks::require;
use crate::fields::fields;
use crate::journal;
use crate::services::SendPhoto;
use crate::time::iso;

const FOLDER: &str = "meter";
const READINGS: &str = "readings.csv";
/// What the device wrote in its log. Kept as long as the photos.
const LOG: &str = "log.txt";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ArchiveConfig {
    pub photos: SendPhoto,
    /// How long they are kept, or 0 for as long as there is room.
    pub photo_days: u16,
    pub readings: bool,
    pub reading_days: u16,
}

fields!(ArchiveConfig { photos, photo_days, readings, reading_days });

impl Default for ArchiveConfig {
    fn default() -> Self {
        Self { photos: SendPhoto::Always, photo_days: 30, readings: true, reading_days: 0 }
    }
}

impl ArchiveConfig {
    pub(crate) fn check(&self) -> Result<(), String> {
        let longest = self.photo_days.max(self.reading_days);
        require(longest <= 3650, "archive.photo_days or reading_days: from 0 to 3650")
    }

    pub(crate) fn enabled(&self) -> bool {
        self.readings || self.photos != SendPhoto::Never
    }
}

/// The memory card.
#[derive(Clone, Debug, Serialize)]
pub struct Card {
    /// Where its files are.
    #[serde(skip)]
    pub folder: PathBuf,
    /// Whether it has a format that the device knows. Otherwise it can only be formatted.
    pub ready: bool,
    /// In bytes.
    pub size: u64,
    pub free: u64,
}

/// The file of a day, or the folder of all.
fn at(card: &Path, parts: &[&str]) -> PathBuf {
    let mut path = card.join(FOLDER);
    path.extend(parts);
    path
}

/// Adds the readings of a photo, which may be empty.
pub(crate) fn save(
    card: &Path,
    config: &ArchiveConfig,
    readings: &[Last],
    photo: &[u8],
) -> Result<(), String> {
    if !config.enabled() {
        return Ok(());
    }
    let time = readings.first().and_then(|last| last.time).ok_or("the clock is not set yet")?;
    let text = |e: io::Error| e.to_string();
    let now = iso(time);
    let (day, clock) = (&now[..10], now[11..19].replace(':', ""));
    let folder = at(card, &[day]);
    if !folder.exists() {
        // Once a day is enough. What cannot be removed must not keep the new readings out.
        clean(card, config, time);
        fs::create_dir_all(&folder).map_err(text)?;
    }
    if config.readings {
        let file = folder.join(READINGS);
        let mut lines = String::new();
        if !file.exists() {
            lines += "time,id,status,value,raw,change,rate_per_minute\n";
        }
        for Last { id, status, value, raw, change, rate_per_minute, .. } in readings {
            let value = value.as_deref().unwrap_or_default();
            lines += &format!("{now},{id},{status},{value},{raw},{change},{rate_per_minute}\n");
        }
        append(&file, lines.as_bytes()).map_err(text)?;
    }
    if config.photos.wanted(readings, photo) {
        // Named after the first problem.
        let status = readings.iter().find(|last| !last.is_valid()).map(|last| last.status);
        let name = format!("{clock}-{}.jpg", status.unwrap_or("valid"));
        fs::write(folder.join(name), photo).map_err(text)?;
    }
    journal::save(|lines| append(&folder.join(LOG), lines.as_bytes())).map_err(text)
}

fn append(file: &Path, content: &[u8]) -> io::Result<()> {
    OpenOptions::new().create(true).append(true).open(file)?.write_all(content)
}

/// Removes what is too old.
fn clean(card: &Path, config: &ArchiveConfig, time: i64) {
    // The names of the days are in the order of time.
    let limit = |days: u16| (days > 0).then(|| iso(time - i64::from(days) * 86_400)[..10].to_owned());
    let (photos, readings) = (limit(config.photo_days), limit(config.reading_days));
    let old = |day: &String, limit: &Option<String>| limit.as_ref().is_some_and(|limit| day < limit);
    let tell = |result: io::Result<()>| result.unwrap_or_else(|e| warn!("memory card: {e}"));
    for day in days(card) {
        for name in names(&at(card, &[&day])) {
            if old(&day, if name == READINGS { &readings } else { &photos }) {
                tell(fs::remove_file(at(card, &[&day, &name])));
            }
        }
        if old(&day, &photos) && names(&at(card, &[&day])).is_empty() {
            tell(fs::remove_dir(at(card, &[&day])));
        }
    }
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<_> = entries.filter_map(|entry| entry.file_name().into_string().ok()).collect();
    names.sort_unstable();
    names
}

fn is_day(name: &str) -> bool {
    name.len() == 10 && name.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-')
}

fn days(card: &Path) -> Vec<String> {
    names(&at(card, &[])).into_iter().filter(|name| is_day(name)).collect()
}

/// What a request asks for, after `/api/archive`.
pub(crate) enum Found {
    List(Value),
    File(&'static str, Vec<u8>),
}

/// Nothing for `path`: the days. `/<day>`: its files. `/<day>/<file>`: its content.
pub(crate) fn find(card: &Path, path: &str) -> Option<Found> {
    let mut parts = path.split('/').skip(1);
    let Some(day) = parts.next() else { return Some(Found::List(json!({ "days": days(card) }))) };
    if !is_day(day) {
        return None;
    }
    let Some(name) = parts.next() else {
        let folder = at(card, &[day]);
        return folder.is_dir().then(|| Found::List(json!({ "files": names(&folder) })));
    };
    // Nothing that could lead to another folder.
    let safe = name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    let content_type = match name.rsplit_once('.') {
        Some((_, "jpg")) => "image/jpeg",
        Some((_, "csv")) => "text/csv",
        Some((_, "txt")) => "text/plain; charset=utf-8",
        _ => return None,
    };
    if !safe || parts.next().is_some() {
        return None;
    }
    fs::read(at(card, &[day, name])).ok().map(|content| Found::File(content_type, content))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last(time: i64, status: &'static str) -> Last {
        Last {
            id: "main".into(),
            time: Some(time),
            status,
            detail: None,
            value: Some("1.5".into()),
            raw: "01.5".into(),
            guessed: false,
            change: 0.5,
            rate_per_minute: 0.1,
            seen: None,
        }
    }

    fn list(card: &Path, path: &str) -> String {
        match find(card, path) {
            Some(Found::List(list)) => list.to_string(),
            _ => "none".into(),
        }
    }

    #[test]
    fn keeps_and_cleans() {
        let card = std::env::temp_dir().join(format!("meter-archive-{}", std::process::id()));
        let _ = fs::remove_dir_all(&card);
        let config = ArchiveConfig { photo_days: 2, reading_days: 4, ..ArchiveConfig::default() };
        let start = 1_798_761_600; // 2027-01-01
        assert_eq!(list(&card, ""), r#"{"days":[]}"#);
        save(&card, &config, &[last(start + 3661, "valid")], b"one").unwrap();
        save(&card, &config, &[last(start + 3700, "decreased")], b"two").unwrap();
        assert_eq!(list(&card, ""), r#"{"days":["2027-01-01"]}"#);
        let files = r#"{"files":["010101-valid.jpg","010140-decreased.jpg","readings.csv"]}"#;
        assert_eq!(list(&card, "/2027-01-01"), files);
        let Some(Found::File("text/csv", csv)) = find(&card, "/2027-01-01/readings.csv") else { panic!() };
        let lines = "time,id,status,value,raw,change,rate_per_minute\n\
                     2027-01-01T01:01:01Z,main,valid,1.5,01.5,0.5,0.1\n\
                     2027-01-01T01:01:40Z,main,decreased,1.5,01.5,0.5,0.1\n";
        assert_eq!(String::from_utf8(csv).unwrap(), lines);
        for wrong in
            ["/2027-01-02", "/..", "/2027-01-01/../x.jpg", "/2027-01-01/a\\b.jpg", "/2027-01-01/x.exe"]
        {
            assert!(find(&card, wrong).is_none(), "{wrong}");
        }

        // The photos leave first, then the readings with their day.
        save(&card, &config, &[last(start + 3 * 86_400, "valid")], b"three").unwrap();
        assert_eq!(list(&card, "/2027-01-01"), r#"{"files":["readings.csv"]}"#);
        // Something that cannot be removed like a photo does not stop the rest.
        fs::create_dir(at(&card, &["2027-01-01", "mine"])).unwrap();
        save(&card, &config, &[last(start + 4 * 86_400, "valid")], b"four").unwrap();
        assert_eq!(list(&card, ""), r#"{"days":["2027-01-01","2027-01-04","2027-01-05"]}"#);
        fs::remove_dir(at(&card, &["2027-01-01", "mine"])).unwrap();
        fs::remove_dir_all(at(&card, &["2027-01-05"])).unwrap();
        save(&card, &config, &[last(start + 5 * 86_400, "valid")], b"five").unwrap();
        assert_eq!(list(&card, ""), r#"{"days":["2027-01-04","2027-01-06"]}"#);
        fs::remove_dir_all(&card).unwrap();
    }
}
