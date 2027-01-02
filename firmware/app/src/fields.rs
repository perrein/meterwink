//! Reads settings from JSON. `serde` does it too, but writes the whole way through the text again for each type: 68 KB
//! more in the firmware of the ESP32-CAM. Here the text becomes a [`Value`] once, and each type only tells the names of
//! its fields.

use std::net::Ipv4Addr;

use serde_json::Value;

pub(crate) trait Read: Sized {
    /// An error starts with a colon when it is about the value itself, otherwise with the field inside it.
    fn read(json: &Value) -> Result<Self, String>;
}

/// The fields of a type, by name.
pub(crate) trait Fields {
    /// Changes one of them. Returns whether it exists.
    fn set(&mut self, name: &str, json: &Value) -> Result<bool, String>;
}

/// More than twice what the largest settings have.
const MOST_PIECES: usize = 4096;

/// Each value of a JSON text takes up to a hundred times its length in memory: half a megabyte of `{"":0},` would fill
/// the whole memory of the device, which then restarts. So they are counted first.
pub(crate) fn check_pieces(json: &[u8], most: usize) -> Result<(), String> {
    let (mut pieces, mut inside, mut escaped) = (0, false, false);
    for byte in json {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = inside,
            b'"' => inside = !inside,
            b',' | b'{' | b'[' if !inside => pieces += 1,
            _ => {}
        }
    }
    if pieces > most { Err("too many values".into()) } else { Ok(()) }
}

/// From a text.
pub(crate) fn parse<T: Read>(json: &[u8]) -> Result<T, String> {
    check_pieces(json, MOST_PIECES)?;
    let json = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    T::read(&json).map_err(|e| e.strip_prefix(": ").map(String::from).unwrap_or(e))
}

/// Changes the fields that are in the JSON, and refuses those that do not exist.
pub(crate) fn fill(fields: &mut dyn Fields, json: &Value) -> Result<(), String> {
    let map = json.as_object().ok_or(": must be an object")?;
    for (name, value) in map {
        if !fields.set(name, value).map_err(|e| within(name, e))? {
            return Err(format!("unknown field `{name}`"));
        }
    }
    Ok(())
}

/// A field that must be there.
pub(crate) fn need<T: Read>(json: &Value, name: &str) -> Result<T, String> {
    let map = json.as_object().ok_or(": must be an object")?;
    let value = map.get(name).ok_or_else(|| format!("{name}: missing"))?;
    T::read(value).map_err(|e| within(name, e))
}

/// A field that may be missing.
pub(crate) fn maybe<T: Read + Default>(json: &Value, name: &str) -> Result<T, String> {
    if json.get(name).is_some() { need(json, name) } else { Ok(T::default()) }
}

pub(crate) fn check_all(json: &Value, needed: &[&str]) -> Result<(), String> {
    let missing = needed.iter().find(|name| json.get(name).is_none());
    missing.map_or(Ok(()), |name| Err(format!("{name}: missing")))
}

/// Adds the name of the field that an error is in.
fn within(name: &str, error: String) -> String {
    // `Config::recover` looks for these, wherever they are.
    if error.starts_with("unknown field") {
        return error;
    }
    format!("{name}{}{error}", if error.starts_with(':') { "" } else { "." })
}

/// Reads a type from all its fields. Those that are missing keep the value that the type starts with, its default one
/// unless another is given, except those of the list, which must be there. It does not compile without all of them.
macro_rules! fields {
    ($type:ident { $($field:ident),+ $(,)? }) => {
        $crate::fields::fields!($type { $($field),+ } from $type::default(), needs []);
    };
    ($type:ident { $($field:ident),+ $(,)? } from $start:expr, needs [$($needed:ident),*]) => {
        impl $crate::fields::Fields for $type {
            fn set(&mut self, name: &str, json: &serde_json::Value) -> Result<bool, String> {
                let Self { $($field),+ } = self;
                match name {
                    $(stringify!($field) => *$field = $crate::fields::Read::read(json)?,)+
                    _ => return Ok(false),
                }
                Ok(true)
            }
        }

        impl $crate::fields::Read for $type {
            fn read(json: &serde_json::Value) -> Result<Self, String> {
                let mut all = $start;
                $crate::fields::fill(&mut all, json)?;
                $crate::fields::check_all(json, &[$(stringify!($needed)),*])?;
                Ok(all)
            }
        }
    };
}
pub(crate) use fields;

/// Reads one of several words. It does not compile without all of them.
macro_rules! words {
    ($type:ident { $($word:literal => $variant:ident),+ $(,)? }) => {
        impl $crate::fields::Read for $type {
            fn read(json: &serde_json::Value) -> Result<Self, String> {
                const WORDS: &[&str] = &[$($word),+];
                const ALL: &[$type] = &[$($type::$variant),+];
                const _: fn($type) = |one| match one {
                    $($type::$variant => (),)+
                };
                Ok(ALL[$crate::fields::word(json, WORDS)?])
            }
        }

        #[cfg(test)]
        impl $type {
            pub(crate) const ALL: &[Self] = &[$(Self::$variant),+];
        }
    };
}
pub(crate) use words;

/// The place of the word that the JSON has.
pub(crate) fn word(json: &Value, words: &[&str]) -> Result<usize, String> {
    let place = json.as_str().and_then(|text| words.iter().position(|word| *word == text));
    place.ok_or_else(|| format!(": must be one of {}", words.join(", ")))
}

fn whole(json: &Value, least: i64, most: i64) -> Result<i64, String> {
    let number = json.as_i64().filter(|number| (least..=most).contains(number));
    number.ok_or_else(|| format!(": must be a whole number from {least} to {most}"))
}

macro_rules! whole {
    ($($type:ident),+) => {
        $(impl Read for $type {
            fn read(json: &Value) -> Result<Self, String> {
                whole(json, $type::MIN as i64, $type::MAX as i64).map(|number| number as $type)
            }
        })+
    };
}
whole!(i8, u8, u16, i64);

impl Read for u64 {
    fn read(json: &Value) -> Result<Self, String> {
        json.as_u64().ok_or_else(|| ": must be a whole number".into())
    }
}

impl Read for f64 {
    fn read(json: &Value) -> Result<Self, String> {
        json.as_f64().ok_or_else(|| ": must be a number".into())
    }
}

impl Read for f32 {
    fn read(json: &Value) -> Result<Self, String> {
        f64::read(json).map(|number| number as f32)
    }
}

impl Read for bool {
    fn read(json: &Value) -> Result<Self, String> {
        json.as_bool().ok_or_else(|| ": must be true or false".into())
    }
}

impl Read for String {
    fn read(json: &Value) -> Result<Self, String> {
        json.as_str().map(Self::from).ok_or_else(|| ": must be a text".into())
    }
}

impl Read for Ipv4Addr {
    fn read(json: &Value) -> Result<Self, String> {
        let address = json.as_str().and_then(|text| text.parse().ok());
        address.ok_or_else(|| ": must be an address such as 192.168.1.20".into())
    }
}

impl<T: Read> Read for Option<T> {
    fn read(json: &Value) -> Result<Self, String> {
        if json.is_null() { Ok(None) } else { T::read(json).map(Some) }
    }
}

impl<T: Read> Read for Vec<T> {
    fn read(json: &Value) -> Result<Self, String> {
        json.as_array().ok_or(": must be a list")?.iter().map(T::read).collect()
    }
}

impl<T: Read, const N: usize> Read for [T; N] {
    fn read(json: &Value) -> Result<Self, String> {
        Vec::read(json)?.try_into().map_err(|_| format!(": must be a list of {N}"))
    }
}

#[cfg(test)]
mod tests {
    use serde::Serialize;
    use serde_json::json;

    use super::*;
    use crate::board::pins::{PinConfig, Pull, Role};
    use crate::config::{RateLimit, Rect, Unreadable};
    use crate::journal::Detail;
    use crate::mqtt::Kind;
    use crate::release::Updates;
    use crate::services::SendPhoto;
    use crate::{Config, Needle};

    /// Reads again what was written.
    fn back<T: Read + Serialize>(value: &T) -> Result<T, String> {
        parse(&serde_json::to_vec(value).unwrap())
    }

    #[test]
    fn words_are_read_as_they_are_written() {
        fn all<T: Read + Serialize + PartialEq>(all: &[T]) -> bool {
            all.iter().all(|one| back(one).as_ref() == Ok(one))
        }
        assert!(all(Role::ALL) && all(Pull::ALL) && all(Unreadable::ALL) && all(Detail::ALL));
        assert!(all(Kind::ALL) && all(Updates::ALL) && all(SendPhoto::ALL));
        assert!(all(&[RateLimit::Off, RateLimit::PerMinute(0.5), RateLimit::PerReading(3.0)]));
    }

    #[test]
    fn settings_are_read_as_they_are_written() {
        let mut config = Config::default();
        let area = Rect { x: 1, y: 2, width: 30, height: 40 };
        config.rotation = -1.25;
        config.markers = vec![area; 2];
        config.values[0].digits = vec![area];
        config.values[0].needles = vec![Needle { area, reversed: true }];
        config.mqtt.password = Some("secret".into());
        config.pins = parse(br#"[{"number": 4, "name": "a", "role": "strip", "color": [1, 2, 3]}]"#).unwrap();
        assert_eq!(back(&config), Ok(config));
    }

    #[test]
    fn counts_before_reading() {
        // Commas and brackets in a text are no values.
        let text = format!(r#"["{}\\", "a\"{}"]"#, ",".repeat(50), "[".repeat(50));
        assert!(serde_json::from_str::<Value>(&text).is_ok());
        assert_eq!(
            (check_pieces(text.as_bytes(), 2), check_pieces(text.as_bytes(), 1).is_err()),
            (Ok(()), true)
        );
        let many = format!("[{}0]", "0,".repeat(MOST_PIECES));
        assert_eq!(parse::<Vec<u8>>(many.as_bytes()), Err("too many values".into()));
    }

    #[test]
    fn errors_name_the_field() {
        let error = |json: Value| Config::read(&json).unwrap_err();
        assert_eq!(
            error(json!({"camera": {"lamp": 300}})),
            "camera.lamp: must be a whole number from 0 to 255"
        );
        assert_eq!(
            error(json!({"camera": {"lamp": 3.5}})),
            "camera.lamp: must be a whole number from 0 to 255"
        );
        assert_eq!(error(json!({"camera": {"colour": 1}})), "unknown field `colour`");
        assert_eq!(error(json!({"markers": [{"x": 1}]})), "markers.y: missing");
        assert_eq!(error(json!({"mqtt": {"enabled": "yes"}})), "mqtt.enabled: must be true or false");
        assert_eq!(parse::<Config>(b"[]"), Err("must be an object".into()));
        assert!(parse::<Config>(b"{").is_err());
        let pin = parse::<PinConfig>(br#"{"number": 4, "name": "a"}"#);
        assert_eq!(pin, Err("role: missing".into()));
    }
}
