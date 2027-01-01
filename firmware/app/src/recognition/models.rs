//! The models: several for the digits, which vote, and one for the needles are in the firmware. Others are
//! files that the user adds, named `dig-...` or `ana-...`.

use meter_core::Kind;
use meter_reader::Reader;
use miniz_oxide::inflate::decompress_to_vec_with_limit;

use crate::board::Board;

/// A model that is in the firmware, compressed by `build.rs`.
macro_rules! included {
    ($name:expr, $file:literal) => {
        ($name, include_bytes!(concat!(env!("OUT_DIR"), "/", $file)))
    };
}

/// Our own, and the fastest.
const WINK: &str = "dig-wink_v1_4";
/// Our own too, with twice as many weights. The small ESP32 has no room for it.
#[cfg(not(small))]
const WINK_LARGE: &str = "dig-wink-large_v1_3";
/// Small, and wrong on other digits than the first one.
#[cfg(small)]
const MINI: &str = "dig-mini_23_s1_q";

/// Those that vote. The first one gives the tenths.
#[cfg(not(small))]
pub const VOTING_DIGITS: [&str; 3] = [WINK, WINK_LARGE, ""];
#[cfg(small)]
pub const VOTING_DIGITS: [&str; 3] = [WINK, MINI, ""];
/// Our own too.
pub const DEFAULT_NEEDLES: &str = "ana-wink_v1_0";

/// The one that takes the place of an older version of ours.
pub fn newer(name: &str) -> Option<&'static str> {
    name.starts_with("dig-wink_v").then_some(WINK)
}

/// All those of the firmware, the default ones first.
const INCLUDED: &[(&str, &[u8])] = &[
    included!(WINK, "dig-wink_v1_4"),
    #[cfg(not(small))]
    included!(WINK_LARGE, "dig-wink-large_v1_3"),
    #[cfg(small)]
    included!(MINI, "dig-mini_23_s1_q"),
    included!(DEFAULT_NEEDLES, "ana-wink_v1_0"),
];

/// Of a model, once decompressed.
const LARGEST: usize = 1 << 20;

const EXTENSION: &str = ".tflite";

/// `kind` of a model, from its name, if the name is right.
fn kind(name: &str) -> Option<Kind> {
    let clean = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    if name.len() > 48 || !name.bytes().all(clean) {
        return None;
    }
    match name.get(..4) {
        Some("dig-") => Some(Kind::Digit),
        Some("ana-") => Some(Kind::Needle { reversed: false }),
        _ => None,
    }
}

pub(crate) fn file(name: &str) -> String {
    format!("{name}{EXTENSION}")
}

/// The compressed file.
fn included(name: &str) -> Option<&'static [u8]> {
    INCLUDED.iter().find(|(known, _)| *known == name).map(|(_, content)| *content)
}

/// The names of the models that are in the firmware.
pub(crate) fn included_names() -> Vec<&'static str> {
    INCLUDED.iter().map(|(name, _)| *name).collect()
}

/// The names of the models for the digits, and for the needles. Those of the firmware come first.
pub(crate) fn names(board: &impl Board) -> [Vec<String>; 2] {
    let files = board.files();
    let of = |start: &str| {
        let added = files.iter().filter_map(|file| file.strip_suffix(EXTENSION));
        let mut added: Vec<_> = added.filter(|name| included(name).is_none()).collect();
        added.sort_unstable();
        let all = included_names().into_iter().chain(added);
        all.filter(|name| name.starts_with(start)).map(String::from).collect()
    };
    [of("dig-"), of("ana-")]
}

pub(crate) fn load(board: &mut impl Board, name: &str) -> Option<Vec<u8>> {
    match included(name) {
        Some(compressed) => decompress_to_vec_with_limit(compressed, LARGEST).ok(),
        None => board.load(&file(name)),
    }
}

/// Whether a file can be added under this name.
pub(crate) fn check(name: &str, content: &[u8]) -> Result<(), String> {
    let kind = kind(name).ok_or("the name must start with dig- or ana-, without spaces")?;
    if included(name).is_some() {
        return Err("this model is already in the firmware".into());
    }
    let reader = Reader::new(content, 0.0).map_err(|e| e.to_string())?;
    if reader.reads(kind) { Ok(()) } else { Err("not a model for digits or needles".into()) }
}
