//! What the Wi-Fi does next. The device only carries it out, so these rules are tested on a computer.
//!
//! The device must never stay out of reach while a network that it knows is there.

use std::time::Duration;

use super::wifi::{Known, WifiConfig};
use crate::Network;

/// How long to wait after each failure to join a network that was just lost, in seconds: most come back at once.
/// Then the last one again and again, as this only lasts until [`GIVE_UP`].
const WAITS: [u64; 3] = [0, 2, 5];
/// How long the router has to accept the device and to give it an address.
pub const PATIENCE: Duration = Duration::from_secs(15);
/// After this time without the network that was lost, the others of the user have their turn too.
pub const ALONE: Duration = Duration::from_secs(30);
/// How often a network that was not there at start is joined again. After a power cut, the router can take longer to
/// start than the device.
pub const JOIN_EVERY: Duration = Duration::from_secs(20);
/// The same while a phone is on the network of the device: trying can cut it off. But a phone that joins
/// it by itself must not keep the device away from the others.
pub const JOIN_SELDOM: Duration = Duration::from_secs(120);
/// After this time without the network joined, the device restarts: this also cures a Wi-Fi that hangs. If no network
/// is there then, it creates its own and goes on looking.
pub const GIVE_UP: Duration = Duration::from_secs(120);
/// How long a network that just failed is left alone, once another one is joined. Shorter when it was only not there.
pub const FORGIVE: Duration = Duration::from_secs(3600);
pub const RETURN: Duration = Duration::from_secs(300);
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
/// The same for a preferred network that never comes: less and less often, up to this.
pub const SEARCH_SELDOM: Duration = Duration::from_secs(3600);
/// Someone may still use the web interface.
pub const USED: Duration = Duration::from_secs(10);
/// How often the router is asked for a sign of life, how often once it was silent, and during the exam.
pub const PING_EVERY: Duration = Duration::from_secs(30);
pub const PING_AGAIN: Duration = Duration::from_secs(2);
const PING_EXAM: Duration = Duration::from_secs(1);
/// A router that never answered that many times is seldom asked again: each time, the device waits in vain.
const DEAF: u8 = 3;
const PING_SELDOM: Duration = Duration::from_secs(600);
/// Silences in a row after which the Wi-Fi stops resting, and after which the network is joined again.
const RESTLESS: u8 = 2;
pub const SILENCES: u8 = 4;
/// In an exam, how many times the router is asked, how many silences are too many while the Wi-Fi rests, and how many
/// still show that it works without the rest.
const QUESTIONS: u8 = 10;
const TOO_MANY: u8 = 3;
const FEW: u8 = 1;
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
    /// The user gave other networks, which this device can join without a restart.
    pub others: bool,
    /// The user prefers another network than the one joined.
    pub second: bool,
    /// How many times in a row the preferred one was searched, in vain.
    pub searches: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Rest,
    /// The network was lost a moment ago: the same one, again.
    JoinAgain,
    /// It is still not there: it and the others of the user, in turn.
    JoinOther,
    /// It does not come back, and someone uses the pages on the network of the device: no restart under their feet.
    MakeOwn,
    /// Nobody needs the network of the device any more: a restart removes it.
    EndWelcome,
    /// On a network that nobody chose: is one of the user there?
    LookForKnown,
    /// On a network of the user: is one there that they prefer?
    LookForPreferred,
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
            match sight.lost {
                lost if lost >= GIVE_UP && quiet > QUIET => Step::Restart { back: false },
                lost if lost >= GIVE_UP => Step::MakeOwn,
                lost if lost >= ALONE && sight.others => Step::JoinOther,
                _ => Step::JoinAgain,
            }
        } else if sight.welcome {
            if quiet > QUIET && sight.running > WELCOME { Step::EndWelcome } else { Step::Rest }
        } else if sight.own {
            Step::LookForKnown
        } else if sight.second && quiet > QUIET && sight.searched > search_every(sight.searches) {
            Step::LookForPreferred
        } else if !sight.second && quiet > QUIET && sight.searched > SEARCH_EVERY {
            Step::Roam
        } else if quiet > USED {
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

/// How long to wait between two searches of the preferred network.
fn search_every(searches: u32) -> Duration {
    (SEARCH_EVERY * searches.saturating_add(1)).min(SEARCH_SELDOM)
}

/// Whether to try again to join a network that was lost, after that many tries, the last one that long ago. `failed`:
/// the Wi-Fi said so, instead of still being busy with it.
pub fn joins_again(tries: usize, since: Duration, failed: bool) -> bool {
    let wait = Duration::from_secs(WAITS[tries.min(WAITS.len() - 1)]);
    tries == 0 || since >= PATIENCE || failed && since >= wait
}

/// The networks of the user to try in turn when the one in use is lost: those that are there, or only the lost one.
pub fn instead(config: &WifiConfig, seen: &[Network], lost: &str) -> Vec<Known> {
    let mut networks = config.candidates(seen);
    networks.retain(|known| {
        known.name == lost
            || config.knows(&known.name) && seen.iter().any(|network| network.name == known.name)
    });
    networks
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
    let mut others = config.candidates(seen);
    // The same name can be there twice, with another password.
    others.retain(|other| Some(other) != config.known.first() && config.knows(&other.name));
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

/// A network that could not be joined, or was lost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub name: String,
    /// Since the start.
    pub at: Duration,
    /// It was only not there: that can change soon.
    pub away: bool,
}

impl Failure {
    /// Replaces what was known about the same network.
    pub fn note(failures: &mut Vec<Self>, name: &str, at: Duration, away: bool) {
        failures.retain(|failure| failure.name != name);
        failures.push(Self { name: name.into(), at, away });
    }

    fn is_forgiven(&self, running: Duration) -> bool {
        running > self.at + if self.away { RETURN } else { FORGIVE }
    }
}

/// The network of the user to go back to, `current` being the one joined. One that failed is left alone for a while,
/// and the device never leaves one for another that the user likes less, or that is too weak.
pub fn to_go_back_to<'a>(
    config: &'a WifiConfig,
    seen: &[Network],
    failed: &[Failure],
    running: Duration,
    current: &str,
) -> Option<&'a Known> {
    let better = config.known.iter().take_while(|known| known.name != current);
    let is_second = config.knows(current);
    better
        .filter(|known| {
            let there =
                |network: &Network| network.name == known.name && (!is_second || !is_weak(network.signal));
            seen.iter().any(there)
        })
        .find(|known| failed.iter().all(|one| one.name != known.name || one.is_forgiven(running)))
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
///
/// It also tells whether the router bears a Wi-Fi that rests: by an exam soon after joining, then whenever a silence
/// ends as soon as the Wi-Fi does not rest.
#[derive(Clone, Copy, Debug, Default)]
pub struct Link {
    /// Some routers never answer: their silence means nothing.
    answers: bool,
    /// How many times it was asked without ever answering.
    unanswered: u8,
    silences: u8,
    attempts: u8,
    exam: Exam,
    /// The Wi-Fi must not rest for now, to see whether that changes something.
    awake: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Exam {
    #[default]
    ToDo,
    /// While the Wi-Fi rests, then the same without the rest if there were too many silences.
    Resting(Marks),
    Awake(Marks),
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Marks {
    asked: u8,
    silences: u8,
}

impl Marks {
    fn add(self, answered: bool) -> Self {
        Self { asked: self.asked + 1, silences: self.silences + u8::from(!answered) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    Fine,
    /// It answers again, after some silences.
    Back,
    /// The same, but only since the Wi-Fi does not rest.
    BackAwake,
    /// It never answered.
    Unknown,
    /// That many silences in a row.
    Silent(u8),
    /// The exam: this router does not bear a Wi-Fi that rests.
    Restless,
    /// Too many: the network has to be joined again.
    JoinAgain,
    /// That changed nothing: only a restart is left.
    Restart,
}

impl Link {
    /// How long to wait before asking the router again.
    pub fn every(&self) -> Duration {
        match self.exam {
            Exam::Resting(_) | Exam::Awake(_) => PING_EXAM,
            _ if self.silences > 0 => PING_AGAIN,
            _ if self.unanswered >= DEAF => PING_SELDOM,
            _ => PING_EVERY,
        }
    }

    /// About how many seconds the present silence lasts.
    pub fn silent_for(&self) -> u64 {
        PING_AGAIN.as_secs() * u64::from(self.silences) + 3 * u64::from(self.silences)
    }

    /// Whether the Wi-Fi must not rest for now.
    pub fn needs_awake(&self) -> bool {
        self.awake
    }

    /// Without an exam: what the router bears is known.
    pub fn trust(&mut self) {
        if self.exam == Exam::ToDo {
            self.exam = Exam::Done;
        }
    }

    /// The router was asked for a sign of life, with the Wi-Fi at rest or not.
    pub fn hear(&mut self, answered: bool, resting: bool) -> Beat {
        self.answers |= answered;
        if !self.answers {
            self.unanswered = self.unanswered.saturating_add(1);
            return Beat::Unknown;
        }
        match self.exam {
            Exam::ToDo if answered && resting => self.exam = Exam::Resting(Marks::default()),
            // A page was opened: another time.
            Exam::Resting(_) if !resting => self.exam = Exam::ToDo,
            Exam::Resting(marks) if resting => {
                let marks = marks.add(answered);
                if marks.silences == TOO_MANY {
                    self.exam = Exam::Awake(Marks::default());
                    self.awake = true;
                    return Beat::Silent(marks.silences);
                }
                self.exam = if marks.asked == QUESTIONS { Exam::Done } else { Exam::Resting(marks) };
            }
            Exam::Awake(marks) if !resting => {
                let marks = marks.add(answered);
                if marks.silences > FEW {
                    // The rest changes nothing.
                    (self.exam, self.awake) = (Exam::Done, false);
                } else if marks.asked == QUESTIONS {
                    *self = Self { answers: true, exam: Exam::Done, ..Self::default() };
                    return Beat::Restless;
                } else {
                    self.exam = Exam::Awake(marks);
                    return if answered { Beat::Fine } else { Beat::Silent(marks.silences) };
                }
            }
            _ => {}
        }
        if answered {
            let (silent, awake) = (self.silences > 0, self.awake);
            *self = Self { answers: true, exam: self.exam, ..Self::default() };
            return match (silent, awake) {
                (true, true) => Beat::BackAwake,
                (true, false) => Beat::Back,
                _ => Beat::Fine,
            };
        }
        self.silences = self.silences.saturating_add(1);
        if self.silences < SILENCES {
            // Leaves the rest first: it is the quickest remedy.
            self.awake |= resting && self.silences >= RESTLESS;
            Beat::Silent(self.silences)
        } else if self.attempts == ATTEMPTS {
            Beat::Restart
        } else {
            self.silences = 0;
            self.awake = false;
            self.attempts += 1;
            Beat::JoinAgain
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
    fn a_lost_network_is_joined_again_then_the_device_restarts() {
        let lost = |after| step(&Sight { connected: false, lost: seconds(after), ..at_home() });
        assert_eq!(lost(0), Step::JoinAgain);
        assert_eq!(lost(119), Step::JoinAgain);
        assert_eq!(lost(120), Step::Restart { back: false });
        // The others of the user do not wait that long.
        let lost = |after| step(&Sight { connected: false, others: true, lost: seconds(after), ..at_home() });
        assert_eq!(lost(29), Step::JoinAgain);
        assert_eq!(lost(30), Step::JoinOther);
        assert_eq!(lost(120), Step::Restart { back: false });
        // Even while someone uses the pages: they are out of reach anyway.
        assert_eq!(step(&Sight { connected: false, quiet: seconds(0), ..at_home() }), Step::JoinAgain);
        // Unless they are on the network of the device, which was still there: it stays.
        let used = Sight { connected: false, own: true, lost: seconds(120), quiet: seconds(60), ..at_home() };
        assert_eq!(step(&used), Step::MakeOwn);
    }

    #[test]
    fn a_lost_network_is_joined_at_once_then_less_and_less_often() {
        assert!(joins_again(0, seconds(0), false));
        // While the Wi-Fi is busy with it, it is left alone.
        assert!(!joins_again(1, seconds(14), false));
        assert!(joins_again(1, seconds(15), false));
        for (tries, wait) in [(1, 2), (2, 5), (3, 5), (30, 5)] {
            assert!(!joins_again(tries, seconds(wait - 1), true), "{tries}");
            assert!(joins_again(tries, seconds(wait), true), "{tries}");
        }

        let config = config(&["home", "work", "far"]);
        let around = [seen("café", -40, false), seen("work", -60, true)];
        assert_eq!(names(&instead(&config, &around, "home")), ["work", "home"]);
        assert_eq!(names(&instead(&config, &[], "work")), ["work"]);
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
        let around = [seen("café", -40, false), seen("work", -90, true)];
        let back = |failed: Option<(u64, bool)>, running| {
            let mut failures = Vec::new();
            if let Some((at, away)) = failed {
                Failure::note(&mut failures, "work", seconds(at), away);
            }
            to_go_back_to(&config, &around, &failures, seconds(running), "café")
                .map(|known| known.name.as_str())
        };
        assert_eq!(back(None, 100), Some("work"));
        // It refused the device: leaving for it would go round in circles.
        assert_eq!(back(Some((10, false)), 3610), None);
        assert_eq!(back(Some((10, false)), 3611), Some("work"));
        // It was only not there.
        assert_eq!(back(Some((10, true)), 310), None);
        assert_eq!(back(Some((10, true)), 311), Some("work"));
        assert_eq!(to_go_back_to(&config, &around[..1], &[], seconds(100), "café"), None);
    }

    #[test]
    fn on_its_second_network_it_goes_back_to_the_preferred_one() {
        let second = |searched, searches| {
            step(&Sight { second: true, searched: seconds(searched), searches, ..at_home() })
        };
        // The search stops the network for two seconds: less and less often.
        assert_eq!(second(600, 0), Step::CheckLink);
        assert_eq!(second(601, 0), Step::LookForPreferred);
        assert_eq!(second(1200, 1), Step::CheckLink);
        assert_eq!(second(1201, 1), Step::LookForPreferred);
        assert_eq!(second(3601, 100), Step::LookForPreferred);

        let config = config(&["home", "work", "far"]);
        let back = |around: &[Network], current| {
            to_go_back_to(&config, around, &[], seconds(700), current).map(|known| known.name.clone())
        };
        let around = [seen("far", -30, true), seen("home", -70, true)];
        assert_eq!(back(&around, "work").as_deref(), Some("home"));
        // Never for one that the user likes less, nor for one that hardly gets here.
        assert_eq!(back(&around[..1], "work"), None);
        assert_eq!(back(&[seen("home", -73, true)], "work"), None);
    }

    #[test]
    fn the_preferred_network_first_then_the_others_that_are_there() {
        let config = config(&["home", "work", "hidden", "far"]);
        let around = [seen("far", -85, true), seen("work", -60, true), seen("home", -50, true)];
        // Those in reach, then the weak ones, then those that are not seen: they may be hidden.
        assert_eq!(names(&others(&config, &around)), ["work", "far", "hidden"]);
        // Given while the settings were locked: the one of the owner first, then the same with its other password.
        let mut doubted = config.clone();
        doubted.suggest("home", "another password");
        let after = others(&doubted, &around);
        assert_eq!(names(&after), ["work", "home", "far", "hidden"]);
        assert_eq!(after[1].password, "another password");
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

    /// A link that passed its exam, or never had one.
    fn link() -> Link {
        let mut link = Link::default();
        link.trust();
        link
    }

    #[test]
    fn a_silent_router_is_joined_again_three_times_then_the_device_restarts() {
        let mut link = link();
        // Some never answer: nothing is known, and they are soon left alone.
        assert_eq!(link.hear(false, false), Beat::Unknown);
        assert_eq!(link.every(), seconds(30));
        assert_eq!(link.hear(false, false), Beat::Unknown);
        assert_eq!(link.every(), seconds(30));
        assert_eq!(link.hear(false, false), Beat::Unknown);
        assert_eq!(link.every(), seconds(600));
        assert_eq!(link.hear(true, false), Beat::Fine);
        assert_eq!(link.every(), seconds(30));
        for attempt in 0..3 {
            for silence in 1..4 {
                assert_eq!(link.hear(false, false), Beat::Silent(silence), "attempt {attempt}");
                // Asked sooner once it was silent.
                assert_eq!(link.every(), seconds(2));
            }
            assert_eq!(link.hear(false, false), Beat::JoinAgain);
            assert_eq!(link.every(), seconds(30));
        }
        for silence in 1..4 {
            assert_eq!(link.hear(false, false), Beat::Silent(silence));
        }
        assert_eq!(link.hear(false, false), Beat::Restart);
        // An answer forgets everything.
        assert_eq!(link.hear(true, false), Beat::Back);
        assert_eq!(link.hear(true, false), Beat::Fine);
        assert_eq!(link.hear(false, false), Beat::Silent(1));
    }

    #[test]
    fn a_silence_first_ends_the_rest() {
        let mut link = link();
        link.hear(true, true);
        assert_eq!(link.hear(false, true), Beat::Silent(1));
        assert!(!link.needs_awake());
        assert_eq!(link.hear(false, true), Beat::Silent(2));
        assert!(link.needs_awake());
        // That was it.
        assert_eq!(link.hear(true, false), Beat::BackAwake);
        assert!(!link.needs_awake());
        // Or not.
        for silence in 1..4 {
            assert_eq!(link.hear(false, silence < 3), Beat::Silent(silence));
        }
        assert_eq!(link.hear(false, false), Beat::JoinAgain);
        assert!(!link.needs_awake());
    }

    /// Goes through an exam with these numbers of silences, at rest then awake.
    fn examine(resting: usize, awake: usize) -> (Link, Vec<Beat>) {
        let mut link = Link::default();
        assert_eq!(link.hear(true, false), Beat::Fine);
        assert_eq!(link.hear(true, true), Beat::Fine);
        let (mut lost, mut beats) = ([resting, awake], Vec::new());
        while link.every() == PING_EXAM {
            let rests = !link.needs_awake();
            let left = &mut lost[usize::from(!rests)];
            // Every other one, until there are enough.
            let answered = *left == 0 || beats.len() % 2 == 0;
            *left -= usize::from(!answered);
            beats.push(link.hear(answered, rests));
        }
        (link, beats)
    }

    #[test]
    fn soon_after_joining_the_router_shows_whether_it_bears_the_rest() {
        for (resting, awake, restless) in
            [(0, 0, false), (2, 0, false), (3, 0, true), (3, 1, true), (3, 2, false), (5, 5, false)]
        {
            let (link, beats) = examine(resting, awake);
            assert_eq!(beats.contains(&Beat::Restless), restless, "{resting} {awake}");
            assert!(!link.needs_awake());
            // Only once.
            assert_eq!(link.exam, Exam::Done);
        }
        // Never for a router that never answers, nor while a page keeps the Wi-Fi awake.
        let mut link = Link::default();
        assert_eq!(link.hear(false, true), Beat::Unknown);
        assert_eq!(link.exam, Exam::ToDo);
        link.hear(true, false);
        assert_eq!(link.every(), PING_EVERY);
        link.hear(true, true);
        assert_eq!(link.every(), PING_EXAM);
        link.hear(true, false);
        assert_eq!((link.every(), link.exam), (PING_EVERY, Exam::ToDo));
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
