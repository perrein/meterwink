//! The whole device without its hardware, on a photo whose value is known.

#[path = "../../reader/tests/sample/mod.rs"]
#[allow(dead_code)]
mod sample;

use std::collections::{BTreeMap, VecDeque};

use meter_app::health::Trouble;
use meter_app::mqtt::{Connection, Event, Message};
use meter_app::services::{Request, Service};
use meter_app::{
    Addressing, App, Board, Camera, Card, Crash, Fetched, FreePin, Gate, Light, Network, OnBoard, PinConfig,
    Power, Reset, Shown, State, WifiConfig, WifiState,
};
use serde_json::{Value, json};

#[derive(Default)]
struct Bench {
    files: BTreeMap<String, Vec<u8>>,
    uptime: u64,
    broken_camera: bool,
    shown: Option<Shown>,
    /// The states that pages could get while a photo was taken.
    meanwhile: Vec<Value>,
    /// Those that come before the usual one.
    photos: VecDeque<Vec<u8>>,
    taken: u32,
    /// How long each takes.
    seconds: u64,
    rests: u32,
    no_clock: bool,
    crashed: bool,
    wifi: WifiConfig,
    offline: bool,
    set_time: Option<i64>,
    restarts: u32,
    connection: Option<Connection>,
    messages: Vec<Message>,
    events: VecDeque<Event>,
    identity: (String, String),
    card: Option<Card>,
    fixed: Option<Addressing>,
    board: Option<String>,
    pins: Vec<PinConfig>,
    power: Power,
    written: Vec<(u8, u8)>,
    changes: VecDeque<(u8, bool)>,
    lights: Vec<Light>,
    requests: Vec<Request>,
    answers: VecDeque<(Service, Result<(), String>)>,
    urls: Vec<String>,
    /// The one given with the last firmware asked for.
    signature: Vec<u8>,
    fetched: VecDeque<Fetched>,
    asked_reset: Option<Reset>,
    welcomes: u32,
    report: Option<Vec<u8>>,
    /// The device is on no network of its owner.
    stray: bool,
    /// The network of the device was asked for with the button.
    welcomed: bool,
    /// Nothing more can be stored.
    full: bool,
}

impl Board for &mut Bench {
    fn photo(&mut self, _: &Camera) -> Result<Vec<u8>, String> {
        if let Some(shown) = &self.shown {
            let state = shown.get("/api/state").and_then(|state| serde_json::from_slice(&state.body).ok());
            self.meanwhile.extend(state);
        }
        self.taken += 1;
        self.uptime += self.seconds;
        if self.broken_camera {
            return Err("unplugged".into());
        }
        Ok(self.photos.pop_front().unwrap_or_else(|| sample::PHOTO.into()))
    }
    fn rest(&mut self) {
        self.rests += 1;
    }
    fn load(&mut self, name: &str) -> Option<Vec<u8>> {
        self.files.get(name).cloned()
    }
    fn store(&mut self, name: &str, content: &[u8]) -> Result<(), String> {
        if self.full {
            return Err("no space left".into());
        }
        self.files.insert(name.into(), content.into());
        Ok(())
    }
    fn remove(&mut self, name: &str) -> Result<(), String> {
        self.files.remove(name).map(drop).ok_or_else(|| "missing".into())
    }
    fn files(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }
    fn card(&self) -> Option<Card> {
        self.card.clone()
    }
    fn format_card(&mut self) -> Result<(), String> {
        let card = self.card.as_mut().ok_or("no card")?;
        (card.ready, card.free) = (true, card.size);
        Ok(())
    }
    fn time(&self) -> Option<i64> {
        (!self.no_clock).then_some(1_800_000_000 + self.uptime as i64)
    }
    fn set_time(&mut self, time: i64) -> Result<(), String> {
        self.set_time = Some(time);
        Ok(())
    }
    fn uptime(&self) -> u64 {
        self.uptime
    }
    fn state(&self) -> State {
        let address = String::new();
        let network = Network { name: "home".into(), signal: -50, secured: true };
        State {
            board: "bench",
            board_chosen: self.board.is_some(),
            camera: Some("OV2640"),
            lamp: true,
            chip: "esp32",
            id: "meter-1".into(),
            uptime: self.uptime,
            free_memory: 0,
            speed: self.power.speed,
            temperature: Some(45),
            network: (!self.offline).then_some(network),
            wifi: WifiState {
                alone: self.wifi.alone,
                trusted: !self.stray,
                welcome: self.welcomed,
                ..WifiState::default()
            },
            address,
            addressing: self.fixed,
            fixed_address: self.fixed.is_some(),
            most_zoom: 320,
            crash: self.crashed.then(|| Crash { reason: "test".into(), report: false }),
        }
    }
    fn networks(&mut self) -> Result<Vec<Network>, String> {
        Ok(Vec::new())
    }
    fn wifi(&self) -> WifiConfig {
        self.wifi.clone()
    }
    fn troubles(&self) -> Vec<Trouble> {
        Vec::new()
    }
    fn set_wifi(&mut self, config: &WifiConfig) -> Result<(), String> {
        self.wifi = config.clone();
        Ok(())
    }
    fn set_address(&mut self, fixed: Option<Addressing>) -> Result<(), String> {
        self.fixed = fixed;
        Ok(())
    }
    fn identify(&mut self, name: &str, time_server: &str) {
        self.identity = (name.into(), time_server.into());
    }
    fn request(&mut self, request: Request) -> Result<(), String> {
        self.requests.push(request);
        Ok(())
    }
    fn answer(&mut self) -> Option<(Service, Result<(), String>)> {
        self.answers.pop_front()
    }
    fn fetch_release(&mut self, url: &str) -> Result<(), String> {
        self.urls.push(url.into());
        Ok(())
    }
    fn fetch_firmware(&mut self, url: &str, signature: &[u8]) -> Result<(), String> {
        self.urls.push(url.into());
        self.signature = signature.into();
        Ok(())
    }
    fn fetched(&mut self) -> Option<Fetched> {
        self.fetched.pop_front()
    }
    fn connect(&mut self, connection: Option<&Connection>) -> Result<(), String> {
        self.connection = connection.cloned();
        Ok(())
    }
    fn publish(&mut self, message: &Message) -> Result<(), String> {
        self.messages.push(message.clone());
        Ok(())
    }
    fn event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }
    fn set_power(&mut self, power: &Power) {
        self.power = power.clone();
    }
    fn free_pins(&self) -> &'static [FreePin] {
        &[
            FreePin { number: 0, input_only: true, on_board: Some(OnBoard::Button) },
            FreePin { number: 1, input_only: false, on_board: None },
            FreePin { number: 2, input_only: false, on_board: Some(OnBoard::Light) },
            FreePin { number: 14, input_only: false, on_board: None },
        ]
    }
    fn boards(&self) -> Vec<&'static str> {
        vec!["bench", "other"]
    }
    fn set_board(&mut self, name: Option<&str>) -> Result<(), String> {
        self.board = name.map(Into::into);
        Ok(())
    }
    fn set_pins(&mut self, pins: &[PinConfig]) -> Vec<(u8, String)> {
        self.pins = pins.into();
        Vec::new()
    }
    fn write_pin(&mut self, number: u8, level: u8) -> Result<(), String> {
        self.written.push((number, level));
        Ok(())
    }
    fn pin_change(&mut self) -> Option<(u8, bool)> {
        self.changes.pop_front()
    }
    fn show(&mut self, light: Light) {
        if self.lights.last() != Some(&light) {
            self.lights.push(light);
        }
    }
    fn crash_report(&mut self) -> Option<Vec<u8>> {
        self.report.clone()
    }
    fn forget_crash(&mut self) {}
    fn asked_reset(&mut self) -> Option<Reset> {
        self.asked_reset.take()
    }
    fn welcome(&mut self) -> Result<(), String> {
        self.welcomes += 1;
        self.fixed = None;
        Ok(())
    }
    fn restart(&mut self) {
        self.restarts += 1;
    }
}

fn call(app: &mut App<&mut Bench>, method: &str, path: &str, body: Value) -> (u16, Value) {
    let response = app.handle(method, path, body.to_string().as_bytes());
    (response.status, serde_json::from_slice(&response.body).unwrap_or_default())
}

fn sample_config() -> Value {
    let rect = |r: &meter_vision::Region| json!({"x": r.x, "y": r.y, "width": r.width, "height": r.height});
    json!({
        "markers": sample::MARKERS.iter().map(rect).collect::<Vec<_>>(),
        "values": [{
            "digits": sample::DIGITS.iter().map(rect).collect::<Vec<_>>(),
            "needles": sample::NEEDLES.iter().map(rect).collect::<Vec<_>>(),
            "meter": {"decimal_shift": -1, "extended_resolution": false},
        }],
    })
}

#[test]
fn a_camera_on_its_side() {
    let mut bench = Bench { photos: vec![sample::STANDING.to_vec(); 2].into(), ..Bench::default() };
    let mut app = App::new(&mut bench);
    assert_eq!(app.handle("POST", "/api/reference", b"").body, sample::STANDING);
    let mut config = sample_config();
    config["rotation"] = json!(90);
    config["camera"] = json!({"portrait": true});
    assert_eq!(call(&mut app, "PUT", "/api/config", config), (200, json!({})));
    let (_, last) = call(&mut app, "POST", "/api/read", json!(null));
    assert_eq!((&last[0]["status"], &last[0]["value"]), (&json!("valid"), &json!(sample::VALUE)));
}

#[test]
fn from_a_new_device_to_a_value() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!((&state["configured"], &state["last"]), (&json!(false), &json!([])));
    assert_eq!(call(&mut app, "POST", "/api/read", json!(null)).0, 409);
    assert_eq!(call(&mut app, "GET", "/api/reference.jpg", json!(null)).0, 404);
    assert_eq!(state["reference"], json!(null));

    assert_eq!(app.handle("POST", "/api/reference", b"").body, sample::PHOTO);
    let mark = call(&mut app, "GET", "/api/state", json!(null)).1["reference"].clone();
    assert!(mark.is_u64());
    assert_eq!(call(&mut app, "PUT", "/api/config", sample_config()), (200, json!({})));
    let (status, last) = call(&mut app, "POST", "/api/read", json!(null));
    let last = &last[0];
    assert_eq!((status, &last["status"], &last["value"]), (200, &json!("valid"), &json!(sample::VALUE)));
    assert_eq!(last["seen"]["digits"].as_array().map(Vec::len), Some(6));
    assert_eq!(last["seen"]["transform"], json!([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    let (_, history) = call(&mut app, "GET", "/api/history", json!(null));
    let past = &history["values"][0];
    assert_eq!(past["hours"], json!([[500_000, 1603.1476]]));
    assert_eq!(past["readings"][0]["status"], json!("valid"));
    // The pages keep the photo as long as its mark is the same.
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["reference"], mark);
    drop(app);
    assert_eq!(call(&mut App::new(&mut bench), "GET", "/api/state", json!(null)).1["reference"], mark);

    // Settings and value survive a restart, and readings happen by themselves.
    bench.uptime = 0;
    let mut app = App::new(&mut bench);
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!((&state["configured"], &state["previous"]), (&json!(true), &json!({"main": 1603.1476})));
    assert_eq!(app.idle(), Some(20));
    app.tick();
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["last"], json!([]));
    drop(app);
    let mut app = App::new(&mut bench);
    app.handle("PUT", "/api/value", br#"{"value": 1604}"#);
    let (_, last) = call(&mut app, "POST", "/api/read", json!(null));
    let last = &last[0];
    assert_eq!((&last["status"], &last["value"]), (&json!("decreased"), &json!("1604.0000")));
    assert_eq!(last["raw"], json!(format!("0{}", sample::VALUE)));
}

#[test]
fn pages_open_during_a_reading() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    call(&mut app, "PUT", "/api/value", json!({"value": 1603}));
    let shown = app.shown();
    app.board_mut().shown = Some(shown.clone());
    app.handle("POST", "/api/read", b"");
    let meanwhile = app.board_mut().meanwhile.clone();
    assert_eq!(meanwhile.len(), 1);
    assert_eq!(meanwhile[0]["reading"], json!(true));
    assert_eq!(meanwhile[0]["previous"], json!({"main": 1603.0}));
    // The device answers again by itself, with the new value.
    assert!(shown.get("/api/state").is_none() && shown.get("/api/history").is_none());
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["reading"], json!(false));
}

#[test]
fn stores_when_the_value_was_last_seen() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    let mut stored_after = |seconds: u64| {
        app.board_mut().uptime += seconds;
        app.handle("POST", "/api/read", b"");
        let stored: Value = serde_json::from_slice(&app.board_mut().files["previous.json"]).unwrap();
        stored[0]["time"].as_i64().unwrap() - 1_800_000_000
    };
    // Not at each reading: the value is the same.
    assert_eq!([stored_after(0), stored_after(300), stored_after(300), stored_after(300)], [0, 0, 600, 600]);
}

#[test]
fn a_restart_does_not_move_what_was_used_to_the_next_hour() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    // At the start of the hour the meter showed less.
    call(&mut app, "PUT", "/api/history", json!({"values": [{"id": "main", "hours": [[500_000, 529.9]]}]}));
    let hours = |app: &mut App<&mut Bench>| {
        call(app, "GET", "/api/history", json!(null)).1["values"][0]["hours"].clone()
    };
    app.handle("POST", "/api/read", b"");
    assert_eq!(hours(&mut app), json!([[500_000, 1603.1476]]));
    drop(app);
    // The same hour is not stored again, but the last value was.
    let mut app = App::new(&mut bench);
    assert_eq!(hours(&mut app), json!([[500_000, 1603.1476]]));
}

#[test]
fn failures_are_explained() {
    let mut bench = Bench { broken_camera: true, ..Bench::default() };
    let mut app = App::new(&mut bench);
    call(
        &mut app,
        "PUT",
        "/api/config",
        json!({"values": [{"digits": [{"x": 0, "y": 0, "width": 20, "height": 32}]}]}),
    );
    let (_, last) = call(&mut app, "POST", "/api/read", json!(null));
    let last = &last[0];
    assert_eq!((&last["status"], &last["detail"]), (&json!("photo"), &json!("unplugged")));
    let camera = json!({"lamp": 10});
    assert_eq!(call(&mut app, "POST", "/api/photo", camera).0, 503);
}

#[test]
fn refuses_wrong_settings() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    let area = |x: u32| json!({"x": x, "y": 0, "width": 20, "height": 32});
    for (config, field) in [
        (json!({"values": [{"digits": [area(621)]}]}), "digits"),
        (json!({"values": [{"digits": [area(70_000)]}]}), "values.digits.x"),
        (json!({"values": [{"digits": vec![area(0); 13]}]}), "digits"),
        (json!({"markers": [area(0)]}), "markers"),
        (json!({"markers": [area(0), area(10)]}), "markers"),
        (json!({"interval": 1441}), "interval"),
        (json!({"pins": [{"number": 9, "name": "a", "role": "input"}]}), "pins.number"),
        (json!({"pins": [{"number": 0, "name": "a", "role": "switch"}]}), "pins.role"),
        (json!({"pins": [{"number": 1, "name": "A b", "role": "input"}]}), "pins.name"),
        (
            json!({"pins": [
                {"number": 1, "name": "a", "role": "input"}, {"number": 1, "name": "b", "role": "input"}
            ]}),
            "used twice",
        ),
        (json!({"name": "My meter"}), "name"),
        (json!({"time_server": "a b"}), "time_server"),
        (json!({"camera": {"contrast": 3}}), "contrast"),
        (json!({"camera": {"zoom": 90}}), "camera.zoom"),
        (json!({"influx": {"enabled": true, "server": "http://a"}}), "influx.database"),
        (json!({"webhook": {"enabled": true, "url": "a"}}), "webhook.url"),
        (json!({"mqtt": {"authority": "x"}}), "mqtt.authority"),
        (json!({"webhook": {"certificate": CERTIFICATE}}), "webhook.certificate_key"),
        (json!({"influx": {"certificate_key": "x"}}), "influx.certificate_key"),
        (json!({"access": {"enabled": true, "password": "short"}}), "access.password"),
        (json!({"rotation": 1e9}), "rotation"),
        (json!({"digit_model": "x"}), "digit_model"),
        (json!({"camera": {"exposure": -128}}), "exposure"),
        (json!({"values": [{"meter": {"decimal_shift": -128}}]}), "decimal_shift"),
        (json!({"values": [{"meter": {"rate_limit": {"per_minute": -1.0}}}]}), "rate_limit"),
        (json!({"mqtt": {"enabled": true}}), "mqtt.server"),
        (json!({"values": []}), "values"),
        (json!({"values": [{"id": "pin"}]}), "values.id"),
        (json!({"values": [{"id": "a", "name": "A"}, {"id": "a", "name": "B"}]}), "values.id"),
        (json!({"values": [{"id": "a", "name": "A"}, {"id": "b", "name": "A"}]}), "values.name"),
        (json!({"values": [{"id": "a"}, {"id": "b", "name": "B"}]}), "values.name"),
        (json!({"typo": 1}), "typo"),
    ] {
        let (status, error) = call(&mut app, "PUT", "/api/config", config);
        assert_eq!(status, 400);
        assert!(error["detail"].as_str().is_some_and(|d| d.contains(field)), "{field}: {error}");
    }
    let too_short = json!({"name": "home", "password": "short"});
    assert_eq!(call(&mut app, "PUT", "/api/network", too_short).0, 400);
    let valid = json!({"name": "home", "password": "long enough"});
    assert_eq!(call(&mut app, "PUT", "/api/network", valid).0, 200);
    drop(app);
    assert_eq!((bench.wifi.known[0].name.as_str(), bench.restarts), ("home", 1));
    assert!(bench.files.is_empty());
}

#[test]
fn several_networks_or_none() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    for name in ["garden", "home"] {
        let network = json!({"name": name, "password": "a password"});
        assert_eq!(call(&mut app, "PUT", "/api/network", network).0, 200);
    }
    let (_, wifi) = call(&mut app, "GET", "/api/wifi", json!(null));
    assert_eq!(wifi, json!({"known": ["home", "garden"], "alone": false, "open": false, "secured": false}));
    // Kept for later: behind the others, and the device stays where it is.
    let later = |name: &str| json!({"name": name, "password": "of later", "later": true});
    assert_eq!(call(&mut app, "PUT", "/api/network", later("new router")).0, 200);
    let names = |app: &mut App<&mut Bench>| {
        app.board_mut().wifi.known.iter().map(|known| known.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(
        (names(&mut app), app.board_mut().restarts),
        (vec!["home".into(), "garden".into(), "new router".into()], 2)
    );
    for i in 3..10 {
        assert_eq!(call(&mut app, "PUT", "/api/network", later(&i.to_string())).0, 200);
    }
    let (status, error) = call(&mut app, "PUT", "/api/network", later("one too many"));
    assert_eq!((status, error["error"].as_str()), (409, Some("many_networks")));
    let keep = json!({"known": ["home", "garden"], "alone": false, "open": false});
    assert_eq!(call(&mut app, "PUT", "/api/wifi", keep).0, 200);
    assert_eq!((names(&mut app), app.board_mut().restarts), (vec!["home".to_owned(), "garden".into()], 2));
    app.board_mut().wifi.note_open("solar", false);
    // The other order, with an unknown name: no restart is needed.
    let form = json!({"known": ["garden", "home", "typo"], "alone": false, "open": true});
    assert_eq!(call(&mut app, "PUT", "/api/wifi", form).0, 200);
    let short = json!({"known": [], "alone": true, "open": true, "password": "short"});
    assert_eq!(call(&mut app, "PUT", "/api/wifi", short).0, 400);
    assert_eq!(app.board_mut().restarts, 2);
    assert_eq!(app.board_mut().wifi.known[0].password, "a password");
    assert_eq!(app.board_mut().wifi.nowhere, ["solar"]);

    let alone = json!({"known": ["garden"], "alone": true, "open": false, "password": "of the device"});
    assert_eq!(call(&mut app, "PUT", "/api/wifi", alone.clone()).0, 200);
    assert_eq!(app.board_mut().restarts, 3);
    // The password stays when it is not given.
    let mut again = alone;
    again.as_object_mut().unwrap().remove("password");
    assert_eq!(call(&mut app, "PUT", "/api/wifi", again).0, 200);
    let board = app.board_mut();
    assert_eq!((board.wifi.password.as_str(), board.restarts), ("of the device", 3));
}

#[test]
fn a_camera_setting_is_checked_before_it_is_tried() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    for (wrong, value) in [("warm_up", 255), ("zoom", 9000), ("exposure", 100), ("lamp", 200)] {
        assert_eq!(call(&mut app, "POST", "/api/photo", json!({wrong: value})).0, 400, "{wrong}");
    }
    assert_eq!(app.board_mut().taken, 0);
    assert_eq!(app.handle("POST", "/api/photo", b"{}").status, 200);
}

#[test]
fn a_phone_gives_the_time_without_a_network() {
    let mut bench = Bench { no_clock: true, ..Bench::default() };
    let mut app = App::new(&mut bench);
    for wrong in [12, 5_000_000_000_i64, i64::MAX] {
        assert_eq!(call(&mut app, "PUT", "/api/time", json!({"time": wrong})).0, 400, "{wrong}");
    }
    assert_eq!(call(&mut app, "PUT", "/api/time", json!({"time": 1_800_000_000})).0, 200);
    assert_eq!(app.board_mut().set_time, Some(1_800_000_000));
    // The time of a server is better.
    app.board_mut().no_clock = false;
    assert_eq!(call(&mut app, "PUT", "/api/time", json!({"time": 1_900_000_000})).0, 409);
    app.board_mut().offline = true;
    assert_eq!(call(&mut app, "PUT", "/api/time", json!({"time": 1_900_000_000})).0, 200);
}

#[test]
fn a_failed_reading_waits_for_the_next_one() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    (config["interval"], config["attempts"]) = (json!(5), json!(2));
    call(&mut app, "PUT", "/api/config", config);
    app.board_mut().broken_camera = true;
    app.board_mut().taken = 0;
    // Every second for an hour, and no more than two photos every five minutes.
    let start = app.board_mut().uptime;
    let mut times = Vec::new();
    for second in 1..=3600 {
        app.board_mut().uptime = start + second;
        let before = app.board_mut().taken;
        app.tick();
        match app.board_mut().taken - before {
            0 => {}
            photos => times.push((second, photos)),
        }
    }
    assert!((11..=12).contains(&times.len()), "{times:?}");
    assert!(times.iter().all(|(_, photos)| *photos == 2), "{times:?}");
    assert!(times.windows(2).all(|pair| pair[1].0 - pair[0].0 >= 300), "{times:?}");
}

#[test]
fn no_network_is_only_a_problem_when_one_is_wanted() {
    let mut bench = Bench { offline: true, ..Bench::default() };
    let mut app = App::new(&mut bench);
    app.board_mut().uptime = 11;
    app.tick();
    app.board_mut().wifi.alone = true;
    app.board_mut().uptime = 22;
    app.tick();
    assert_eq!(app.board_mut().lights, [Light::Offline, Light::Off]);
}

#[test]
fn the_server_of_the_values_is_joined_when_the_network_comes_back() {
    let mut bench = Bench { offline: true, ..Bench::default() };
    let mut app = App::new(&mut bench);
    let mqtt = json!({"mqtt": {"enabled": true, "server": "ha.local"}});
    assert_eq!(call(&mut app, "PUT", "/api/config", mqtt).0, 200);
    app.tick();
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["mqtt"], "off");
    app.board_mut().offline = false;
    app.tick();
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["mqtt"], "connecting");
}

/// Handles an event, and returns the messages sent since the last call by topic.
fn sent(app: &mut App<&mut Bench>, event: Option<Event>) -> BTreeMap<String, String> {
    app.board_mut().events.extend(event);
    app.tick();
    app.board_mut().messages.drain(..).map(|m| (m.topic, m.payload)).collect()
}

#[test]
fn sends_the_values() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    let mqtt = json!({"enabled": true, "server": "ha.local", "user": "me", "password": "secret"});
    config["mqtt"] = mqtt;
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 200);
    let connection = app.board_mut().connection.clone().unwrap();
    assert_eq!((connection.url.as_str(), connection.password.as_str()), ("mqtt://ha.local:1883", "secret"));
    call(&mut app, "POST", "/api/read", json!(null));
    assert!(sent(&mut app, Some(Event::Refused)).is_empty());
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["mqtt"], json!("refused"));

    // Everything is sent once connected.
    let messages = sent(&mut app, Some(Event::Connected));
    assert_eq!(messages["meter/status"], "online");
    let state: Value = serde_json::from_str(&messages["meter/state"]).unwrap();
    assert_eq!((&state["value"], &state["status"]), (&json!(1603.1476), &json!("valid")));
    assert_eq!(state["temperature"], json!(45));
    assert_eq!((&state["time"], &state["signal"]), (&json!("2027-01-15T08:00:00Z"), &json!(-50)));
    let device: Value = serde_json::from_str(&messages["homeassistant/device/meter-1/config"]).unwrap();
    let value = &device["components"]["value"];
    assert_eq!((&value["device_class"], &value["unit_of_measurement"]), (&json!("water"), &json!("m³")));
    assert_eq!(value["value_template"], json!("{{ value_json.value }}"));
    assert_eq!(device["components"]["temperature"]["device_class"], json!("temperature"));
    assert_eq!((&device["state_topic"], &value["name"]), (&json!("meter/state"), &json!(null)));

    // The commands.
    let received =
        |topic: &str, payload: &str| Event::Received { topic: topic.into(), payload: payload.into() };
    assert!(sent(&mut app, Some(received("meter/read", "PRESS"))).contains_key("meter/state"));
    let messages = sent(&mut app, Some(received("meter/set_value", "1604")));
    assert!(messages["meter/state"].contains("decreased"));
    // A server that retains it would give it again at each connection.
    assert_eq!(messages["meter/set_value"], "");
    // Several at once are only worth one reading.
    let before = call(&mut app, "GET", "/api/history", json!(null)).1["values"][0]["readings"].clone();
    app.board_mut().events.extend([received("meter/read", ""), received("meter/read", "")]);
    app.tick();
    let after = call(&mut app, "GET", "/api/history", json!(null)).1["values"][0]["readings"].clone();
    let count = |readings: &Value| readings.as_array().map(Vec::len);
    assert_eq!(count(&after), count(&before).map(|count| count + 1));

    // The password is not given back, and does not follow to another server.
    let (_, shown) = call(&mut app, "GET", "/api/config", json!(null));
    assert_eq!((&shown["mqtt"]["user"], &shown["mqtt"]["password"]), (&json!("me"), &json!(null)));
    call(&mut app, "PUT", "/api/config", shown.clone());
    assert_eq!(app.board_mut().connection.as_ref().unwrap().password, "secret");
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["mqtt"], json!("connected"));
    app.board_mut().messages.clear();
    let mut other = shown;
    other["mqtt"]["server"] = json!("elsewhere");
    call(&mut app, "PUT", "/api/config", other);
    assert_eq!(app.board_mut().connection.as_ref().unwrap().password, "");

    // The server left keeps nothing.
    let messages = sent(&mut app, None);
    let kept = messages.values().filter(|payload| !payload.is_empty()).count();
    assert_eq!((messages.len(), kept), (3, 0));
}

#[test]
fn the_speed_is_a_setting() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    // As soon as it starts.
    assert_eq!(app.board_mut().power, Power::default());
    let mut config = sample_config();
    config["power"] = json!({"speed": 160, "rest": false, "wifi_rest": false});
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 200);
    assert_eq!(app.board_mut().power, Power { speed: 160, rest: false, wifi_rest: false, board: 0 });
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["device"]["speed"], json!(160));
    // A reading keeps the speed at which it was done.
    call(&mut app, "POST", "/api/read", json!(null));
    config["power"]["speed"] = json!(80);
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 200);
    let state = call(&mut app, "GET", "/api/state", json!(null)).1;
    assert_eq!((&state["steps_speed"], &state["device"]["speed"]), (&json!(160), &json!(80)));
    config["power"]["speed"] = json!(400);
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 400);
}

#[test]
fn sends_to_other_services() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    config["influx"] = json!({"enabled": true, "server": "http://db", "database": "home", "secret": "token"});
    config["webhook"] = json!({"enabled": true, "url": "http://hook", "key": "key", "photo": "always"});
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 200);
    let state = |app: &mut App<&mut Bench>| call(app, "GET", "/api/state", json!(null)).1;
    assert_eq!(state(&mut app)["influx"]["state"], json!("waiting"));
    assert!(app.board_mut().requests.is_empty());
    call(&mut app, "POST", "/api/read", json!(null));
    let requests = std::mem::take(&mut app.board_mut().requests);
    assert_eq!(requests.iter().map(|r| r.method).collect::<Vec<_>>(), ["POST", "POST", "PUT"]);
    assert_eq!(requests[0].body, b"meter value=1603.1476 1800000000");
    let reading: Value = serde_json::from_slice(&requests[1].body).unwrap();
    let reading = &reading[0];
    assert_eq!((&reading["value"], &reading["name"]), (&json!(1603.1476), &json!("meter")));
    assert_eq!(requests[2].body, sample::PHOTO);

    app.board_mut().answers.extend([(Service::Influx, Ok(())), (Service::Webhook, Err("404".into()))]);
    app.tick();
    let now = state(&mut app);
    assert_eq!(now["influx"]["state"], json!("sent"));
    assert_eq!(now["webhook"], json!({"state": "failed", "detail": "404"}));

    // The secrets are not given back. They stay, but not for another server.
    let (_, mut shown) = call(&mut app, "GET", "/api/config", json!(null));
    let text = shown.to_string();
    assert!(!text.contains("token") && !text.contains("\"key\""), "{text}");
    shown["influx"]["field"] = json!("volume");
    shown["webhook"]["url"] = json!("http://elsewhere");
    call(&mut app, "PUT", "/api/config", shown);
    let requests = std::mem::take(&mut app.board_mut().requests);
    assert!(requests[0].headers.contains(&("Authorization", "Token token".into())));
    assert_eq!(requests[1].headers.len(), 1);

    let metrics = String::from_utf8(app.handle("GET", "/metrics", b"").body).unwrap();
    assert!(
        metrics.contains("\nmeter_value{id=\"main\"} 1603.1476\n")
            && metrics.contains("meter_problem{id=\"main\"} 0\n"),
        "{metrics}"
    );
}

/// A device that was set up, has no password and is on no network of its owner only lets one give it a network:
/// whoever reaches it may just be near it.
#[test]
fn a_stored_time_that_makes_no_sense_stops_nothing() {
    let previous = json!([{"id": "main", "value": 12.5, "time": i64::MAX}]).to_string().into_bytes();
    let files = BTreeMap::from([("previous.json".to_string(), previous)]);
    let mut bench = Bench { files, no_clock: true, uptime: 100, ..Bench::default() };
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "PUT", "/api/value", json!({"value": 13})).0, 200);
}

#[test]
fn locked_away_from_the_networks_of_the_owner() {
    let mut bench = Bench { stray: true, ..Bench::default() };
    let mut app = App::new(&mut bench);
    let locked =
        |app: &mut App<&mut Bench>| call(app, "GET", "/api/state", json!(null)).1["locked"] == json!(true);
    // A new device is open to the one who sets it up.
    assert!(!locked(&mut app));
    assert_eq!(call(&mut app, "PUT", "/api/config", json!({"name": "gas"})).0, 200);
    let home = json!({"name": "home", "password": "of my wifi"});
    assert_eq!(call(&mut app, "PUT", "/api/network", home).0, 200);
    assert!(!app.board_mut().wifi.known[0].unproven);
    // As long as this network was never joined, its password may just be wrong: nobody is locked out.
    app.tick();
    assert!(!locked(&mut app) && !app.board_mut().wifi.settled);
    app.board_mut().stray = false;
    app.tick();
    assert!(app.board_mut().wifi.settled);

    // Its network is lost: the one of the device, or an open one, is all that leads to it.
    app.board_mut().stray = true;
    assert!(locked(&mut app) && app.access().is_locked());
    let closed = [
        ("GET", "/api/config"),
        ("PUT", "/api/config"),
        ("PUT", "/api/language"),
        ("GET", "/api/history"),
        ("PUT", "/api/history"),
        ("GET", "/api/log"),
        ("GET", "/metrics"),
        ("GET", "/api/crash"),
        ("GET", "/api/reference.jpg"),
        ("PUT", "/api/reference.jpg"),
        ("GET", "/api/last.jpg"),
        ("GET", "/api/archive"),
        ("POST", "/api/photo"),
        ("POST", "/api/read"),
        ("PUT", "/api/value"),
        ("PUT", "/api/model/dig-other"),
        ("PUT", "/api/pin/lamp"),
        ("PUT", "/api/wifi"),
        ("PUT", "/api/address"),
        ("PUT", "/api/board"),
        ("PUT", "/api/demo"),
        ("PUT", "/api/demo/places"),
        ("POST", "/api/card/format"),
        ("POST", "/api/release/install"),
        ("POST", "/api/update"),
        ("POST", "/api/reset"),
        ("POST", "/api/restart"),
    ];
    for (method, path) in closed {
        let (status, error) = call(&mut app, method, path, json!({"keep_wifi": false}));
        assert_eq!((status, error["error"].as_str()), (403, Some("locked")), "{method} {path}");
        assert!(!meter_app::web::open_when_locked(method, path), "{method} {path}");
    }
    assert_eq!((app.board_mut().restarts, app.board_mut().wifi.known.len()), (1, 1));
    for path in ["/api/state", "/api/networks", "/api/wifi"] {
        assert_eq!(call(&mut app, "GET", path, json!(null)).0, 200, "{path}");
        assert!(meter_app::web::open_when_locked("GET", &format!("{path}?x")));
    }

    // Giving the network of the owner once more, as it is known, changes nothing: it still opens the settings.
    for later in [false, true] {
        let same = json!({"name": "home", "password": "of my wifi", "later": later});
        assert_eq!(call(&mut app, "PUT", "/api/network", same).0, 200);
        assert!(app.board_mut().wifi.trusts("home", "of my wifi"), "{later}");
    }

    // A network can be given, but it does not open the settings: the neighbour could give one too.
    let other = json!({"name": "new router", "password": "its password"});
    assert_eq!(call(&mut app, "PUT", "/api/network", other).0, 200);
    let again = json!({"name": "home", "password": "another one", "later": true});
    assert_eq!(call(&mut app, "PUT", "/api/network", again).0, 200);
    // The one of the owner stays as it was, and first: its router may come back.
    let known = app.board_mut().wifi.clone();
    assert_eq!(
        known.known.iter().map(|k| (k.name.as_str(), k.unproven)).collect::<Vec<_>>(),
        [("home", false), ("home", true), ("new router", true)]
    );
    assert_eq!(known.known[0].password, "of my wifi");
    assert_eq!(call(&mut app, "GET", "/api/wifi", json!(null)).1["known"], json!(["home", "new router"]));
    // Once there, the device works, and stays locked.
    let locks = |name: &str, password: &str| {
        known.locks(&WifiState { trusted: known.trusts(name, password), ..WifiState::default() })
    };
    assert!(locks("new router", "its password") && locks("home", "another one"));
    assert!(!locks("home", "of my wifi"));
    // Nor does giving it again.
    let other = json!({"name": "new router", "password": "its password"});
    assert_eq!(call(&mut app, "PUT", "/api/network", other.clone()).0, 200);
    assert!(!app.board_mut().wifi.trusts("new router", "its password"));

    // Whoever is near learns nothing about the meter, and does not change a clock that is right.
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!((&state["last"], &state["previous"], &state["live"]), (&json!([]), &json!({}), &json!(null)));
    assert_eq!(call(&mut app, "PUT", "/api/time", json!({"time": 4_000_000_000_i64})).0, 409);
    app.board_mut().offline = true;
    assert_eq!(call(&mut app, "PUT", "/api/time", json!({"time": 4_000_000_000_i64})).0, 409);
    app.board_mut().offline = false;

    // Who holds the cable of the device is its owner. The others stay locked out meanwhile.
    let given = app.handle_at_device("PUT", "/api/network", other.to_string().as_bytes());
    assert_eq!(given.status, 200);
    assert!(app.board_mut().wifi.trusts("new router", "its password") && locked(&mut app));
    assert_eq!(app.handle_at_device("GET", "/api/config", b"").status, 200);
    assert!(app.access().is_locked());

    // What opens it: the button of the device, a network of the owner, a password for the pages, or the choice to
    // live without a network.
    app.board_mut().welcomed = true;
    assert!(!locked(&mut app) && !app.access().is_locked());
    app.board_mut().welcomed = false;
    app.board_mut().stray = false;
    assert!(!locked(&mut app));
    let access = json!({"access": {"enabled": true, "password": "long enough"}});
    assert_eq!(call(&mut app, "PUT", "/api/config", access).0, 200);
    app.board_mut().stray = true;
    assert!(!locked(&mut app));
    assert_eq!(call(&mut app, "PUT", "/api/config", json!({"access": {"enabled": false}})).0, 200);
    assert!(locked(&mut app));
    app.board_mut().wifi.alone = true;
    assert!(!locked(&mut app));
    app.board_mut().wifi.alone = false;

    // Holding the button says that the networks are the right ones.
    app.board_mut().asked_reset = Some(Reset::Access);
    app.tick();
    let board = app.board_mut();
    assert_eq!((board.welcomes, board.wifi.known.iter().filter(|k| k.unproven).count()), (1, 0));
}

/// The report of a crash is given to others: no password may be read in it.
#[test]
fn a_crash_report_has_no_password() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "GET", "/api/crash", json!(null)).0, 404);
    let key = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nBKcwggSjAgEAAoIBAQC7\n-----END PRIVATE KEY-----\n";
    let certificate = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n";
    let config = json!({
        "access": {"enabled": true, "user": "me", "password": "of the pages"},
        "mqtt": {"server": "ha", "user": "u", "password": "of mqtt", "certificate": certificate, "certificate_key": key},
        "influx": {"server": "http://10.0.0.2:8086", "user": "u", "secret": "of influx"},
        "webhook": {"url": "https://a.b/c", "key": "of the hook", "user": "u", "password": "hook password"},
    });
    let (status, error) = call(&mut app, "PUT", "/api/config", config);
    assert_eq!(status, 200, "{error}");
    for (name, password) in [("home", "of my wifi"), ("garden", "of the garden")] {
        let network = json!({"name": name, "password": password});
        assert_eq!(call(&mut app, "PUT", "/api/network", network).0, 200);
    }
    let own =
        json!({"known": ["garden", "home"], "alone": false, "open": false, "password": "of Meter itself"});
    assert_eq!(call(&mut app, "PUT", "/api/wifi", own).0, 200);

    let secrets = [
        "of the pages",
        "of mqtt",
        "of influx",
        "of the hook",
        "hook password",
        "of my wifi",
        "of the garden",
        "of Meter itself",
        "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC",
        "BKcwggSjAgEAAoIBAQC7",
        // `me:of the pages`, as the browser sends it.
        "bWU6b2YgdGhlIHBhZ2Vz",
    ];
    let mut report = b"\x7fELF stack of a task: ".to_vec();
    for secret in secrets {
        report.extend(secret.as_bytes());
        report.extend(b"\0 and then ");
    }
    report.extend(key.as_bytes());
    let length = report.len();
    app.board_mut().report = Some(report);
    let response = app.handle("GET", "/api/crash", b"");
    let text = String::from_utf8_lossy(&response.body);
    assert_eq!((response.status, response.body.len()), (200, length));
    for secret in secrets {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert!(text.starts_with("\u{7f}ELF stack of a task: ************\0 and then *******\0"), "{text}");
    // What is no secret stays, to find the cause.
    assert_eq!(text.matches("\0 and then ").count(), secrets.len());
    assert!(text.ends_with(&"*".repeat(key.len())), "{text}");
}

#[test]
fn backup_password_and_name() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    assert_eq!(app.board_mut().identity.0, "meter");
    let config =
        json!({"name": "gas", "interval": 0, "access": {"enabled": true, "password": "long enough"}});
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 200);
    assert_eq!(app.board_mut().identity.0, "gas");
    assert_eq!(app.idle(), None);
    assert_eq!(app.access().gate(None, None), Gate::Password);
    assert_eq!(app.access().gate(Some("Basic bWV0ZXI6bG9uZyBlbm91Z2g="), None), Gate::Open);

    assert_eq!(app.handle("PUT", "/api/reference.jpg", b"not a photo").status, 400);
    assert_eq!(app.handle("PUT", "/api/reference.jpg", sample::PHOTO).status, 200);
    assert_eq!(app.handle("GET", "/api/reference.jpg", b"").body, sample::PHOTO);
    assert_eq!(
        call(
            &mut app,
            "PUT",
            "/api/history",
            json!({"values": [{"id": "main", "hours": [[2, 1.0], [1, 2.0]]}]})
        )
        .0,
        400
    );
    let (_, mut history) = call(&mut app, "GET", "/api/history", json!(null));
    history["values"] = json!([{"id": "main", "hours": [[1, 1.0], [2, 2.0]], "readings": []}]);
    assert_eq!(call(&mut app, "PUT", "/api/history", history.clone()).0, 200);
    assert_eq!(call(&mut app, "GET", "/api/history", json!(null)).1, history);
}

#[test]
fn keeps_readings_on_the_card() {
    let folder = std::env::temp_dir().join(format!("meter-card-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    call(&mut app, "POST", "/api/read", json!(null));
    assert_eq!(app.handle("GET", "/api/archive", b"").status, 404);
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["card"], json!(null));

    app.board_mut().card = Some(Card { folder: folder.clone(), ready: true, size: 1000, free: 10 });
    call(&mut app, "POST", "/api/read", json!(null));
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!(
        (&state["card"], &state["archive"]["state"]),
        (&json!({"ready": true, "size": 1000, "free": 10}), &json!("sent"))
    );
    assert_eq!(call(&mut app, "GET", "/api/archive", json!(null)).1, json!({"days": ["2027-01-15"]}));
    let photo = app.handle("GET", "/api/archive/2027-01-15/080000-valid.jpg", b"");
    assert_eq!((photo.content_type, photo.body.as_slice()), ("image/jpeg", sample::PHOTO));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn other_models() {
    let content = include_bytes!("../../../models/dig-mini_23_s1_q.tflite");
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    config["digit_model"] = json!("dig-other");
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 400);
    for (name, content) in [
        ("dig-other", &b"nonsense"[..]),
        ("dig-wink-large_v1_3", content),
        ("other", content),
        ("dig-../x", content),
    ] {
        assert_eq!(app.handle("PUT", &format!("/api/model/{name}"), content).status, 400, "{name}");
    }
    let path = "/api/model/dig-other";
    app.board_mut().full = true;
    let refused = app.handle("PUT", path, content);
    assert_eq!(
        (refused.status, refused.body.starts_with(br#"{"detail":"no space left","error":"full""#)),
        (507, true)
    );
    app.board_mut().full = false;
    assert_eq!(app.handle("PUT", path, content).status, 200);
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!(state["digit_models"], json!(["dig-wink_v1_4", "dig-wink-large_v1_3", "dig-other"]));
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 200);
    let (_, last) = call(&mut app, "POST", "/api/read", json!(null));
    let last = &last[0];
    assert_eq!(last["value"], json!(sample::VALUE));
    assert_eq!(app.handle("DELETE", path, b"").status, 409);
    assert_eq!(app.handle("DELETE", "/api/model/dig-wink_v1_4", b"").status, 404);
    // Alone.
    config["second_digit_model"] = json!("");
    config["third_digit_model"] = json!("");
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 200);
    assert_eq!(call(&mut app, "POST", "/api/read", json!(null)).1[0]["value"], json!(sample::VALUE));
    // Not the same twice.
    config["second_digit_model"] = config["digit_model"].clone();
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 400);
    drop(app);

    // Without its file, the device goes back to the model of the firmware and keeps the rest.
    bench.files.remove("dig-other.tflite");
    let mut app = App::new(&mut bench);
    let (_, config) = call(&mut app, "GET", "/api/config", json!(null));
    let voting = ["digit_model", "second_digit_model", "third_digit_model"].map(|name| &config[name]);
    assert_eq!(voting, ["dig-wink_v1_4", "dig-wink-large_v1_3", ""]);
    assert_eq!(config["values"][0]["digits"].as_array().map(Vec::len), Some(6));
    assert_eq!(app.handle("DELETE", path, b"").status, 404);
    assert_eq!(app.handle("PUT", path, content).status, 200);
    assert_eq!(app.handle("DELETE", path, b"").status, 200);
}

#[test]
fn pins_of_the_board() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    config["mqtt"] = json!({"enabled": true, "server": "ha"});
    config["pins"] = json!([
        {"number": 0, "name": "start", "role": "button", "inverted": true},
        {"number": 1, "name": "door", "role": "input"},
        {"number": 2, "name": "pump-relay", "role": "switch"},
        {"number": 14, "name": "light", "role": "dimmer"},
    ]);
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 200);
    assert_eq!(app.board_mut().pins.len(), 4);
    // The first state of a button is not a press.
    app.board_mut().changes.extend([(0, true), (1, false)]);
    let messages = sent(&mut app, Some(Event::Connected));
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["last"], json!([]));
    assert_eq!((&*messages["meter/pin/pump-relay"], &*messages["meter/pin/light"]), ("OFF", "0"));
    assert!(!messages.contains_key("meter/pin/start"));
    let device: Value = serde_json::from_str(&messages["homeassistant/device/meter-1/config"]).unwrap();
    let component = |name: &str| device["components"][name].clone();
    assert_eq!(component("pin_pump-relay")["platform"], json!("switch"));
    assert_eq!(component("pin_pump-relay")["name"], json!("Pump relay"));
    assert_eq!(component("pin_light")["brightness_scale"], json!(100));
    assert_eq!(component("pin_door")["command_topic"], json!(null));
    assert_eq!(component("pin_start"), json!(null));

    // A press reads the meter, an input is shown.
    app.board_mut().changes.extend([(0, false), (0, true), (1, true)]);
    let messages = sent(&mut app, None);
    assert_eq!(messages["meter/pin/door"], "ON");
    assert!(messages.contains_key("meter/state"));
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!(state["last"][0]["status"], json!("valid"));
    let door = json!({"name": "door", "role": "input", "level": 100, "failure": null});
    assert_eq!(state["pins"][1], door);

    // The outputs, from the page and from the server.
    assert_eq!(call(&mut app, "PUT", "/api/pin/pump-relay", json!({"level": 1})).0, 200);
    assert_eq!(call(&mut app, "PUT", "/api/pin/light", json!({"level": 101})).0, 400);
    assert_eq!(call(&mut app, "PUT", "/api/pin/door", json!({"level": 1})).0, 404);
    let set = Event::Received { topic: "meter/pin/light/set".into(), payload: "30".into() };
    let messages = sent(&mut app, Some(set));
    assert_eq!((&*messages["meter/pin/pump-relay"], &*messages["meter/pin/light"]), ("ON", "30"));
    assert!(!messages.contains_key("meter/state"));
    assert_eq!(app.board_mut().written, [(2, 100), (14, 30)]);

    // Other settings leave the outputs alone. A pin removed leaves the server and Home Assistant.
    config["interval"] = json!(7);
    call(&mut app, "PUT", "/api/config", config.clone());
    assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).1["pins"][2]["level"], json!(100));
    app.board_mut().messages.clear();
    config["pins"].as_array_mut().unwrap().remove(2);
    call(&mut app, "PUT", "/api/config", config);
    let messages = std::mem::take(&mut app.board_mut().messages);
    assert_eq!((&*messages[0].topic, &*messages[0].payload), ("meter/pin/pump-relay", ""));
    let device: Value = serde_json::from_str(&messages[1].payload).unwrap();
    assert_eq!(device["components"]["pin_pump-relay"], json!({"platform": "switch"}));
    assert!(messages[2].topic.starts_with("homeassistant") && !messages[2].payload.contains("pump-relay"));
}

#[test]
fn fixed_address() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    let mut fixed =
        json!({"address": "10.0.0.9", "mask": "255.255.255.0", "gateway": "10.0.0.1", "dns": "10.0.0.1"});
    assert_eq!(call(&mut app, "PUT", "/api/address", fixed.clone()).0, 200);
    let device = call(&mut app, "GET", "/api/state", json!(null)).1["device"].clone();
    assert_eq!((&device["addressing"], &device["fixed_address"]), (&fixed, &json!(true)));
    fixed["gateway"] = json!("10.0.1.1");
    assert_eq!(call(&mut app, "PUT", "/api/address", fixed.clone()).0, 400);
    fixed["gateway"] = json!("router");
    assert_eq!(call(&mut app, "PUT", "/api/address", fixed).0, 400);
    assert_eq!(call(&mut app, "PUT", "/api/address", json!(null)).0, 200);
    drop(app);
    assert_eq!(bench.fixed, None);
}

#[test]
fn the_board_is_found_or_chosen() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    let state = call(&mut app, "GET", "/api/state", json!(null)).1;
    assert_eq!(
        (&state["boards"], &state["device"]["board_chosen"]),
        (&json!(["bench", "other"]), &json!(false))
    );
    assert_eq!(state["free_pins"][0]["on_board"], "button");
    assert_eq!(call(&mut app, "PUT", "/api/board", json!("toaster")).0, 400);
    assert_eq!(call(&mut app, "PUT", "/api/board", json!("other")).0, 200);
    assert_eq!(app.board_mut().board.as_deref(), Some("other"));
    assert_eq!(call(&mut app, "PUT", "/api/board", json!(null)).0, 200);
    drop(app);
    assert_eq!(bench.board, None);
}

#[test]
fn several_values() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    let whole = config["values"][0].clone();
    // The same drums without the needles, as another number of the same photo.
    let day = json!({"name": "Day", "digits": whole["digits"], "needles": whole["needles"], "meter": whole["meter"]});
    let night =
        json!({"id": "night", "name": "Night", "kind": "energy", "unit": "kWh", "digits": whole["digits"]});
    config["values"] = json!([day, night]);
    config["mqtt"] = json!({"enabled": true, "server": "ha"});
    config["influx"] = json!({"enabled": true, "server": "http://db", "database": "home"});
    config["webhook"] = json!({"enabled": true, "url": "http://hook"});
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()), (200, json!({})));
    let messages = sent(&mut app, Some(Event::Connected));
    let device: Value = serde_json::from_str(&messages["homeassistant/device/meter-1/config"]).unwrap();
    let component = |name: &str, key: &str| device["components"][name][key].clone();
    assert_eq!(
        (component("value", "name"), component("value", "state_topic")),
        (json!("Day"), json!("meter/state"))
    );
    assert_eq!(component("night_value", "name"), json!("Night"));
    assert_eq!(component("night_value", "device_class"), json!("energy"));
    assert_eq!(component("night_value", "state_topic"), json!("meter/night/state"));
    assert_eq!(component("night_problem", "name"), json!("Night problem"));

    let (_, last) = call(&mut app, "POST", "/api/read", json!(null));
    assert_eq!((&last[0]["id"], &last[0]["value"]), (&json!("main"), &json!(sample::VALUE)));
    assert_eq!((&last[1]["id"], &last[1]["status"]), (&json!("night"), &json!("valid")));
    assert_eq!(last[1]["seen"]["needles"], json!([]));
    let night: f64 = last[1]["value"].as_str().unwrap().parse().unwrap();
    assert!((16031.0..16032.0).contains(&night), "{night}");
    let messages = sent(&mut app, None);
    let state: Value = serde_json::from_str(&messages["meter/night/state"]).unwrap();
    assert_eq!(
        (&state["value"], &state["label"], &state["unit"]),
        (&json!(night), &json!("Night"), &json!("kWh"))
    );
    let requests = std::mem::take(&mut app.board_mut().requests);
    let lines = format!("meter value=1603.1476 1800000000\nmeter,id=night value={night} 1800000000");
    assert_eq!(String::from_utf8_lossy(&requests[0].body), lines);
    let body: Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(body.as_array().map(Vec::len), Some(2));

    // Each is corrected by itself, from the page and from the server.
    assert_eq!(call(&mut app, "PUT", "/api/value", json!({"id": "night", "value": 600})).0, 200);
    assert_eq!(call(&mut app, "PUT", "/api/value", json!({"id": "other", "value": 600})).0, 404);
    let state = |app: &mut App<&mut Bench>| call(app, "GET", "/api/state", json!(null)).1;
    assert_eq!(state(&mut app)["previous"], json!({"main": 1603.1476, "night": 600.0}));
    let set = Event::Received { topic: "meter/night/set_value".into(), payload: "530".into() };
    assert!(sent(&mut app, Some(set)).contains_key("meter/night/state"));
    assert_eq!(state(&mut app)["last"][1]["status"], json!("valid"));

    // Another name keeps all. Removing a value leaves nothing of it.
    config["values"][1]["name"] = json!("Off-peak");
    call(&mut app, "PUT", "/api/config", config.clone());
    let (_, history) = call(&mut app, "GET", "/api/history", json!(null));
    assert_eq!(history["values"][1]["readings"].as_array().map(Vec::len), Some(2));
    app.board_mut().messages.clear();
    config["values"].as_array_mut().unwrap().pop();
    call(&mut app, "PUT", "/api/config", config);
    let messages = std::mem::take(&mut app.board_mut().messages);
    assert_eq!((&*messages[0].topic, &*messages[0].payload), ("meter/night/state", ""));
    let device: Value = serde_json::from_str(&messages[1].payload).unwrap();
    assert_eq!(device["components"]["night_problem"], json!({"platform": "binary_sensor"}));
    assert!(!messages[2].payload.contains("night"));
    let now = state(&mut app);
    assert_eq!(
        (&now["previous"], now["last"].as_array().map(Vec::len)),
        (&json!({"main": 1603.1476}), Some(1))
    );
    assert_eq!(call(&mut app, "GET", "/api/history", json!(null)).1["values"][1], json!(null));
    drop(app);
    let mut app = App::new(&mut bench);
    assert_eq!(state(&mut app)["previous"], json!({"main": 1603.1476}));
}

const CERTIFICATE: &str = "-----BEGIN CERTIFICATE-----\nx\n-----END CERTIFICATE-----";

#[test]
fn client_certificate_and_light() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    let key = "-----BEGIN PRIVATE KEY-----\nx\n-----END PRIVATE KEY-----";
    config["mqtt"] = json!({"enabled": true, "server": "ha", "encrypted": true, "certificate": CERTIFICATE,
        "certificate_key": key});
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()), (200, json!({})));
    let (_, mut shown) = call(&mut app, "GET", "/api/config", json!(null));
    assert_eq!(
        (&shown["mqtt"]["certificate"], &shown["mqtt"]["certificate_key"]),
        (&json!(CERTIFICATE), &json!(null))
    );
    shown["interval"] = json!(9);
    assert_eq!(call(&mut app, "PUT", "/api/config", shown.clone()).0, 200);
    assert_eq!(app.board_mut().connection.as_ref().unwrap().trust.key, key);
    // The key does not follow to another server, so the certificate is of no use there.
    shown["mqtt"]["server"] = json!("elsewhere");
    assert_eq!(call(&mut app, "PUT", "/api/config", shown).0, 400);

    // Off, on during a reading, off again; then slow after a problem.
    sent(&mut app, Some(Event::Connected));
    app.board_mut().lights.clear();
    call(&mut app, "POST", "/api/read", json!(null));
    assert_eq!(app.board_mut().lights, [Light::Busy, Light::Off]);
    app.board_mut().broken_camera = true;
    call(&mut app, "POST", "/api/read", json!(null));
    assert_eq!(app.board_mut().lights, [Light::Busy, Light::Off, Light::Busy, Light::Problem]);
}

#[test]
fn doubtful_readings_are_tried_again() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    assert_eq!(call(&mut app, "PUT", "/api/config", sample_config()).0, 200);
    let read = |app: &mut App<&mut Bench>| {
        app.board_mut().taken = 0;
        let (_, last) = call(app, "POST", "/api/read", json!(null));
        (last[0]["status"].as_str().unwrap().to_owned(), app.board_mut().taken)
    };
    // A good reading needs one photo.
    assert_eq!(read(&mut app), ("valid".into(), 1));
    // A file cut short, as after a glitch of the camera.
    app.board_mut().photos.push_back(sample::PHOTO[..20_000].into());
    assert_eq!(read(&mut app), ("valid".into(), 2));
    // What stays wrong is told after three.
    app.handle("PUT", "/api/value", br#"{"value": 1604}"#);
    assert_eq!(read(&mut app), ("decreased".into(), 3));
    app.board_mut().broken_camera = true;
    assert_eq!(read(&mut app), ("photo".into(), 3));
}

#[test]
fn a_wrong_reading_does_not_spoil_the_next_photo() {
    let mut bench = Bench { seconds: 2, ..Bench::default() };
    let mut app = App::new(&mut bench);
    let digit = json!({"x": 328, "y": 113, "width": 29, "height": 57});
    let config = json!({"values": [{"digits": [digit], "meter": {"extended_resolution": false}}]});
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 200);
    app.handle("PUT", "/api/value", br#"{"value": 5.5}"#);
    app.board_mut().uptime += 3600;
    // 5, lower than before, then 6: half a unit in an hour, and not in two seconds.
    let photos: [&[u8]; 2] =
        [include_bytes!("meters/aquajet-lower.jpg"), include_bytes!("meters/aquajet.jpg")];
    app.board_mut().photos.extend(photos.map(Vec::from));
    let (_, last) = call(&mut app, "POST", "/api/read", Value::Null);
    assert_eq!((&last[0]["status"], &last[0]["raw"]), (&json!("valid"), &json!("6")));
    assert_eq!(app.board_mut().taken, 2);
}

#[test]
fn the_flow_is_limited_without_a_clock() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    app.handle("PUT", "/api/value", br#"{"value": 1573}"#);
    drop(app);
    // After a power cut, the router is not there yet: 30 units in 20 seconds are not possible.
    (bench.uptime, bench.no_clock) = (20, true);
    let mut app = App::new(&mut bench);
    let status = |app: &mut App<&mut Bench>| {
        call(app, "POST", "/api/read", Value::Null).1[0]["status"].as_str().unwrap().to_owned()
    };
    assert_eq!(status(&mut app), "increased_too_fast");
    // They are after some hours.
    app.board_mut().uptime = 4 * 3600;
    assert_eq!(status(&mut app), "valid");
}

#[test]
fn waits_after_a_crash_and_turns_the_lamp_off() {
    let mut bench = Bench { crashed: true, ..Bench::default() };
    let mut app = App::new(&mut bench);
    assert_eq!(app.idle(), Some(300));
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    call(&mut app, "POST", "/api/read", Value::Null);
    assert_eq!((app.board_mut().taken, app.board_mut().rests), (2, 1));
}

#[test]
fn a_photo_instead_of_the_camera() {
    let mut bench = Bench { broken_camera: true, ..Bench::default() };
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "PUT", "/api/config", sample_config()).0, 200);
    assert_eq!(app.handle("PUT", "/api/test.jpg", b"not a photo").status, 400);
    assert_eq!(app.handle("PUT", "/api/test.jpg", sample::PHOTO).status, 200);
    // Also after a restart.
    drop(app);
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["test_photo"], true);
    assert_eq!(app.handle("POST", "/api/reference", b"").body, sample::PHOTO);
    assert_eq!(call(&mut app, "POST", "/api/read", Value::Null).1[0]["status"], "valid");

    assert_eq!(app.handle("DELETE", "/api/test.jpg", b"").status, 200);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["test_photo"], false);
    assert_eq!(app.handle("POST", "/api/reference", b"").status, 503);
    assert_eq!(bench.taken, 1);
}

#[test]
fn the_announcements_follow_their_prefix() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    let mut config = sample_config();
    config["mqtt"] = json!({"enabled": true, "server": "ha"});
    call(&mut app, "PUT", "/api/config", config.clone());
    assert!(sent(&mut app, Some(Event::Connected)).contains_key("homeassistant/device/meter-1/config"));
    config["mqtt"]["discovery"] = json!("home//ha");
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 400);
    // Nothing stays at the old place.
    config["mqtt"]["discovery"] = json!("home/ha");
    app.board_mut().messages.clear();
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 200);
    assert_eq!(sent(&mut app, None)["homeassistant/device/meter-1/config"], "");
    let messages = sent(&mut app, Some(Event::Connected));
    assert!(messages["home/ha/device/meter-1/config"].contains("components"));
    assert!(!messages.contains_key("homeassistant/device/meter-1/config"));
}

#[test]
fn the_language_changes_alone() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    let before = call(&mut app, "GET", "/api/config", Value::Null).1;
    assert_eq!(before["language"], "", "the one of the browser");
    assert_eq!(call(&mut app, "PUT", "/api/language", json!("Deutsch!")).0, 400);
    assert_eq!(call(&mut app, "PUT", "/api/language", json!("de")).0, 200);
    let mut after = call(&mut app, "GET", "/api/config", Value::Null).1;
    assert_eq!(after["language"].take(), "de");
    after["language"] = json!("");
    assert_eq!(after, before);
}

#[test]
fn a_demonstration_gives_back_what_was_there() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "PUT", "/api/config", sample_config()).0, 200);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "POST", "/api/read", Value::Null);
    let real = |app: &mut App<&mut Bench>| {
        let state = call(app, "GET", "/api/state", Value::Null).1;
        (
            state["previous"].clone(),
            call(app, "GET", "/api/history", Value::Null).1["values"][0]["hours"].clone(),
        )
    };
    let before = real(&mut app);

    assert_eq!(app.handle("PUT", "/api/demo", &[12, 0]).status, 400);
    assert_eq!(app.handle("PUT", "/api/demo", &[12, 0].repeat(168)).status, 200);
    let history = call(&mut app, "GET", "/api/history", Value::Null).1;
    let hours = history["values"][0]["hours"].as_array().unwrap();
    assert_eq!(hours.len(), 35 * 24);
    assert!(hours.windows(2).all(|two| two[0][1].as_f64() <= two[1][1].as_f64()));

    // The photo is always the same, and so is the value. What was used before leads to it.
    let value = |app: &mut App<&mut Bench>| {
        let last = &call(app, "POST", "/api/read", Value::Null).1[0];
        assert_eq!(last["status"], "valid", "{last}");
        last["value"].as_str().unwrap().parse::<f64>().unwrap()
    };
    for _ in 0..2 {
        assert_eq!(value(&mut app), 15.668);
        let past = call(&mut app, "GET", "/api/history", Value::Null).1["values"][0].clone();
        let (hours, readings) = (past["hours"].as_array().unwrap(), past["readings"].as_array().unwrap());
        assert_eq!((hours.len(), readings.len()), (35 * 24, 24));
        assert_eq!(hours.last().unwrap()[1], json!(15.668));
        assert!(hours.windows(2).all(|two| two[0][1].as_f64() <= two[1][1].as_f64()));
        let day = 15.668 - hours[35 * 24 - 25][1].as_f64().unwrap();
        assert!((0.17..0.41).contains(&day), "{day}");
        assert!(readings.iter().all(|reading| reading["change"].as_f64().unwrap() > 0.0));
        app.board_mut().uptime += 7200;
    }
    let kept = call(&mut app, "GET", "/api/state", Value::Null).1["previous"].clone();
    assert_eq!(kept.as_object().unwrap().values().next(), Some(&json!(15.668)));

    // It goes on after a restart, and nothing of it is left once it ends.
    drop(app);
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["demo"], true);
    value(&mut app);
    assert_eq!(
        call(&mut app, "GET", "/api/history", Value::Null).1["values"][0]["readings"]
            .as_array()
            .unwrap()
            .len(),
        24
    );
    assert_eq!(app.handle("PUT", "/api/test.jpg", sample::PHOTO).status, 200);
    assert_eq!(call(&mut app, "DELETE", "/api/demo", Value::Null).0, 200);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["test_photo"], false, "the camera is back");
    assert_eq!(real(&mut app), before);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["demo"], false);
    drop(app);
    assert!(!bench.files.keys().any(|name| name.contains("demo")));
}

#[test]
fn a_demonstration_that_could_not_end_can_end_again() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    call(&mut app, "POST", "/api/read", Value::Null);
    let hours = |app: &mut App<&mut Bench>| {
        call(app, "GET", "/api/history", Value::Null).1["values"][0]["hours"].clone()
    };
    let before = hours(&mut app);
    assert_eq!(app.handle("PUT", "/api/demo", &[12, 0].repeat(168)).status, 200);
    app.board_mut().full = true;
    assert_eq!(call(&mut app, "DELETE", "/api/demo", Value::Null).0, 500);
    drop(app);
    bench.full = false;
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["demo"], true);
    assert_eq!(call(&mut app, "DELETE", "/api/demo", Value::Null).0, 200);
    assert_eq!(hours(&mut app), before);
}

#[test]
fn a_demonstration_goes_on_without_the_meter() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    call(&mut app, "PUT", "/api/value", json!({"value": 1603}));
    assert_eq!(app.handle("PUT", "/api/demo", &[12, 0].repeat(168)).status, 200);
    app.board_mut().broken_camera = true;
    app.handle("POST", "/api/read", b"");
    let last = &call(&mut app, "GET", "/api/state", Value::Null).1["last"][0];
    assert_eq!((&last["status"], &last["detail"]), (&json!("valid"), &json!(null)));
    assert_eq!(last["value"], "15.668", "that of the photo of the pages");
}

/// The frames on its photo are kept apart, and read for real.
#[test]
fn the_photo_of_the_demonstration_can_be_framed() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    let own = call(&mut app, "GET", "/api/config", Value::Null).1;
    let digit = |i: u32| json!({"x": (1151 + i * 447 + 5) / 10, "y": 164, "width": 36, "height": 52});
    let needle = json!({"x": 413, "y": 243, "width": 130, "height": 130, "reversed": false});
    let places = |needles: Value| json!({"rotation": 0, "digits": (0..8).map(digit).collect::<Vec<_>>(), "needles": needles, "decimal_shift": -3});
    let put = |app: &mut App<&mut Bench>, places: Value| call(app, "PUT", "/api/demo/places", places).0;
    assert_eq!(put(&mut app, places(json!([needle]))), 400, "there is none");
    assert_eq!(app.handle("PUT", "/api/demo", &[12, 0].repeat(168)).status, 200);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["demo_places"], Value::Null);
    assert_eq!(put(&mut app, json!({"digits": []})), 400);
    let outside = json!([{"x": 9000, "y": 0, "width": 130, "height": 130, "reversed": false}]);
    assert_eq!(put(&mut app, places(outside)), 400);

    let read = |app: &mut App<&mut Bench>| call(app, "POST", "/api/read", Value::Null).1[0].clone();
    assert_eq!(put(&mut app, places(json!([needle]))), 200);
    for _ in 0..2 {
        let last = read(&mut app);
        assert_eq!(last["status"], "valid", "{last}");
        assert!(last["value"].as_str().unwrap().starts_with("15.6681"), "{last}");
        let turned = last["seen"]["needles"][0].as_u64().unwrap();
        assert!((12..=16).contains(&turned), "{last}");
        let past = call(&mut app, "GET", "/api/history", Value::Null).1["values"][0]["hours"].clone();
        let hours: Vec<_> = past.as_array().unwrap().iter().map(|hour| hour[1].as_f64()).collect();
        assert!(hours.is_sorted() && hours.last().unwrap().unwrap() > 15.668, "{last}");
    }
    // The setup stores the same again at its end.
    assert_eq!(put(&mut app, places(json!([needle]))), 200);
    assert!(call(&mut app, "GET", "/api/state", Value::Null).1["last"][0]["seen"].is_object());
    // Without a camera too, and after a restart.
    drop(app);
    let mut app = App::new(&mut bench);
    app.board_mut().broken_camera = true;
    let kept = call(&mut app, "GET", "/api/state", Value::Null).1["demo_places"].clone();
    assert_eq!(kept["needles"], json!([needle]));
    assert!(read(&mut app)["value"].as_str().unwrap().starts_with("15.6681"));

    // Frames beside the digits show nothing: this is told, and the value of before stays.
    let beside: Vec<_> =
        (0..8).map(|i| json!({"x": 20 + i * 40, "y": 400, "width": 36, "height": 52})).collect();
    let nothing = json!({"digits": beside, "needles": [], "decimal_shift": -3});
    assert_eq!(put(&mut app, nothing), 200);
    let last = read(&mut app);
    assert_eq!((&last["status"], &last["value"]), (&json!("unreadable"), &json!("15.668")));

    // The own meter never changed, and nothing of this is left at the end.
    assert_eq!(call(&mut app, "GET", "/api/config", Value::Null).1, own);
    assert_eq!(call(&mut app, "DELETE", "/api/demo", Value::Null).0, 200);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["demo_places"], Value::Null);
    drop(app);
    assert!(!bench.files.keys().any(|name| name.contains("demo")));
}

/// It would stay in the history of Home Assistant.
#[test]
fn a_demonstration_is_only_sent_when_asked() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    let mut config = sample_config();
    config["mqtt"] = json!({"enabled": true, "server": "ha"});
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 200);
    app.handle("POST", "/api/reference", b"");
    assert_eq!(call(&mut app, "PUT", "/api/demo/sent", json!(true)).0, 400, "there is none");
    app.handle("PUT", "/api/demo", &[12, 0].repeat(168));
    sent(&mut app, Some(Event::Connected));
    call(&mut app, "POST", "/api/read", Value::Null);
    assert!(!sent(&mut app, None).contains_key("meter/state"));

    // At once, then after each reading, even after a restart.
    assert_eq!(call(&mut app, "PUT", "/api/demo/sent", json!(true)).0, 200);
    assert!(sent(&mut app, None)["meter/state"].contains("valid"));
    drop(app);
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "GET", "/api/state", Value::Null).1["demo_sent"], true);
    sent(&mut app, Some(Event::Connected));
    call(&mut app, "POST", "/api/read", Value::Null);
    assert!(sent(&mut app, None)["meter/state"].contains("valid"));

    assert_eq!(call(&mut app, "PUT", "/api/demo/sent", json!(false)).0, 200);
    call(&mut app, "POST", "/api/read", Value::Null);
    assert!(!sent(&mut app, None).contains_key("meter/state"));
}

#[test]
fn a_demonstration_stays_out_of_the_other_services() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    assert_eq!(call(&mut app, "PUT", "/api/config", config.clone()).0, 200);
    app.handle("PUT", "/api/demo", &[12, 0].repeat(168));
    call(&mut app, "POST", "/api/read", Value::Null);
    // New settings send the last reading at once, but not this one.
    config["influx"] = json!({"enabled": true, "server": "http://db", "database": "home"});
    config["webhook"] = json!({"enabled": true, "url": "http://hook"});
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 200);
    call(&mut app, "POST", "/api/read", Value::Null);
    assert!(app.board_mut().requests.is_empty());
    call(&mut app, "DELETE", "/api/demo", Value::Null);
    call(&mut app, "POST", "/api/read", Value::Null);
    assert_eq!(app.board_mut().requests.len(), 2);
}

const RELEASES: &str = "https://github.com/someone/meter/releases";

/// Lets a day go by.
fn tomorrow(app: &mut App<&mut Bench>) {
    app.board_mut().uptime += 24 * 3600;
    app.tick();
}

#[test]
fn finds_and_installs_new_versions() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.set_releases(RELEASES);
    let update = |app: &mut App<&mut Bench>| call(app, "GET", "/api/state", json!(null)).1["update"].clone();
    app.tick();
    assert!(app.board_mut().urls.is_empty(), "too early");
    assert_eq!(call(&mut app, "POST", "/api/release/install", json!(null)).0, 409);

    tomorrow(&mut app);
    assert_eq!(app.board_mut().urls, [format!("{RELEASES}/latest/download/release.json")]);
    assert_eq!(update(&mut app)["doing"], json!("looking"));
    app.board_mut().fetched.push_back(Fetched::Release(Ok(release("9.8.7"))));
    app.tick();
    assert_eq!((&update(&mut app)["doing"], &update(&mut app)["found"]), (&json!(null), &json!("9.8.7")));
    // It only tells, unless the user asks for more.
    app.tick();
    assert_eq!(app.board_mut().urls.len(), 1);

    assert_eq!(call(&mut app, "POST", "/api/release/install", json!(null)).0, 200);
    assert_eq!(app.board_mut().urls[1], format!("{RELEASES}/download/v9.8.7/esp32-firmware.bin"));
    // With the signature that the release gives for this chip, for the board to check.
    assert_eq!(app.board_mut().signature, [0x30, 6, 2, 1, 9, 2, 1, 8]);
    app.board_mut().fetched.push_back(Fetched::Part(40));
    app.tick();
    assert_eq!((&update(&mut app)["doing"], &update(&mut app)["part"]), (&json!("installing"), &json!(40)));
    app.board_mut().fetched.push_back(Fetched::Installed(Ok(())));
    app.tick();
    assert_eq!(app.board_mut().restarts, 1);
    drop(app);

    // The same version as before starts: the new one did not work, and is not tried again by itself.
    bench.uptime = 0;
    let mut app = App::new(&mut bench);
    app.set_releases(RELEASES);
    assert_eq!(update(&mut app)["failed"], json!("9.8.7"));
    let config = json!({"updates": "install"});
    call(&mut app, "PUT", "/api/config", config);
    app.board_mut().urls.clear();
    for version in ["9.8.7", "9.8.8"] {
        tomorrow(&mut app);
        app.board_mut().fetched.push_back(Fetched::Release(Ok(release(version))));
        app.tick();
    }
    let urls = &app.board_mut().urls;
    assert_eq!(urls.iter().filter(|url| url.contains("9.8.7")).count(), 0);
    assert_eq!(urls.last(), Some(&format!("{RELEASES}/download/v9.8.8/esp32-firmware.bin")));
}

/// A release as GitHub gives it, signed for the chip of the bench and for another.
fn release(version: &str) -> Vec<u8> {
    let signatures = json!({"esp32": "3006020109020108", "esp32s3": "3006020101020102"});
    json!({"version": version, "boards": {}, "signatures": signatures}).to_string().into_bytes()
}

#[test]
fn a_version_that_is_not_signed_is_not_offered() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.set_releases(RELEASES);
    call(&mut app, "PUT", "/api/config", json!({"updates": "install"}));
    for answer in
        [r#"{"version": "9.8.7"}"#, r#"{"version": "9.8.7", "signatures": {"esp32s3": "3006020101020102"}}"#]
    {
        assert_eq!(call(&mut app, "POST", "/api/release", json!(null)).0, 200);
        app.board_mut().fetched.push_back(Fetched::Release(Ok(answer.into())));
        app.tick();
        let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
        assert_eq!(state["update"]["found"], json!(null));
        assert_eq!(state["update"]["error"], json!("version 9.8.7 is not signed for this board"));
        assert_eq!(call(&mut app, "POST", "/api/release/install", json!(null)).0, 409);
    }
    // Nothing but the two looks: no firmware was asked for.
    assert_eq!(app.board_mut().urls.len(), 2);
}

#[test]
fn old_versions_and_failures_change_nothing() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.set_releases(RELEASES);
    call(&mut app, "PUT", "/api/config", json!({"updates": "install"}));
    for (answer, error) in [(Ok(release("0.0.1")), json!(null)), (Err("HTTP 404".into()), json!("HTTP 404"))]
    {
        assert_eq!(call(&mut app, "POST", "/api/release", json!(null)).0, 200);
        app.board_mut().fetched.push_back(Fetched::Release(answer));
        app.tick();
        let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
        assert_eq!((&state["update"]["found"], &state["update"]["error"]), (&json!(null), &error));
    }
    assert_eq!(app.board_mut().urls.len(), 2);

    // Nor does it look when it must not.
    call(&mut app, "PUT", "/api/config", json!({"updates": "never"}));
    tomorrow(&mut app);
    assert_eq!(app.board_mut().urls.len(), 2);
}

#[test]
fn no_reading_while_a_version_is_installed() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.set_releases(RELEASES);
    app.handle("POST", "/api/reference", b"");
    call(&mut app, "PUT", "/api/config", sample_config());
    app.board_mut().taken = 0;
    call(&mut app, "POST", "/api/release", json!(null));
    app.board_mut().uptime += 3600;
    app.tick();
    assert_eq!(app.board_mut().taken, 0);
    app.board_mut().fetched.push_back(Fetched::Release(Err("no connection".into())));
    app.tick();
    assert_eq!(app.board_mut().taken, 1);
}

#[test]
fn a_card_in_another_format_can_be_formatted() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    assert_eq!(call(&mut app, "POST", "/api/card/format", json!(null)).0, 404);
    let folder = std::env::temp_dir().join("meter-unformatted");
    app.board_mut().card = Some(Card { folder, ready: false, size: 64 << 30, free: 0 });
    assert_eq!(call(&mut app, "GET", "/api/archive", json!(null)).0, 404);
    assert_eq!(call(&mut app, "POST", "/api/card/format", json!(null)).0, 200);
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!(state["card"], json!({"ready": true, "size": 64_u64 << 30, "free": 64_u64 << 30}));
}

/// A device that was used: with a value, a password, networks and Home Assistant.
fn used(bench: &mut Bench) -> App<&mut Bench> {
    bench.wifi.choose("home", "password");
    bench.wifi.password = "of the device".into();
    let mut app = App::new(bench);
    app.handle("POST", "/api/reference", b"");
    let mut config = sample_config();
    config["access"] = json!({"enabled": true, "user": "me", "password": "forgotten"});
    config["mqtt"] = json!({"enabled": true, "server": "ha.local"});
    assert_eq!(call(&mut app, "PUT", "/api/config", config).0, 200);
    app.board_mut().events.push_back(Event::Connected);
    app.tick();
    call(&mut app, "POST", "/api/read", json!(null));
    app.board_mut().messages.clear();
    app
}

#[test]
fn a_forgotten_password_loses_nothing_else() {
    let mut bench = Bench::default();
    let mut app = used(&mut bench);
    app.board_mut().asked_reset = Some(Reset::Access);
    app.tick();
    assert_eq!(app.access().gate(None, None), Gate::Open);
    let (_, config) = call(&mut app, "GET", "/api/config", json!(null));
    assert_eq!(config["access"]["enabled"], json!(false));
    assert_eq!(config["mqtt"]["server"], json!("ha.local"));
    drop(app);
    assert_eq!((bench.welcomes, bench.restarts), (1, 1));
    assert!(bench.wifi.password.is_empty() && bench.wifi.knows("home"));
    let mut app = App::new(&mut bench);
    assert_eq!(app.access().gate(None, None), Gate::Open);
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!((&state["configured"], &state["previous"]["main"]), (&json!(true), &json!(1603.1476)));
}

#[test]
fn erases_everything() {
    let mut bench = Bench::default();
    let mut app = used(&mut bench);
    // It must say what becomes of the Wi-Fi.
    assert_eq!(call(&mut app, "POST", "/api/reset", json!({})).0, 400);
    assert!(!app.board_mut().files.is_empty());
    assert_eq!(call(&mut app, "POST", "/api/reset", json!({"keep_wifi": true})).0, 200);
    let (_, state) = call(&mut app, "GET", "/api/state", json!(null));
    assert_eq!((&state["configured"], &state["reference"]), (&json!(false), &json!(null)));
    assert_eq!(state["previous"], json!({}));
    assert_eq!(app.access().gate(None, None), Gate::Open);
    // Home Assistant forgets it.
    let gone = |message: &Message| message.topic.starts_with("homeassistant/") && message.payload.is_empty();
    assert!(app.board_mut().messages.iter().any(gone));
    drop(app);
    assert!(bench.files.is_empty(), "{:?}", bench.files.keys());
    assert!(bench.wifi.knows("home"));
    assert_eq!((bench.restarts, bench.welcomes), (1, 0));
}

#[test]
fn erases_the_wifi_too_at_the_device() {
    let mut bench = Bench::default();
    let mut app = used(&mut bench);
    app.board_mut().asked_reset = Some(Reset::Everything);
    app.tick();
    drop(app);
    assert!(bench.files.is_empty());
    assert_eq!(bench.wifi, WifiConfig::default());
    assert_eq!(bench.restarts, 1);
}

/// Every address that changes something.
const WRITING: [(&str, &str); 33] = [
    ("PUT", "/api/config"),
    ("PUT", "/api/language"),
    ("POST", "/api/photo"),
    ("POST", "/api/reference"),
    ("PUT", "/api/reference.jpg"),
    ("PUT", "/api/test.jpg"),
    ("DELETE", "/api/test.jpg"),
    ("PUT", "/api/demo"),
    ("PUT", "/api/demo/sent"),
    ("PUT", "/api/demo/places"),
    ("DELETE", "/api/demo"),
    ("POST", "/api/read"),
    ("PUT", "/api/history"),
    ("PUT", "/api/pins/1"),
    ("PUT", "/api/models/dig-other.tflite"),
    ("DELETE", "/api/models/dig-other.tflite"),
    ("POST", "/api/card/format"),
    ("POST", "/api/release"),
    ("POST", "/api/release/install"),
    ("PUT", "/api/value"),
    ("PUT", "/api/network"),
    ("PUT", "/api/wifi"),
    ("PUT", "/api/time"),
    ("PUT", "/api/board"),
    ("PUT", "/api/address"),
    ("DELETE", "/api/crash"),
    ("POST", "/api/reset"),
    ("POST", "/api/restart"),
    ("POST", "/api/nothing"),
    ("PUT", "/api/models/"),
    ("PUT", "/api/pins/"),
    ("PUT", "/api/pins/99999999999999999999"),
    ("GET", "/api/archive/../../config"),
];

/// A page of another version, a script, a file cut by a bad connection: whatever is sent, the device
/// answers, and goes on.
#[test]
fn nothing_sent_breaks_the_device() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    assert_eq!(call(&mut app, "PUT", "/api/config", sample_config()).0, 200);
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    let mut bodies: Vec<Vec<u8>> = [
        "",
        "{",
        "null",
        "[]",
        "{}",
        "1e999",
        "-0",
        "\"\"",
        "true",
        "\u{feff}{}",
        "{\"a\":1,\"a\":2}",
        "[1,2",
        "nul",
    ]
    .iter()
    .map(|text| text.as_bytes().to_vec())
    .collect();
    bodies.push("[".repeat(5000).into_bytes());
    bodies.push("{\"a\":".repeat(3000).into_bytes());
    bodies.push(format!("\"{}\"", "x".repeat(70_000)).into_bytes());
    bodies.push(vec![0xff; 4000]);
    bodies.push(vec![0; 4000]);
    // The start of a photo, and one cut in the middle.
    bodies.push(sample::PHOTO[..3].to_vec());
    bodies.push(sample::PHOTO[..sample::PHOTO.len() / 2].to_vec());
    bodies.push(sample_config().to_string().as_bytes()[..200].to_vec());
    for length in [1, 7, 64, 1000] {
        bodies.push((0..length).map(|_| random() as u8).collect());
    }
    for (method, path) in WRITING {
        for body in &bodies {
            let status = app.handle(method, path, body).status;
            assert!((200..500).contains(&status), "{method} {path}: {status} for {} bytes", body.len());
        }
        assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).0, 200, "after {method} {path}");
        app.tick();
    }
}

/// Every place of the settings, with every value that a mistake could put there.
fn spoiled(config: &Value) -> Vec<Value> {
    fn places(value: &Value, here: String, found: &mut Vec<String>) {
        found.push(here.clone());
        match value {
            Value::Object(fields) => {
                fields.iter().for_each(|(name, field)| places(field, format!("{here}/{name}"), found))
            }
            // The first one stands for the others.
            Value::Array(items) => {
                items.iter().take(1).for_each(|item| places(item, format!("{here}/0"), found))
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    places(config, String::new(), &mut found);
    let odd = [
        json!(null),
        json!(-1),
        json!(0),
        json!(1),
        json!(255),
        json!(65_536),
        json!(4_294_967_296_u64),
        json!(-9e15),
        json!(0.5),
        json!(""),
        json!("x".repeat(300)),
        json!("../../a b\u{0}é"),
        json!(true),
        json!([]),
        json!({}),
        json!(vec![json!({}); 40]),
    ];
    let mut all = Vec::new();
    for place in found.iter().filter(|place| !place.is_empty()) {
        for odd in &odd {
            let mut changed = config.clone();
            *changed.pointer_mut(place).unwrap() = odd.clone();
            all.push(changed);
        }
        // Many times the same thing.
        if let Some(Value::Array(items)) = config.pointer(place)
            && let Some(first) = items.first()
        {
            let mut changed = config.clone();
            *changed.pointer_mut(place).unwrap() = json!(vec![first.clone(); 40]);
            all.push(changed);
        }
    }
    all
}

/// Wrong settings are refused, or the device works with them: it never stops, now or at the next start.
/// What is refused before it fills the memory, and what must still pass.
#[test]
fn nothing_sent_fills_the_memory() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    let many = format!("[{}0]", "{\"\":0},".repeat(60_000));
    for (method, path) in [
        ("PUT", "/api/config"),
        ("PUT", "/api/network"),
        ("PUT", "/api/time"),
        ("POST", "/api/photo"),
        ("PUT", "/api/history"),
    ] {
        let response = app.handle(method, path, many.as_bytes());
        let body = String::from_utf8_lossy(&response.body);
        assert!(response.status == 400 && body.contains("too many values"), "{path}: {body}");
    }
    // A good photo, whose header tells another size.
    let mut photo = sample::PHOTO.to_vec();
    let frame = photo.windows(2).position(|mark| mark == [0xFF, 0xC0]).unwrap();
    photo[frame + 5..frame + 9].copy_from_slice(&[1200_u16.to_be_bytes(), 1600_u16.to_be_bytes()].concat());
    let response = app.handle("PUT", "/api/test.jpg", &photo);
    assert_eq!(response.status, 400);
    assert!(String::from_utf8_lossy(&response.body).contains("not 640x480"));

    // The largest settings, and the largest history.
    let mut config = sample_config();
    let area = json!({"x": 100, "y": 100, "width": 20, "height": 30});
    let mut value = config["values"][0].clone();
    value["digits"] = vec![area.clone(); 12].into();
    value["needles"] =
        vec![json!({"x": 100, "y": 100, "width": 20, "height": 20, "reversed": true}); 12].into();
    config["values"] = (0..4)
        .map(|i| {
            let mut value = value.clone();
            value["id"] = format!("value-{i}").into();
            value["name"] = format!("Value {i}").into();
            value
        })
        .collect();
    let certificate =
        format!("-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n", ",".repeat(8000));
    config["mqtt"] = json!({"enabled": true, "server": "host", "authority": certificate});
    assert_eq!(call(&mut app, "PUT", "/api/config", config), (200, json!({})));
    let hours: Vec<_> = (0..840).map(|hour| json!([490_000 + hour, 12_345.678])).collect();
    let values: Vec<_> = (0..4).map(|i| json!({"id": format!("value-{i}"), "hours": hours})).collect();
    assert_eq!(call(&mut app, "PUT", "/api/history", json!({"values": values})), (200, json!({})));
}

#[test]
fn no_setting_breaks_the_device() {
    let mut bench = Bench::default();
    let mut app = App::new(&mut bench);
    app.handle("POST", "/api/reference", b"");
    assert_eq!(call(&mut app, "PUT", "/api/config", sample_config()).0, 200);
    let (_, good) = call(&mut app, "GET", "/api/config", json!(null));
    let (mut accepted, mut refused) = (0, 0);
    for (turn, changed) in spoiled(&good).into_iter().enumerate() {
        let (status, answer) = call(&mut app, "PUT", "/api/config", changed.clone());
        match status {
            200 => accepted += 1,
            400 | 409 => {
                refused += 1;
                continue;
            }
            _ => panic!("{status} {answer} for {changed}"),
        }
        // What was accepted is used at once, and read again at the next start.
        if turn % 4 == 0 {
            app.handle("POST", "/api/read", b"");
            app.tick();
            drop(app);
            app = App::new(&mut bench);
        }
        assert_eq!(call(&mut app, "GET", "/api/state", json!(null)).0, 200, "{changed}");
        assert_eq!(call(&mut app, "PUT", "/api/config", good.clone()).0, 200, "after {changed}");
    }
    // Both happen: the test would mean nothing otherwise.
    assert!(accepted > 100 && refused > 100, "{accepted} accepted, {refused} refused");
    // With the right ones again, the meter is read as before. The value kept may come from odd settings.
    let (_, last) = call(&mut app, "POST", "/api/read", json!(null));
    assert_eq!(last[0]["raw"], json!(format!("0{}", sample::VALUE)));
}
