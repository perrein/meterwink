//! The device on a computer: the same application and web interface, with a photo of a meter
//! instead of a camera. Open http://localhost:8080
//!
//! With the argument `new`, starts as a device that was never set up. With `unformatted`, its memory card has to be
//! formatted. With `trouble`, its network was lost several times.

#[path = "../../reader/tests/sample/mod.rs"]
#[allow(dead_code)]
mod sample;

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs};

use log::{Level, Log, Metadata, Record, info, warn};
use meter_app::health::{Cause, Cure, Trouble};
use meter_app::mqtt::{Connection, Event, Message};
use meter_app::services::{Request, Service};
use meter_app::{
    Access, Addressing, App, Board, Camera, Card, Crash, Fetched, FreePin, Light, Live, Memory, Monitor,
    Network, OnBoard, PinConfig, Power, Reset, Response, Space, State, Task, WifiConfig, WifiState, journal,
    web,
};

/// The first is there unless another one is chosen.
const BOARDS: [&str; 3] = ["Simulator", "Simulator without a lamp", "Simulator without a camera"];

fn has_trouble() -> bool {
    env::args().any(|argument| argument == "trouble")
}

struct Computer {
    board: Option<&'static str>,
    folder: PathBuf,
    start: Instant,
    wifi: WifiConfig,
    fixed: Option<Addressing>,
    speed: u16,
    event: Option<Event>,
    answers: Vec<(Service, Result<(), String>)>,
    changes: Vec<(u8, bool)>,
    crashed: bool,
    /// Whether its card is in a format that the device knows.
    formatted: bool,
    fetched: VecDeque<Fetched>,
}

/// Prints the log.
struct Print;

impl Log for Print {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Info
    }
    fn log(&self, record: &Record) {
        println!("{} {}", record.level(), record.args());
    }
    fn flush(&self) {}
}

impl Board for Computer {
    fn photo(&mut self, settings: &Camera) -> Result<Vec<u8>, String> {
        std::thread::sleep(Duration::from_millis(150));
        Ok(if settings.portrait { sample::STANDING } else { sample::PHOTO }.into())
    }

    fn rest(&mut self) {}

    fn load(&mut self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.folder.join(name)).ok()
    }

    fn store(&mut self, name: &str, content: &[u8]) -> Result<(), String> {
        fs::write(self.folder.join(name), content).map_err(|e| e.to_string())
    }

    fn remove(&mut self, name: &str) -> Result<(), String> {
        fs::remove_file(self.folder.join(name)).map_err(|e| e.to_string())
    }

    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let files = entries.filter(|entry| entry.path().is_file());
        files.filter_map(|entry| entry.file_name().into_string().ok()).collect()
    }

    fn card(&self) -> Option<Card> {
        let (size, ready) = (32 << 30, self.formatted);
        Some(Card { folder: self.folder.join("card"), ready, size, free: if ready { 31 << 30 } else { 0 } })
    }

    fn format_card(&mut self) -> Result<(), String> {
        std::thread::sleep(Duration::from_secs(1));
        self.formatted = true;
        match fs::remove_dir_all(self.folder.join("card")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    fn time(&self) -> Option<i64> {
        SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok().map(|time| time.as_secs() as i64)
    }

    fn set_time(&mut self, time: i64) -> Result<(), String> {
        println!("time {time}");
        Ok(())
    }

    fn uptime(&self) -> u64 {
        self.start.elapsed().as_secs()
    }

    fn state(&self) -> State {
        // Any password that starts with `wrong` is refused.
        let refused = self.wifi.known.iter().find(|known| known.password.starts_with("wrong"));
        let joined = self.wifi.known.iter().find(|known| !known.password.starts_with("wrong"));
        let joined = joined.filter(|_| !self.wifi.alone);
        State {
            board: BOARDS.into_iter().find(|name| self.board.as_ref() == Some(name)).unwrap_or(BOARDS[0]),
            board_chosen: self.board.is_some(),
            // As when it is not plugged in well.
            camera: (self.board != Some(BOARDS[2])).then_some("OV3660"),
            lamp: self.board != Some(BOARDS[1]),
            chip: "esp32s3",
            id: "meter-simulator".into(),
            uptime: self.uptime(),
            free_memory: 180 * 1024,
            speed: self.speed,
            temperature: Some(47),
            network: joined.map(|known| Network { name: known.name.clone(), signal: -58, secured: true }),
            wifi: WifiState {
                alone: self.wifi.alone,
                own: joined.is_none(),
                // `stray`: as on an open network that it found by itself.
                chosen: joined.is_some() && !env::args().any(|argument| argument == "stray"),
                // `locked`: as after a network was given through the one of the device.
                trusted: joined.is_some() && !env::args().any(|argument| argument == "locked"),
                welcome: false,
                refused: refused.map(|known| known.name.clone()),
                nowhere: self.wifi.nowhere.clone(),
                restless: has_trouble() && joined.is_some(),
                losses: self.troubles().len() / 2,
            },
            address: "localhost:8080".into(),
            addressing: self.fixed.or(joined.map(|_| Addressing {
                address: Ipv4Addr::new(192, 168, 1, 50),
                mask: Ipv4Addr::new(255, 255, 255, 0),
                gateway: Ipv4Addr::new(192, 168, 1, 1),
                dns: Ipv4Addr::new(192, 168, 1, 1),
            })),
            fixed_address: self.fixed.is_some(),
            most_zoom: 320,
            crash: self.crashed.then(|| Crash { reason: "called `None.unwrap()`".into(), report: true }),
        }
    }

    fn networks(&mut self) -> Result<Vec<Network>, String> {
        let network = |name: &str, signal, secured| Network { name: name.into(), signal, secured };
        Ok(vec![
            network("Home", -58, true),
            network("Neighbour <b>", -79, true),
            network("Coffee shop", -85, false),
        ])
    }

    fn wifi(&self) -> WifiConfig {
        self.wifi.clone()
    }

    /// `trouble`: as with a router that does not bear a Wi-Fi that rests.
    fn troubles(&self) -> Vec<Trouble> {
        if !has_trouble() {
            return Vec::new();
        }
        let now = self.time().unwrap_or(0);
        let trouble = |ago, cause, reason, signal, resting, seconds, cure| Trouble {
            time: Some(now - ago),
            network: "Home".into(),
            cause,
            reason,
            signal,
            resting,
            seconds,
            cure,
        };
        vec![
            trouble(190_000, Cause::Gone, 201, -61, true, Some(214), Some(Cure::Restart)),
            trouble(93_000, Cause::Refused, 15, -60, false, Some(48), Some(Cure::Other)),
            trouble(12_000, Cause::Dismissed, 4, -58, true, Some(4), Some(Cure::Joined)),
            trouble(9_000, Cause::Silent, 0, -58, true, Some(9), Some(Cure::Awake)),
        ]
    }

    fn set_wifi(&mut self, config: &WifiConfig) -> Result<(), String> {
        println!("wifi {config:?}");
        self.wifi = config.clone();
        Ok(())
    }

    fn set_address(&mut self, fixed: Option<Addressing>) -> Result<(), String> {
        println!("address {fixed:?}");
        self.fixed = fixed;
        Ok(())
    }

    fn identify(&mut self, name: &str, time_server: &str) {
        println!("name {name}, time server {time_server:?}");
    }

    /// Only prints the requests. Those to an address with `wrong` fail.
    fn request(&mut self, request: Request) -> Result<(), String> {
        println!("{} {} ({} bytes)", request.method, request.url, request.body.len());
        let result = if request.url.contains("wrong") { Err("HTTP 404".into()) } else { Ok(()) };
        self.answers.push((request.service, result));
        Ok(())
    }

    fn answer(&mut self) -> Option<(Service, Result<(), String>)> {
        self.answers.pop()
    }

    /// Version 9.0.0 is always there.
    fn fetch_release(&mut self, url: &str) -> Result<(), String> {
        println!("release {url}");
        let release = br#"{"version": "9.0.0", "signatures": {"esp32s3": "3006020101020102"}}"#;
        self.fetched.push_back(Fetched::Release(Ok(release.into())));
        Ok(())
    }

    fn fetch_firmware(&mut self, url: &str, _signature: &[u8]) -> Result<(), String> {
        println!("firmware {url}");
        self.fetched.extend((1..=20).map(|part| Fetched::Part(part * 5)));
        self.fetched.push_back(Fetched::Installed(Err("the simulator stays as it is".into())));
        Ok(())
    }

    fn fetched(&mut self) -> Option<Fetched> {
        std::thread::sleep(Duration::from_millis(if self.fetched.is_empty() { 0 } else { 150 }));
        self.fetched.pop_front()
    }

    /// Only prints the messages. The password `wrong` is refused.
    fn connect(&mut self, connection: Option<&Connection>) -> Result<(), String> {
        println!("mqtt: {:?}", connection.map(|connection| &connection.url));
        self.event =
            connection.map(|c| if c.password == "wrong" { Event::Refused } else { Event::Connected });
        Ok(())
    }

    fn publish(&mut self, Message { topic, payload, .. }: &Message) -> Result<(), String> {
        println!("mqtt: {topic} {payload}");
        Ok(())
    }

    fn event(&mut self) -> Option<Event> {
        self.event.take()
    }

    fn set_power(&mut self, power: &Power) {
        println!("{power:?}");
        self.speed = power.speed;
    }

    fn free_pins(&self) -> &'static [FreePin] {
        &[
            FreePin { number: 0, input_only: true, on_board: Some(OnBoard::Button) },
            FreePin { number: 1, input_only: false, on_board: None },
            FreePin { number: 2, input_only: false, on_board: Some(OnBoard::Light) },
            FreePin { number: 14, input_only: false, on_board: None },
            FreePin { number: 21, input_only: false, on_board: None },
        ]
    }

    fn boards(&self) -> Vec<&'static str> {
        BOARDS.into()
    }

    fn set_board(&mut self, name: Option<&str>) -> Result<(), String> {
        println!("board {name:?}");
        self.board = BOARDS.into_iter().find(|known| Some(*known) == name);
        Ok(())
    }

    /// The inputs are on. Pin 21 is broken.
    fn set_pins(&mut self, pins: &[PinConfig]) -> Vec<(u8, String)> {
        println!("pins: {pins:?}");
        self.changes = pins.iter().filter(|pin| pin.role.is_input()).map(|pin| (pin.number, true)).collect();
        let broken = pins.iter().filter(|pin| pin.number == 21);
        broken.map(|pin| (pin.number, "broken".into())).collect()
    }

    fn write_pin(&mut self, number: u8, level: u8) -> Result<(), String> {
        println!("pin {number}: {level} %");
        Ok(())
    }

    fn pin_change(&mut self) -> Option<(u8, bool)> {
        self.changes.pop()
    }

    fn show(&mut self, _: Light) {}

    fn crash_report(&mut self) -> Option<Vec<u8>> {
        self.crashed.then(|| b"report".into())
    }

    fn forget_crash(&mut self) {
        self.crashed = false;
    }

    fn asked_reset(&mut self) -> Option<Reset> {
        None
    }

    fn welcome(&mut self) -> Result<(), String> {
        println!("welcome");
        self.fixed = None;
        Ok(())
    }

    fn restart(&mut self) {
        println!("restart");
        self.start = Instant::now();
    }
}

fn main() -> io::Result<()> {
    let folder = env::temp_dir().join("meter-simulator");
    let new = env::args().any(|argument| argument == "new");
    if new && folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(&folder)?;
    journal::start(Box::new(Print), None).map_err(|e| io::Error::other(e.to_string()))?;
    if has_trouble() {
        info!(target: "meter_device", "version {}, started after: Software", meter_app::VERSION);
        let network = "meter_device::network";
        warn!(target: network, "network lost (4, -58 dBm, the wifi was resting)");
        info!(target: network, "the network is back after 4 s");
        info!(target: network, "Home does not bear a wifi that rests");
        warn!(target: "meter_device::camera", "camera: not found");
    }
    let mut wifi = WifiConfig::default();
    if !new {
        wifi.choose("Garden", "password");
        wifi.choose("Home", "password");
        wifi.note_open("Coffee shop", false);
        // `locked`: it was on one of them before.
        wifi.settled = env::args().any(|argument| argument == "locked");
    }
    let computer = Computer {
        folder,
        start: Instant::now(),
        wifi,
        board: None,
        fixed: None,
        speed: 240,
        event: None,
        answers: Vec::new(),
        changes: Vec::new(),
        crashed: true,
        formatted: !env::args().any(|argument| argument == "unformatted"),
        fetched: VecDeque::new(),
    };
    let mut app = App::new(computer);
    app.set_releases("https://github.com/someone/meter/releases");
    let access = app.access();

    app.set_live(Live::start(look)?);
    let listener = TcpListener::bind("127.0.0.1:8080")?;
    println!("http://localhost:8080");
    listener.set_nonblocking(true)?;
    loop {
        app.tick();
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                if let Err(e) = serve(&mut app, &access, stream) {
                    eprintln!("{e}");
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Err(e),
        }
    }
}

/// Made-up numbers that move.
fn look() -> Monitor {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    let time = START.elapsed().as_micros() as u64;
    let second = time as f64 / 1e6;
    // The sum of a load that goes up and down: its integral.
    let busy = |part: f64, wave: f64| ((second + wave * (second / 3.0).sin()) * part * 1e6) as u32;
    let task = |(id, (name, core, priority, busy, stack)): (usize, (&str, Option<u8>, u32, u32, u32))| Task {
        id: id as u32,
        name: name.into(),
        core,
        priority,
        state: if name == "main" { "running" } else { "waiting" },
        busy,
        stack,
    };
    let (main, web, wifi) = (busy(0.35, 2.5), busy(0.04, 1.0), busy(0.06, 0.0));
    let tasks = [
        ("IDLE0", Some(0), 0, (time as u32).saturating_sub(main + wifi), 900),
        ("IDLE1", Some(1), 0, (time as u32).saturating_sub(web), 940),
        ("main", Some(0), 1, main, 40_156),
        ("httpd", None, 5, web, 3_100),
        ("wifi", Some(0), 23, wifi, 2_400),
        ("live", None, 5, busy(0.004, 0.0), 420),
        ("helper", Some(1), 5, 0, 5_276),
        ("mqtt_task", None, 5, busy(0.0002, 0.0), 3_180),
        ("cam_task", Some(1), 23, 0, 3_276),
        ("tiT", None, 18, busy(0.002, 1.0), 1_208),
        ("esp_timer", Some(0), 22, busy(0.0007, 0.0), 2_520),
        ("mdns", Some(0), 1, busy(0.0001, 0.0), 3_012),
        ("sys_evt", Some(0), 20, 0, 1_040),
        ("Tmr Svc", None, 1, 0, 1_364),
        ("ipc0", Some(0), 24, 0, 520),
        ("ipc1", Some(1), 24, 0, 512),
    ];
    let free = 60_000 + (20_000.0 * (second / 5.0).sin()) as usize;
    Monitor {
        time,
        cores: 2,
        tasks: tasks.into_iter().enumerate().map(task).collect(),
        internal: Memory { size: 330_000, free, lowest: 38_000, largest: free / 2 },
        external: Memory { size: 8 << 20, free: 7_900_000, lowest: 5_200_000, largest: 7_800_000 },
        storage: Space { size: 4 << 20, used: 700_000 },
        firmware: Space { size: 3 << 20, used: 1_861_904 },
        temperature: Some(47.5),
    }
}

/// Just enough HTTP for a browser.
fn serve(app: &mut App<Computer>, access: &Access, mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(500)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut words = line.split_whitespace().map(String::from);
    let (Some(method), Some(path)) = (words.next(), words.next()) else { return Ok(()) };
    let (mut length, mut guarded, mut authorization, mut host) = (0, false, None, None);
    loop {
        line.clear();
        reader.read_line(&mut line)?;
        let Some((name, value)) = line.split_once(':') else { break };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap_or(0);
        }
        if name.eq_ignore_ascii_case("authorization") {
            authorization = Some(value.trim().to_owned());
        }
        if name.eq_ignore_ascii_case("host") {
            host = Some(value.trim().to_owned());
        }
        guarded |= name.eq_ignore_ascii_case(web::GUARD);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;

    let later = path == web::READ_LATER;
    let uri = path;
    let path = uri.split('?').next().unwrap_or_default();
    let mut more: String = web::SAFE.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
    let refusal = web::refusal(access.gate(authorization.as_deref(), host.as_deref()));
    let response = if let Some((status, (name, value), words)) = refusal {
        more += &format!("{name}: {value}\r\n");
        Response { status, content_type: "text/plain; charset=utf-8", body: words.into() }
    } else if let Some(file) = web::FILES.iter().find(|file| file.path == path) {
        // Read again each time, to see changes without compiling.
        let name = if path == "/" { "/index.html" } else { path };
        let body = fs::read(format!("{}/../../web/dist{name}", env!("CARGO_MANIFEST_DIR")))?;
        Response { status: 200, content_type: file.content_type, body }
    } else if method != "GET" && !guarded {
        Response::error(403, "guard", web::GUARD)
    } else if access.is_locked() && !web::open_when_locked(&method, path) {
        Response::error(403, "locked", "the device is not on a network of its owner")
    } else if (method.as_str(), path) == ("POST", "/api/update") {
        match web::check_firmware(&body) {
            Ok(()) => Response { status: 200, content_type: "application/json", body: b"{}".into() },
            Err(e) => Response::error(400, "firmware", e),
        }
    } else if later {
        Response { status: 202, content_type: "application/json", body: b"{}".into() }
    } else {
        app.handle(&method, path, &body)
    };
    println!("{method} {path} {}", response.status);
    let head = format!(
        "HTTP/1.1 {} -\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nConnection: close\r\n{more}\r\n",
        response.status,
        response.content_type,
        response.body.len(),
        web::keeping(&uri, response.status)
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    drop((stream, reader));
    if later && response.status == 202 {
        app.handle(&method, path, &body);
    }
    Ok(())
}
