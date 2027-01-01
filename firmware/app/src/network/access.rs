//! The password of the web interface, if there is one.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::checks::{line, require};
use crate::fields::fields;
use crate::services::basic;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AccessConfig {
    pub enabled: bool,
    pub user: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

fields!(AccessConfig { enabled, user, password });

impl Default for AccessConfig {
    fn default() -> Self {
        Self { enabled: false, user: "meter".into(), password: None }
    }
}

impl AccessConfig {
    pub(crate) fn check(&self) -> Result<(), String> {
        let password = self.password.as_deref().unwrap_or_default();
        // The browser sends both separated by a colon.
        let user = !self.user.is_empty() && !self.user.contains(':') && line(&self.user);
        require(user, "access.user: missing, too long or with a colon")?;
        let strong = password.chars().count() >= 8 && line(password);
        require(!self.enabled || strong, "access.password: at least 8 characters")
    }
}

/// Wrong passwords in a row after which nobody is listened to for a while: guessing takes too long.
const MOST_WRONG: u8 = 5;
const PAUSE: Duration = Duration::from_secs(30);

/// Names that only exist inside a house: no web site of the Internet can have one.
const HOME: [&str; 6] = [".local", ".lan", ".home", ".internal", ".localdomain", ".home.arpa"];

/// What the web server does with a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Open,
    /// The password is missing or wrong: the browser asks for it.
    Password,
    /// Too many wrong passwords: later.
    Wait,
    /// The request was made for another web site, whose name was then led to the device.
    Foreign,
}

#[derive(Default)]
struct Guard {
    /// The `Authorization` that opens, if a password is wanted.
    expected: Option<String>,
    wrong: u8,
    last_wrong: Option<Instant>,
    /// Only a network can be given.
    locked: bool,
}

/// Tells which requests may pass. The web server keeps a copy, that follows the settings.
#[derive(Clone, Default)]
pub struct Access(Arc<Mutex<Guard>>);

/// Whether a browser reached the device by its address or by a name of the house. A page of another web site can
/// make its own name lead to the device, and would then be free to do everything here.
fn is_home(host: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    if host.starts_with('[') {
        return true;
    }
    let name = host.rsplit_once(':').map_or(host.as_str(), |(name, _)| name).trim_end_matches('.');
    name.parse::<Ipv4Addr>().is_ok() || !name.contains('.') || HOME.iter().any(|end| name.ends_with(end))
}

impl Access {
    pub(crate) fn set(&self, config: &AccessConfig) {
        let password = config.password.as_deref().unwrap_or_default();
        let expected = config.enabled.then(|| basic(&config.user, password));
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = Guard { expected, locked: guard.locked, ..Guard::default() };
    }

    pub(crate) fn lock(&self, locked: bool) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).locked = locked;
    }

    /// Whether the web server must refuse all but `web::open_when_locked`.
    pub fn is_locked(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).locked
    }

    /// `authorization` and `host`: these headers of the request.
    pub fn gate(&self, authorization: Option<&str>, host: Option<&str>) -> Gate {
        self.gate_at(authorization, host, Instant::now())
    }

    fn gate_at(&self, authorization: Option<&str>, host: Option<&str>, now: Instant) -> Gate {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Its parts are borrowed one by one.
        let guard = &mut *guard;
        let Some(expected) = guard.expected.as_deref() else {
            // With a password, the other web site would have to know it.
            return if host.is_none_or(is_home) { Gate::Open } else { Gate::Foreign };
        };
        let Some(given) = authorization.filter(|given| !given.is_empty()) else { return Gate::Password };
        if guard.wrong >= MOST_WRONG {
            if guard.last_wrong.is_some_and(|last| now.saturating_duration_since(last) < PAUSE) {
                return Gate::Wait;
            }
            guard.wrong = 0;
        }
        // Always looks at every character, so that the time taken tells nothing.
        let different = given.bytes().zip(expected.bytes()).fold(0, |all, (a, b)| all | (a ^ b));
        if given.len() == expected.len() && different == 0 {
            guard.wrong = 0;
            Gate::Open
        } else {
            guard.wrong += 1;
            guard.last_wrong = Some(now);
            Gate::Password
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_with_the_password() {
        let access = Access::default();
        assert_eq!(access.gate(None, None), Gate::Open);
        let mut config = protected();
        config.check().unwrap();
        access.set(&config);
        assert_eq!(access.gate(Some(&basic("me", "long enough")), None), Gate::Open);
        for header in [None, Some(""), Some("Basic"), Some(&*basic("me", "long enougH"))] {
            assert_eq!(access.gate(header, None), Gate::Password);
        }
        config.password = None;
        assert!(config.check().is_err());
        config.enabled = false;
        access.set(&config);
        assert_eq!(access.gate(None, None), Gate::Open);
    }

    fn protected() -> AccessConfig {
        AccessConfig { enabled: true, user: "me".into(), password: Some("long enough".into()) }
    }

    #[test]
    fn guessing_takes_too_long() {
        let access = Access::default();
        access.set(&protected());
        let (right, wrong) = (basic("me", "long enough"), basic("me", "a guess"));
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        // A browser that does not know the password yet is not guessing.
        for _ in 0..20 {
            assert_eq!(access.gate_at(None, None, start), Gate::Password);
        }
        for _ in 0..MOST_WRONG - 1 {
            assert_eq!(access.gate_at(Some(&wrong), None, start), Gate::Password);
        }
        // The right one in time forgives the others.
        assert_eq!(access.gate_at(Some(&right), None, start), Gate::Open);
        for _ in 0..MOST_WRONG {
            assert_eq!(access.gate_at(Some(&wrong), None, start), Gate::Password);
        }
        for given in [&wrong, &right] {
            assert_eq!(access.gate_at(Some(given), None, after(29)), Gate::Wait);
        }
        assert_eq!(access.gate_at(None, None, after(29)), Gate::Password);
        assert_eq!(access.gate_at(Some(&wrong), None, after(31)), Gate::Password);
        assert_eq!(access.gate_at(Some(&right), None, after(32)), Gate::Open);
    }

    #[test]
    fn only_by_an_address_or_a_name_of_the_house() {
        let access = Access::default();
        for home in [
            "10.1.0.181",
            "192.168.71.1:80",
            "meter.local",
            "Meter-5B46BC.local:8080",
            "meter",
            "meter.lan",
            "meter.home.arpa.",
            "localhost:8080",
            "[fe80::1]:80",
        ] {
            assert_eq!(access.gate(None, Some(home)), Gate::Open, "{home}");
        }
        for foreign in ["evil.example", "meter.local.evil.example", "10.1.0.181.evil.example:80", "a.box"] {
            assert_eq!(access.gate(None, Some(foreign)), Gate::Foreign, "{foreign}");
        }
        // Behind a name of one's own, the password protects.
        access.set(&protected());
        let right = basic("me", "long enough");
        assert_eq!(access.gate(Some(&right), Some("meter.example.org")), Gate::Open);
        assert_eq!(access.gate(None, Some("evil.example")), Gate::Password);
    }
}
