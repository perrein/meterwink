//! The versions of the firmware that GitHub offers.

use std::fmt::{self, Display, Formatter};

use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::fields::words;

/// Of this firmware. GitHub gives the one of the release that it builds.
pub const VERSION: &str = match option_env!("METER_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
/// Page of the releases, such as `https://github.com/<owner>/<project>/releases`. Given when the firmware is
/// built: a firmware built without it is only updated by hand.
pub const RELEASES: Option<&str> = option_env!("METER_RELEASES");

/// What the device does with a new version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Updates {
    /// Does not even look for one.
    Never,
    #[default]
    Tell,
    Install,
}

words!(Updates { "never" => Never, "tell" => Tell, "install" => Install });

/// Compared number by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// From `1.2.3`. Anything else, such as a trial version, is not one to offer.
    pub fn new(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| part.parse().ok());
        let version = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(version))
    }
}

impl Display for Version {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// The public key of the project, as openssl writes it (DER). A device only installs by itself a firmware that
/// was signed with the private key that goes with it: whoever puts another file in a release, or between GitHub
/// and the device, cannot have it installed. A project of its own has its own pair of keys: see `tools/release.py`.
pub const SIGNING_KEY: &[u8] = include_bytes!("signing-key.der");
/// No signature is longer: two numbers of 32 bytes, and what holds them.
const LONGEST_SIGNATURE: usize = 72;

pub(crate) fn last_url(releases: &str) -> String {
    format!("{releases}/latest/download/release.json")
}

/// `chip` is `esp32` or `esp32s3`.
pub(crate) fn firmware_url(releases: &str, version: Version, chip: &str) -> String {
    format!("{releases}/download/v{version}/{chip}-firmware.bin")
}

/// The version of a release, and the signature of its firmware for this chip. Without one, it is not a version
/// to offer.
pub(crate) fn read(release: &[u8], chip: &str) -> Result<(Version, Vec<u8>), String> {
    // `release.json`: the installation page uses the rest of it. `signatures` has, by chip, the signature of
    // its firmware, in hexadecimal.
    let release: Value = serde_json::from_slice(release).map_err(|e| e.to_string())?;
    let version = release["version"].as_str().unwrap_or_default();
    let version = Version::new(version).ok_or_else(|| format!("{version}: not a version"))?;
    let signature = release["signatures"][chip].as_str().and_then(bytes);
    let signature = signature.ok_or_else(|| format!("version {version} is not signed for this board"))?;
    Ok((version, signature))
}

/// From hexadecimal.
fn bytes(text: &str) -> Option<Vec<u8>> {
    let even = text.len().is_multiple_of(2) && text.is_ascii() && !text.is_empty();
    if !even || text.len() > 2 * LONGEST_SIGNATURE {
        return None;
    }
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_numbers() {
        let version = |text| Version::new(text).unwrap();
        assert!(version("0.10.0") > version("0.9.12"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert_eq!(version("1.2.3").to_string(), "1.2.3");
        for wrong in ["", "1.2", "1.2.3.4", "v1.2.3", "1.2.3-rc1", "1.2.x"] {
            assert_eq!(Version::new(wrong), None, "{wrong}");
        }
        assert!(Version::new(VERSION).is_some());
    }

    #[test]
    fn reads_what_the_release_says() {
        let release = br#"{"version": "2.0.1", "boards": {}, "signatures": {"esp32": "3006020101020102"}}"#;
        assert_eq!(read(release, "esp32"), Ok((Version([2, 0, 1]), vec![0x30, 6, 2, 1, 1, 2, 1, 2])));
        assert!(read(b"<html>Not found</html>", "esp32").is_err());
    }

    #[test]
    fn a_release_must_be_signed_for_the_chip() {
        let not_signed = "version 2.0.1 is not signed for this board";
        for release in [
            r#"{"version": "2.0.1"}"#,
            r#"{"version": "2.0.1", "signatures": {"esp32s3": "3006020101020102"}}"#,
            r#"{"version": "2.0.1", "signatures": {"esp32": ""}}"#,
            r#"{"version": "2.0.1", "signatures": {"esp32": "30060"}}"#,
            r#"{"version": "2.0.1", "signatures": {"esp32": "zz"}}"#,
        ] {
            assert_eq!(read(release.as_bytes(), "esp32"), Err(not_signed.into()), "{release}");
        }
        let long = format!(r#"{{"version": "2.0.1", "signatures": {{"esp32": "{}"}}}}"#, "00".repeat(73));
        assert_eq!(read(long.as_bytes(), "esp32"), Err(not_signed.into()));
    }

    #[test]
    fn the_key_is_a_public_key_of_the_curve() {
        // What openssl writes for P-256: 26 bytes that say so, then the point.
        assert_eq!(SIGNING_KEY.len(), 91);
        assert_eq!(&SIGNING_KEY[..4], [0x30, 0x59, 0x30, 0x13]);
        assert_eq!(SIGNING_KEY[26], 4);
    }
}
