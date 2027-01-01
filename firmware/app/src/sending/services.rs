//! Sends each reading to other services over HTTP: an InfluxDB database, and any address that
//! accepts JSON (a webhook).

use serde::Serialize;

use crate::app::Last;
use crate::checks::{decimal, line, require, url};
use crate::config::MAIN;
use crate::fields::{fields, words};
use crate::network::trust::Trust;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Influx {
    pub enabled: bool,
    /// 1 has databases and users, 2 and 3 have buckets, organizations and tokens.
    pub version: u8,
    /// `http://` or `https://`, name, and port.
    pub server: String,
    /// Or bucket.
    pub database: String,
    pub organization: String,
    pub user: String,
    /// Password or token. Never given back by the API, like all secrets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    pub measurement: String,
    pub field: String,
    /// Certificate that signs the one of the server, in PEM. Empty for the public ones.
    pub authority: String,
    /// Shows to the server who the device is, in PEM. Most servers do not ask for it.
    pub certificate: String,
    /// Private key of this certificate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate_key: Option<String>,
}

fields!(Influx {
    enabled,
    version,
    server,
    database,
    organization,
    user,
    secret,
    measurement,
    field,
    authority,
    certificate,
    certificate_key
});

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Webhook {
    pub enabled: bool,
    pub url: String,
    /// Sent in the header `APIKEY`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub user: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// When the photo is sent too.
    pub photo: SendPhoto,
    pub authority: String,
    /// Shows to the server who the device is, in PEM. Most servers do not ask for it.
    pub certificate: String,
    /// Private key of this certificate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate_key: Option<String>,
}

fields!(Webhook { enabled, url, key, user, password, photo, authority, certificate, certificate_key });

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SendPhoto {
    #[default]
    Never,
    Failures,
    Always,
}

words!(SendPhoto { "never" => Never, "failures" => Failures, "always" => Always });

impl SendPhoto {
    pub(crate) fn wanted(self, readings: &[Last], photo: &[u8]) -> bool {
        let wanted = match self {
            Self::Never => false,
            Self::Failures => !readings.iter().all(Last::is_valid),
            Self::Always => true,
        };
        // When the camera failed, the photo is the one before.
        wanted && !photo.is_empty() && readings.iter().all(|last| last.status != "photo")
    }
}

impl Default for Influx {
    fn default() -> Self {
        Self {
            enabled: false,
            version: 2,
            server: String::new(),
            database: String::new(),
            organization: String::new(),
            user: String::new(),
            secret: None,
            measurement: "meter".into(),
            field: "value".into(),
            authority: String::new(),
            certificate: String::new(),
            certificate_key: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Influx,
    Webhook,
}

impl Service {
    pub fn name(self) -> &'static str {
        match self {
            Self::Influx => "Influx",
            Self::Webhook => "Webhook",
        }
    }
}

/// An HTTP request, sent in the background.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub service: Service,
    /// `POST` or `PUT`.
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    pub trust: Trust,
}

/// How the last sending to a service went.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Delivery {
    pub(crate) state: Progress,
    pub(crate) detail: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Progress {
    Off,
    /// For a reading or an answer.
    Waiting,
    Sent,
    Failed,
}

impl Delivery {
    pub(crate) fn before(enabled: bool) -> Self {
        Self { state: if enabled { Progress::Waiting } else { Progress::Off }, detail: None }
    }
}

impl From<Result<(), String>> for Delivery {
    fn from(result: Result<(), String>) -> Self {
        match result {
            Ok(()) => Self { state: Progress::Sent, detail: None },
            Err(detail) => Self { state: Progress::Failed, detail: Some(detail) },
        }
    }
}

impl Influx {
    pub(crate) fn check(&self) -> Result<(), String> {
        require((1..=2).contains(&self.version), "influx.version: 1 or 2")?;
        let unused = !self.enabled && self.server.is_empty();
        let server = url(&self.server) && !self.server.contains(['?', '#']);
        require(unused || server, "influx.server: not an address")?;
        require(!self.enabled || !self.database.is_empty(), "influx.database: missing")?;
        for (name, text) in [
            ("database", &self.database),
            ("organization", &self.organization),
            ("user", &self.user),
            ("measurement", &self.measurement),
            ("field", &self.field),
        ] {
            require(line(text), &format!("influx.{name}: too long, or on several lines"))?;
        }
        let named = !self.measurement.is_empty() && !self.field.is_empty();
        require(named, "influx.measurement or field: missing")?;
        let secret = self.secret.as_deref().unwrap_or_default();
        require(line(secret), "influx.secret: too long, or on several lines")?;
        self.trust().check("influx")
    }

    fn trust(&self) -> Trust {
        Trust::new(&self.authority, &self.certificate, self.certificate_key.as_deref())
    }

    /// Writes the readings that are valid, one per line.
    pub(crate) fn request(&self, readings: &[Last]) -> Option<Request> {
        let line = |last: &Last| {
            let value = decimal(last.value.as_deref().filter(|_| last.is_valid())?)?;
            let mut line = escaped(&self.measurement);
            if last.id != MAIN {
                line += &format!(",id={}", last.id);
            }
            line += &format!(" {}={value}", escaped(&self.field));
            if let Some(time) = last.time {
                line += &format!(" {time}");
            }
            Some(line)
        };
        let body = readings.iter().filter_map(line).collect::<Vec<_>>().join("\n");
        if !self.enabled || body.is_empty() {
            return None;
        }
        let server = self.server.trim_end_matches('/');
        let secret = self.secret.as_deref().unwrap_or_default();
        let database = encoded(&self.database);
        let (url, authorization) = if self.version == 1 {
            let basic = (!self.user.is_empty()).then(|| basic(&self.user, secret));
            (format!("{server}/write?db={database}&precision=s"), basic)
        } else {
            let organization = encoded(&self.organization);
            let url = format!("{server}/api/v2/write?org={organization}&bucket={database}&precision=s");
            (url, (!secret.is_empty()).then(|| format!("Token {secret}")))
        };
        let mut headers = vec![("Content-Type", "text/plain; charset=utf-8".into())];
        headers.extend(authorization.map(|value| ("Authorization", value)));
        let (service, trust) = (Service::Influx, self.trust());
        Some(Request { service, method: "POST", url, headers, body: body.into(), trust })
    }
}

impl Webhook {
    pub(crate) fn check(&self) -> Result<(), String> {
        let unused = !self.enabled && self.url.is_empty();
        require(unused || url(&self.url), "webhook.url: not an address")?;
        let password = self.password.as_deref().unwrap_or_default();
        let key = self.key.as_deref().unwrap_or_default();
        let lines = line(&self.user) && line(password) && line(key);
        require(lines, "webhook.key, user or password: too long, or on several lines")?;
        self.trust().check("webhook")
    }

    fn trust(&self) -> Trust {
        Trust::new(&self.authority, &self.certificate, self.certificate_key.as_deref())
    }

    /// The readings, in JSON, then maybe their photo.
    pub(crate) fn requests(&self, readings: &[Last], json: String, photo: &[u8]) -> Vec<Request> {
        if !self.enabled {
            return Vec::new();
        }
        let request = |method, url, content_type: &str, body| {
            let mut headers = vec![("Content-Type", content_type.to_owned())];
            headers.extend(self.key.clone().filter(|key| !key.is_empty()).map(|key| ("APIKEY", key)));
            if !self.user.is_empty() {
                let password = self.password.as_deref().unwrap_or_default();
                headers.push(("Authorization", basic(&self.user, password)));
            }
            Request { service: Service::Webhook, method, url, headers, body, trust: self.trust() }
        };
        let mut requests = vec![request("POST", self.url.clone(), "application/json", json.into())];
        if self.photo.wanted(readings, photo) {
            let mark = if self.url.contains('?') { '&' } else { '?' };
            let url = format!(
                "{}{mark}timestamp={}",
                self.url,
                readings.first().and_then(|last| last.time).unwrap_or_default()
            );
            requests.push(request("PUT", url, "image/jpeg", photo.to_vec()));
        }
        requests
    }
}

/// In the address of a request.
fn encoded(text: &str) -> String {
    let encode = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    text.bytes().map(encode).collect()
}

/// In a line of InfluxDB.
fn escaped(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if matches!(c, ',' | ' ' | '=') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// The header of the "Basic" authentication.
pub(crate) fn basic(user: &str, password: &str) -> String {
    format!("Basic {}", base64(format!("{user}:{password}").as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let at = |i: usize| u32::from(group.get(i).copied().unwrap_or(0));
        let bits = (at(0) << 16) | (at(1) << 8) | at(2);
        for i in 0..4 {
            let letter = LETTERS[((bits >> (18 - 6 * i)) & 63) as usize];
            text.push(if i <= group.len() { letter.into() } else { '=' });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last(status: &'static str) -> Last {
        Last {
            id: MAIN.into(),
            time: Some(1_800_000_000),
            status,
            detail: None,
            value: Some("530.0080".into()),
            raw: String::new(),
            guessed: false,
            change: 0.0,
            rate_per_minute: 0.0,
            seen: None,
        }
    }

    #[test]
    fn base64_of_the_standard() {
        for (text, code) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")]
        {
            assert_eq!(base64(text.as_bytes()), code);
        }
    }

    #[test]
    fn influx_lines() {
        let mut influx = Influx {
            enabled: true,
            server: "http://10.0.0.2:8086/".into(),
            database: "my home".into(),
            organization: "me&co".into(),
            secret: Some("abc".into()),
            measurement: "water meter".into(),
            ..Influx::default()
        };
        influx.check().unwrap();
        let request = influx.request(&[last("valid")]).unwrap();
        let url = "http://10.0.0.2:8086/api/v2/write?org=me%26co&bucket=my%20home&precision=s";
        assert_eq!(request.url, url);
        assert_eq!(request.body, br"water\ meter value=530.008 1800000000");
        assert!(request.headers.contains(&("Authorization", "Token abc".into())));
        assert_eq!(influx.request(&[last("decreased")]), None);
        let several = [last("valid"), last("decreased"), Last { id: "night".into(), ..last("valid") }];
        let lines =
            b"water\\ meter value=530.008 1800000000\nwater\\ meter,id=night value=530.008 1800000000";
        assert_eq!(influx.request(&several).unwrap().body, lines);

        (influx.version, influx.user) = (1, "me".into());
        let request = influx.request(&[last("valid")]).unwrap();
        assert_eq!(request.url, "http://10.0.0.2:8086/write?db=my%20home&precision=s");
        assert!(request.headers.contains(&("Authorization", "Basic bWU6YWJj".into())));
    }

    #[test]
    fn webhook_photos() {
        let url = "https://a.b/c?d=1";
        let with = |photo| Webhook { enabled: true, url: url.into(), photo, ..Webhook::default() };
        let count = |photo, status| with(photo).requests(&[last(status)], String::new(), b"jpeg").len();
        assert_eq!((count(SendPhoto::Never, "decreased"), count(SendPhoto::Failures, "valid")), (1, 1));
        assert_eq!((count(SendPhoto::Failures, "decreased"), count(SendPhoto::Always, "valid")), (2, 2));
        assert_eq!(count(SendPhoto::Always, "photo"), 1);
        let photo = with(SendPhoto::Always).requests(&[last("valid")], String::new(), b"jpeg").remove(1);
        assert_eq!((photo.method, photo.url), ("PUT", format!("{url}&timestamp=1800000000")));
        for wrong in ["", "a.b", "ftp://a", "http://", "http://a b", "http://a\r\nX: 1"] {
            let webhook = Webhook { url: wrong.into(), ..with(SendPhoto::Never) };
            assert!(webhook.check().is_err(), "{wrong}");
        }
    }
}
