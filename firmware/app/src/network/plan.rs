//! What the Wi-Fi does next. The device only carries it out, so these rules are tested on a computer.
//!
//! The device must never stay out of reach while a network that it knows is there.

use std::time::Duration;

use super::wifi::{Known, WifiConfig};
use crate::Network;

/// How often a network that is lost, or was not there at start, is joined again. After a power cut, the
/// router can take longer to start than the device.
pub const JOIN_EVERY: Duration = Duration::from_secs(20);
/// The same while a phone is on the network of the device: trying can cut it off. But a phone that joins
/// it by itself must not keep the device away from the others.
pub const JOIN_SELDOM: Duration = Duration::from_secs(120);
/// After this time without the network joined, the device creates its own and looks for others.
pub const GIVE_UP: Duration = Duration::from_secs(120);
/// How long a network that just failed is left alone, once another one is joined.
pub const FORGIVE: Duration = Duration::from_secs(3600);
/// Only a restart is left after all this time without any network.
pub const SETUP_TIME: Duration = Duration::from_secs(1800);
/// How long the network of the device stays next to another one, for someone who could not get in.
pub const WELCOME: Duration = Duration::from_secs(600);
/// Nobody waits for an answer of the web interface.
pub const QUIET: Duration = Duration::from_secs(60);
/// A new fixed address is left if nobody opens the web interface within this time.
pub const TRIAL: Duration = Duration::from_secs(300);
/// Below this signal, in dBm, another access point of the same network is searched from time to time.
/// The search stops the network for two seconds.
pub const WEAK: i8 = -72;
/// How much stronger it must be to change.
pub const BETTER: i8 = 8;
pub const SEARCH_EVERY: Duration = Duration::from_secs(600);
/// How often the router is asked for a sign of life, and how often once it was silent.
pub const PING_EVERY: Duration = Duration::from_secs(60);
pub const PING_AGAIN: Duration = Duration::from_secs(10);
/// Silences in a row after which the network is joined again.
pub const SILENCES: u8 = 3;
/// If joining again that many times changes nothing, only a restart is left.
pub const ATTEMPTS: u8 = 3;

/// What the device sees when it looks after its network.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sight {
    /// The user wants no other network than the one of the device.
    pub alone: bool,
    /// The user gave at least one network.
    pub knows_some: bool,
    /// A network was joined, at start or since.
    pub joined: bool,
    /// The access point still holds the device.
    pub connected: bool,
    /// Since when it does not, if so.
    pub lost: Duration,
    /// The network of the device is there to help someone get in.
    pub welcome: bool,
    /// The network of the device is there.
    pub own: bool,
    /// Time since the web interface was last used.
    pub quiet: Duration,
    /// Time since the start.
    pub running: Duration,
    /// Time since the last search of access points.
    pub searched: Duration,
    /// Without a network joined: one accepted the device in the meantime, and gave it an address.
    pub reached: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Rest,
    /// The network was lost a moment ago: the same one, again.
    JoinAgain,
    /// It does not come back: the network of the device, next to the search of the others.
    MakeOwn,
    /// Nobody needs the network of the device any more: a restart removes it.
    EndWelcome,
    /// On a network that nobody chose: is one of the user there?
    LookForKnown,
    /// Is another access point stronger?
    Roam,
    /// Does data still go through?
    CheckLink,
    /// A restart joins the network that is there, or is all that is left.
    Restart {
        back: bool,
    },
    /// The next network that could work.
    TryNext,
}

/// What to do now. To be asked regularly.
pub fn step(sight: &Sight) -> Step {
    let Sight { quiet, .. } = *sight;
    if sight.alone {
        Step::Rest
    } else if sight.joined {
        if !sight.connected {
            if sight.lost < GIVE_UP { Step::JoinAgain } else { Step::MakeOwn }
        } else if sight.welcome {
            if quiet > QUIET && sight.running > WELCOME { Step::EndWelcome } else { Step::Rest }
        } else if sight.own {
            Step::LookForKnown
        } else if quiet > QUIET && sight.searched > SEARCH_EVERY {
            Step::Roam
        } else if quiet > PING_AGAIN {
            Step::CheckLink
        } else {
            Step::Rest
        }
    // Trying disturbs the network of the device: not while someone uses its pages.
    } else if quiet > JOIN_EVERY {
        if sight.reached || (quiet > SETUP_TIME && sight.knows_some) {
            Step::Restart { back: sight.reached }
        } else {
            Step::TryNext
        }
    } else {
        Step::Rest
    }
}

/// Whether a new fixed address is given up: nobody came to it.
pub fn leaves_trial(trial: bool, joined: bool, quiet: Duration) -> bool {
    trial && joined && quiet > TRIAL
}

/// How long to wait between two networks to try, with that many phones on the network of the device.
/// `None` on a new device with one: someone is choosing the network.
pub fn tries_every(guests: usize, knows_some: bool) -> Option<Duration> {
    match guests {
        0 => Some(JOIN_EVERY),
        _ if knows_some => Some(JOIN_SELDOM),
        _ => None,
    }
}

/// At start, the networks of the user to try after the preferred one, the best first.
pub fn others(config: &WifiConfig, seen: &[Network]) -> Vec<Known> {
    let first = config.known.first().map(|first| first.name.as_str());
    let mut others = config.candidates(seen);
    others.retain(|other| Some(other.name.as_str()) != first && config.knows(&other.name));
    others
}

/// Without a network, those to try in turn. An open network that led nowhere at start would only make the
/// device restart again and again.
pub fn to_try(config: &WifiConfig, seen: &[Network], failed: &[String]) -> Vec<Known> {
    let mut networks = config.candidates(seen);
    networks.retain(|network| config.knows(&network.name) || !failed.contains(&network.name));
    networks
}

/// The one of this turn.
pub fn of_turn(networks: &[Known], turn: usize) -> Option<&Known> {
    networks.get(turn % networks.len().max(1))
}

/// On a network that nobody chose: whether it is time to search for one of the user.
pub fn looks_for_known(knows_some: bool, quiet: Duration, searched: Duration) -> bool {
    knows_some && quiet >= QUIET && searched >= SEARCH_EVERY
}

/// The network of the user to go back to. One that failed at this start is left alone for an hour.
pub fn to_go_back_to<'a>(
    config: &'a WifiConfig,
    seen: &[Network],
    failed: &[String],
    running: Duration,
) -> Option<&'a Known> {
    let forgiven = running > FORGIVE;
    let there = |known: &&Known| seen.iter().any(|network| network.name == known.name);
    config.known.iter().filter(there).find(|known| forgiven || !failed.contains(&known.name))
}

/// What an open network that nobody chose turned out to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tried {
    /// It did not accept the device.
    Closed,
    /// No time server answers through it.
    Nowhere,
    Works,
}

/// What the search of an open network gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Open {
    /// The one that leads to the Internet: the device is on it.
    pub works: Option<String>,
    /// Those that led nowhere, to remember.
    pub nowhere: Vec<String>,
    /// Without one that works: the one that did before, to join again. Without the Internet for now, it is
    /// still the network of the house.
    pub house: Option<Known>,
}

/// Tries the networks without password that nobody chose, the most promising first, until one leads to the
/// Internet. `attempt` joins one and says what it is; it leaves one that does not work.
pub fn find_open<E>(
    config: &WifiConfig,
    seen: &[Network],
    mut attempt: impl FnMut(&Known) -> Result<Tried, E>,
) -> Result<Open, E> {
    let mut found = Open::default();
    for open in config.candidates(seen) {
        if config.knows(&open.name) {
            continue;
        }
        match attempt(&open)? {
            Tried::Closed => {}
            Tried::Works => {
                found.works = Some(open.name);
                found.house = None;
                break;
            }
            Tried::Nowhere if open.name == config.worked => found.house = Some(open),
            Tried::Nowhere => found.nowhere.push(open.name),
        }
    }
    Ok(found)
}

/// Whether to change to another access point of the same network, the strongest one having this signal.
pub fn roams(current: i8, best_other: i8) -> bool {
    is_weak(current) && best_other >= current.saturating_add(BETTER)
}

pub fn is_weak(signal: i8) -> bool {
    signal < WEAK
}

/// Whether data really goes through. The Wi-Fi can look connected and carry nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Link {
    /// Some routers never answer: their silence means nothing.
    answers: bool,
    silences: u8,
    attempts: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    Fine,
    /// It answers again, after some silences.
    Back,
    /// It never answered.
    Unknown,
    /// That many silences in a row.
    Silent(u8),
    /// Too many: the network has to be joined again.
    JoinAgain,
    /// That changed nothing: only a restart is left.
    Restart,
}

impl Link {
    /// How long to wait before asking the router again.
    pub fn every(&self) -> Duration {
        if self.silences > 0 { PING_AGAIN } else { PING_EVERY }
    }

    /// The router was asked for a sign of life.
    pub fn hear(&mut self, answered: bool) -> Beat {
        if answered {
            let back = self.silences > 0;
            *self = Self { answers: true, silences: 0, attempts: 0 };
            if back { Beat::Back } else { Beat::Fine }
        } else if !self.answers {
            Beat::Unknown
        } else {
            self.silences += 1;
            if self.silences < SILENCES {
                Beat::Silent(self.silences)
            } else if self.attempts == ATTEMPTS {
                Beat::Restart
            } else {
                self.silences = 0;
                self.attempts += 1;
                Beat::JoinAgain
            }
        }
    }
}

/// Whether the network is there but does not accept the device: `WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT`,
/// `AUTH_FAIL`, `HANDSHAKE_TIMEOUT`, and the two for another kind of security.
pub fn is_refusal(reason: u16) -> bool {
    matches!(reason, 15 | 202 | 204 | 210 | 211)
}

/// Why a network was not joined, from the reason that the Wi-Fi gives.
pub fn explain(reason: u16) -> String {
    match reason {
        0 => "no address after 15 seconds".into(),
        201 => "not found".into(),
        _ if is_refusal(reason) => format!("password refused ({reason})"),
        _ => format!("not joined ({reason})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn seen(name: &str, signal: i8, secured: bool) -> Network {
        Network { name: name.into(), signal, secured }
    }

    fn config(known: &[&str]) -> WifiConfig {
        let mut config = WifiConfig::default();
        for name in known.iter().rev() {
            config.choose(name, "a password");
        }
        config
    }

    fn names(networks: &[Known]) -> Vec<&str> {
        networks.iter().map(|known| known.name.as_str()).collect()
    }

    /// On its network, nobody at the pages for an hour.
    fn at_home() -> Sight {
        Sight {
            knows_some: true,
            joined: true,
            connected: true,
            quiet: seconds(3600),
            running: seconds(7200),
            searched: seconds(30),
            ..Sight::default()
        }
    }

    #[test]
    fn a_lost_network_is_joined_again_then_the_device_makes_its_own() {
        let lost = |after| step(&Sight { connected: false, lost: seconds(after), ..at_home() });
        assert_eq!(lost(0), Step::JoinAgain);
        assert_eq!(lost(119), Step::JoinAgain);
        assert_eq!(lost(120), Step::MakeOwn);
        // Even while someone uses the pages: they are out of reach anyway.
        assert_eq!(step(&Sight { connected: false, quiet: seconds(0), ..at_home() }), Step::JoinAgain);
    }

    #[test]
    fn without_a_network_the_others_are_tried_and_a_restart_joins_the_one_that_came() {
        let out = Sight { joined: false, connected: false, own: true, ..at_home() };
        let quiet = |quiet| step(&Sight { quiet: seconds(quiet), ..out });
        // Not while someone uses the pages on the network of the device.
        assert_eq!(quiet(20), Step::Rest);
        assert_eq!(quiet(21), Step::TryNext);
        assert_eq!(step(&Sight { reached: true, quiet: seconds(21), ..out }), Step::Restart { back: true });
        // Half an hour without anything: something may hang.
        assert_eq!(quiet(1800), Step::TryNext);
        assert_eq!(quiet(1801), Step::Restart { back: false });
        // A new device waits for someone as long as needed.
        assert_eq!(step(&Sight { knows_some: false, quiet: seconds(86400), ..out }), Step::TryNext);
    }

    #[test]
    fn alone_it_looks_for_nothing() {
        let alone = Sight { alone: true, joined: false, connected: false, own: true, ..at_home() };
        assert_eq!(step(&alone), Step::Rest);
        assert!(others(&WifiConfig { alone: true, ..config(&["home", "work"]) }, &[]).is_empty());
    }

    #[test]
    fn the_network_to_help_someone_in_leaves_after_ten_minutes() {
        let helping = |running, quiet| {
            step(&Sight {
                welcome: true,
                own: true,
                running: seconds(running),
                quiet: seconds(quiet),
                ..at_home()
            })
        };
        assert_eq!(helping(600, 3600), Step::Rest);
        assert_eq!(helping(601, 3600), Step::EndWelcome);
        // Not under the feet of someone who uses it.
        assert_eq!(helping(3600, 60), Step::Rest);
        assert_eq!(helping(3600, 61), Step::EndWelcome);
    }

    #[test]
    fn at_home_it_checks_the_link_and_looks_for_a_better_access_point() {
        assert_eq!(step(&at_home()), Step::CheckLink);
        assert_eq!(step(&Sight { searched: seconds(601), ..at_home() }), Step::Roam);
        // The search stops the network for two seconds: not while someone uses the pages.
        assert_eq!(step(&Sight { searched: seconds(601), quiet: seconds(60), ..at_home() }), Step::CheckLink);
        assert_eq!(step(&Sight { quiet: seconds(10), ..at_home() }), Step::Rest);
        assert!(roams(-73, -65));
        assert!(!roams(-73, -66));
        assert!(!roams(-72, -40));
        assert!(!roams(-90, i8::MIN));
        assert!(roams(i8::MIN, -100));
    }

    #[test]
    fn on_a_network_that_nobody_chose_it_goes_back_to_one_of_the_user() {
        assert_eq!(step(&Sight { own: true, ..at_home() }), Step::LookForKnown);
        assert!(looks_for_known(true, seconds(60), seconds(600)));
        assert!(!looks_for_known(true, seconds(59), seconds(600)));
        assert!(!looks_for_known(true, seconds(60), seconds(599)));
        assert!(!looks_for_known(false, seconds(3600), seconds(3600)));

        let config = config(&["home", "work"]);
        let around = [seen("café", -40, false), seen("work", -70, true)];
        let back = |failed: &[&str], running| {
            let failed: Vec<String> = failed.iter().map(ToString::to_string).collect();
            to_go_back_to(&config, &around, &failed, seconds(running)).map(|known| known.name.as_str())
        };
        assert_eq!(back(&[], 100), Some("work"));
        // It refused the device at this start: restarting for it would go round in circles.
        assert_eq!(back(&["work"], 3600), None);
        assert_eq!(back(&["work"], 3601), Some("work"));
        assert_eq!(to_go_back_to(&config, &[seen("café", -40, false)], &[], seconds(100)), None);
    }

    #[test]
    fn the_preferred_network_first_then_the_others_that_are_there() {
        let config = config(&["home", "work", "hidden", "far"]);
        let around = [seen("far", -85, true), seen("work", -60, true), seen("home", -50, true)];
        // Those in reach, then the weak ones, then those that are not seen: they may be hidden.
        assert_eq!(names(&others(&config, &around)), ["work", "far", "hidden"]);
        // Never an open one in between, even if the user accepts them.
        let open = WifiConfig { open: true, ..config };
        assert_eq!(
            names(&others(&open, &[seen("café", -30, false), seen("work", -60, true)])),
            ["work", "hidden", "far"]
        );
    }

    #[test]
    fn each_network_has_its_turn() {
        let config = config(&["home", "work"]);
        let around = [seen("work", -60, true), seen("home", -50, true)];
        let networks = to_try(&config, &around, &[]);
        let turns: Vec<_> =
            (0..5).filter_map(|turn| of_turn(&networks, turn)).map(|known| known.name.as_str()).collect();
        assert_eq!(turns, ["home", "work", "home", "work", "home"]);
        assert_eq!(of_turn(&[], 3), None);
        // One that refused the device is still tried: the password may be right, and the router wrong.
        let failed = ["home".to_string()];
        assert_eq!(names(&to_try(&config, &around, &failed)), ["home", "work"]);
    }

    #[test]
    fn an_open_network_only_on_a_new_device_or_if_asked() {
        let around = [seen("café", -40, false), seen("home", -50, true), seen("neighbour", -60, true)];
        assert_eq!(names(&to_try(&WifiConfig::default(), &around, &[])), ["café"]);
        assert_eq!(names(&to_try(&config(&["home"]), &around, &[])), ["home"]);
        let asked = WifiConfig { open: true, ..config(&["home"]) };
        assert_eq!(names(&to_try(&asked, &around, &[])), ["home", "café"]);
        // One that led nowhere at this start is left alone.
        assert_eq!(names(&to_try(&asked, &around, &["café".to_string()])), ["home"]);
    }

    #[test]
    fn someone_on_the_network_of_the_device_is_not_cut_off() {
        assert_eq!(tries_every(0, false), Some(seconds(20)));
        assert_eq!(tries_every(0, true), Some(seconds(20)));
        // A phone that joined it by itself must not keep the device away from its networks.
        assert_eq!(tries_every(1, true), Some(seconds(120)));
        // On a new device, someone is choosing the network.
        assert_eq!(tries_every(2, false), None);
    }

    #[test]
    fn a_new_device_takes_the_open_network_that_leads_to_the_internet() {
        let around = [
            seen("printer", -30, false),
            seen("home", -45, true),
            seen("hotel", -50, false),
            seen("guests", -70, false),
        ];
        let find = |config: &WifiConfig, works: &[&str], closed: &[&str]| {
            find_open(config, &around, |open| {
                Ok::<_, ()>(match open.name.as_str() {
                    name if closed.contains(&name) => Tried::Closed,
                    name if works.contains(&name) => Tried::Works,
                    _ => Tried::Nowhere,
                })
            })
            .unwrap()
        };

        // The strongest first, and never one with a password.
        let found = find(&WifiConfig::default(), &["guests"], &[]);
        assert_eq!(found.works.as_deref(), Some("guests"));
        assert_eq!(found.nowhere, ["printer", "hotel"]);
        assert_eq!(found.house, None);

        // It stops at the first one that works.
        let found = find(&WifiConfig::default(), &["hotel", "guests"], &["printer"]);
        assert_eq!(found, Open { works: Some("hotel".into()), ..Open::default() });

        // None works: nothing is joined.
        let found = find(&WifiConfig::default(), &[], &["hotel"]);
        assert_eq!(found, Open { nowhere: vec!["printer".into(), "guests".into()], ..Open::default() });

        // The one that worked before comes first, and is kept during a failure of the Internet.
        let before =
            WifiConfig { worked: "guests".into(), nowhere: vec!["printer".into()], ..WifiConfig::default() };
        let found = find(&before, &[], &[]);
        assert_eq!(found.house.map(|house| house.name).as_deref(), Some("guests"));
        assert_eq!(found.nowhere, ["hotel", "printer"]);
        let found = find(&before, &["hotel"], &[]);
        assert_eq!(found, Open { works: Some("hotel".into()), ..Open::default() });

        // With a network of the user, only if asked, and never that one.
        let chosen = WifiConfig { open: true, ..config(&["hotel"]) };
        let found = find(&chosen, &["hotel", "guests"], &[]);
        assert_eq!(found.works.as_deref(), Some("guests"));
        assert_eq!(found.nowhere, ["printer"]);
    }

    #[test]
    fn a_failure_of_the_attempt_stops_the_search() {
        let around = [seen("printer", -30, false), seen("hotel", -50, false)];
        let mut asked = 0;
        let found = find_open(&WifiConfig::default(), &around, |_| {
            asked += 1;
            Err::<Tried, _>("the Wi-Fi fails")
        });
        assert_eq!((found, asked), (Err("the Wi-Fi fails"), 1));
    }

    #[test]
    fn a_silent_router_is_joined_again_three_times_then_the_device_restarts() {
        let mut link = Link::default();
        // Some never answer: nothing is known.
        assert_eq!(link.hear(false), Beat::Unknown);
        assert_eq!(link.every(), seconds(60));
        assert_eq!(link.hear(true), Beat::Fine);
        for attempt in 0..3 {
            assert_eq!(link.hear(false), Beat::Silent(1), "attempt {attempt}");
            // Asked sooner once it was silent.
            assert_eq!(link.every(), seconds(10));
            assert_eq!(link.hear(false), Beat::Silent(2));
            assert_eq!(link.hear(false), Beat::JoinAgain);
            assert_eq!(link.every(), seconds(60));
        }
        assert_eq!(link.hear(false), Beat::Silent(1));
        assert_eq!(link.hear(false), Beat::Silent(2));
        assert_eq!(link.hear(false), Beat::Restart);

        // An answer forgets everything.
        let mut link = Link::default();
        link.hear(true);
        for _ in 0..3 {
            link.hear(false);
        }
        assert_eq!(link.hear(false), Beat::Silent(1));
        assert_eq!(link.hear(true), Beat::Back);
        assert_eq!(link.hear(true), Beat::Fine);
        for _ in 0..3 {
            assert_eq!(link.hear(false), Beat::Silent(1));
            assert_eq!(link.hear(false), Beat::Silent(2));
            assert_eq!(link.hear(false), Beat::JoinAgain);
        }
    }

    #[test]
    fn a_new_fixed_address_is_left_if_nobody_comes() {
        assert!(leaves_trial(true, true, seconds(301)));
        assert!(!leaves_trial(true, true, seconds(300)));
        // Without the network, nobody can come.
        assert!(!leaves_trial(true, false, seconds(3600)));
        assert!(!leaves_trial(false, true, seconds(3600)));
    }

    #[test]
    fn a_refused_password_is_told_apart() {
        for reason in [15, 202, 204, 210, 211] {
            assert!(is_refusal(reason));
            assert!(explain(reason).starts_with("password refused"));
        }
        assert!(!is_refusal(201));
        assert_eq!(explain(201), "not found");
        assert_eq!(explain(0), "no address after 15 seconds");
        assert_eq!(explain(8), "not joined (8)");
    }
}
