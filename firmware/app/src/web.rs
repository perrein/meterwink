//! The web interface, built by Vite in `web/dist` and compressed with gzip.

pub(crate) mod api;
pub(crate) mod live;
pub(crate) mod shown;

pub struct File {
    pub path: &'static str,
    pub content_type: &'static str,
    pub gzip: &'static [u8],
    /// The content never changes: another one would have another name.
    pub fixed: bool,
}

// `FILES`, written by `build.rs`.
include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// Changes with the files: browsers that have this version need not download it again.
pub const TAG: &str = env!("WEB_TAG");

/// Tells whether the start of a file can be a firmware, before writing it to the flash. The whole
/// is checked at the end. The files start with 0xE9.
pub fn check_firmware(start: &[u8]) -> Result<(), &'static str> {
    if start.first() == Some(&0xE9) { Ok(()) } else { Err("not a firmware file") }
}

/// Sent with every answer. No other web site may show these pages inside its own, where a click could be
/// meant for something else; a browser must not guess the kind of a file; and only the scripts of the device
/// run in its pages.
pub const SAFE: [(&str, &str); 4] = [
    ("X-Content-Type-Options", "nosniff"),
    ("X-Frame-Options", "DENY"),
    ("Referrer-Policy", "no-referrer"),
    (
        "Content-Security-Policy",
        "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
         connect-src 'self' http: data: blob: https://raw.githubusercontent.com; frame-ancestors 'none'; base-uri 'none'; \
         form-action 'self'",
    ),
];

/// What a request that may not pass is told: the status, a header, and a few words.
pub fn refusal(gate: crate::Gate) -> Option<(u16, (&'static str, &'static str), &'static str)> {
    match gate {
        crate::Gate::Open => None,
        // The browser then shows a window for it.
        crate::Gate::Password => {
            Some((401, ("WWW-Authenticate", "Basic realm=\"Meter\", charset=\"UTF-8\""), "password"))
        }
        crate::Gate::Wait => Some((429, ("Retry-After", "30"), "too many wrong passwords, wait 30 seconds")),
        crate::Gate::Foreign => Some((
            403,
            ("Cache-Control", "no-store"),
            "open the device by its address, or by its name ending in .local",
        )),
    }
}

/// What stays open while the settings are locked: seeing where the device is, and giving it a network.
pub fn open_when_locked(method: &str, path: &str) -> bool {
    let path = path.split('?').next().unwrap_or_default();
    matches!(
        (method, path),
        ("GET", "/api/state" | "/api/networks" | "/api/wifi") | ("PUT", "/api/network" | "/api/time")
    )
}

/// Header that requests changing something must have, whatever its value. Other web sites
/// open in the browser cannot send it.
pub const GUARD: &str = "X-Meter";
/// Asks for a reading without waiting for its end: the page follows it by itself.
pub const READ_LATER: &str = "/api/read?wait=0";

/// How long a browser may keep an answer of the API. A page asks for the reference photo with its
/// mark, which changes with the photo.
pub fn keeping(uri: &str, status: u16) -> &'static str {
    if status == 200 && uri.starts_with("/api/reference.jpg?") {
        "private, max-age=31536000, immutable"
    } else {
        "no-store"
    }
}
