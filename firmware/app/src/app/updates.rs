//! New versions of the firmware: looks for them, and installs them.

use log::{info, warn};
use serde::Serialize;
use serde_json::{Value, json};

use super::App;
use crate::board::{Board, Fetched};
use crate::fields::{self, Read, need};
use crate::release::{self, Updates, VERSION, Version};

/// Stored just before a new version starts, to know afterwards whether it did.
const TRIED: &str = "update.json";
/// Seconds before the first look, for the network to be ready and the first reading to be over.
const FIRST_LOOK: u64 = 180;
const LOOK_EVERY: u64 = 24 * 3600;
/// After a look that failed.
const LOOK_AGAIN: u64 = 3600;

#[derive(Serialize)]
struct Tried {
    version: String,
    /// The one that installed it.
    from: String,
}

impl Read for Tried {
    fn read(json: &Value) -> Result<Self, String> {
        Ok(Self { version: need(json, "version")?, from: need(json, "from")? })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Busy {
    #[default]
    No,
    Looking,
    /// How much is installed, in percent.
    Installing(u8),
}

#[derive(Default)]
pub(crate) struct Update {
    /// The page of the releases, if this firmware knows one.
    pub(crate) releases: Option<String>,
    busy: Busy,
    /// The last version, when it is newer than this one.
    found: Option<Version>,
    /// The signature of its firmware for this chip.
    signature: Vec<u8>,
    /// When GitHub last answered.
    looked: Option<i64>,
    error: Option<String>,
    /// A version that was installed, but did not work: the device went back to this one.
    failed: Option<Version>,
    /// Uptime of the next look.
    next: u64,
}

impl Update {
    pub(super) fn start(board: &mut impl Board) -> Self {
        let mut update =
            Self { releases: release::RELEASES.map(String::from), next: FIRST_LOOK, ..Self::default() };
        let tried = board.load(TRIED).and_then(|json| fields::parse::<Tried>(&json).ok());
        if let Some(Tried { version, from }) = tried {
            if from == VERSION {
                warn!("version {version} did not work, back to version {VERSION}");
                update.failed = Version::new(&version);
            } else {
                // Either this one, or another that was installed by hand since.
                info!("version {VERSION} replaced version {from}");
                let _ = board.remove(TRIED);
            }
        }
        update
    }

    /// No reading may start: there would not be enough memory for both.
    pub(super) fn is_busy(&self) -> bool {
        self.busy != Busy::No
    }

    pub(crate) fn state(&self) -> Value {
        let (doing, part) = match self.busy {
            Busy::No => (None, None),
            Busy::Looking => (Some("looking"), None),
            Busy::Installing(part) => (Some("installing"), Some(part)),
        };
        json!({
            "releases": self.releases,
            "doing": doing,
            "part": part,
            "found": self.found,
            "looked": self.looked,
            "error": self.error,
            "failed": self.failed,
        })
    }
}

impl<B: Board> App<B> {
    /// Asks GitHub for the last version. The answer comes later.
    pub(crate) fn look_for_update(&mut self) -> Result<(), String> {
        let releases = self.update.releases.as_deref().ok_or("this firmware does not know where to look")?;
        if self.update.is_busy() {
            return Ok(());
        }
        self.board.fetch_release(&release::last_url(releases))?;
        self.update.busy = Busy::Looking;
        self.update.error = None;
        self.tell_state();
        Ok(())
    }

    /// Installs the version found, then restarts.
    pub(crate) fn install_update(&mut self) -> Result<(), String> {
        let (Some(releases), Some(version)) = (&self.update.releases, self.update.found) else {
            return Err("no new version".into());
        };
        if self.update.is_busy() {
            return Err("already busy".into());
        }
        let url = release::firmware_url(releases, version, self.board.state().chip);
        self.board.fetch_firmware(&url, &self.update.signature)?;
        info!("installing version {version}");
        self.update.busy = Busy::Installing(0);
        self.update.error = None;
        self.tell_state();
        Ok(())
    }

    pub(super) fn tick_update(&mut self) {
        while let Some(fetched) = self.board.fetched() {
            self.on_fetched(fetched);
            self.tell_state();
        }
        let wanted = self.config.updates;
        if self.update.is_busy() || wanted == Updates::Never || self.update.releases.is_none() {
            return;
        }
        // Not under the eyes of someone who uses the pages: the device restarts at the end.
        let new = self.update.found.filter(|found| self.update.failed != Some(*found));
        let alone = self.live().is_none();
        if wanted == Updates::Install && new.is_some() && self.update.error.is_none() && alone {
            if let Err(e) = self.install_update() {
                self.update.error = Some(e);
            }
        } else if self.board.uptime() >= self.update.next
            && self.board.state().network.is_some()
            && let Err(e) = self.look_for_update()
        {
            warn!("update: {e}");
            self.update.next = self.board.uptime() + LOOK_AGAIN;
        }
    }

    fn on_fetched(&mut self, fetched: Fetched) {
        let result = match fetched {
            Fetched::Part(part) => {
                self.update.busy = Busy::Installing(part);
                return;
            }
            Fetched::Release(content) => content.and_then(|content| {
                let (last, signature) = release::read(&content, self.board.state().chip)?;
                self.update.signature = signature;
                self.update.found = Some(last).filter(|last| Version::new(VERSION) < Some(*last));
                self.update.looked = self.board.time();
                self.update.next = self.board.uptime() + LOOK_EVERY;
                info!("last version: {last}");
                Ok(())
            }),
            Fetched::Installed(Ok(())) => {
                self.update.busy = Busy::Installing(100);
                self.start_update();
                return;
            }
            Fetched::Installed(Err(e)) => Err(e),
        };
        self.update.busy = Busy::No;
        if result.is_err() {
            self.update.next = self.board.uptime() + LOOK_AGAIN;
        }
        self.update.error = result.err().inspect(|e| warn!("update: {e}"));
    }

    fn start_update(&mut self) {
        let version = self.update.found.map(|version| version.to_string()).unwrap_or_default();
        // Without them, only what this start would tell is missing.
        if let Ok(tried) = serde_json::to_vec(&Tried { version, from: VERSION.into() }) {
            let _ = self.board.store(TRIED, &tried);
        }
        let _ = self.store_previous();
        self.board.restart();
    }
}
