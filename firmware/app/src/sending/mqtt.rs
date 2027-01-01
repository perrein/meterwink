//! What is sent to an MQTT server, and what it asks for.
//!
//! Three topics: `<topic>/status` (`online` or `offline`), `<topic>/state` (the last reading, in
//! JSON), and the announcement for Home Assistant. Two are listened to: `<topic>/read` reads the
//! meter now, `<topic>/set_value` corrects its value.
//!
//! These are of the first value of the meter. The others add their `id`: `<topic>/<id>/state` and
//! `<topic>/<id>/set_value`.
//!
//! Each pin has `<topic>/pin/<name>` with its state, and the outputs `<topic>/pin/<name>/set`.

use serde::Serialize;
use serde_json::{Value, json};

use crate::app::Last;
use crate::board::pins::{self, PinConfig, Role};
use crate::checks::{decimal, require};
use crate::config::{MAIN, ValueConfig};
use crate::fields::{fields, words};
use crate::sending::home_assistant::{Rate, discovery, discovery_topic};
use crate::time::iso;
use crate::{Config, State, Trust};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mqtt {
    pub enabled: bool,
    /// Name or address, with the port if it is not the usual one.
    pub server: String,
    /// With TLS. The port is then 8883 if there is none.
    pub encrypted: bool,
    /// Certificate that signs the one of the server, in PEM. Empty for the public ones.
    pub authority: String,
    /// Shows to the server who the device is, in PEM. Most servers do not ask for it.
    pub certificate: String,
    /// Private key of this certificate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate_key: Option<String>,
    pub user: String,
    /// Never given back by the API. When it is missing, the one stored is kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Start of all topics.
    pub topic: String,
    /// Announces the meter to Home Assistant.
    pub home_assistant: bool,
    /// Where Home Assistant listens to the announcements.
    pub discovery: String,
}

fields!(Mqtt {
    enabled,
    server,
    encrypted,
    authority,
    certificate,
    certificate_key,
    user,
    password,
    topic,
    home_assistant,
    discovery
});

/// What the meter counts. The unit is not enough: water and gas are both in m³.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Water,
    Gas,
    Energy,
    Other,
}

words!(Kind { "water" => Water, "gas" => Gas, "energy" => Energy, "other" => Other });

impl Default for Mqtt {
    fn default() -> Self {
        Self {
            enabled: false,
            server: String::new(),
            encrypted: false,
            authority: String::new(),
            certificate: String::new(),
            certificate_key: None,
            user: String::new(),
            password: None,
            topic: "meter".into(),
            home_assistant: true,
            discovery: "homeassistant".into(),
        }
    }
}

impl Mqtt {
    /// Name and port of the server.
    fn address(&self) -> Option<(&str, u16)> {
        let (host, port) = match self.server.split_once(':') {
            Some((host, port)) => (host, port.parse().ok().filter(|port| *port > 0)?),
            None => (self.server.as_str(), if self.encrypted { 8883 } else { 1883 }),
        };
        let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
        (!host.is_empty() && host.len() <= 253 && host.chars().all(valid)).then_some((host, port))
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        let unused = self.server.is_empty() && !self.enabled;
        require(unused || self.address().is_some(), "mqtt.server: a name or an address, and maybe a port")?;
        for (name, topic) in [("topic", &self.topic), ("discovery", &self.discovery)] {
            let valid = !topic.contains(['+', '#']) && !topic.chars().any(char::is_control);
            let parts = topic.split('/').all(|part| !part.is_empty());
            let valid = valid && parts && topic.len() <= 64;
            require(valid, &format!("mqtt.{name}: empty part, + or #, or too long"))?;
        }
        let password = self.password.as_deref().unwrap_or_default();
        let clean = |text: &str| text.len() <= 128 && !text.contains('\0');
        require(clean(&self.user) && clean(password), "mqtt.user or mqtt.password: too long")?;
        self.trust().check("mqtt")
    }

    fn trust(&self) -> Trust {
        Trust::new(&self.authority, &self.certificate, self.certificate_key.as_deref())
    }

    pub(crate) fn at(&self, name: &str) -> String {
        format!("{}/{name}", self.topic)
    }

    /// A topic of one of the values.
    pub(crate) fn of(&self, id: &str, name: &str) -> String {
        if id == MAIN { self.at(name) } else { self.at(&format!("{id}/{name}")) }
    }
}

/// All messages are sent with quality of service 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub topic: String,
    pub payload: String,
    /// Kept by the server for those who come later.
    pub retain: bool,
}

/// How to connect to the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    /// `mqtt://name:port`, or `mqtts://` with TLS.
    pub url: String,
    pub trust: Trust,
    pub client: String,
    pub user: String,
    pub password: String,
    /// Sent by the server when the device disappears.
    pub will: Message,
    pub topics: [String; 4],
}

/// How the connection is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Link {
    Off,
    Connecting,
    Connected,
    /// Wrong user or password.
    Refused,
    Unreachable,
}

/// What happens on the connection. The board connects again by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Connected,
    Disconnected,
    /// Wrong user or password.
    Refused,
    Unreachable,
    Received {
        topic: String,
        payload: String,
    },
}

impl Event {
    /// For the log, where the pages look for these words.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Connected => "Connected",
            Self::Disconnected => "Disconnected",
            Self::Refused => "Refused",
            Self::Unreachable => "Unreachable",
            Self::Received { .. } => "Received",
        }
    }
}

/// What a message received asks for.
#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Read,
    SetValue { id: String, value: f64 },
    SetPin { name: String, level: u8 },
}

fn retained(topic: String, payload: impl Into<String>) -> Message {
    Message { topic, payload: payload.into(), retain: true }
}

pub(crate) fn connection(mqtt: &Mqtt, id: &str) -> Option<Connection> {
    let (host, port) = mqtt.address().filter(|_| mqtt.enabled)?;
    Some(Connection {
        url: format!("{}://{host}:{port}", if mqtt.encrypted { "mqtts" } else { "mqtt" }),
        trust: mqtt.trust(),
        client: id.into(),
        user: mqtt.user.clone(),
        password: mqtt.password.clone().unwrap_or_default(),
        will: retained(mqtt.at("status"), "offline"),
        topics: ["read", "set_value", "+/set_value", "pin/+/set"].map(|name| mqtt.at(name)),
    })
}

pub(crate) fn command(mqtt: &Mqtt, topic: &str, payload: &str) -> Option<Command> {
    let name = topic.strip_prefix(&mqtt.topic)?.strip_prefix('/')?;
    if name == "read" {
        Some(Command::Read)
    } else if let Some(pin) = name.strip_prefix("pin/") {
        let name = pin.strip_suffix("/set")?.into();
        pins::level(payload).map(|level| Command::SetPin { name, level })
    } else {
        let id = if name == "set_value" { MAIN } else { name.strip_suffix("/set_value")? };
        let value = decimal(payload.trim()).filter(|value| value.is_finite() && *value >= 0.0)?;
        Some(Command::SetValue { id: id.into(), value })
    }
}

/// What leaves with a change of the settings.
pub(crate) struct Gone {
    pub pins: Vec<PinConfig>,
    /// Their `id`.
    pub values: Vec<String>,
}

/// The state of a pin.
pub(crate) fn pin(mqtt: &Mqtt, pin: &PinConfig, level: u8) -> Message {
    let payload = match pin.role {
        Role::Dimmer => level.to_string(),
        _ => if level > 0 { "ON" } else { "OFF" }.into(),
    };
    retained(mqtt.at(&format!("pin/{}", pin.name)), payload)
}

/// Empties the topics of what is gone, and removes it from Home Assistant: it must be announced once
/// more, without any detail.
pub(crate) fn forget(config: &Config, state: &State, gone: &Gone) -> Vec<Message> {
    let mut messages = empty(&config.mqtt, &gone.pins, gone.values.iter().map(String::as_str));
    if config.mqtt.home_assistant && !messages.is_empty() {
        messages
            .push(retained(discovery_topic(&config.mqtt, &state.id), discovery(config, state, Some(gone))));
    }
    messages
}

/// Leaves nothing in the topics of these pins and values.
fn empty<'a>(mqtt: &Mqtt, pins: &[PinConfig], ids: impl Iterator<Item = &'a str>) -> Vec<Message> {
    let pins = pins.iter().filter(|pin| pin.role.is_shown());
    let pins = pins.map(|pin| retained(mqtt.at(&format!("pin/{}", pin.name)), ""));
    ids.map(|id| retained(mqtt.of(id, "state"), "")).chain(pins).collect()
}

/// Once connected, and again when the settings change.
pub(crate) fn hello(config: &Config, state: &State) -> [Message; 2] {
    let home = config.mqtt.home_assistant;
    let announcement = if home { discovery(config, state, None) } else { String::new() };
    [
        retained(discovery_topic(&config.mqtt, &state.id), announcement),
        retained(config.mqtt.at("status"), "online"),
    ]
}

/// Before leaving a server: nothing outdated stays there. `forget` also removes the device from
/// Home Assistant.
pub(crate) fn goodbye(old: &Config, id: &str, forget: bool) -> Vec<Message> {
    let mqtt = &old.mqtt;
    let mut messages = empty(mqtt, &old.pins, old.values.iter().map(|value| value.id.as_str()));
    messages.push(retained(mqtt.at("status"), "offline"));
    if forget {
        messages.push(retained(discovery_topic(mqtt, id), ""));
        messages.push(retained(mqtt.at("status"), ""));
    }
    messages
}

/// Of one of the values.
pub(crate) fn reading(config: &Config, last: &Last, state: &State) -> Option<Message> {
    let value = config.value(&last.id)?;
    let payload = describe(config, value, last, state).to_string();
    Some(retained(config.mqtt.of(&value.id, "state"), payload))
}

/// All of them, for other services.
pub(crate) fn readings(config: &Config, readings: &[Last], state: &State) -> String {
    let one = |last: &Last| Some(describe(config, config.value(&last.id)?, last, state));
    Value::Array(readings.iter().filter_map(one).collect()).to_string()
}

fn describe(config: &Config, value: &ValueConfig, last: &Last, state: &State) -> Value {
    // Subtractions leave digits such as 0.0060000000000172.
    let round = |value: f64| (value * 1e6).round() / 1e6;
    let rate = Rate::of(&value.unit);
    json!({
        "name": config.name,
        "id": value.id,
        "label": value.name,
        "value": last.value.as_deref().and_then(decimal),
        "unit": value.unit,
        "status": last.status,
        "raw": last.raw,
        "unread": last.unread(),
        "change": round(last.change),
        "rate": round(last.rate_per_minute * rate.factor),
        "rate_unit": rate.unit,
        "time": last.time.map(iso),
        "signal": state.network.as_ref().map(|network| network.signal),
        "temperature": state.temperature,
        "uptime": state.uptime,
        "free_memory": state.free_memory,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_and_topics() {
        let with = |server: &str, topic: &str| Mqtt {
            enabled: true,
            server: server.into(),
            topic: topic.into(),
            ..Mqtt::default()
        };
        for (server, url) in [("10.0.0.2", "mqtt://10.0.0.2:1883"), ("ha.local:1884", "mqtt://ha.local:1884")]
        {
            assert_eq!(connection(&with(server, "meter"), "id").map(|c| c.url).as_deref(), Some(url));
        }
        for server in ["", "mqtt://ha", "ha:0", "ha:x", "ha:1:2", "a b", "user@ha"] {
            assert!(with(server, "meter").check().is_err(), "{server}");
        }
        let encrypted = Mqtt { encrypted: true, ..with("ha", "meter") };
        assert_eq!(connection(&encrypted, "id").map(|c| c.url).as_deref(), Some("mqtts://ha:8883"));
        for (topic, valid) in
            [("home/water", true), ("", false), ("/a", false), ("a/", false), ("a/#", false)]
        {
            assert_eq!(with("ha", topic).check().is_ok(), valid, "{topic}");
        }
        assert!(Mqtt::default().check().is_ok());
    }

    #[test]
    fn commands() {
        let mqtt = Mqtt::default();
        let set = |id: &str| Command::SetValue { id: id.into(), value: 12.5 };
        assert_eq!(command(&mqtt, "meter/read", "PRESS"), Some(Command::Read));
        assert_eq!(command(&mqtt, "meter/set_value", " 12.5 "), Some(set("main")));
        assert_eq!(command(&mqtt, "meter/night/set_value", "12.5"), Some(set("night")));
        for payload in ["", "x", "-1", "NaN", "inf"] {
            assert_eq!(command(&mqtt, "meter/set_value", payload), None);
        }
        assert_eq!(command(&mqtt, "meter/state", ""), None);
        let pin = |level| Some(Command::SetPin { name: "relay".into(), level });
        for (payload, expected) in
            [("ON", pin(100)), ("OFF", pin(0)), ("42", pin(42)), ("101", None), ("on", None), ("", None)]
        {
            assert_eq!(command(&mqtt, "meter/pin/relay/set", payload), expected, "{payload}");
        }
        assert_eq!(command(&mqtt, "meter/pin/relay", "ON"), None);
    }
}
