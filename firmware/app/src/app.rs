//! The device: what it knows, and what it does from one second to the next.

mod demo;
mod links;
mod reading;
mod reset;
mod settings;
mod updates;

use log::{info, warn};
use meter_core::{Meter, Status};
use serde::Serialize;
use serde_json::json;

use self::demo::Example;
use self::reading::{Stored, load_previous, meters};
use self::updates::Update;
use crate::board::pins::{Light, Role};
use crate::mqtt::Link;
use crate::recognition::pipeline::{Pipeline, Report};
use crate::records::demo::{Demo, Places};
use crate::records::history::History;
use crate::services::{Delivery, Progress, Service};
use crate::web::live::Live;
use crate::web::shown::Shown;
use crate::{Access, Board, Config, fields, journal, recognition::models};

const CONFIG: &str = "config.json";
const REFERENCE: &str = "reference.jpg";
/// Used instead of the camera as long as it is stored.
const TEST_PHOTO: &str = "test.jpg";
/// Stored as long as it runs.
const DEMO: &str = "demo.bin";
/// The frames placed on its photo, if someone did.
const DEMO_PLACES: &str = "demo-places.json";
const PREVIOUS: &str = "previous.json";
const HISTORY: &str = "history.json";

/// The device: its settings, its last reading, and the board it runs on.
pub struct App<B> {
    pub(crate) board: B,
    pub(crate) config: Config,
    /// One for each value of the settings, in the same order.
    meters: Vec<Meter>,
    /// When what they showed was last stored, in the time of [`App::now`].
    stored: i64,
    /// When the device started, or before. Only used until the clock is set.
    started: i64,
    /// Names of the models for the digits, and for the needles. Reading them from the flash takes
    /// time.
    pub(crate) models: [Vec<String>; 2],
    /// Built when first needed, and again when the settings change.
    pipeline: Option<Pipeline>,
    /// One for each value too, or none before the first reading.
    pub(crate) last: Vec<Last>,
    pub(crate) last_photo: Vec<u8>,
    /// The [`mark`] of the reference photo, if there is one.
    pub(crate) reference: Option<u32>,
    /// Whether a stored photo replaces the camera.
    pub(crate) testing: bool,
    /// Made-up values, as long as someone wants to see them.
    pub(crate) demo: Option<Demo>,
    /// The frames on its photo, once someone has placed some.
    pub(crate) example: Option<Example>,
    /// How long each step of the last reading took, in milliseconds.
    pub(crate) steps: Vec<(&'static str, u32)>,
    /// The speed of the chip during this reading, in MHz.
    pub(crate) steps_speed: u16,
    pub(crate) history: History,
    pub(crate) link: Link,
    pub(crate) influx: Delivery,
    pub(crate) webhook: Delivery,
    /// How the last reading was kept on the memory card.
    pub(crate) archive: Delivery,
    pub(crate) update: Update,
    /// Of the outputs and inputs, in percents, by number.
    levels: Vec<(u8, u8)>,
    /// The pins that could not be used, and why.
    failures: Vec<(u8, String)>,
    access: Access,
    /// Whether the device is known to have been on a network of the user.
    settled: bool,
    shown: Shown,
    live: Option<Live>,
    /// Uptime of the last news to the open pages, in seconds.
    told: u64,
    /// Uptime of the next reading, in seconds. None when they are only on demand.
    next: Option<u64>,
}

/// The last reading of a value.
#[derive(Clone, Debug, Serialize)]
pub struct Last {
    /// Of the value, in the settings.
    pub id: String,
    /// Seconds since 1970, if the clock was set.
    pub time: Option<i64>,
    /// `valid`, or why the value was not accepted.
    pub status: &'static str,
    /// Technical detail of a failure.
    pub detail: Option<String>,
    /// The value to use, with all its decimals.
    pub value: Option<String>,
    /// What the photo shows. The digits that it does not show are the last ones known, or 0.
    pub raw: String,
    /// Whether some digits were never read, and count as 0.
    pub guessed: bool,
    pub change: f64,
    pub rate_per_minute: f64,
    pub seen: Option<Report>,
}

impl Last {
    /// How many digits and needles this photo did not show.
    pub(crate) fn unread(&self) -> usize {
        let all = self.seen.iter().flat_map(|seen| seen.digits.iter().chain(&seen.needles));
        all.filter(|tenths| tenths.is_none()).count()
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.status == Status::Valid.name()
    }
}

/// Seconds before the first reading, for the network and the clock to be ready.
const FIRST_READING: u64 = 20;
/// The same after a crash. If a reading caused it, this leaves the time to change the settings.
const AFTER_CRASH: u64 = 300;
/// Seconds between two news to the open pages when nothing happens.
const TELL_EVERY: u64 = 10;

/// Tells a photo from another, so that the pages only load the reference photo when it changed (FNV-1a).
pub(crate) fn mark(photo: &[u8]) -> u32 {
    photo.iter().fold(0x811c_9dc5, |mark, byte| (mark ^ u32::from(*byte)).wrapping_mul(0x0100_0193))
}

impl<B: Board> App<B> {
    pub fn new(mut board: B) -> Self {
        let mut config = board.load(CONFIG).map(|json| Config::recover(&json)).unwrap_or_default();
        let models = models::names(&board);
        config.repair_models(&models);
        let stored = load_previous(board.load(PREVIOUS));
        let meters = meters(&config, |id| Stored::find(&stored, id));
        let mut history = board.load(HISTORY).map(|json| History::load(&json)).unwrap_or_default();
        let first = if board.state().crash.is_some() { AFTER_CRASH } else { FIRST_READING };
        let next = (config.interval > 0).then(|| board.uptime() + first);
        let testing = board.files().iter().any(|name| name == TEST_PHOTO);
        let reference = board.load(REFERENCE).map(|photo| mark(&photo));
        let demo = board.load(DEMO).and_then(|stored| Demo::load(&stored));
        let places = demo.as_ref().and_then(|_| board.load(DEMO_PLACES));
        let example = places.and_then(|json| fields::parse::<Places>(&json).ok()).map(Example::new);
        for Stored { id, value, time, .. } in &stored {
            // The demonstration only replaces the first value, and what is stored is that of the photo.
            let made_up = demo.is_some() && config.values.first().is_some_and(|first| first.id == *id);
            if history.values.iter().any(|past| past.id == *id) {
                history.complete(id, *time, if made_up { demo::SHOWN } else { *value });
            }
        }
        let update = Update::start(&mut board);
        let access = Access::default();
        access.set(&config.access);
        journal::set_detail(config.log);
        board.identify(&config.name, &config.time_server);
        board.set_power(&config.power);
        let mut app = Self {
            board,
            meters,
            stored: 0,
            started: stored.iter().map(|stored| stored.time).max().unwrap_or(0),
            models,
            pipeline: None,
            last: Vec::new(),
            last_photo: Vec::new(),
            reference,
            testing,
            demo,
            example,
            steps: Vec::new(),
            steps_speed: 0,
            history,
            link: Link::Off,
            influx: Delivery::before(config.influx.enabled),
            webhook: Delivery::before(config.webhook.enabled),
            archive: Delivery::before(config.archive.enabled()),
            update,
            levels: Vec::new(),
            failures: Vec::new(),
            access,
            settled: false,
            shown: Shown::default(),
            live: None,
            told: 0,
            next,
            config,
        };
        app.apply_pins();
        app.connect();
        app
    }

    pub fn board_mut(&mut self) -> &mut B {
        &mut self.board
    }

    /// Where to look for new versions, instead of where this firmware was told to when it was built.
    pub fn set_releases(&mut self, page: &str) {
        self.update.releases = Some(page.into());
    }

    /// Tells open pages what happens from now on.
    pub fn set_live(&mut self, live: Live) {
        self.live = Some(live);
    }

    /// For the web server: which requests may pass.
    pub fn access(&self) -> Access {
        self.access.clone()
    }

    /// For the web server: what to answer during a reading.
    pub fn shown(&self) -> Shown {
        self.shown.clone()
    }

    /// What a page needs to follow the device.
    pub(crate) fn live_key(&self) -> Option<&str> {
        self.live.as_ref().map(|live| live.key.as_str())
    }

    /// Whether a page is open.
    pub fn is_watched(&self) -> bool {
        self.live().is_some()
    }

    fn live(&self) -> Option<&Live> {
        self.live.as_ref().filter(|live| live.watched())
    }

    /// What the device is busy with: `photo`, `read` or nothing.
    fn tell_step(&self, step: Option<&str>) {
        if let Some(live) = self.live() {
            live.send("step", &json!(step).to_string());
        }
    }

    fn tell_state(&mut self) {
        let state = self.board.state();
        self.told = state.uptime;
        let failed =
            [&self.influx, &self.webhook, &self.archive].iter().any(|one| one.state == Progress::Failed);
        let lost = matches!(self.link, Link::Refused | Link::Unreachable);
        self.board.show(if state.network.is_none() && !state.wifi.alone {
            Light::Offline
        } else if failed || lost || !self.last.iter().all(Last::is_valid) {
            Light::Problem
        } else {
            Light::Off
        });
        if let Some(live) = self.live() {
            live.send("state", &self.state(self.locked()).to_string());
        }
    }

    /// Seconds until the next reading, if it is planned.
    pub fn idle(&self) -> Option<u64> {
        self.next.map(|next| next.saturating_sub(self.board.uptime()))
    }

    /// Whether only a network can be given: see `WifiConfig::locks`. A password for the pages keeps them open.
    pub(crate) fn locked(&self) -> bool {
        !self.config.access.enabled && self.board.wifi().locks(&self.board.state().wifi)
    }

    /// Remembers that a network of the user was joined: see `WifiConfig::locks`.
    fn settle(&mut self) {
        if self.settled || !self.board.state().wifi.trusted {
            return;
        }
        self.settled = true;
        let mut wifi = self.board.wifi();
        if !wifi.settled {
            wifi.settled = true;
            if let Err(e) = self.board.set_wifi(&wifi) {
                warn!("network: {e}");
            }
        }
    }

    /// Handles what happened, and reads the meter if it is time to. To be called every second or so.
    pub fn tick(&mut self) {
        self.settle();
        // The web server answers some requests by itself.
        self.access.lock(self.locked());
        self.connect_late();
        // Several requests at once only ask for one reading.
        let mut wanted = false;
        if let Some(reset) = self.board.asked_reset() {
            self.reset(reset);
        }
        while let Some(event) = self.board.event() {
            wanted |= self.on_event(event);
            self.tell_state();
        }
        while let Some((number, on)) = self.board.pin_change() {
            let Some(pin) = self.config.pins.iter().find(|pin| pin.number == number) else { continue };
            // The first state of a button is not a press.
            if pin.role == Role::Button && on && self.level(number).is_some() {
                info!("button pressed");
                wanted = true;
            }
            self.set_level(number, if on { 100 } else { 0 });
            self.publish_pins(Some(number));
            self.tell_state();
        }
        while let Some((service, result)) = self.board.answer() {
            if let Err(e) = &result {
                warn!("{}: {e}", service.name());
            }
            match service {
                Service::Influx => self.influx = result.into(),
                Service::Webhook => self.webhook = result.into(),
            }
            self.tell_state();
        }
        self.tick_update();
        // Also shows which pages are gone.
        if self.board.uptime() >= self.told + TELL_EVERY {
            self.tell_state();
        }
        if self.update.is_busy() {
            // The reading comes right after.
            if wanted {
                self.next = Some(self.board.uptime());
            }
            return;
        }
        let due = self.idle() == Some(0);
        if (wanted || due) && self.config.has_regions() {
            self.read();
        } else if due {
            self.schedule();
        }
    }

    fn schedule(&mut self) {
        let interval = u64::from(self.config.interval) * 60;
        self.next = (interval > 0).then(|| self.board.uptime() + interval);
    }
}
