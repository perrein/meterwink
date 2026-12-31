//! Checks common to several settings.

pub(crate) fn require(valid: bool, text: &str) -> Result<(), String> {
    if valid { Ok(()) } else { Err(text.into()) }
}

/// A name for addresses and topics.
pub(crate) fn slug(text: &str, longest: usize) -> bool {
    let letters = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    (1..=longest).contains(&text.len()) && text.chars().all(letters)
}

/// Can be part of a header.
pub(crate) fn line(text: &str) -> bool {
    text.len() <= 256 && !text.chars().any(char::is_control)
}

pub(crate) fn url(text: &str) -> bool {
    let rest = text.strip_prefix("http://").or_else(|| text.strip_prefix("https://"));
    let clean = text.len() <= 256 && text.bytes().all(|byte| byte.is_ascii_graphic());
    clean && rest.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric()))
}

/// Reads a number. The standard library does it with a table of 10 KB, for which the ESP32-CAM has no room.
pub(crate) fn decimal(text: &str) -> Option<f64> {
    let (sign, digits) = text.strip_prefix('-').map_or((1.0, text), |digits| (-1.0, digits));
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let number =
        (whole.len() + part.len() <= 18).then(|| format!("{whole}{part}").parse::<u64>().ok()).flatten();
    match number {
        Some(number) => Some(sign * number as f64 / 10_f64.powi(part.len() as i32)),
        // Such as `1e3`.
        None => serde_json::from_str(text).ok(),
    }
}

#[cfg(test)]
mod decimals {
    use super::decimal;

    #[test]
    fn reads_numbers_as_the_standard_library_does() {
        let long = [
            "1110.09",
            "0",
            "007.50",
            "-3.25",
            "15668",
            "0.1",
            "530.008",
            "12345678.9012345",
            "1e3",
            ".5",
            "5.",
        ];
        for text in long {
            assert_eq!(decimal(text), text.parse().ok(), "{text}");
        }
        for number in (0..200_000).step_by(37) {
            let text = format!("{}.{:03}", number / 1000, number % 1000);
            assert_eq!(decimal(&text), text.parse().ok(), "{text}");
        }
        for text in ["", ".", "-", "1.2.3", "1.-2", "twelve", "NaN", "1 2", "0x10"] {
            assert_eq!(decimal(text), None, "{text}");
        }
    }
}
