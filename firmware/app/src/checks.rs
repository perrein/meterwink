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
