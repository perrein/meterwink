//! What Home Assistant needs to show the meter by itself, in one message for the MQTT server.

use serde_json::{Value, json};

use crate::board::pins::{PinConfig, Role};
use crate::config::{MAIN, ValueConfig};
use crate::mqtt::{Gone, Kind, Mqtt};
use crate::release::VERSION;
use crate::{Config, State};

/// The unit in which Home Assistant expects the flow or the power.
pub(crate) struct Rate {
    /// From one unit per minute.
    pub factor: f64,
    pub unit: String,
    class: Option<&'static str>,
}

impl Rate {
    pub fn of(unit: &str) -> Self {
        let (factor, name, class) = match unit {
            "m³" => (60.0, "m³/h", "volume_flow_rate"),
            "L" => (1.0, "L/min", "volume_flow_rate"),
            "gal" => (1.0, "gal/min", "volume_flow_rate"),
            "ft³" => (1.0, "ft³/min", "volume_flow_rate"),
            "Wh" => (60.0, "W", "power"),
            "kWh" => (60.0, "kW", "power"),
            "MWh" => (60.0, "MW", "power"),
            _ => return Self { factor: 60.0, unit: format!("{unit}/h"), class: None },
        };
        Self { factor, unit: name.into(), class: Some(class) }
    }
}

/// Home Assistant refuses a class with a unit it does not know.
fn device_class(kind: Kind, unit: &str) -> Option<&'static str> {
    match (kind, unit) {
        (Kind::Water, "m³" | "L" | "ft³" | "gal" | "CCF") => Some("water"),
        (Kind::Gas, "m³" | "L" | "ft³" | "CCF") => Some("gas"),
        (_, "Wh" | "kWh" | "MWh" | "MJ" | "GJ") if kind != Kind::Other => Some("energy"),
        _ => None,
    }
}

pub(crate) fn discovery_topic(mqtt: &Mqtt, id: &str) -> String {
    format!("{}/device/{id}/config", mqtt.discovery)
}

/// One message for the device and all its entities. Those with a class and no name get theirs
/// from Home Assistant, in the language of the user.
/// <https://www.home-assistant.io/integrations/mqtt/#device-discovery-payload>
pub(crate) fn discovery(config: &Config, state: &State, gone: Option<&Gone>) -> String {
    let mqtt = &config.mqtt;
    let diagnostic = |key: &str, name: Option<&str>, more: Value| {
        let common = json!({ "name": name, "entity_category": "diagnostic" });
        entity(state, MAIN, key, "sensor", [common, more])
    };
    let mut message = json!({
        "device": {
            "identifiers": [state.id],
            "name": capitalized(&config.name),
            "model": state.board,
            "sw_version": VERSION,
            "configuration_url": format!("http://{}", state.address),
        },
        "origin": { "name": "Meter reader", "sw_version": VERSION },
        // Those of the device are the same for all values.
        "state_topic": config.values.first().map(|value| mqtt.of(&value.id, "state")),
        "availability_topic": mqtt.at("status"),
        "qos": 1,
        "components": {
            "time": diagnostic("time", Some("Last reading"), json!({ "device_class": "timestamp" })),
            "signal": diagnostic("signal", None, json!({
                "device_class": "signal_strength", "unit_of_measurement": "dBm", "state_class": "measurement",
            })),
            "read": {
                "platform": "button",
                "unique_id": format!("{}_read", state.id),
                "name": "Read now",
                "icon": "mdi:camera",
                "command_topic": mqtt.at("read"),
            },
        },
    });
    let components = &mut message["components"];
    if state.temperature.is_some() {
        components["temperature"] = diagnostic(
            "temperature",
            Some("Temperature of the board"),
            json!({ "device_class": "temperature", "unit_of_measurement": "°C", "state_class": "measurement" }),
        );
    }
    for value in &config.values {
        for (key, entity) in value_entities(config, value, state) {
            components[component(&value.id, key)] = entity;
        }
    }
    for pin in config.pins.iter().filter(|pin| pin.role.is_shown()) {
        components[format!("pin_{}", pin.name)] = pin_entity(mqtt, pin, &state.id);
    }
    if let Some(gone) = gone {
        for pin in gone.pins.iter().filter(|pin| pin.role.is_shown()) {
            components[format!("pin_{}", pin.name)] = json!({ "platform": platform(pin.role) });
        }
        for id in &gone.values {
            for key in ["value", "rate", "problem", "status", "raw"] {
                let platform = if key == "problem" { "binary_sensor" } else { "sensor" };
                components[component(id, key)] = json!({ "platform": platform });
            }
        }
    }
    message.to_string()
}

fn component(id: &str, key: &str) -> String {
    if id == MAIN { key.into() } else { format!("{id}_{key}") }
}

fn entity(state: &State, id: &str, key: &str, platform: &str, more: [Value; 2]) -> Value {
    let mut entity = json!({
        "platform": platform,
        "unique_id": format!("{}_{}", state.id, component(id, key)),
        "value_template": format!("{{{{ value_json.{key} }}}}"),
    });
    if let Value::Object(entity) = &mut entity {
        for more in more {
            let Value::Object(more) = more else { continue };
            // `null` stands for an option that is left out.
            entity.extend(more.into_iter().filter(|(_, value)| !value.is_null()));
        }
    }
    entity
}

fn value_entities(config: &Config, value: &ValueConfig, state: &State) -> [(&'static str, Value); 5] {
    let class = device_class(value.kind, &value.unit);
    let rate = Rate::of(&value.unit);
    // Alone, they get their name from Home Assistant when it knows their class.
    let several = config.values.len() > 1;
    let name = |text: &str, known: bool| match (several, known) {
        (true, _) if text == "value" => Some(value.name.clone()),
        (true, _) => Some(format!("{} {text}", value.name)),
        (false, true) => None,
        (false, false) => Some(capitalized(text)),
    };
    let one = |key: &'static str, platform: &str, name: Option<String>, more: Value| {
        let common = json!({ "name": name, "state_topic": config.mqtt.of(&value.id, "state") });
        (key, entity(state, &value.id, key, platform, [common, more]))
    };
    let state = match value.kind {
        _ if !value.meter.allow_decrease => "total_increasing",
        // A pressure or a temperature, not a sum.
        Kind::Other => "measurement",
        _ => "total",
    };
    [
        one(
            "value",
            "sensor",
            name("value", class.is_some()),
            json!({
                "icon": "mdi:counter",
                "device_class": class,
                "unit_of_measurement": value.unit,
                "state_class": state,
            }),
        ),
        one(
            "rate",
            "sensor",
            name("rate", rate.class.is_some()),
            json!({
                "device_class": rate.class,
                "unit_of_measurement": rate.unit,
                "state_class": "measurement",
            }),
        ),
        one(
            "problem",
            "binary_sensor",
            name("problem", true),
            json!({
                "device_class": "problem",
                "value_template": "{{ 'OFF' if value_json.status == 'valid' else 'ON' }}",
            }),
        ),
        one(
            "status",
            "sensor",
            name("status", false),
            json!({
                "icon": "mdi:list-status", "entity_category": "diagnostic",
            }),
        ),
        one(
            "raw",
            "sensor",
            name("raw value", false),
            json!({
                "icon": "mdi:counter", "entity_category": "diagnostic",
            }),
        ),
    ]
}

fn platform(role: Role) -> &'static str {
    match role {
        Role::Switch => "switch",
        Role::Dimmer => "light",
        _ => "binary_sensor",
    }
}

fn pin_entity(mqtt: &Mqtt, pin: &PinConfig, id: &str) -> Value {
    let topic = mqtt.at(&format!("pin/{}", pin.name));
    let mut entity = json!({
        "platform": platform(pin.role),
        "unique_id": format!("{id}_pin_{}", pin.name),
        "name": capitalized(&pin.name.replace('-', " ")),
        "state_topic": topic,
    });
    if pin.role.is_controlled() {
        entity["command_topic"] = json!(format!("{topic}/set"));
    }
    if pin.role == Role::Dimmer {
        entity["state_value_template"] = json!("{{ 'ON' if value | int > 0 else 'OFF' }}");
        entity["brightness_state_topic"] = json!(topic);
        entity["brightness_command_topic"] = json!(format!("{topic}/set"));
        entity["brightness_scale"] = json!(100);
        // Turning it on only sends its brightness.
        entity["on_command_type"] = json!("brightness");
    }
    entity
}

/// `name` only has ASCII letters.
fn capitalized(name: &str) -> String {
    name[..1].to_uppercase() + &name[1..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_match_units() {
        assert_eq!(device_class(Kind::Gas, "m³"), Some("gas"));
        assert_eq!(device_class(Kind::Water, "kWh"), Some("energy"));
        assert_eq!(device_class(Kind::Water, "barrel"), None);
        assert_eq!(device_class(Kind::Other, "m³"), None);
    }
}
