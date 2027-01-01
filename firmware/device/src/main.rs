//! The firmware: connects the application (`meter-app`) to the board.

mod boards;
mod camera;
mod card;
mod console;
mod crash;
mod decimals;
mod guard;
mod http;
mod lamp;
mod mark;
mod memory;
mod monitor;
mod mqtt;
mod network;
mod pins;
mod portal;
mod power;
mod rescue;
mod server;
mod signature;
mod storage;
mod update;

use std::convert::Infallible;
use std::error::Error;
use std::ffi::CStr;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use boards::{Choice, Wiring};
use camera::Camera;
use card::Card;
use console::Console;
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::reset::{self, ResetReason};
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
use esp_idf_svc::log::EspIdfLogger;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use guard::Guard;
use http::Sending;
use lamp::Lamp;
use log::{error, info, warn};
use meter_app::health::{Health, Trouble};
use meter_app::mqtt::{Connection, Event, Message};
use meter_app::services::{Request, Service};
use meter_app::{
    Addressing, App, Board, Crash, Fetched, FreePin, Light, Live, Network, PinConfig, Power, Reset, State,
    WifiConfig, journal,
};
use monitor::Thermometer;
use mqtt::Mqtt;
use network::Wifi;
use pins::Pins;
use rescue::Starts;
use server::Work;
use storage::Storage;
use update::Fetching;

/// The lamp stays on between photos taken in a row, for a steady picture.
const LAMP_TIME: Duration = Duration::from_secs(4);
/// How often the lamp is told again to be off. A coloured LED may miss it, and would stay on until the next photo.
const OFF_EVERY: Duration = Duration::from_secs(5);
/// Brightness of the lamp when it says something, in percent.
const SIGNAL: u8 = 30;
/// A photo this old still shows the present, as in a video.
const RECENT: Duration = Duration::from_millis(400);
/// A new firmware that runs this long and joined the network is kept, even if nobody opens its web interface.
const TRIAL: Duration = Duration::from_secs(60);
/// Without the network for this long, the old one is used again: the new one could never be replaced from afar.
const LONGEST_TRIAL: Duration = Duration::from_secs(600);
/// Before it starts again when it cannot go on: leaves time to read why, through the cable.
const REMORSE: Duration = Duration::from_secs(10);
/// What was learned about the networks.
const HEALTH: &str = "health";
/// Any earlier time means that the clock was never set.
const FIRST_TIME: i64 = 1_750_000_000;
/// The device is about to restart by itself: the Wi-Fi that stops for it is not a network that is lost.
static LEAVING: AtomicBool = AtomicBool::new(false);

struct Device {
    start: Instant,
    /// How its parts are connected, and who said so.
    wiring: &'static Wiring,
    choice: Choice,
    storage: Storage,
    wifi: Wifi,
    mqtt: Mqtt,
    /// Topics to listen to, asked again at each connection.
    topics: Vec<String>,
    sending: Sending,
    fetching: Fetching,
    camera: Option<Camera>,
    card: Option<Card>,
    /// Of the board.
    lamp: Lamp,
    pins: Pins,
    thermometer: Arc<Thermometer>,
    /// In MHz.
    speed: u16,
    /// Whether the user lets the Wi-Fi rest, and whether it does.
    wifi_rest: (bool, bool),
    /// The last crash, until the user has seen it.
    crash: Option<Crash>,
    /// Settings in use and time of the last photo, while the lamp is on.
    settled: Option<(meter_app::Camera, Instant)>,
    /// When the lamp was last told to be off.
    off: Instant,
    starts: Starts,
    #[cfg(esp32s3)]
    button: Option<rescue::Button>,
}

fn main() {
    esp_idf_svc::sys::link_patches();
    // Nobody may be there to switch the device off and on: whatever fails, it starts again.
    let Err(e) = run();
    error!("the device cannot go on: {e}");
    thread::sleep(REMORSE);
    crash::stop(&e.to_string());
}

/// Only returns when it cannot go on.
fn run() -> Result<Infallible, Box<dyn Error>> {
    journal::start(Box::new(EspIdfLogger::new(())), crash::memory()).map_err(|e| e.to_string())?;
    mark::keep();
    // Before all that can take long or hang.
    let _guard = Guard::start().inspect_err(|e| warn!("guard: {e}")).ok();
    info!("version {}, started after: {}", meter_app::VERSION, crash::name(ResetReason::get()));

    let crash = crash::start();
    let chip = Peripherals::take()?;
    let storage = Storage::open()?;
    let settings = EspDefaultNvsPartition::take()?;
    // Before the lamp and the card: only the camera tells which board this is.
    let choice = Choice::open(settings.clone())?;
    let candidates = choice.candidates();
    let (wiring, camera) = match Camera::find(&candidates) {
        Ok((wiring, camera)) => (wiring, Some(camera)),
        // Without a camera, the web interface can still explain the problem.
        Err(e) => {
            warn!("camera: {e}");
            (candidates[0], None)
        }
    };
    if camera.is_some() {
        choice.remember(wiring)?;
    }
    let mut lamp = Lamp::new(wiring.lamp, chip.ledc.timer1, chip.ledc.channel1)?;
    lamp.set(0)?;
    let starts = Starts::count(settings.clone())?;
    if starts.is_asked() {
        flash(&mut lamp);
    }
    let card = wiring
        .card
        .and_then(|pins| Card::open(chip.sdmmc1, pins).inspect_err(|e| info!("no memory card: {e}")).ok());
    let health = storage.load(HEALTH).map(|text| Health::load(&text)).unwrap_or_default();
    let wifi = Wifi::start(chip.modem, settings, health)?;
    let start = Instant::now();
    let (mqtt, topics) = (Mqtt::default(), Vec::new());
    let sending = Sending::default();
    let (work, received) = sync_channel(1);
    let pins = Pins::new(chip.ledc.timer2, work.clone());
    #[cfg(esp32s3)]
    let button = rescue::Button::new(work.clone()).inspect_err(|e| warn!("button: {e}")).ok();
    #[cfg(esp32s3)]
    let thermometer = Arc::new(Thermometer::new(chip.temp_sensor));
    #[cfg(esp32)]
    let thermometer = Arc::new(Thermometer::default());
    let mut app = App::new(Device {
        start,
        wiring,
        choice,
        storage,
        wifi,
        mqtt,
        topics,
        sending,
        fetching: Fetching::default(),
        camera,
        card,
        lamp,
        pins,
        thermometer: thermometer.clone(),
        speed: 0,
        wifi_rest: (false, false),
        crash,
        settled: None,
        off: start,
        starts,
        #[cfg(esp32s3)]
        button,
    });
    let _server = server::start(&app.access(), &app.shown(), work)?;
    let meter = monitor::Meter::new(thermometer);
    next_thread(c"live", None, Stack::Outside);
    match Live::start(move || meter.look()) {
        Ok(live) => app.set_live(live),
        // Pages then ask for the state from time to time.
        Err(e) => warn!("live: {e}"),
    }
    prepare_helper();
    memory::log("ready");

    let mut console = Console::start();
    let mut used = Instant::now();
    let mut confirmed = false;
    loop {
        guard::is_well();
        match received.recv_timeout(Duration::from_secs(1)) {
            Ok(Work::Wake) => {}
            Ok(Work::Read) => {
                used = Instant::now();
                app.handle("POST", "/api/read", &[]);
            }
            Ok(Work::Call(call)) => {
                used = Instant::now();
                let response = app.handle(call.method, &call.path, &call.body);
                // The others come too often to be worth a line.
                if call.method != "GET" && call.path != "/api/photo" || response.status >= 500 {
                    let time = used.elapsed().as_millis() as u64;
                    info!("{} {}: {} in {time} ms", call.method, call.path, response.status);
                }
                // The browser may have left.
                let _ = call.answer.send(response);
                app.board_mut().wifi.keep_address();
                if !confirmed {
                    update::confirm();
                    confirmed = true;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("web server stopped".into()),
        }
        if !confirmed && start.elapsed() > TRIAL {
            if app.board_mut().wifi.is_as_wanted() || !update::is_on_trial() {
                update::confirm();
                confirmed = true;
            } else if start.elapsed() > LONGEST_TRIAL {
                warn!("the new firmware found no network");
                app.board_mut().keep_health(true);
                reset::restart();
            }
        }
        while let Some(asked) = console.asked() {
            used = Instant::now();
            let response = app.handle_at_device(asked.method, asked.path, asked.body.as_bytes());
            console.answer(asked.path, &response);
        }
        app.tick();
        let watched = app.is_watched();
        app.board_mut().maintain(used.elapsed(), watched);
    }
}

/// Sets the brightness of the lamp of the board, and of those of the user.
fn light(lamp: &mut Lamp, pins: &mut Pins, board: u8, others: u8) {
    if let Err(e) = lamp.set(board) {
        warn!("lamp: {e}");
    }
    pins.light(others);
}

/// Tells whoever switched the device off and on again that this was enough.
fn flash(lamp: &mut Lamp) {
    for level in [SIGNAL, 0].repeat(4) {
        let _ = lamp.set(level);
        thread::sleep(Duration::from_millis(150));
    }
}

impl Device {
    /// While the button is held, the lamp tells what letting it go would do: slow flashes, then fast ones.
    #[cfg(esp32s3)]
    fn signal(&mut self) -> bool {
        let Some(held) = self.button.as_ref().and_then(rescue::Button::held) else { return false };
        let period = if held == Reset::Access { 1000 } else { 200 };
        let lit = self.start.elapsed().as_millis() % period < period / 2;
        let _ = self.lamp.set(if lit { SIGNAL } else { 0 });
        self.settled = None;
        true
    }

    /// The Wi-Fi rests, except while a page is open or a firmware arrives. What the device sends by itself, and
    /// the programs that ask for its value, do not need more.
    fn rest_wifi(&mut self, watched: bool) {
        let (allowed, resting) = self.wifi_rest;
        let rest = allowed && !watched && !update::is_running() && self.wifi.can_rest();
        if rest != resting {
            match self.wifi.set_rest(rest) {
                Ok(()) => self.wifi_rest.1 = rest,
                Err(e) => warn!("rest of the wifi: {e}"),
            }
        }
    }

    fn maintain(&mut self, quiet: Duration, watched: bool) {
        #[cfg(esp32s3)]
        if self.signal() {
            return;
        }
        if self.settled.as_ref().is_some_and(|(_, last)| last.elapsed() > LAMP_TIME)
            || self.settled.is_none() && self.off.elapsed() > OFF_EVERY
        {
            self.rest();
        }
        if LEAVING.load(Ordering::Relaxed) {
            // Also when the web server asked for the restart, after a firmware that it received.
            self.keep_health(true);
            return;
        }
        self.rest_wifi(watched);
        if !update::is_running() && self.wifi.maintain(quiet) {
            self.keep_health(true);
            reset::restart();
        }
        self.keep_health(false);
    }

    /// Stores what was learned about the networks. `leaving`: before a restart.
    fn keep_health(&mut self, leaving: bool) {
        let Some(text) = self.wifi.learned(leaving) else { return };
        if text.is_empty() {
            // Nothing is known any more: no file either.
            let _ = self.storage.remove(HEALTH);
        } else if let Err(e) = self.storage.store(HEALTH, &text) {
            warn!("network: {e}");
        }
    }

    /// Takes a photo, with the lamp and the settings of the user.
    fn capture(&mut self, settings: &meter_app::Camera) -> Result<Vec<u8>, String> {
        let camera = match &mut self.camera {
            Some(running) => running,
            none => {
                let camera = Camera::find(&[self.wiring]).map_err(|e| format!("not found: {e}"))?.1;
                info!("camera started again");
                none.insert(camera)
            }
        };
        let settled = self.settled.take().filter(|(current, _)| current == settings);
        let recent = settled.as_ref().is_some_and(|(_, last)| last.elapsed() < RECENT);
        if settled.is_none() {
            camera.rest(false);
            camera.set(settings);
            let board = if settings.board_lamp { settings.lamp } else { 0 };
            light(&mut self.lamp, &mut self.pins, board, settings.lamp);
            // Time for the lamp to warm up, and for the camera to adapt to its light.
            thread::sleep(Duration::from_millis(u64::from(settings.warm_up) * 100));
        }
        // The driver keeps a photo in advance. It is recent enough when they are taken in a row.
        if !recent {
            camera.skip();
        }
        let photo = camera.capture().map_err(|e| e.to_string());
        self.settled = Some((settings.clone(), Instant::now()));
        photo
    }
}

impl Board for Device {
    fn photo(&mut self, settings: &meter_app::Camera) -> Result<Vec<u8>, String> {
        let photo = self.capture(settings);
        if photo.is_err() {
            // Starts it again for the next one, with its settings: it may only have been stuck.
            self.camera = None;
            self.rest();
        }
        photo
    }

    fn rest(&mut self) {
        self.settled = None;
        self.off = Instant::now();
        light(&mut self.lamp, &mut self.pins, 0, 0);
        if let Some(camera) = &mut self.camera {
            camera.rest(true);
        }
    }

    fn load(&mut self, name: &str) -> Option<Vec<u8>> {
        self.storage.load(name)
    }

    fn store(&mut self, name: &str, content: &[u8]) -> Result<(), String> {
        self.storage.store(name, content).map_err(|e| e.to_string())
    }

    fn remove(&mut self, name: &str) -> Result<(), String> {
        self.storage.remove(name).map_err(|e| e.to_string())
    }

    fn files(&self) -> Vec<String> {
        self.storage.files()
    }

    fn card(&self) -> Option<meter_app::Card> {
        self.card.as_ref()?.state()
    }

    fn format_card(&mut self) -> Result<(), String> {
        self.card.as_mut().ok_or("no card")?.format()
    }

    fn time(&self) -> Option<i64> {
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64;
        (time > FIRST_TIME).then_some(time)
    }

    fn set_time(&mut self, time: i64) -> Result<(), String> {
        network::set_time(time)
    }

    fn uptime(&self) -> u64 {
        self.start.elapsed().as_secs()
    }

    fn state(&self) -> State {
        State {
            board: self.wiring.name,
            board_chosen: self.choice.is_chosen(),
            camera: self.camera.as_ref().and_then(Camera::name),
            lamp: self.wiring.lamp.is_some(),
            chip: update::CHIP,
            id: self.wifi.id(),
            uptime: self.uptime(),
            free_memory: memory::free(),
            speed: self.speed,
            temperature: self.thermometer.celsius().map(|degrees| degrees.round() as i8),
            network: self.wifi.joined(),
            wifi: self.wifi.state(),
            address: self.wifi.address(),
            addressing: self.wifi.addressing(),
            fixed_address: self.wifi.is_fixed(),
            crash: self.crash.clone(),
            most_zoom: self.camera.as_ref().map_or(100, Camera::most_zoom),
        }
    }

    fn networks(&mut self) -> Result<Vec<Network>, String> {
        self.wifi.search().map_err(|e| e.to_string())
    }

    fn wifi(&self) -> WifiConfig {
        self.wifi.config().clone()
    }

    fn troubles(&self) -> Vec<Trouble> {
        self.wifi.troubles()
    }

    fn set_wifi(&mut self, config: &WifiConfig) -> Result<(), String> {
        self.wifi.set_config(config)
    }

    fn set_address(&mut self, fixed: Option<Addressing>) -> Result<(), String> {
        self.wifi.set_address(fixed).map_err(|e| e.to_string())?;
        self.restart();
        Ok(())
    }

    fn identify(&mut self, name: &str, time_server: &str) {
        if let Err(e) = self.wifi.identify(name, time_server) {
            warn!("name or time server: {e}");
        }
    }

    fn request(&mut self, request: Request) -> Result<(), String> {
        self.sending.request(request)
    }

    fn answer(&mut self) -> Option<(Service, Result<(), String>)> {
        self.sending.answer()
    }

    fn fetch_release(&mut self, url: &str) -> Result<(), String> {
        self.fetching.release(url)
    }

    fn fetch_firmware(&mut self, url: &str, signature: &[u8]) -> Result<(), String> {
        self.fetching.firmware(url, signature)
    }

    fn fetched(&mut self) -> Option<Fetched> {
        self.fetching.news()
    }

    fn connect(&mut self, connection: Option<&Connection>) -> Result<(), String> {
        self.topics = connection.map(|connection| connection.topics.to_vec()).unwrap_or_default();
        self.mqtt.connect(connection)
    }

    fn publish(&mut self, message: &Message) -> Result<(), String> {
        self.mqtt.publish(message).inspect_err(|e| warn!("mqtt: {}: {e}", message.topic))
    }

    fn event(&mut self) -> Option<Event> {
        let event = self.mqtt.event()?;
        if event == Event::Connected {
            self.mqtt.subscribe(&self.topics);
        }
        if !matches!(event, Event::Received { .. }) {
            info!("mqtt: {}", event.name());
        }
        Some(event)
    }

    fn set_power(&mut self, power: &Power) {
        match power::set(power, crash::is_weak()) {
            Ok(speed) => {
                self.speed = speed;
                info!("{speed} MHz{}", if power.rest { ", less at rest" } else { "" });
            }
            Err(e) => warn!("speed: {e}"),
        }
        self.wifi_rest.0 = power.wifi_rest;
    }

    fn free_pins(&self) -> &'static [FreePin] {
        self.wiring.free
    }

    fn boards(&self) -> Vec<&'static str> {
        boards::BOARDS.iter().map(|board| board.name).collect()
    }

    fn set_board(&mut self, name: Option<&str>) -> Result<(), String> {
        self.choice.choose(name).map_err(|e| e.to_string())
    }

    fn set_pins(&mut self, pins: &[PinConfig]) -> Vec<(u8, String)> {
        // The lamps are now off: the next photo turns them on again.
        self.settled = None;
        let _ = self.lamp.set(0);
        #[cfg(esp32s3)]
        if let Some(button) = &self.button {
            button.share(pins);
        }
        self.pins.set(pins)
    }

    fn write_pin(&mut self, number: u8, level: u8) -> Result<(), String> {
        self.pins.write(number, level)
    }

    fn pin_change(&mut self) -> Option<(u8, bool)> {
        self.pins.change()
    }

    fn show(&mut self, light: Light) {
        self.pins.show(light);
    }

    fn crash_report(&mut self) -> Option<Vec<u8>> {
        crash::read()
    }

    fn forget_crash(&mut self) {
        self.crash = None;
        crash::forget();
    }

    fn asked_reset(&mut self) -> Option<Reset> {
        #[cfg(esp32s3)]
        if let Some(reset) = self.button.as_ref().and_then(rescue::Button::asked) {
            return Some(reset);
        }
        self.starts.asked()
    }

    fn welcome(&mut self) -> Result<(), String> {
        self.wifi.welcome().map_err(|e| e.to_string())
    }

    fn restart(&mut self) {
        self.keep_health(true);
        restart_soon();
    }
}

/// Where the stack of a thread is.
#[derive(Clone, Copy, PartialEq)]
enum Stack {
    /// Inside the chip, as it must be for all that writes to the flash.
    Inside,
    /// In the PSRAM where the chip allows it, which leaves the room inside to the rest. Only for threads that never
    /// change where the flash is seen in the memory, as an update does: the ESP32-S3 then stops them.
    Outside,
}

/// Prepares the threads that this one starts from now on. The names are shown by the monitor.
fn next_thread(name: &'static CStr, core: Option<Core>, stack: Stack) {
    let mut settings = ThreadSpawnConfiguration { name: Some(name), pin_to_core: core, ..Default::default() };
    // The ESP32 stops reading the PSRAM each time it reads or writes the flash: no stack can be there.
    if cfg!(esp32s3) && stack == Stack::Outside {
        settings.stack_alloc_caps = MallocCap::Spiram | MallocCap::Cap8bit;
    }
    if let Err(e) = settings.set() {
        warn!("thread {}: {e}", name.to_string_lossy());
    }
}

/// Starts a thread, then prepares for the one that `meter-app` starts by itself: it helps with the
/// readings, on the core that the main thread leaves free.
fn spawn(
    name: &'static CStr,
    stack: usize,
    work: impl FnOnce() + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    next_thread(name, None, Stack::Inside);
    let started = thread::Builder::new().stack_size(stack).spawn(work);
    prepare_helper();
    started
}

fn prepare_helper() {
    next_thread(c"helper", Some(Core::Core1), Stack::Outside);
}

/// Leaves the time to answer the browser.
fn restart_soon() {
    LEAVING.store(true, Ordering::Relaxed);
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(1));
        reset::restart();
    });
}
