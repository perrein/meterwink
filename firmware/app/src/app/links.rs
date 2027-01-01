//! What goes out of the device and comes back: MQTT, the other services, the memory card, the pins.

use log::{debug, warn};
use serde_json::{Value, json};

use super::{App, Last};
use crate::board::pins::{PinConfig, Role};
use crate::mqtt::{self, Command, Event, Link, Message};
use crate::{Board, records::archive};

impl<B: Board> App<B> {
    pub(super) fn publish_readings(&mut self) {
        // Made-up values stay here, unless someone wants to see them there.
        if self.demo.as_ref().is_some_and(|demo| !demo.sent) {
            return;
        }
        let state = self.board.state();
        let message = |last: &Last| mqtt::reading(&self.config, last, &state);
        let messages: Vec<_> = self.last.iter().filter_map(message).collect();
        self.publish(&messages);
    }

    /// Puts the last reading on the memory card, if there is one.
    pub(super) fn keep(&mut self) {
        let Some(card) = self.board.card().filter(|card| card.ready) else { return };
        if self.config.archive.enabled() {
            let kept = archive::save(&card.folder, &self.config.archive, &self.last, &self.last_photo);
            if let Err(e) = &kept {
                warn!("memory card: {e}");
            }
            self.archive = kept.into();
        }
    }

    /// Sends the last reading to the database.
    pub(super) fn send_to_influx(&mut self) {
        // Made-up values stay here.
        if self.demo.is_some() {
            return;
        }
        let request = self.config.influx.request(&self.last);
        if let Some(Err(e)) = request.map(|request| self.board.request(request)) {
            self.influx = Err(e).into();
        }
    }

    /// Sends the last reading to the webhook.
    pub(super) fn send_to_webhook(&mut self) {
        if self.last.is_empty() || self.demo.is_some() {
            return;
        }
        let json = mqtt::readings(&self.config, &self.last, &self.board.state());
        for request in self.config.webhook.requests(&self.last, json, &self.last_photo) {
            if let Err(e) = self.board.request(request) {
                self.webhook = Err(e).into();
                return;
            }
        }
    }

    /// Uses the pins of the settings. Turns all outputs off.
    pub(super) fn apply_pins(&mut self) {
        self.failures = self.board.set_pins(&self.config.pins);
        for (number, e) in &self.failures {
            warn!("pin {number}: {e}");
        }
        let outputs = self.config.pins.iter().filter(|pin| pin.role.is_controlled());
        // The inputs come with their first state.
        self.levels = outputs.map(|pin| (pin.number, 0)).collect();
    }

    pub(super) fn level(&self, pin: u8) -> Option<u8> {
        self.levels.iter().find(|(number, _)| *number == pin).map(|(_, level)| *level)
    }

    pub(super) fn set_level(&mut self, pin: u8, level: u8) {
        self.levels.retain(|(number, _)| *number != pin);
        self.levels.push((pin, level));
    }

    /// `None` if there is no output with this name.
    pub(crate) fn set_pin(&mut self, name: &str, level: u8) -> Option<Result<(), String>> {
        let pin = self.config.pins.iter().find(|pin| pin.name == name && pin.role.is_controlled())?;
        let (number, level) = match pin.role {
            Role::Switch if level > 0 => (pin.number, 100),
            _ => (pin.number, level),
        };
        let result = self.board.write_pin(number, level);
        match &result {
            Ok(()) => self.set_level(number, level),
            Err(e) => warn!("pin {number}: {e}"),
        }
        // Also after a failure, to show that nothing changed.
        self.publish_pins(Some(number));
        self.tell_state();
        Some(result)
    }

    pub(crate) fn pin_states(&self) -> Vec<Value> {
        let state = |pin: &PinConfig| {
            let failure = self.failures.iter().find(|(number, _)| *number == pin.number).map(|(_, e)| e);
            let level = self.level(pin.number);
            json!({ "name": pin.name, "role": pin.role, "level": level, "failure": failure })
        };
        self.config.pins.iter().map(state).collect()
    }

    /// Sends the state of a pin, or of all.
    pub(super) fn publish_pins(&mut self, only: Option<u8>) {
        if self.link != Link::Connected {
            return;
        }
        let shown = |pin: &&PinConfig| pin.role.is_shown() && only.is_none_or(|only| only == pin.number);
        let level = |pin: &PinConfig| Some(mqtt::pin(&self.config.mqtt, pin, self.level(pin.number)?));
        let messages: Vec<_> = self.config.pins.iter().filter(shown).filter_map(level).collect();
        self.publish(&messages);
    }

    /// Connects to the MQTT server of the settings, if any.
    pub(super) fn connect(&mut self) {
        let state = self.board.state();
        let connection = mqtt::connection(&self.config.mqtt, &state.id).filter(|_| state.network.is_some());
        self.link = match (self.board.connect(connection.as_ref()), connection) {
            (Err(_), _) => Link::Unreachable,
            (Ok(()), Some(_)) => Link::Connecting,
            (Ok(()), None) => Link::Off,
        };
    }

    /// The network was missing when the settings were saved, or came since the start: the server waits for its turn.
    pub(super) fn connect_late(&mut self) {
        if self.link == Link::Off && self.config.mqtt.enabled && self.board.state().network.is_some() {
            self.connect();
        }
    }

    /// Without a connection the messages are lost: the state is sent again after connecting.
    pub(super) fn publish(&mut self, messages: &[Message]) {
        for message in messages {
            debug!("mqtt: {} = {}", message.topic, message.payload);
            let _ = self.board.publish(message);
        }
    }

    /// Sends all that the server should have.
    pub(super) fn announce(&mut self) {
        let state = self.board.state();
        self.publish(&mqtt::hello(&self.config, &state));
        self.publish_pins(None);
        self.publish_readings();
    }

    /// Returns whether it asks for a reading.
    pub(super) fn on_event(&mut self, event: Event) -> bool {
        match event {
            Event::Connected => {
                self.link = Link::Connected;
                self.announce();
            }
            // The reason of a failure comes before, and is more useful.
            Event::Disconnected if self.link == Link::Connected => self.link = Link::Connecting,
            Event::Disconnected => {}
            Event::Refused => self.link = Link::Refused,
            Event::Unreachable => self.link = Link::Unreachable,
            Event::Received { topic, payload } => {
                debug!("mqtt: received {topic} = {payload}");
                match mqtt::command(&self.config.mqtt, &topic, &payload) {
                    Some(Command::Read) => return true,
                    // The reading shows whether the correction is right.
                    Some(Command::SetValue { id, value }) => {
                        // A server that was told to retain it would give this old value again at each connection.
                        self.publish(&[Message { topic, payload: String::new(), retain: true }]);
                        return self.set_previous(&id, value).is_some();
                    }
                    Some(Command::SetPin { name, level }) => drop(self.set_pin(&name, level)),
                    None => {}
                }
            }
        }
        false
    }
}
