//! The web API. The README has the list.

use serde::Serialize;
use serde_json::{Map, Value as Json, json};

use crate::board::memory::outside;
use crate::board::report;
use crate::fields::{self, Read, maybe, need};
use crate::network::wifi::check_password;
use crate::records::archive::{self, Found};
use crate::records::history::History;
use crate::release::VERSION;
use crate::{
    Addressing, App, Board, Camera, Config, WifiConfig, journal, recognition::models, recognition::pipeline,
};

pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Response {
    fn json(value: &impl Serialize) -> Self {
        match serde_json::to_vec(value) {
            Ok(body) => Self { status: 200, content_type: "application/json", body },
            Err(e) => Self::error(500, "internal", &e.to_string()),
        }
    }

    /// `code` is for programs, `detail` for people.
    pub fn error(status: u16, code: &str, detail: &str) -> Self {
        let body = json!({ "error": code, "detail": detail }).to_string().into_bytes();
        Self { status, content_type: "application/json", body }
    }

    fn done(result: Result<(), String>) -> Self {
        match result {
            Ok(()) => Self::json(&json!({})),
            Err(e) => Self::error(500, "storage", &e),
        }
    }

    fn text(text: String) -> Self {
        Self { status: 200, content_type: "text/plain; charset=utf-8", body: text.into() }
    }

    fn jpeg(body: Vec<u8>) -> Self {
        Self { status: 200, content_type: "image/jpeg", body }
    }

    fn photo(result: Result<Vec<u8>, String>) -> Self {
        result.map_or_else(|e| Self::error(503, "camera", &e), Self::jpeg)
    }

    fn stored(photo: Option<Vec<u8>>) -> Self {
        photo.map_or_else(|| Self::error(404, "no_photo", "no photo yet"), Self::jpeg)
    }
}

struct Level {
    level: u8,
}

impl Read for Level {
    fn read(json: &Json) -> Result<Self, String> {
        need(json, "level").map(|level| Self { level })
    }
}

/// Followed by the name of a pin.
const PIN: &str = "/api/pin/";
/// Followed by the name of a model.
const MODEL: &str = "/api/model/";

struct Join {
    name: String,
    password: String,
    /// Kept for the day the others are missing, instead of joined now.
    later: bool,
}

impl Read for Join {
    fn read(json: &Json) -> Result<Self, String> {
        Ok(Self {
            name: need(json, "name")?,
            password: maybe(json, "password")?,
            later: maybe(json, "later")?,
        })
    }
}

/// The Wi-Fi without its passwords.
struct WifiForm {
    /// The names to keep, the preferred one first.
    known: Vec<String>,
    alone: bool,
    open: bool,
    /// Of the network of the device. It stays when it is missing, and an empty one removes it.
    password: Option<String>,
}

impl Read for WifiForm {
    fn read(json: &Json) -> Result<Self, String> {
        Ok(Self {
            known: need(json, "known")?,
            alone: need(json, "alone")?,
            open: need(json, "open")?,
            password: maybe(json, "password")?,
        })
    }
}

/// Any earlier time is wrong: the firmware did not exist.
const FIRST_TIME: i64 = 1_750_000_000;
/// In 2100. The history would wait for a time that is too far.
const LAST_TIME: i64 = 4_102_444_800;

struct Time {
    time: i64,
}

impl Read for Time {
    fn read(json: &Json) -> Result<Self, String> {
        need(json, "time").map(|time| Self { time })
    }
}

struct Erase {
    keep_wifi: bool,
}

impl Read for Erase {
    fn read(json: &Json) -> Result<Self, String> {
        need(json, "keep_wifi").map(|keep_wifi| Self { keep_wifi })
    }
}

struct Value {
    /// The first one when it is missing.
    id: Option<String>,
    value: f64,
}

impl Read for Value {
    fn read(json: &Json) -> Result<Self, String> {
        Ok(Self { id: maybe(json, "id")?, value: need(json, "value")? })
    }
}

/// Runs `work` on the JSON received.
fn with<T: Read>(body: &[u8], work: impl FnOnce(T) -> Response) -> Response {
    match fields::parse(body) {
        Ok(value) => work(value),
        Err(e) => Response::error(400, "invalid", &e),
    }
}

impl<B: Board> App<B> {
    pub fn handle(&mut self, method: &str, path: &str, body: &[u8]) -> Response {
        let locked = self.locked();
        self.access().lock(locked);
        self.answer(method, path, body, locked)
    }

    /// For who holds the cable of the device, who could as well replace all that is in it: nothing is locked, and a
    /// network given this way is one of the owner.
    pub fn handle_at_device(&mut self, method: &str, path: &str, body: &[u8]) -> Response {
        self.answer(method, path, body, false)
    }

    fn answer(&mut self, method: &str, path: &str, body: &[u8], locked: bool) -> Response {
        if locked && !super::open_when_locked(method, path) {
            return Response::error(403, "locked", "the device is not on a network of its owner");
        }
        match (method, path) {
            ("GET", "/api/state") => Response::json(&self.state(locked)),

            ("GET", "/api/config") => Response::json(&self.config.without_secrets()),
            ("PUT", "/api/config") => with(body, |mut config: Config| {
                config.keep_secrets(&self.config);
                match config.check().and_then(|()| self.check_board(&config)) {
                    Ok(()) => Response::done(self.set_config(config)),
                    Err(e) => Response::error(400, "invalid", &e),
                }
            }),

            // Alone, for the installation page and for the first page, which know no other setting.
            ("PUT", "/api/language") => with(body, |language: String| {
                let config = Config { language, ..self.config.clone() };
                match config.check() {
                    Ok(()) => Response::done(self.set_config(config)),
                    Err(e) => Response::error(400, "invalid", &e),
                }
            }),

            // With the camera settings received, to try them before storing them.
            ("POST", "/api/photo") => with(body, |camera: Camera| match camera.check() {
                Ok(()) => Response::photo(self.photo(&camera)),
                Err(e) => Response::error(400, "invalid", &e),
            }),
            ("GET", "/api/reference.jpg") => Response::stored(self.reference()),
            ("POST", "/api/reference") => Response::photo(self.take_reference()),
            // This and `PUT /api/history` restore a backup.
            ("PUT", "/api/reference.jpg") => match pipeline::check_photo(body) {
                Ok(()) => Response::done(self.set_reference(body)),
                Err(e) => Response::error(400, "invalid", &e),
            },

            // A photo used instead of the camera, to try the device without a meter.
            ("PUT", "/api/test.jpg") => match pipeline::check_photo(body) {
                Ok(()) => Response::done(self.set_test_photo(Some(body))),
                Err(e) => Response::error(400, "invalid", &e),
            },
            ("DELETE", "/api/test.jpg") => Response::done(self.set_test_photo(None)),

            // Made-up values, to see the pages after a month of readings.
            ("PUT", "/api/demo") => match self.start_demo(body) {
                Ok(()) => Response::json(&json!({})),
                Err(e) => Response::error(400, "invalid", &e),
            },
            ("PUT", "/api/demo/sent") => with(body, |sent| match self.send_demo(sent) {
                Ok(()) => Response::json(&json!({})),
                Err(e) => Response::error(400, "invalid", &e),
            }),
            ("PUT", "/api/demo/places") if self.demo.is_none() => {
                Response::error(400, "invalid", "there is no demonstration")
            }
            ("PUT", "/api/demo/places") => with(body, |places| match self.set_example(places) {
                Ok(()) => Response::json(&json!({})),
                Err(e) => Response::error(400, "invalid", &e),
            }),
            ("DELETE", "/api/demo") => Response::done(self.stop_demo()),

            ("POST", "/api/read") if !self.config.has_regions() => {
                Response::error(409, "no_regions", "no digit and no needle to read")
            }
            ("POST", "/api/read") => Response::json(&self.read()),
            ("GET", "/api/last.jpg") => {
                Response::stored((!self.last_photo.is_empty()).then(|| outside(&self.last_photo)))
            }
            ("GET", "/api/history") => Response::json(&self.history),
            ("PUT", "/api/history") => match History::received(body) {
                Ok(history) if history.is_sound() => Response::done(self.set_history(history)),
                Ok(_) => Response::error(400, "invalid", "hours: not in order, or too many"),
                Err(e) => Response::error(400, "invalid", &e),
            },
            ("PUT", path) if path.starts_with(PIN) => with(body, |Level { level }| {
                if level > 100 {
                    return Response::error(400, "invalid", "level: from 0 to 100");
                }
                match self.set_pin(&path[PIN.len()..], level) {
                    Some(Ok(())) => Response::json(&json!({})),
                    Some(Err(e)) => Response::error(500, "pin", &e),
                    None => Response::error(404, "not_found", "no output with this name"),
                }
            }),
            ("PUT" | "DELETE", path) if path.starts_with(MODEL) => {
                let name = &path[MODEL.len()..];
                if method == "PUT" {
                    match models::check(name, body) {
                        // Most often because its memory is full.
                        Ok(()) => match self.add_model(name, body) {
                            Err(e) => Response::error(507, "full", &e),
                            done => Response::done(done),
                        },
                        Err(e) => Response::error(400, "invalid", &e),
                    }
                } else if self.config.uses_model(name) {
                    Response::error(409, "invalid", "this model is in use")
                } else if self.models.iter().flatten().any(|known| known == name)
                    && !models::included_names().contains(&name)
                {
                    Response::done(self.remove_model(name))
                } else {
                    Response::error(404, "not_found", path)
                }
            }
            ("GET", path) if path.starts_with("/api/archive") => {
                let rest = &path["/api/archive".len()..];
                match self
                    .board
                    .card()
                    .filter(|card| card.ready)
                    .and_then(|card| archive::find(&card.folder, rest))
                {
                    Some(Found::List(list)) => Response::json(&list),
                    Some(Found::File(content_type, body)) => Response { status: 200, content_type, body },
                    None => Response::error(404, "not_found", path),
                }
            }
            ("POST", "/api/card/format") if self.board.card().is_none() => {
                Response::error(404, "no_card", "no memory card")
            }
            ("POST", "/api/card/format") => match self.format_card() {
                Ok(()) => Response::json(&json!({})),
                Err(e) => Response::error(500, "card", &e),
            },
            // The state then tells how it goes.
            ("POST", "/api/release") => match self.look_for_update() {
                Ok(()) => Response::json(&json!({})),
                Err(e) => Response::error(409, "update", &e),
            },
            ("POST", "/api/release/install") => match self.install_update() {
                Ok(()) => Response::json(&json!({})),
                Err(e) => Response::error(409, "update", &e),
            },
            ("GET", "/api/log") => Response::text(journal::text()),
            ("GET", "/metrics") => Response::text(self.metrics()),
            ("PUT", "/api/value") => with(body, |Value { id, value }| {
                if value < 0.0 {
                    return Response::error(400, "invalid", "value: must be positive");
                }
                let id = id.or_else(|| Some(self.config.values.first()?.id.clone())).unwrap_or_default();
                let done = self.set_previous(&id, value).map(Response::done);
                done.unwrap_or_else(|| Response::error(404, "not_found", "no value with this id"))
            }),

            ("GET", "/api/networks") => match self.board.networks() {
                Ok(networks) => Response::json(&networks),
                Err(e) => Response::error(503, "network", &e),
            },
            ("GET", "/api/network") => Response::json(&self.board.troubles()),
            ("PUT", "/api/network") => with(body, |Join { name, password, later }| {
                if !(1..=32).contains(&name.len()) || check_password(&password).is_err() {
                    return Response::error(400, "invalid", "name or password: wrong length");
                }
                let mut wifi = self.board.wifi();
                let kept = if locked && !wifi.is_sure(&name, &password) {
                    wifi.suggest(&name, &password)
                } else if later {
                    wifi.remember(&name, &password)
                } else {
                    wifi.choose(&name, &password);
                    true
                };
                if !kept {
                    return Response::error(409, "many_networks", "forget a network first");
                }
                Response::done(self.set_wifi(&wifi, !later))
            }),
            ("GET", "/api/wifi") => {
                let wifi = self.board.wifi();
                let WifiConfig { alone, open, ref password, .. } = wifi;
                let secured = !password.is_empty();
                Response::json(
                    &json!({ "known": wifi.names(), "alone": alone, "open": open, "secured": secured }),
                )
            }
            ("PUT", "/api/wifi") => with(body, |WifiForm { known, alone, open, password }| {
                let before = self.board.wifi();
                let password = password.unwrap_or_else(|| before.password.clone());
                if let Err(e) = check_password(&password) {
                    return Response::error(400, "invalid", &e);
                }
                let known = before.named(&known);
                let wifi = WifiConfig { known, alone, open, password, ..before.clone() };
                // The network joined must not go away for a change that can wait.
                let restart = (wifi.alone, &wifi.password) != (before.alone, &before.password);
                Response::done(self.set_wifi(&wifi, restart))
            }),
            // Those who come with a phone give the time when no server does.
            ("PUT", "/api/time") => with(body, |Time { time }| {
                if !(FIRST_TIME..LAST_TIME).contains(&time) {
                    return Response::error(400, "invalid", "time: in the past, or too far");
                }
                // While the settings are locked, a clock that is right stays so.
                if self.board.time().is_some() && (locked || self.board.state().network.is_some()) {
                    return Response::error(409, "invalid", "the clock is set already");
                }
                Response::done(self.board.set_time(time))
            }),
            // A name, or `null` to find it by itself.
            ("PUT", "/api/board") => with(body, |name: Option<String>| {
                if name.as_ref().is_some_and(|name| !self.board.boards().contains(&name.as_str())) {
                    return Response::error(400, "invalid", "board: not one that this firmware knows");
                }
                let done = self.board.set_board(name.as_deref());
                if done.is_ok() {
                    self.board.restart();
                }
                Response::done(done)
            }),
            // An address, or `null` for the one of the router.
            ("PUT", "/api/address") => {
                with(body, |fixed: Option<Addressing>| match fixed.map_or(Ok(()), |fixed| fixed.check()) {
                    Ok(()) => Response::done(self.board.set_address(fixed)),
                    Err(e) => Response::error(400, "invalid", &e),
                })
            }
            ("GET", "/api/crash") => match self.board.crash_report() {
                Some(report) => Response {
                    status: 200,
                    content_type: "application/octet-stream",
                    body: report::without(report, &self.secrets()),
                },
                None => Response::error(404, "not_found", "no report"),
            },
            ("DELETE", "/api/crash") => {
                self.board.forget_crash();
                Response::json(&json!({}))
            }
            // Says what to do with the Wi-Fi, so that nothing is erased by mistake.
            ("POST", "/api/reset") => with(body, |Erase { keep_wifi }| Response::done(self.erase(keep_wifi))),
            ("POST", "/api/restart") => {
                self.board.restart();
                Response::json(&json!({}))
            }
            _ => Response::error(404, "not_found", path),
        }
    }

    /// `hidden`: what the meter shows stays unsaid, as does the key of what happens. Whoever is near the device could
    /// see whether someone is at home.
    pub(crate) fn state(&self, hidden: bool) -> serde_json::Value {
        let (previous, last) = if hidden { (Map::new(), &[][..]) } else { (self.previous(), &self.last[..]) };
        json!({
            "version": VERSION,
            "time": self.board.time(),
            "device": self.board.state(),
            "configured": self.config.has_regions(),
            "reading": false,
            "next_reading": self.idle(),
            "previous": previous,
            "last": last,
            "mqtt": self.link,
            "influx": self.influx,
            "webhook": self.webhook,
            "card": self.board.card(),
            "archive": self.archive,
            "update": self.update.state(),
            "free_pins": self.board.free_pins(),
            "boards": self.board.boards(),
            "pins": self.pin_states(),
            "live": self.live_key().filter(|_| !hidden),
            "steps": self.steps,
            "steps_speed": self.steps_speed,
            "reference": self.reference,
            "test_photo": self.testing,
            "locked": self.locked(),
            "demo": self.demo.is_some(),
            "demo_sent": self.demo.as_ref().is_some_and(|demo| demo.sent),
            "demo_places": self.example.as_ref().filter(|_| !hidden).map(|example| &example.places),
            "included_models": models::included_names(),
            "digit_models": self.models[0],
            "needle_models": self.models[1],
        })
    }
}
