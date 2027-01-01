//! What the device learns from the troubles of its network: a list for the user, and which routers do not bear a
//! Wi-Fi that rests.
//!
//! A Wi-Fi that rests only listens at some of the calls of the router, which must keep the messages meanwhile. Some
//! routers lose them, or send the device away. Nothing tells that in advance, so it is judged from what happens.

use std::collections::VecDeque;

use log::info;
use serde::Serialize;

/// How many troubles are remembered.
const MOST: usize = 30;
/// How many routers are remembered.
const MOST_ROUTERS: usize = 10;
/// Two suspicious troubles within this time, in seconds, and the router is judged.
const WINDOW: u64 = 6 * 3600;
/// When the network takes longer to come back, in seconds, the router itself was away.
const SHORT: u64 = 40;
/// Below this signal, in dBm, a loss needs no other explanation.
const DECENT: i8 = -75;
const DAY: i64 = 86_400;
/// The first judgement is forgotten after these days, as the router may have a new firmware. Each other one of the
/// same router lasts longer, up to `LONGEST` times.
const DAYS: i64 = 7;
const LONGEST: u8 = 4;
/// Seconds between two times that this is stored: the flash wears out.
const STORE_EVERY: u64 = 600;

/// What went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// The router is not heard any more.
    Gone,
    /// The router sent the device away.
    Dismissed,
    /// The router does not accept the password any more.
    Refused,
    /// The device is still connected, but nothing goes through.
    Silent,
}

impl Cause {
    /// From the reason that the Wi-Fi gives. 0 without any.
    pub fn of(reason: u16) -> Self {
        match reason {
            // `BEACON_TIMEOUT`, `NO_AP_FOUND` and those for an access point that does not fit any more.
            200 | 201 | 212 => Self::Gone,
            _ if super::plan::is_refusal(reason) => Self::Refused,
            _ => Self::Dismissed,
        }
    }
}

/// How it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cure {
    /// The same network was joined again.
    Joined,
    /// The Wi-Fi stopped resting, and everything went through again.
    Awake,
    /// Another network of the user was joined.
    Other,
    Restart,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Trouble {
    /// Seconds since 1970, if the clock was set.
    pub time: Option<i64>,
    pub network: String,
    pub cause: Cause,
    /// The number that the Wi-Fi gives, for experts. 0 without any.
    pub reason: u16,
    /// In dBm, the last time that it was known.
    pub signal: i8,
    /// Whether the Wi-Fi was resting.
    pub resting: bool,
    /// How long it lasted. `None` when a restart without a clock ended it.
    pub seconds: Option<u64>,
    /// `None` while it lasts.
    pub cure: Option<Cure>,
}

/// Numbers on a line, then the name of a network, which may have spaces. JSON would take 8 KB more of the firmware, and
/// the ESP32-CAM has no room for it.
fn numbers<const N: usize>(line: &str, kind: &str) -> Option<([i64; N], String)> {
    let mut parts = line.strip_prefix(kind)?.splitn(N + 1, ' ');
    let mut numbers = [0; N];
    for number in &mut numbers {
        *number = parts.next()?.parse().ok()?;
    }
    Some((numbers, parts.next()?.into()))
}

/// In place of what is not known.
const UNKNOWN: i64 = -1;
const CAUSES: [Cause; 4] = [Cause::Gone, Cause::Dismissed, Cause::Refused, Cause::Silent];
const CURES: [Cure; 4] = [Cure::Joined, Cure::Awake, Cure::Other, Cure::Restart];

impl Trouble {
    fn write(&self) -> String {
        let place = |cure| CURES.iter().position(|other| *other == cure).map_or(UNKNOWN, |at| at as i64);
        format!(
            "T{} {} {} {} {} {} {} {}\n",
            self.time.unwrap_or(UNKNOWN),
            self.cause as u8,
            self.reason,
            self.signal,
            u8::from(self.resting),
            self.seconds.map_or(UNKNOWN, |seconds| seconds as i64),
            self.cure.map_or(UNKNOWN, place),
            self.network,
        )
    }

    fn read(line: &str) -> Option<Self> {
        let ([time, cause, reason, signal, resting, seconds, cure], network) = numbers(line, "T")?;
        Some(Self {
            time: (time != UNKNOWN).then_some(time),
            network,
            cause: *CAUSES.get(usize::try_from(cause).ok()?)?,
            reason: reason.try_into().ok()?,
            signal: signal.try_into().ok()?,
            resting: resting == 1,
            seconds: seconds.try_into().ok(),
            cure: usize::try_from(cure).ok().and_then(|at| CURES.get(at)).copied(),
        })
    }
}

impl Router {
    fn write(&self) -> String {
        format!("R{} {} {} {}\n", u8::from(self.bears), self.since, self.times, self.name)
    }

    fn read(line: &str) -> Option<Self> {
        let ([bears, since, times], name) = numbers(line, "R")?;
        Some(Self { name, bears: bears == 1, since, times: times.try_into().ok()? })
    }
}

/// What is known about a router.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Router {
    name: String,
    /// `false`: the Wi-Fi does not rest there. `true`: it made no difference, so it is not judged again for now.
    bears: bool,
    /// Seconds since 1970, or 0 if the clock was not set yet.
    since: i64,
    /// How many times it was found not to bear it.
    times: u8,
}

/// The present, as the board knows it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    /// Seconds since the start.
    pub running: u64,
    /// Seconds since 1970, once the clock is set.
    pub time: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Health {
    /// The last one at the end.
    troubles: VecDeque<Trouble>,
    routers: Vec<Router>,
    /// Since when the present one lasts, in seconds since the start.
    lost: u64,
    /// When something suspicious happened on `suspected`, in seconds since the start.
    suspicious: Vec<u64>,
    suspected: String,
    changed: bool,
    stored: Option<u64>,
}

impl Health {
    /// What `to_store` gave. A line that makes no sense is left out.
    pub fn load(text: &[u8]) -> Self {
        let mut health = Self::default();
        for line in String::from_utf8_lossy(text).lines() {
            if let Some(trouble) = Trouble::read(line) {
                health.add(trouble);
            } else if let Some(router) = Router::read(line).filter(|_| health.routers.len() < MOST_ROUTERS) {
                health.routers.push(router);
            }
        }
        health
    }

    /// What to store, if it is time to. `leaving`: before a restart.
    pub fn to_store(&mut self, now: Now, leaving: bool) -> Option<Vec<u8>> {
        let recent = self.stored.is_some_and(|stored| now.running < stored + STORE_EVERY);
        if !self.changed || recent && !leaving {
            return None;
        }
        (self.changed, self.stored) = (false, Some(now.running));
        let troubles =
            self.troubles.iter().filter(|trouble| is_one_line(&trouble.network)).map(Trouble::write);
        let routers = self.routers.iter().filter(|router| is_one_line(&router.name)).map(Router::write);
        Some(troubles.chain(routers).collect::<String>().into_bytes())
    }

    /// Only the last ones stay.
    fn add(&mut self, trouble: Trouble) {
        while self.troubles.len() >= MOST {
            self.troubles.pop_front();
        }
        self.troubles.push_back(trouble);
    }

    pub fn troubles(&self) -> impl DoubleEndedIterator<Item = &Trouble> {
        self.troubles.iter()
    }

    /// How many there were in the last 24 hours.
    pub fn recent(&self, now: Now) -> usize {
        let Some(time) = now.time else { return 0 };
        self.troubles
            .iter()
            .filter(|trouble| trouble.time.is_some_and(|then| time.saturating_sub(then) < DAY))
            .count()
    }

    fn present(&mut self) -> Option<&mut Trouble> {
        self.troubles.back_mut().filter(|trouble| trouble.cure.is_none())
    }

    /// The network does not work any more. Nothing changes if that is already known.
    pub fn lost(&mut self, now: Now, network: &str, reason: u16, silent: bool, signal: i8, resting: bool) {
        if self.present().is_some() {
            return;
        }
        self.lost = now.running;
        self.changed = true;
        self.add(Trouble {
            time: now.time,
            network: network.into(),
            cause: if silent { Cause::Silent } else { Cause::of(reason) },
            reason,
            signal,
            resting,
            seconds: None,
            cure: None,
        });
    }

    /// A network works again. Returns after how many seconds, if it was lost.
    pub fn back(&mut self, now: Now, network: &str) -> Option<u64> {
        let seconds = now.running.saturating_sub(self.lost);
        let same = self.present()?.network == network;
        self.end(seconds, if same { Cure::Joined } else { Cure::Other });
        let trouble = self.troubles.back()?;
        let odd = matches!(trouble.cause, Cause::Gone | Cause::Dismissed)
            && seconds <= SHORT
            && trouble.signal >= DECENT;
        if same && odd {
            let resting = trouble.resting;
            self.suspect(now, network, resting);
        }
        Some(seconds)
    }

    /// The router was silent while the Wi-Fi rested, and answered as soon as it did not.
    pub fn woke(&mut self, now: Now, network: &str, signal: i8, seconds: u64) {
        self.lost(now, network, 0, true, signal, true);
        self.end(seconds, Cure::Awake);
        self.suspect(now, network, true);
    }

    /// The first start after a trouble that did not end otherwise.
    pub fn restarted(&mut self, now: Now) {
        let Some(trouble) = self.present() else { return };
        let since = trouble.time.zip(now.time).map(|(then, time)| time.saturating_sub(then));
        let seconds = since.and_then(|seconds| u64::try_from(seconds).ok());
        trouble.seconds = seconds;
        trouble.cure = Some(Cure::Restart);
        self.changed = true;
    }

    fn end(&mut self, seconds: u64, cure: Cure) {
        if let Some(trouble) = self.present() {
            trouble.seconds = Some(seconds);
            trouble.cure = Some(cure);
            self.changed = true;
        }
    }

    /// Something happened that a router which does not bear the rest explains. If it happens as much without the rest,
    /// that was not the reason.
    fn suspect(&mut self, now: Now, network: &str, resting: bool) {
        let bears = self.router(network).map(|router| router.bears);
        // `None`: not judged yet.
        if bears == Some(true) || resting != bears.is_none() {
            return;
        }
        // Two networks that each lose the device once say nothing about either.
        if self.suspected != network {
            self.suspicious.clear();
            self.suspected = network.into();
        }
        self.suspicious.retain(|then| now.running < then + WINDOW);
        self.suspicious.push(now.running);
        if self.suspicious.len() >= 2 {
            self.judge(now, network, !resting);
        }
    }

    /// Remembers whether this router bears a Wi-Fi that rests.
    pub fn judge(&mut self, now: Now, network: &str, bears: bool) {
        info!("{network} {} a wifi that rests", if bears { "is not disturbed by" } else { "does not bear" });
        self.suspicious.clear();
        self.changed = true;
        let before = self.routers.iter().find(|router| router.name == network);
        let times = before.map_or(0, |router| router.times);
        self.routers.retain(|router| router.name != network);
        self.routers.insert(
            0,
            Router {
                name: network.into(),
                bears,
                since: now.time.unwrap_or(0),
                times: if bears { times } else { times.saturating_add(1) },
            },
        );
        self.routers.truncate(MOST_ROUTERS);
    }

    fn router(&self, network: &str) -> Option<&Router> {
        self.routers.iter().find(|router| router.name == network && router.since != FORGOTTEN)
    }

    /// Whether the Wi-Fi can rest on this network. To be asked regularly: a judgement does not last for ever.
    pub fn bears_rest(&mut self, now: Now, network: &str) -> bool {
        let known =
            self.routers.iter_mut().find(|router| router.name == network && router.since != FORGOTTEN);
        let Some(router) = known else { return true };
        if let Some(time) = now.time {
            // Also when the clock was wrong and went back: the judgement would last for ever.
            if router.since == 0 || time < router.since {
                router.since = time;
                self.changed = true;
            } else if time.saturating_sub(router.since)
                > DAYS * DAY * i64::from(router.times.clamp(1, LONGEST))
            {
                info!("the wifi may rest again on {network}, to see");
                // Only `times` still counts.
                router.since = FORGOTTEN;
                self.changed = true;
                return true;
            }
        }
        router.bears
    }

    /// Whether the Wi-Fi does not rest because of this router.
    pub fn is_restless(&self, network: &str) -> bool {
        self.router(network).is_some_and(|router| !router.bears)
    }

    /// Whether it was already judged, one way or the other.
    pub fn is_judged(&self, network: &str) -> bool {
        self.router(network).is_some()
    }

    /// The user forgets all networks: nothing may still tell their names, where it is stored either.
    pub fn forget(&mut self) {
        let changed = self.changed || !self.troubles.is_empty() || !self.routers.is_empty();
        *self = Self { changed, ..Self::default() };
    }
}

/// The name of a network may have a line break, which would be read as two lines: such a one is not stored.
fn is_one_line(name: &str) -> bool {
    !name.contains(['\n', '\r'])
}

/// In place of the time of a judgement that is over.
const FORGOTTEN: i64 = -1;

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 1_800_000_000;

    fn at(running: u64) -> Now {
        Now { running, time: Some(START + running as i64) }
    }

    /// The router sends the device away, which joins it again after some seconds.
    fn loss(health: &mut Health, running: u64, seconds: u64, reason: u16, signal: i8) {
        let resting = health.bears_rest(at(running), "home");
        health.lost(at(running), "home", reason, false, signal, resting);
        health.back(at(running + seconds), "home");
    }

    #[test]
    fn a_router_that_loses_a_resting_device_twice_does_not_get_one_any_more() {
        for reason in [0, 2, 4, 6, 7, 34, 200] {
            let mut health = Health::default();
            loss(&mut health, 1000, 5, reason, -60);
            assert!(health.bears_rest(at(1010), "home"), "once is nothing: {reason}");
            loss(&mut health, 9000, 5, reason, -60);
            assert!(!health.bears_rest(at(9010), "home"), "{reason}");
            // The others are not concerned.
            assert!(health.bears_rest(at(9010), "work"));
        }
        // Once on each of two networks is still nothing.
        let mut health = Health::default();
        health.lost(at(1000), "home", 200, false, -60, true);
        health.back(at(1005), "home");
        health.lost(at(2000), "work", 200, false, -60, true);
        health.back(at(2005), "work");
        assert!(health.bears_rest(at(2010), "home") && health.bears_rest(at(2010), "work"));
    }

    #[test]
    fn what_has_another_reason_says_nothing_about_the_rest() {
        let twice = |seconds, reason, signal, apart: u64| {
            let mut health = Health::default();
            loss(&mut health, 1000, seconds, reason, signal);
            loss(&mut health, 1000 + apart, seconds, reason, signal);
            health.bears_rest(at(100_000), "home")
        };
        assert!(!twice(5, 200, -60, 3600));
        // The router restarts, the signal is weak, the password changed, or it is only once a night.
        assert!(twice(90, 200, -60, 3600));
        assert!(twice(5, 200, -80, 3600));
        assert!(twice(5, 15, -60, 3600));
        assert!(twice(5, 200, -60, 86_400));
    }

    #[test]
    fn if_it_goes_on_without_the_rest_that_was_not_the_reason() {
        let mut health = Health::default();
        for running in [1000, 2000] {
            loss(&mut health, running, 5, 200, -60);
        }
        assert!(!health.bears_rest(at(2100), "home"));
        for running in [3000, 4000] {
            loss(&mut health, running, 5, 200, -60);
        }
        assert!(health.bears_rest(at(4100), "home"));
        // Not judged again before a week.
        for running in [5000, 6000, 7000] {
            loss(&mut health, running, 5, 200, -60);
        }
        assert!(health.bears_rest(at(7100), "home"));
        let later = 4100 + 8 * 86_400;
        assert!(health.bears_rest(at(later), "home"));
        for running in [later, later + 1000] {
            loss(&mut health, running, 5, 200, -60);
        }
        assert!(!health.bears_rest(at(later + 1100), "home"));
    }

    #[test]
    fn a_judgement_is_tried_again_later_and_later() {
        let mut health = Health::default();
        let mut running = 1000;
        for weeks in [1, 2, 3, 4, 4] {
            health.judge(at(running), "home", false);
            let days = weeks * 7 * 86_400;
            assert!(!health.bears_rest(at(running + days), "home"), "{weeks}");
            assert!(health.is_judged("home"));
            running += days + 1;
            assert!(health.bears_rest(at(running), "home"), "{weeks}");
            assert!(!health.is_judged("home"));
        }
    }

    #[test]
    fn without_a_clock_a_judgement_counts_from_when_it_is_set() {
        let mut health = Health::default();
        health.judge(Now { running: 50, time: None }, "home", false);
        assert!(!health.bears_rest(Now { running: 60, time: None }, "home"));
        assert!(!health.bears_rest(at(100), "home"));
        assert!(!health.bears_rest(at(100 + 7 * 86_400), "home"));
        assert!(health.bears_rest(at(101 + 7 * 86_400), "home"));

        // Nor with a clock that was years ahead when the router was judged.
        let mut health = Health::default();
        health.judge(at(900_000_000), "home", false);
        assert!(!health.bears_rest(at(100), "home"));
        assert!(health.bears_rest(at(101 + 7 * 86_400), "home"));
    }

    #[test]
    fn a_router_that_only_answers_an_awake_device_is_judged_too() {
        let mut health = Health::default();
        health.woke(at(1000), "home", -50, 9);
        assert!(health.bears_rest(at(1001), "home"));
        health.woke(at(2000), "home", -50, 9);
        assert!(!health.bears_rest(at(2001), "home"));
        let last = health.troubles().next_back().unwrap();
        assert_eq!((last.cause, last.cure, last.seconds), (Cause::Silent, Some(Cure::Awake), Some(9)));
    }

    #[test]
    fn a_trouble_is_told_once_from_its_start_to_its_end() {
        let mut health = Health::default();
        assert_eq!(health.back(at(10), "home"), None);
        health.lost(at(100), "home", 200, false, -60, true);
        health.lost(at(105), "home", 201, false, -60, true);
        assert_eq!(health.troubles().count(), 1);
        assert_eq!(health.back(at(130), "work"), Some(30));
        let trouble = health.troubles().next().unwrap();
        assert_eq!((trouble.cause, trouble.reason, trouble.cure), (Cause::Gone, 200, Some(Cure::Other)));
        assert_eq!(health.recent(at(200)), 1);
        assert_eq!(health.recent(at(90_000)), 0);

        // Only the last ones stay.
        for i in 0..40 {
            loss(&mut health, 1000 + i * 100, 90, 201, -60);
        }
        assert_eq!(health.troubles().count(), 30);
    }

    #[test]
    fn what_is_stored_comes_back_whole() {
        let mut health = Health::default();
        for (reason, name) in [(200, "home"), (4, "a name with spaces"), (15, "\u{e9}t\u{e9} 2")] {
            health.lost(at(reason.into()), name, reason, false, -60, reason == 4);
            health.back(at(u64::from(reason) + 3), if reason == 15 { "other" } else { name });
        }
        health.lost(Now::default(), "", 0, true, 0, true);
        health.judge(at(10), "home", false);
        health.judge(Now::default(), "a name with spaces", true);
        let stored = health.to_store(at(1), true).unwrap();
        let next = Health::load(&stored);
        assert_eq!((&next.troubles, &next.routers), (&health.troubles, &health.routers));
        // One bad line does not lose the others.
        let bad = [b"T1 9 0 0 0 0 0 home\nT\n{}\n\xff\n", stored.as_slice()].concat();
        assert_eq!(Health::load(&bad).troubles, health.troubles);

        // A name cannot add lines of its own, and a file that is too long does not fill the memory.
        let mut odd = Health::default();
        odd.lost(at(5), "café\nR0 5 1 home", 200, false, -60, true);
        odd.judge(at(5), "one\rtwo", false);
        assert_eq!(odd.to_store(at(6), true).as_deref(), Some(&b""[..]));
        let long = "T5 0 200 -60 1 3 0 home\n".repeat(100) + &"R0 5 1 home\n".repeat(100);
        let loaded = Health::load(long.as_bytes());
        assert_eq!((loaded.troubles.len(), loaded.routers.len()), (MOST, MOST_ROUTERS));
    }

    #[test]
    fn it_outlives_a_restart_without_wearing_out_the_flash() {
        let mut health = Health::default();
        assert_eq!(health.to_store(at(5), true), None);
        health.lost(at(100), "home", 200, false, -60, true);
        let stored = health.to_store(at(101), false).unwrap();
        assert_eq!(health.to_store(at(102), true), None);
        health.back(at(110), "home");
        assert_eq!(health.to_store(at(111), false), None);
        assert!(health.to_store(at(701), false).is_some());

        // What was stored did not end: the restart did it.
        let mut next = Health::load(&stored);
        next.restarted(Now { running: 3, time: Some(START + 160) });
        let trouble = next.troubles().next().unwrap();
        assert_eq!((trouble.cure, trouble.seconds), (Some(Cure::Restart), Some(60)));
        assert!(next.to_store(at(4), false).is_some());
        // What is forgotten is also forgotten where it was stored, once.
        next.forget();
        assert_eq!(next.to_store(at(5), false).as_deref(), Some(&b""[..]));
        next.forget();
        assert_eq!(next.to_store(at(6), true), None);
    }
}
