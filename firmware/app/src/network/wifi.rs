//! Which Wi-Fi network to join, and what to do when none is there.

use serde::Serialize;
use serde_json::Value as Json;

use crate::Network;
use crate::checks::require;
use crate::fields::{self, Read, maybe, need};

/// How many networks are remembered, so that those of later, of another house or of a new router can be given
/// in advance. The last one is then forgotten.
pub(crate) const MOST: usize = 10;
/// How many open networks that led nowhere are remembered.
const MOST_NOWHERE: usize = 5;
/// Below this signal, in dBm, a network is only used if no other is there.
const USABLE: i8 = -80;

/// What the user chose. It is stored apart from the other settings, and never leaves the device.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct WifiConfig {
    /// The networks to join, the preferred one first.
    pub known: Vec<Known>,
    /// Works for good without any of them, with only the network of the device.
    pub alone: bool,
    /// When none of them is there, joins a network without password that nobody chose.
    pub open: bool,
    /// The last one of these that led to the Internet. It is tried before the others.
    pub worked: String,
    /// Those that led nowhere, such as one of a device waiting for its settings. They are tried last.
    pub nowhere: Vec<String>,
    /// Of the network of the device. It has none when this is empty.
    pub password: String,
    /// One of the networks of the user was joined once: since then, the device has an owner to protect.
    pub settled: bool,
}

impl Read for WifiConfig {
    fn read(json: &Json) -> Result<Self, String> {
        json.as_object().ok_or(": must be an object")?;
        // Other fields are left out without a word: losing the networks would be worse.
        Ok(Self {
            known: maybe(json, "known")?,
            alone: maybe(json, "alone")?,
            open: maybe(json, "open")?,
            worked: maybe(json, "worked")?,
            nowhere: maybe(json, "nowhere")?,
            password: maybe(json, "password")?,
            settled: maybe(json, "settled")?,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Known {
    pub name: String,
    pub password: String,
    /// Given while the settings were locked: maybe by someone else, who was near the device. On such a network,
    /// they stay locked.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unproven: bool,
}

impl Read for Known {
    fn read(json: &Json) -> Result<Self, String> {
        Ok(Self {
            name: need(json, "name")?,
            password: maybe(json, "password")?,
            unproven: maybe(json, "unproven")?,
        })
    }
}

/// How it goes.
#[derive(Clone, Debug, Default, Serialize)]
pub struct WifiState {
    /// Whether the user wants no other network than the one of the device.
    pub alone: bool,
    /// Whether the network of the device is there.
    pub own: bool,
    /// Whether the user chose the network joined.
    pub chosen: bool,
    /// Whether that was with the settings open: the device is then where its owner wants it.
    pub trusted: bool,
    /// Whether the network of the device is there because someone asked for it with the button.
    pub welcome: bool,
    /// The network that is there, but does not accept the password.
    pub refused: Option<String>,
    /// The networks without password that led nowhere.
    pub nowhere: Vec<String>,
    /// Whether this router does not bear a Wi-Fi that rests, so that it does not.
    pub restless: bool,
    /// How many times the network was lost within a day.
    pub losses: usize,
}

/// Limits of the Wi-Fi standard.
pub(crate) fn check_password(password: &str) -> Result<(), String> {
    require(matches!(password.len(), 0 | 8..=63), "password: wrong length")
}

impl WifiConfig {
    pub fn to_json(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|e| e.to_string())
    }

    pub fn from_json(text: &[u8]) -> Option<Self> {
        fields::parse(text).ok()
    }

    /// Prefers this network from now on. The others stay, in case it does not work.
    pub fn choose(&mut self, name: &str, password: &str) {
        self.known.retain(|known| known.name != name);
        self.known.insert(0, Known { name: name.into(), password: password.into(), unproven: false });
        self.known.truncate(MOST);
        self.nowhere.retain(|other| other != name);
        self.alone = false;
    }

    /// Keeps a network for later, after the others, without leaving the one in use. `false` without room for it.
    pub fn remember(&mut self, name: &str, password: &str) -> bool {
        if let Some(known) = self.known.iter_mut().find(|known| known.name == name) {
            known.password = password.into();
            known.unproven = false;
        } else if self.known.len() < MOST {
            self.known.push(Known { name: name.into(), password: password.into(), unproven: false });
        } else {
            return false;
        }
        self.nowhere.retain(|other| other != name);
        true
    }

    /// Remembers whether a network that nobody chose led to the Internet. Tells if this is new.
    pub fn note_open(&mut self, name: &str, works: bool) -> bool {
        let before = (self.worked.clone(), self.nowhere.clone());
        if works {
            self.worked = name.into();
            self.nowhere.retain(|other| other != name);
        } else if !self.nowhere.iter().any(|other| other == name) {
            self.nowhere.insert(0, name.into());
            self.nowhere.truncate(MOST_NOWHERE);
        }
        before != (self.worked.clone(), self.nowhere.clone())
    }

    /// Whether to join a network that nobody chose: always on a new device, to be found more easily.
    pub fn joins_open(&self) -> bool {
        !self.alone && (self.open || self.known.is_empty())
    }

    /// The networks to try, the best first, `seen` being those in reach.
    pub fn candidates(&self, seen: &[Network]) -> Vec<Known> {
        if self.alone {
            return Vec::new();
        }
        let signal = |known: &Known| {
            seen.iter().filter(|network| network.name == known.name).map(|network| network.signal).max()
        };
        let mut known = self.known.clone();
        // Those of the same rank stay in the order of the user. A hidden network is never seen.
        known.sort_by_key(|known| match signal(known) {
            Some(signal) if signal >= USABLE => 0,
            Some(_) => 1,
            None => 2,
        });
        if self.joins_open() {
            let mut open: Vec<_> = seen.iter().filter(|network| !network.secured).collect();
            open.retain(|network| !self.known.iter().any(|known| known.name == network.name));
            open.sort_by_key(|network| {
                let rank =
                    i8::from(self.nowhere.contains(&network.name)) - i8::from(self.worked == network.name);
                (rank, -i16::from(network.signal))
            });
            known.extend(open.iter().map(|network| Known { name: network.name.clone(), ..Known::default() }));
        }
        known
    }

    pub fn knows(&self, name: &str) -> bool {
        self.known.iter().any(|known| known.name == name)
    }

    /// Whether the user chose this network with the settings open.
    pub fn trusts(&self, name: &str) -> bool {
        self.known.iter().any(|known| known.name == name && !known.unproven)
    }

    /// Whether the user gave just this with the settings open. Hearing it again teaches nothing new: it must not
    /// bring a doubt, or the owner who chooses the network in use again would lock themselves out for good.
    pub fn is_sure(&self, name: &str, password: &str) -> bool {
        self.known.iter().any(|known| known.name == name && known.password == password && !known.unproven)
    }

    /// This network was given while the settings were locked.
    pub fn doubt(&mut self, name: &str) {
        self.known.iter_mut().filter(|known| known.name == name).for_each(|known| known.unproven = true);
    }

    /// Someone at the device itself says that all of them are right.
    pub fn prove(&mut self) {
        self.known.iter_mut().for_each(|known| known.unproven = false);
    }

    /// Whether only a network can be given, without a password for the pages: the device was on a network of
    /// its owner, and is not any more. Whoever reaches it now may just be near it. Before that, a password
    /// typed wrong at the first setup must not lock anyone out.
    pub fn locks(&self, state: &WifiState) -> bool {
        self.settled && !self.known.is_empty() && !self.alone && !state.welcome && !state.trusted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(name: &str, signal: i8, secured: bool) -> Network {
        Network { name: name.into(), signal, secured }
    }

    fn names(config: &WifiConfig, seen: &[Network]) -> Vec<String> {
        config.candidates(seen).into_iter().map(|known| known.name).collect()
    }

    #[test]
    fn a_new_network_does_not_replace_the_one_that_works() {
        let mut config = WifiConfig { alone: true, ..WifiConfig::default() };
        config.choose("old", "password");
        config.choose("new", "a mistake");
        assert!(!config.alone);
        assert_eq!(names(&config, &[seen("old", -50, true), seen("new", -60, true)]), ["new", "old"]);
        config.choose("new", "corrected");
        assert_eq!(config.known.len(), 2);
        assert_eq!(config.known[0].password, "corrected");
        for i in 0..20 {
            config.choose(&i.to_string(), "");
        }
        assert_eq!(config.known.len(), MOST);
    }

    #[test]
    fn networks_for_later_wait_behind_the_others() {
        let mut config = WifiConfig::default();
        config.choose("home", "password");
        assert!(config.remember("new router", "its password"));
        assert!(config.remember("new router", "corrected"));
        let known = |config: &WifiConfig| config.known.iter().map(|k| k.name.clone()).collect::<Vec<_>>();
        assert_eq!(known(&config), ["home", "new router"]);
        assert_eq!(config.known[1].password, "corrected");
        // The day the router is replaced, the new one is the only one there.
        assert_eq!(names(&config, &[seen("new router", -60, true)]), ["new router", "home"]);
        for i in 2..MOST {
            assert!(config.remember(&i.to_string(), ""));
        }
        assert!(!config.remember("one too many", ""));
        assert!(config.remember("home", "changed"));
        assert_eq!(config.known.len(), MOST);
    }

    #[test]
    fn the_best_network_in_reach_comes_first() {
        let mut config = WifiConfig::default();
        for name in ["hidden", "far", "second", "first"] {
            config.choose(name, "password");
        }
        let around = [
            seen("far", -88, true),
            seen("second", -40, true),
            seen("first", -70, true),
            seen("cafe", -30, false),
        ];
        assert_eq!(names(&config, &around), ["first", "second", "far", "hidden"]);
        config.open = true;
        assert_eq!(names(&config, &around), ["first", "second", "far", "hidden", "cafe"]);
        // The preferred one is too weak.
        assert_eq!(names(&config, &[seen("first", -85, true), seen("second", -60, true)])[0], "second");
    }

    #[test]
    fn open_networks_that_lead_nowhere_come_last() {
        let around = [seen("solar", -30, false), seen("cafe", -60, false), seen("guests", -70, false)];
        let mut config = WifiConfig { open: true, ..WifiConfig::default() };
        assert_eq!(names(&config, &around), ["solar", "cafe", "guests"]);
        assert!(config.note_open("solar", false));
        // The flash is only written when something changed.
        assert!(!config.note_open("solar", false));
        assert_eq!(names(&config, &around), ["cafe", "guests", "solar"]);
        assert!(config.note_open("guests", true));
        assert!(!config.note_open("guests", true));
        assert_eq!(names(&config, &around), ["guests", "cafe", "solar"]);
        // It works after all, or the user wants it anyway.
        assert!(config.note_open("solar", true));
        assert!(config.nowhere.is_empty());
        config.note_open("cafe", false);
        config.choose("cafe", "");
        assert!(config.nowhere.is_empty());
        for i in 0..10 {
            config.note_open(&i.to_string(), false);
        }
        assert_eq!(config.nowhere.len(), MOST_NOWHERE);
    }

    #[test]
    fn only_a_new_device_joins_an_open_network_by_itself() {
        let around = [seen("cafe", -70, false), seen("home", -40, true), seen("station", -50, false)];
        let mut config = WifiConfig::default();
        assert_eq!(names(&config, &around), ["station", "cafe"]);
        config.choose("home", "password");
        assert_eq!(names(&config, &around), ["home"]);
        config.alone = true;
        config.open = true;
        assert!(names(&config, &around).is_empty());
    }
}
