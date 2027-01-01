//! Wi-Fi: joins one of the networks of the user, or creates one to choose them from.
//!
//! The device must never stay out of reach while a network that it knows is there. So when one is
//! missing or refuses the password, it tries the others, and creates its own next to them.
#![allow(unsafe_code)]

use std::ffi::CString;
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use esp_idf_svc::eventloop::{EspSubscription, EspSystemEventLoop, System};
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::ipv4::{
    ClientConfiguration as Addresses, ClientSettings, Configuration as IpConfiguration, Mask,
    RouterConfiguration, Subnet,
};
use esp_idf_svc::mdns::EspMdns;
use esp_idf_svc::netif::{EspNetif, NetifConfiguration};
use esp_idf_svc::nvs::{EspDefaultNvs, EspDefaultNvsPartition};
use esp_idf_svc::ping::{Configuration as Ping, EspPing};
use esp_idf_svc::sntp::{EspSntp, SntpConf, SyncStatus};
use esp_idf_svc::sys::{
    EspError, esp, esp_netif_set_hostname, esp_wifi_ap_get_sta_list, esp_wifi_set_inactive_time,
    settimeofday, timeval, wifi_interface_t_WIFI_IF_STA, wifi_sta_list_t,
};
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi,
    PowerSaveMode, WifiDriver, WifiEvent,
};
use log::{info, warn};
use meter_app::health::{Health, Now, Trouble};
use meter_app::plan::{self, Beat, Failure, PATIENCE, Sight, Step, Tried};
use meter_app::{Addressing, Known, Network, WifiConfig, WifiState};

use crate::{FIRST_TIME, guard, portal};

/// Name of the network created by the device.
const NAME: &str = "Meter";
const TRIES: u8 = 3;
/// Seconds without any call of the router after which it is gone. The usual 6 are short for a Wi-Fi that rests, and
/// only listens to one call out of three with some routers.
const DEAF: u16 = 10;
/// How long the router has to answer. When the Wi-Fi rests, half a second is common.
const ANSWER: Duration = Duration::from_secs(3);

/// `WIFI_REASON_ASSOC_LEAVE`.
const LEFT: u16 = 8;

pub struct Wifi {
    wifi: BlockingWifi<EspWifi<'static>>,
    settings: EspDefaultNvs,
    config: WifiConfig,
    start: Instant,
    joined: bool,
    /// Whether the network of the device is there. It stays next to one that nobody chose.
    own: bool,
    /// Whether that is only to help someone get in.
    welcome: bool,
    /// The network of the last attempt, and why it failed, 0 if it did not.
    aimed: Known,
    reason: Arc<AtomicU16>,
    _watch: EspSubscription<'static, System>,
    /// The networks that could not be joined, or were lost.
    failed: Vec<Failure>,
    refused: Option<String>,
    /// When the network was lost, when one was last tried again, and how many times.
    lost: Option<Instant>,
    tried: Option<Instant>,
    tries: usize,
    /// The network in use, or the one that was lost, and the password that it accepted.
    name: String,
    password: String,
    /// Its last signal, in dBm.
    signal: i8,
    /// Whether the Wi-Fi rests.
    resting: bool,
    /// Whether the network was left because nothing went through.
    silent: bool,
    health: Health,
    /// Goes through the networks to try, one each time.
    turn: usize,
    /// The address chosen by the user.
    fixed: Option<Addressing>,
    /// Whether nobody used it yet.
    trial: bool,
    /// The last search of a better access point or network, and how many in a row found nothing.
    searched: Instant,
    searches: u32,
    /// When the router was last asked for a sign of life.
    checked: Instant,
    link: plan::Link,
    /// Keeps the clock right, with its server.
    clock: Option<(String, EspSntp<'static>)>,
    names: Option<EspMdns>,
}

impl Wifi {
    /// `health`: what was learned before.
    pub fn start(
        modem: Modem<'static>,
        storage: EspDefaultNvsPartition,
        health: Health,
    ) -> Result<Self, EspError> {
        let events = EspSystemEventLoop::take()?;
        let settings = EspDefaultNvs::new(storage.clone(), "network", true)?;
        let mut text = [0; 80];
        let fixed = settings.get_str("fixed", &mut text)?.and_then(read_addressing);
        let trial = fixed.is_some() && settings.get_u8("trial")? == Some(1);
        let config = load(&settings)?;
        // Only for this start.
        let welcome = settings.remove("welcome")?;
        let reason = Arc::new(AtomicU16::new(0));
        let last = reason.clone();
        let watch = events.subscribe::<WifiEvent, _>(move |event: WifiEvent| {
            // When the device leaves by itself, nothing failed.
            if let WifiEvent::StaDisconnected(event) = event
                && event.reason() != LEFT
            {
                last.store(event.reason(), Ordering::Relaxed);
            }
        })?;
        let driver = WifiDriver::new(modem, events.clone(), Some(storage))?;
        let wifi = EspWifi::wrap_all(driver, client(fixed)?, router()?)?;
        let wifi = BlockingWifi::wrap(wifi, events)?;
        let mut this = Self {
            wifi,
            settings,
            config,
            start: Instant::now(),
            joined: false,
            own: false,
            welcome,
            aimed: Known::default(),
            reason,
            _watch: watch,
            failed: Vec::new(),
            refused: None,
            lost: None,
            tried: None,
            tries: 0,
            name: String::new(),
            password: String::new(),
            signal: 0,
            resting: false,
            silent: false,
            health,
            turn: 0,
            fixed,
            trial,
            searched: Instant::now(),
            searches: 0,
            checked: Instant::now(),
            link: plan::Link::default(),
            clock: None,
            names: None,
        };
        // Shown by the router.
        let mut own = [0; 33];
        if let Some(own) = this.settings.get_str("hostname", &mut own)? {
            this.show_name(own)?;
        }

        if welcome {
            this.create()?;
        }
        this.joined = this.join_known()?;
        if !this.joined {
            this.create()?;
        }
        this.set_rest(false)?;
        if !this.joined && this.config.joins_open() {
            this.joined = this.join_open()?;
        }
        info!("address: {}", this.address());
        if this.joined {
            this.health.restarted(this.now());
            this.arrive();
        }
        this.names = EspMdns::take().inspect_err(|e| warn!("mdns: {e}")).ok();
        Ok(this)
    }

    /// The name is `http://<name>.local` at once, and the one that the router shows after a restart.
    pub fn identify(&mut self, name: &str, time_server: &str) -> Result<(), EspError> {
        if let Some(names) = &mut self.names {
            names.set_hostname(name)?;
        }
        let mut old = [0; 33];
        if self.settings.get_str("hostname", &mut old)? != Some(name) {
            self.settings.set_str("hostname", name)?;
        }
        if self.joined && self.clock.as_ref().is_none_or(|(server, _)| server != time_server) {
            // There can only be one.
            self.clock = None;
            let mut settings = SntpConf::default();
            if !time_server.is_empty() {
                settings.servers[0] = time_server;
            }
            self.clock = Some((time_server.into(), EspSntp::new(&settings)?));
        }
        Ok(())
    }

    /// Saving power delays every answer until the next call of the router: 0.26 s on average instead of 0.014 with one of them.
    pub fn set_rest(&mut self, rest: bool) -> Result<(), EspError> {
        self.wifi.wifi_mut().set_power_save(if rest {
            PowerSaveMode::Minimum
        } else {
            PowerSaveMode::None
        })?;
        self.resting = rest;
        Ok(())
    }

    /// Whether the Wi-Fi can rest, as far as the router is concerned.
    pub fn can_rest(&mut self) -> bool {
        let now = self.now();
        !self.link.needs_awake() && self.health.bears_rest(now, &self.name)
    }

    fn now(&self) -> Now {
        let clock =
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        Now { running: self.start.elapsed().as_secs(), time: (clock > FIRST_TIME).then_some(clock) }
    }

    /// Gives the name to the router, from the next time it is asked for an address.
    fn show_name(&self, name: &str) -> Result<(), EspError> {
        let name = CString::new(name).unwrap_or_default();
        // SAFETY: the interface lives as long as `self`, and copies the name.
        esp!(unsafe { esp_netif_set_hostname(self.wifi.wifi().sta_netif().handle(), name.as_ptr()) })
    }

    /// Joins the first network of the user that works. The preferred one is tried at once, and the others
    /// are only searched if it fails.
    fn join_known(&mut self) -> Result<bool, EspError> {
        let Some(first) = self.config.known.first().cloned().filter(|_| !self.config.alone) else {
            return Ok(false);
        };
        if self.join(&first)? {
            return Ok(true);
        }
        if self.config.known.len() > 1 {
            self.leave_fixed_address()?;
            let seen = self.search().unwrap_or_default();
            for other in plan::others(&self.config, &seen) {
                if self.join(&other)? {
                    return Ok(true);
                }
            }
        }
        self.wifi.stop()?;
        Ok(false)
    }

    /// Joins a network without password that nobody chose, and keeps the one of the device: the user may
    /// not know where to find it.
    fn join_open(&mut self) -> Result<bool, EspError> {
        let seen = self.search().unwrap_or_default();
        let config = self.config.clone();
        let found = plan::find_open(&config, &seen, |open| -> Result<Tried, EspError> {
            if !self.join(open)? {
                return Ok(Tried::Closed);
            }
            if reaches_internet()? {
                return Ok(Tried::Works);
            }
            info!("{} leads nowhere", open.name);
            self.wifi.wifi_mut().disconnect()?;
            Ok(Tried::Nowhere)
        })?;
        for name in found.nowhere {
            self.note_open(&name, false);
            self.note_failure(&name, 0);
        }
        if let Some(name) = &found.works {
            self.note_open(name, true);
            return Ok(true);
        }
        // Without the Internet for now, it is still the network of the house.
        found.house.map_or(Ok(false), |house| self.join(&house))
    }

    fn note_open(&mut self, name: &str, works: bool) {
        let mut config = self.config.clone();
        if config.note_open(name, works)
            && let Err(e) = self.set_config(&config)
        {
            warn!("network: {e}");
        }
    }

    fn join(&mut self, network: &Known) -> Result<bool, EspError> {
        info!("joining {}", network.name);
        self.aim(network)?;
        self.wifi.start()?;
        // SAFETY: has no condition. Without it, the usual time counts.
        if let Err(e) = esp!(unsafe { esp_wifi_set_inactive_time(wifi_interface_t_WIFI_IF_STA, DEAF) }) {
            warn!("network: {e}");
        }
        let mut reason = 0;
        for _ in 0..TRIES {
            guard::is_well();
            self.reason.store(0, Ordering::Relaxed);
            let start = Instant::now();
            self.wifi.wifi_mut().connect()?;
            while start.elapsed() < PATIENCE {
                if self.is_reached()? {
                    return Ok(true);
                }
                reason = self.reason.load(Ordering::Relaxed);
                if reason != 0 {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            warn!("network: {}", plan::explain(reason));
        }
        // Connected without an address: the next attempt must start afresh.
        let _ = self.wifi.wifi_mut().disconnect();
        self.note_failure(&network.name, reason);
        self.note_refusal(reason);
        Ok(false)
    }

    /// Whether a network is joined and gave an address.
    fn is_reached(&self) -> Result<bool, EspError> {
        let wifi = self.wifi.wifi();
        Ok(wifi.driver().is_sta_connected()? && wifi.sta_netif().is_up()?)
    }

    fn note_failure(&mut self, name: &str, reason: u16) {
        // `WIFI_REASON_NO_AP_FOUND`.
        Failure::note(&mut self.failed, name, self.start.elapsed(), reason == 201);
    }

    fn note_refusal(&mut self, reason: u16) {
        if plan::is_refusal(reason) && self.refused.is_none() {
            self.refused = Some(self.aimed.name.clone());
        }
    }

    /// The network that the next connection goes to.
    fn aim(&mut self, network: &Known) -> Result<(), EspError> {
        self.aimed.clone_from(network);
        self.reason.store(0, Ordering::Relaxed);
        let client = credentials(network);
        let configuration =
            if self.own { Configuration::Mixed(client, self.own()) } else { Configuration::Client(client) };
        self.wifi.set_configuration(&configuration)
    }

    /// The network of the device. Without a password unless the user gave one: it usually only exists
    /// until another one is joined.
    fn own(&self) -> AccessPointConfiguration {
        let password = self.config.password.as_str();
        AccessPointConfiguration {
            ssid: NAME.try_into().unwrap_or_default(),
            auth_method: if password.is_empty() { AuthMethod::None } else { AuthMethod::WPA2Personal },
            password: password.try_into().unwrap_or_default(),
            ..Default::default()
        }
    }

    fn create(&mut self) -> Result<(), EspError> {
        info!("creating the network {NAME}");
        self.own = true;
        // The settings of the Wi-Fi cannot change while a connection is in progress.
        let _ = self.wifi.wifi_mut().disconnect();
        // The client side is needed to search for networks.
        self.aim(&self.config.known.first().cloned().unwrap_or_default())?;
        self.wifi.start()?;
        portal::open();
        Ok(())
    }

    /// Creates the network of the device at the next start, even if another one is joined, and forgets the
    /// fixed address.
    pub fn welcome(&mut self) -> Result<(), EspError> {
        self.settings.remove("fixed")?;
        self.settings.set_u8("welcome", 1)
    }

    /// The fixed address belongs to the preferred network: another one gives its own.
    fn leave_fixed_address(&mut self) -> Result<(), EspError> {
        if self.fixed.take().is_some() {
            self.trial = false;
            self.wifi.stop()?;
            self.wifi.wifi_mut().swap_netif_sta(client(None)?)?;
            self.wifi.start()?;
        }
        Ok(())
    }

    /// The name of the network that holds the device, if any.
    fn current(&self) -> Option<(String, i8)> {
        let info = self.wifi.wifi().get_ap_info().ok()?;
        Some((info.ssid.as_str().into(), info.signal_strength))
    }

    /// A network was just joined.
    fn arrive(&mut self) {
        let Some((name, signal)) = self.current() else { return };
        if name != self.name {
            // The one that the user prefers is searched some time after this one is joined, not at once.
            (self.link, self.searches, self.searched) = (plan::Link::default(), 0, Instant::now());
        }
        self.refused.take_if(|refused| *refused == name);
        if self.aimed.name == name {
            self.password.clone_from(&self.aimed.password);
            let mut config = self.config.clone();
            if config.note_joined(&name, &self.password)
                && let Err(e) = self.set_config(&config)
            {
                warn!("network: {e}");
            }
        }
        (self.name, self.signal) = (name, signal);
        if self.health.is_judged(&self.name) {
            self.link.trust();
        }
        self.checked = Instant::now();
    }

    /// What to store for the next start, if anything. `leaving`: before a restart.
    pub fn learned(&mut self, leaving: bool) -> Option<Vec<u8>> {
        let now = self.now();
        self.health.to_store(now, leaving)
    }

    pub fn troubles(&self) -> Vec<Trouble> {
        self.health.troubles().cloned().collect()
    }

    /// To be called regularly. `quiet`: time since the web interface was last used. Returns whether only a restart
    /// is left.
    #[must_use]
    pub fn maintain(&mut self, quiet: Duration) -> bool {
        if self.config.alone {
            return false;
        }
        if plan::leaves_trial(self.trial, self.joined, quiet) {
            warn!("nobody came to the new address, going back to the one of the router");
            match self.set_address(None) {
                Ok(()) => return true,
                Err(e) => warn!("address: {e}"),
            }
        }
        let held = self.joined && self.wifi.wifi().driver().is_sta_connected().unwrap_or(false);
        // Once it was lost, it is only back with an address.
        let connected = held && (self.lost.is_none() || self.is_reached().unwrap_or(false));
        let lost = if self.joined && !connected { self.leave() } else { Duration::ZERO };
        if connected && self.lost.is_some() {
            self.come_back();
        }
        let sight = Sight {
            alone: self.config.alone,
            knows_some: !self.config.known.is_empty(),
            joined: self.joined,
            connected,
            lost,
            welcome: self.welcome,
            own: self.own,
            quiet,
            running: self.start.elapsed(),
            searched: self.searched.elapsed(),
            reached: !self.joined && self.is_reached().unwrap_or(false),
            // The fixed address belongs to the preferred network: only a restart gives another one.
            others: self.config.known.len() > 1 && self.fixed.is_none(),
            second: self.config.known.first().is_some_and(|first| first.name != self.name)
                && self.config.knows(&self.name),
            searches: self.searches,
        };
        match plan::step(&sight) {
            Step::Rest => {}
            Step::JoinAgain => self.try_again(false),
            Step::JoinOther => self.try_again(true),
            Step::MakeOwn => {
                warn!("the network does not come back");
                self.joined = false;
                (self.tried, self.tries) = (None, 0);
                if let Err(e) = self.create() {
                    // Nobody could reach the device any more.
                    warn!("network: {e}, restarting");
                    return true;
                }
            }
            Step::EndWelcome => {
                info!("nobody needs the network {NAME} any more, restarting");
                return true;
            }
            Step::LookForKnown => return self.look_for_known(quiet),
            Step::LookForPreferred => return self.look_for_preferred(),
            Step::Roam => {
                self.searched = Instant::now();
                if let Err(e) = self.roam() {
                    warn!("access points: {e}");
                }
            }
            Step::CheckLink => return self.check_link(),
            Step::Restart { back } => {
                info!("{}, restarting", if back { "a network is there" } else { "still no network" });
                return true;
            }
            Step::TryNext => self.try_next(),
        }
        false
    }

    /// The network is missing. Returns since when.
    fn leave(&mut self) -> Duration {
        if let Some(lost) = self.lost {
            return lost.elapsed();
        }
        self.lost = Some(Instant::now());
        (self.tried, self.tries) = (None, 0);
        let (reason, now) = (self.reason.load(Ordering::Relaxed), self.now());
        if !self.silent {
            let rest = if self.resting { ", the wifi was resting" } else { "" };
            warn!("network lost ({reason}, {} dBm{rest})", self.signal);
        }
        self.health.lost(now, &self.name, reason, self.silent, self.signal, self.resting);
        self.silent = false;
        let name = self.name.clone();
        self.note_failure(&name, reason);
        Duration::ZERO
    }

    /// A network holds the device again: the same one, or another one of the user.
    fn come_back(&mut self) {
        let Some((name, _)) = self.current() else { return };
        self.lost = None;
        self.reason.store(0, Ordering::Relaxed);
        let now = self.now();
        let after = self.health.back(now, &name).unwrap_or(0);
        if name == self.name {
            info!("the network is back after {after} s");
        } else {
            info!("{name} instead of {} after {after} s", self.name);
        }
        self.arrive();
    }

    /// Joins the network that was lost, or the others of the user in turn, without waiting for the result.
    fn try_again(&mut self, others: bool) {
        let reason = self.reason.load(Ordering::Relaxed);
        let failed = reason != 0;
        let since = self.tried.map_or(Duration::MAX, |last| last.elapsed());
        if !plan::joins_again(self.tries, since, failed) {
            return;
        }
        if failed && self.aimed.name == self.name {
            // What the lost network says now: when it is only away, it is soon worth going back to it.
            let name = self.name.clone();
            self.note_failure(&name, reason);
        }
        self.tries += 1;
        let next = others.then(|| self.next_instead(reason)).flatten();
        self.tried = Some(Instant::now());
        self.reason.store(0, Ordering::Relaxed);
        if let Some(next) = next
            && let Err(e) = self.aim(&next)
        {
            warn!("network: {e}");
        }
        if self.wifi.wifi().driver().is_sta_connected().unwrap_or(false) {
            // Joined, but it gave no address.
            let _ = self.wifi.wifi_mut().disconnect();
        }
        let _ = self.wifi.wifi_mut().connect();
    }

    /// The network of this turn, among those that are there. `reason`: why the last one was not joined.
    fn next_instead(&mut self, reason: u16) -> Option<Known> {
        // The search fails while a connection is in progress.
        let _ = self.wifi.wifi_mut().disconnect();
        let seen = self.search().unwrap_or_default();
        let networks = plan::instead(&self.config, &seen, &self.name);
        self.turn += 1;
        let next = plan::of_turn(&networks, self.turn - 1).cloned()?;
        let (last, why) = (&self.aimed.name, plan::explain(reason));
        info!("joining {}, {} networks in reach ({last}: {why})", next.name, seen.len());
        Some(next)
    }

    /// Joins the next network that could work, without waiting for the result.
    fn try_next(&mut self) {
        // On a new device with a phone on its network, someone is choosing the network.
        let guests = usize::try_from(guests()).unwrap_or(0);
        let Some(every) = plan::tries_every(guests, !self.config.known.is_empty()) else { return };
        if self.tried.is_some_and(|last| last.elapsed() < every) {
            return;
        }
        let first = self.tried.replace(Instant::now()).is_none();
        self.note_refusal(self.reason.load(Ordering::Relaxed));
        // The search fails while a connection is in progress.
        let _ = self.wifi.wifi_mut().disconnect();
        let seen = self.search().unwrap_or_default();
        let failed: Vec<String> = self.failed.iter().map(|failure| failure.name.clone()).collect();
        let networks = plan::to_try(&self.config, &seen, &failed);
        if first {
            info!("{} networks in reach, trying again {} of them or hidden", seen.len(), networks.len());
        }
        let Some(next) = plan::of_turn(&networks, self.turn) else { return };
        self.turn += 1;
        if let Err(e) = self.aim(next).and_then(|()| self.wifi.wifi_mut().connect()) {
            warn!("network: {e}");
        }
    }

    /// Goes back to a network of the user as soon as one is there, after joining one that nobody chose. Returns
    /// whether to restart for it.
    fn look_for_known(&mut self, quiet: Duration) -> bool {
        plan::looks_for_known(!self.config.known.is_empty(), quiet, self.searched.elapsed())
            && self.find_better().is_some_and(|known| {
                info!("{} is there, restarting", known.name);
                true
            })
    }

    /// The same from another network of the user, such as after a power cut when the router starts slowly.
    fn look_for_preferred(&mut self) -> bool {
        let Some(known) = self.find_better() else {
            self.searches += 1;
            return false;
        };
        // Its fixed address needs a restart.
        if self.settings.str_len("fixed").is_ok_and(|length| length.is_some()) {
            info!("{} is there, restarting", known.name);
            return true;
        }
        info!("{} is there, joining it", known.name);
        let _ = self.wifi.wifi_mut().disconnect();
        if let Err(e) = self.aim(&known).and_then(|()| self.wifi.wifi_mut().connect()) {
            warn!("network: {e}");
        }
        // Not a trouble. If that fails, all of them have their turn.
        self.lost = Some(Instant::now());
        (self.tried, self.tries) = (self.lost, 1);
        self.note_failure(&known.name, 0);
        false
    }

    fn find_better(&mut self) -> Option<Known> {
        self.searched = Instant::now();
        let seen = self.search().unwrap_or_default();
        let running = self.start.elapsed();
        plan::to_go_back_to(&self.config, &seen, &self.failed, running, &self.name).cloned()
    }

    /// Joins the network again when nothing goes through any more. Returns whether only a restart is left.
    fn check_link(&mut self) -> bool {
        if self.checked.elapsed() < self.link.every() {
            return false;
        }
        self.checked = Instant::now();
        self.signal = self.current().map_or(self.signal, |(_, signal)| signal);
        let silent_for = self.link.silent_for();
        let (answered, resting) = (self.is_router_there(), self.resting);
        match self.link.hear(answered, resting) {
            Beat::Fine | Beat::Unknown => {}
            Beat::Back => info!("the router answers again"),
            Beat::BackAwake => {
                info!("the router answers again, now that the wifi does not rest");
                let now = self.now();
                self.health.woke(now, &self.name, self.signal, silent_for);
            }
            Beat::Restless => {
                let now = self.now();
                self.health.judge(now, &self.name, false);
            }
            Beat::Silent(silences) => {
                let rest = if resting { ", the wifi rests" } else { "" };
                warn!("the router does not answer ({silences} of {}{rest})", plan::SILENCES);
            }
            Beat::Restart => {
                warn!("the router still does not answer, restarting");
                return true;
            }
            Beat::JoinAgain => {
                warn!("the router does not answer, joining the network again");
                self.silent = true;
                let _ = self.wifi.wifi_mut().disconnect();
            }
        }
        false
    }

    /// Asks the router for a sign of life. Some only answer to names.
    fn is_router_there(&self) -> bool {
        let interface = self.wifi.wifi().sta_netif();
        let Ok(router) = interface.get_ip_info().map(|info| info.subnet.gateway) else { return false };
        // It always waits for the interval, even after the answer.
        let one =
            Ping { count: 1, interval: Duration::from_millis(20), timeout: ANSWER, ..Default::default() };
        let ping = EspPing::new(interface.get_index()).ping(router, &one);
        ping.is_ok_and(|all| all.received > 0) || interface.get_dns() == router && answers_names(router)
    }

    /// Changes to a stronger access point of the same network, in a house that has several.
    fn roam(&mut self) -> Result<(), EspError> {
        let current = self.wifi.wifi().get_ap_info()?;
        if !plan::is_weak(current.signal_strength) {
            return Ok(());
        }
        let found = self.wifi.scan()?;
        let same = found.iter().filter(|other| other.ssid == current.ssid && other.bssid != current.bssid);
        let best = same.map(|other| other.signal_strength).max().unwrap_or(i8::MIN);
        info!("weak signal: {} dBm, best other access point: {best} dBm", current.signal_strength);
        if plan::roams(current.signal_strength, best) {
            // Joins the strongest one, as after a loss but at once.
            self.wifi.wifi_mut().disconnect()?;
            self.wifi.wifi_mut().connect()?;
            self.lost = Some(Instant::now());
            (self.tried, self.tries) = (self.lost, 1);
        }
        Ok(())
    }

    pub fn address(&self) -> String {
        let wifi = self.wifi.wifi();
        let interface = if self.joined { wifi.sta_netif() } else { wifi.ap_netif() };
        interface.get_ip_info().map(|info| info.ip.to_string()).unwrap_or_default()
    }

    pub fn addressing(&self) -> Option<Addressing> {
        let interface = self.wifi.wifi().sta_netif();
        let info = self.joined.then(|| interface.get_ip_info().ok())??;
        let mask = u32::MAX.checked_shl(32 - u32::from(info.subnet.mask.0)).unwrap_or(0);
        Some(Addressing {
            address: info.ip,
            mask: mask.into(),
            gateway: info.subnet.gateway,
            dns: interface.get_dns(),
        })
    }

    pub fn is_fixed(&self) -> bool {
        self.fixed.is_some()
    }

    /// From the next start.
    pub fn set_address(&mut self, fixed: Option<Addressing>) -> Result<(), EspError> {
        match fixed {
            Some(Addressing { address, mask, gateway, dns }) => {
                self.settings.set_u8("trial", 1)?;
                self.settings.set_str("fixed", &format!("{address} {mask} {gateway} {dns}"))
            }
            None => self.settings.remove("fixed").map(drop),
        }
    }

    /// Someone uses the web interface: the address works.
    pub fn keep_address(&mut self) {
        if self.trial && self.joined {
            self.trial = false;
            info!("the fixed address works, it is kept");
            if let Err(e) = self.settings.set_u8("trial", 0) {
                warn!("address: {e}");
            }
        }
    }

    /// From the address of the Wi-Fi interface, which is unique.
    pub fn id(&self) -> String {
        let [.., a, b, c] = self.wifi.wifi().sta_netif().get_mac().unwrap_or_default();
        format!("meter-{a:02x}{b:02x}{c:02x}")
    }

    pub fn joined(&self) -> Option<Network> {
        let info = self.joined.then(|| self.wifi.wifi().get_ap_info().ok())??;
        Some(Network {
            name: info.ssid.as_str().into(),
            signal: info.signal_strength,
            secured: info.auth_method != Some(AuthMethod::None),
        })
    }

    /// Whether it is on a network, or has none to join.
    pub fn is_as_wanted(&self) -> bool {
        self.joined || self.config.alone || self.config.known.is_empty()
    }

    pub fn search(&mut self) -> Result<Vec<Network>, EspError> {
        let mut networks: Vec<Network> = Vec::new();
        // The strongest first. A name seen twice is one network with several access points.
        for found in self.wifi.scan()? {
            let name = found.ssid.as_str();
            if !name.is_empty() && !networks.iter().any(|network| network.name == name) {
                networks.push(Network {
                    name: name.into(),
                    signal: found.signal_strength,
                    secured: found.auth_method != Some(AuthMethod::None),
                });
            }
        }
        Ok(networks)
    }

    pub fn config(&self) -> &WifiConfig {
        &self.config
    }

    /// The networks count at once, the rest from the next start.
    pub fn set_config(&mut self, config: &WifiConfig) -> Result<(), String> {
        self.store(config, &config.to_json()?).map_err(|e| e.to_string())?;
        self.config = config.clone();
        if config.known.is_empty() {
            self.health.forget();
        }
        Ok(())
    }

    fn store(&mut self, config: &WifiConfig, text: &[u8]) -> Result<(), EspError> {
        let first = config.known.first();
        if first.map(|first| &first.name) != self.config.known.first().map(|first| &first.name) {
            // A fixed address belongs to the network before.
            self.settings.remove("fixed")?;
        }
        // For a firmware of before, which only knows one network.
        let Known { name, password, .. } = first.cloned().unwrap_or_default();
        self.settings.set_str("password", &password)?;
        self.settings.set_str("name", &name)?;
        self.settings.set_blob("networks", text)
    }

    pub fn state(&self) -> WifiState {
        let joined = self.joined.then(|| self.wifi.wifi().get_ap_info().ok()).flatten();
        // While a network is only missing for a moment, the device is still where it was: this must not lock it.
        let joined = match &joined {
            Some(joined) => Some(joined.ssid.as_str()),
            None => self.joined.then_some(self.name.as_str()),
        };
        let trusted = |name: &str| {
            let password = if name == self.name { &self.password } else { &self.aimed.password };
            self.config.trusts(name, password)
        };
        WifiState {
            alone: self.config.alone,
            own: self.own,
            chosen: joined.is_some_and(|name| self.config.knows(name)),
            trusted: joined.is_some_and(trusted),
            welcome: self.welcome,
            refused: self.refused.clone().filter(|name| self.config.knows(name)),
            nowhere: self.config.nowhere.clone(),
            restless: self.joined && self.health.is_restless(&self.name),
            losses: self.health.recent(self.now()),
        }
    }
}

/// Without a network, only a phone knows the time.
pub fn set_time(time: i64) -> Result<(), String> {
    let time = timeval { tv_sec: time, tv_usec: 0 };
    // SAFETY: `time` lives during the call, and no time zone is given.
    match unsafe { settimeofday(&raw const time, std::ptr::null()) } {
        0 => Ok(()),
        _ => Err("the clock refuses this time".into()),
    }
}

fn load(settings: &EspDefaultNvs) -> Result<WifiConfig, EspError> {
    if let Some(length) = settings.blob_len("networks")? {
        let mut text = vec![0; length];
        if let Some(config) = settings.get_blob("networks", &mut text)?.and_then(WifiConfig::from_json) {
            return Ok(config);
        }
    }
    // From a firmware of before, or from `tools/wifi.py`.
    let (mut name, mut password) = ([0; 33], [0; 65]);
    let name = settings.get_str("name", &mut name)?.unwrap_or_default();
    let password = settings.get_str("password", &mut password)?.unwrap_or_default();
    let mut config = WifiConfig::default();
    if !name.is_empty() {
        config.choose(name, password);
    }
    Ok(config)
}

/// Whether a time server answers. Many open networks are those of other devices waiting for their
/// settings, or first ask to accept some terms on a page.
fn reaches_internet() -> Result<bool, EspError> {
    let clock = EspSntp::new(&SntpConf::default())?;
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        guard::is_well();
        if clock.get_sync_status() == SyncStatus::Completed {
            return Ok(true);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(false)
}

/// Whether this server of names answers at all. What it says does not matter.
fn answers_names(server: Ipv4Addr) -> bool {
    /// Asks for the servers of the root, with the number 1.
    const QUESTION: [u8; 17] = [0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1];
    let ask = || {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_read_timeout(Some(ANSWER))?;
        socket.connect((server, 53))?;
        socket.send(&QUESTION)?;
        socket.recv(&mut [0; 32])
    };
    // The end of a long answer is dropped.
    ask().is_ok_and(|length| length > 0)
}

/// How many phones and computers are on the network of the device.
fn guests() -> i32 {
    let mut list = wifi_sta_list_t::default();
    // SAFETY: `list` lives during the call.
    match esp!(unsafe { esp_wifi_ap_get_sta_list(&raw mut list) }) {
        Ok(()) => list.num,
        Err(_) => 0,
    }
}

fn credentials(Known { name, password, .. }: &Known) -> ClientConfiguration {
    ClientConfiguration {
        ssid: name.as_str().try_into().unwrap_or_default(),
        password: password.as_str().try_into().unwrap_or_default(),
        // The weakest that is accepted: a network of the same name without a password is not.
        auth_method: if password.is_empty() { AuthMethod::None } else { AuthMethod::WPA },
        ..Default::default()
    }
}

/// The four addresses, separated by spaces.
fn read_addressing(text: &str) -> Option<Addressing> {
    let mut parts = text.split(' ').map(|part| part.parse().ok());
    let mut next = || parts.next().flatten();
    Some(Addressing { address: next()?, mask: next()?, gateway: next()?, dns: next()? })
}

/// The network of the device: phones ask it for every name.
fn router() -> Result<EspNetif, EspError> {
    let subnet = Subnet { gateway: portal::HERE, mask: Mask(24) };
    let router = RouterConfiguration { subnet, dns: Some(portal::HERE), ..Default::default() };
    EspNetif::new_with_conf(&NetifConfiguration {
        ip_configuration: Some(IpConfiguration::Router(router)),
        ..NetifConfiguration::wifi_default_router()
    })
}

/// The interface that joins the network of the user.
fn client(fixed: Option<Addressing>) -> Result<EspNetif, EspError> {
    let mut settings = NetifConfiguration::wifi_default_client();
    if let Some(Addressing { address, mask, gateway, dns }) = fixed {
        let subnet = Subnet { gateway, mask: Mask(mask.to_bits().count_ones() as u8) };
        let fixed = ClientSettings { ip: address, subnet, dns: Some(dns), secondary_dns: None };
        settings.ip_configuration = Some(IpConfiguration::Client(Addresses::Fixed(fixed)));
    }
    EspNetif::new_with_conf(&settings)
}
