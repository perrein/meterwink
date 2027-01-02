//! Changes of the settings and of the models.

use log::{info, warn};

use super::reading::{Stored, meters};
use super::{App, CONFIG, HISTORY};
use crate::board::pins::{self, PinConfig};
use crate::checks::require;
use crate::mqtt::{self, Gone, Link};
use crate::services::{Delivery, basic};
use crate::{Board, Config, WifiConfig, journal, recognition::models};

impl<B: Board> App<B> {
    pub(crate) fn check_board(&self, config: &Config) -> Result<(), String> {
        pins::check_board(&config.pins, self.board.free_pins())?;
        let [digits, needles] = &self.models;
        require(digits.contains(&config.digit_model), "digit_model: unknown")?;
        let voting: Vec<_> = config.digit_models().collect();
        require(voting.iter().all(|name| digits.contains(name)), "other digit models: unknown")?;
        let twice = |(i, name)| voting[..i].contains(name);
        require(!voting.iter().enumerate().any(twice), "digit models: the same twice")?;
        require(needles.contains(&config.needle_model), "needle_model: unknown")
    }

    /// Erases the memory card. Takes some seconds.
    pub(crate) fn format_card(&mut self) -> Result<(), String> {
        self.show_meanwhile(false);
        let result = self.board.format_card();
        self.shown.clear();
        match &result {
            Ok(()) => info!("memory card formatted"),
            Err(e) => warn!("memory card: {e}"),
        }
        self.archive = Delivery::before(self.config.archive.enabled());
        self.tell_state();
        result
    }

    /// All that must not be read by others, also in the forms in which it is sent.
    pub(crate) fn secrets(&self) -> Vec<String> {
        let Config { mqtt, influx, webhook, access, .. } = &self.config;
        let wifi = self.board.wifi();
        let mut secrets: Vec<String> = [
            &mqtt.password,
            &mqtt.certificate_key,
            &influx.secret,
            &influx.certificate_key,
            &webhook.key,
            &webhook.password,
            &webhook.certificate_key,
            &access.password,
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
        secrets.extend(wifi.known.into_iter().map(|known| known.password));
        secrets.push(wifi.password);
        // A user and its password, as a browser or the device sends them.
        let sent = [
            (&access.user, &access.password),
            (&influx.user, &influx.secret),
            (&webhook.user, &webhook.password),
        ];
        for (user, password) in sent {
            if let Some(password) = password {
                secrets.push(basic(user, password).split_off("Basic ".len()));
            }
        }
        // Each line of a key: the lines are not always kept together.
        let lines: Vec<String> = secrets.iter().flat_map(|secret| secret.lines()).map(String::from).collect();
        secrets.extend(lines.into_iter().filter(|line| !line.starts_with("-----")));
        secrets
    }

    /// Without a restart, the network joined stays for now.
    pub(crate) fn set_wifi(&mut self, wifi: &WifiConfig, restart: bool) -> Result<(), String> {
        self.board.set_wifi(wifi)?;
        if restart {
            self.board.restart();
        }
        Ok(())
    }

    pub(crate) fn remove_model(&mut self, name: &str) -> Result<(), String> {
        self.board.remove(&models::file(name))?;
        self.models = models::names(&self.board);
        self.tell_state();
        Ok(())
    }

    /// `content` was checked.
    pub(crate) fn add_model(&mut self, name: &str, content: &[u8]) -> Result<(), String> {
        self.board.store(&models::file(name), content)?;
        self.models = models::names(&self.board);
        self.pipeline = None;
        self.tell_state();
        Ok(())
    }

    /// `config` was checked, and has its secrets.
    pub(crate) fn set_config(&mut self, config: Config) -> Result<(), String> {
        let json = serde_json::to_vec(&config).map_err(|e| e.to_string())?;
        self.board.store(CONFIG, &json)?;
        let previous = self.previous_values();
        let of = |id: &str| Stored::find(&previous, id);
        self.meters = meters(&config, of);
        let before = std::mem::replace(&mut self.config, config);
        self.forget_values(&before);
        self.pipeline = None;
        if let Some(example) = &mut self.example {
            example.forget();
        }
        self.schedule();
        self.access.set(&self.config.access);
        journal::set_detail(self.config.log);
        if (&self.config.name, &self.config.time_server) != (&before.name, &before.time_server) {
            self.board.identify(&self.config.name, &self.config.time_server);
        }
        if self.config.power != before.power {
            self.board.set_power(&self.config.power);
        }
        // Sending the last reading at once shows whether the settings work.
        if self.config.influx != before.influx {
            self.influx = Delivery::before(self.config.influx.enabled);
            self.send_to_influx();
        }
        if self.config.webhook != before.webhook {
            self.webhook = Delivery::before(self.config.webhook.enabled);
            self.send_to_webhook();
        }
        if self.config.archive != before.archive {
            self.archive = Delivery::before(self.config.archive.enabled());
        }
        if self.config.pins != before.pins {
            self.apply_pins();
        }
        let (old, new) = (&before.mqtt, &self.config.mqtt);
        let connected = self.link == Link::Connected;
        if new != old {
            let same = new.server == old.server && new.discovery == old.discovery;
            let forget = !new.enabled || !new.home_assistant || !same;
            if connected {
                let id = self.board.state().id;
                self.publish(&mqtt::goodbye(&before, &id, forget));
            }
            self.connect();
        } else if connected {
            let same = |a: &PinConfig, b: &PinConfig| a.name == b.name && a.role == b.role;
            let mut pins = before.pins;
            pins.retain(|old| !self.config.pins.iter().any(|new| same(new, old)));
            let values = before.values.into_iter().map(|value| value.id);
            let values = values.filter(|id| self.config.value(id).is_none()).collect();
            self.publish(&mqtt::forget(&self.config, &self.board.state(), &Gone { pins, values }));
            self.announce();
        }
        if let Some(live) = self.live() {
            live.send("config", "null");
        }
        self.tell_state();
        Ok(())
    }

    /// Drops what is known of the values that left the settings.
    fn forget_values(&mut self, before: &Config) {
        if before.values.iter().all(|value| self.config.value(&value.id).is_some()) {
            return;
        }
        self.last.retain(|last| self.config.value(&last.id).is_some());
        self.history.values.retain(|past| self.config.value(&past.id).is_some());
        // What stays in the flash is only useless.
        let _ = self.store_previous();
        let _ = self.board.store(HISTORY, &self.history.stored());
    }
}
