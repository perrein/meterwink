//! What the user connected to the free pins.
#![allow(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use esp_idf_svc::hal::gpio::{AnyIOPin, Input, Level, Output, PinDriver, Pull};
use esp_idf_svc::hal::ledc::config::TimerConfig;
use esp_idf_svc::hal::ledc::{
    CHANNEL2, CHANNEL3, CHANNEL4, CHANNEL5, CHANNEL6, CHANNEL7, LedcDriver, LedcTimerDriver, LowSpeed, TIMER2,
};
use esp_idf_svc::hal::units::Hertz;
use esp_idf_svc::sys::EspError;
use log::warn;
use meter_app::{Light, PinConfig, Role};

use crate::lamp::Strip;
use crate::server::Work;

/// Too fast for the eye and for the camera.
const DIMMING: Hertz = Hertz(5000);
/// The contacts of a button bounce for some milliseconds: a state counts once it lasts.
const EVERY: Duration = Duration::from_millis(10);
const STEADY: u8 = 4;

enum Driver {
    Switch(PinDriver<'static, Output>),
    Dimmer(LedcDriver<'static>),
    Strip(Strip),
}

struct Out {
    number: u8,
    lamp: bool,
    inverted: bool,
    color: [u8; 3],
    driver: Driver,
}

struct Watch {
    number: u8,
    inverted: bool,
    pin: PinDriver<'static, Input>,
    /// None until it is known.
    on: Option<bool>,
    /// How many times in a row it was different.
    different: u8,
}

/// A status light.
struct Status {
    pin: PinDriver<'static, Output>,
    inverted: bool,
}

/// Whether a status light is on, `time` being a number of turns of the thread.
fn is_lit(light: u8, time: u32) -> bool {
    const BUSY: u8 = Light::Busy as u8;
    const PROBLEM: u8 = Light::Problem as u8;
    const OFFLINE: u8 = Light::Offline as u8;
    match light {
        BUSY => true,
        PROBLEM => time % 200 < 100,
        OFFLINE => time % 24 < 12,
        _ => false,
    }
}

/// The thread that looks at the inputs, and makes the status lights blink.
struct Watcher {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

pub struct Pins {
    timer: Option<&'static LedcTimerDriver<'static, LowSpeed>>,
    free_timer: Option<TIMER2<'static>>,
    outputs: Vec<Out>,
    watcher: Option<Watcher>,
    changes: Receiver<(u8, bool)>,
    sender: Sender<(u8, bool)>,
    /// Wakes the main thread.
    wake: SyncSender<Work>,
    /// What the status lights show.
    light: Arc<AtomicU8>,
}

impl Pins {
    pub fn new(timer: TIMER2<'static>, wake: SyncSender<Work>) -> Self {
        let (sender, changes) = channel();
        let (outputs, watcher) = (Vec::new(), None);
        let light = Arc::new(AtomicU8::new(Light::Off as u8));
        Self { timer: None, free_timer: Some(timer), outputs, watcher, changes, sender, wake, light }
    }

    /// Returns the pins that failed, and why.
    pub fn set(&mut self, pins: &[PinConfig]) -> Vec<(u8, String)> {
        // Those before are released first: they may be used again.
        if let Some(Watcher { stop, thread }) = self.watcher.take() {
            stop.store(true, Ordering::Relaxed);
            let _ = thread.join();
        }
        self.outputs.clear();
        while self.changes.try_recv().is_ok() {}

        let mut failures = Vec::new();
        let (mut watched, mut lights) = (Vec::new(), Vec::new());
        let mut dimmed = 0;
        for pin in pins {
            let result = if pin.role.is_input() {
                input(pin).map(|input| watched.push(input))
            } else if pin.role == Role::Status {
                let output = PinDriver::output(place(pin)).map_err(|e| e.to_string());
                output.map(|output| lights.push(Status { pin: output, inverted: pin.inverted }))
            } else {
                self.output(pin, &mut dimmed)
            };
            if let Err(e) = result {
                failures.push((pin.number, e));
            }
        }
        if !watched.is_empty() || !lights.is_empty() {
            let stop = Arc::new(AtomicBool::new(false));
            let (stopped, sender, wake) = (stop.clone(), self.sender.clone(), self.wake.clone());
            let light = self.light.clone();
            let run = move || watch(watched, lights, &light, &stopped, &sender, &wake);
            match crate::spawn(c"inputs", 4096, run) {
                Ok(thread) => self.watcher = Some(Watcher { stop, thread }),
                Err(e) => warn!("inputs: {e}"),
            }
        }
        failures
    }

    fn output(&mut self, pin: &PinConfig, dimmed: &mut usize) -> Result<(), String> {
        let text = |e: EspError| e.to_string();
        let driver = match pin.role {
            Role::Strip => Driver::Strip(Strip::new(place(pin), pin.lights.into()).map_err(text)?),
            // The brightness of the lamp can be chosen.
            Role::Dimmer | Role::Lamp => {
                *dimmed += 1;
                Driver::Dimmer(dimmer(self.timer().map_err(text)?, *dimmed, place(pin)).map_err(text)?)
            }
            _ => Driver::Switch(PinDriver::output(place(pin)).map_err(text)?),
        };
        let lamp = matches!(pin.role, Role::Lamp | Role::Strip | Role::SwitchedLamp);
        let mut out = Out { number: pin.number, lamp, inverted: pin.inverted, color: pin.color, driver };
        out.set(0).map_err(text)?;
        self.outputs.push(out);
        Ok(())
    }

    /// Common to all dimmed pins, and kept until the end.
    fn timer(&mut self) -> Result<&'static LedcTimerDriver<'static, LowSpeed>, EspError> {
        if let Some(free) = self.free_timer.take() {
            let timer = LedcTimerDriver::new(free, &TimerConfig::new().frequency(DIMMING))?;
            self.timer = Some(Box::leak(Box::new(timer)));
        }
        self.timer.ok_or_else(EspError::from_infallible::<{ esp_idf_svc::sys::ESP_FAIL }>)
    }

    pub fn write(&mut self, number: u8, level: u8) -> Result<(), String> {
        let output = self.outputs.iter_mut().find(|output| output.number == number);
        output.ok_or("this pin could not be used")?.set(level).map_err(|e| e.to_string())
    }

    /// Sets the brightness of the lamps of the user.
    pub fn light(&mut self, level: u8) {
        for output in self.outputs.iter_mut().filter(|output| output.lamp) {
            if let Err(e) = output.set(level) {
                warn!("lamp on pin {}: {e}", output.number);
            }
        }
    }

    pub fn show(&mut self, light: Light) {
        self.light.store(light as u8, Ordering::Relaxed);
    }

    pub fn change(&mut self) -> Option<(u8, bool)> {
        self.changes.try_recv().ok()
    }
}

impl Out {
    fn set(&mut self, percent: u8) -> Result<(), EspError> {
        let percent = percent.min(100);
        match &mut self.driver {
            Driver::Switch(pin) => pin.set_level(Level::from((percent > 0) != self.inverted)),
            Driver::Dimmer(pin) => {
                let most = pin.get_max_duty();
                let duty = most * u32::from(percent) / 100;
                pin.set_duty(if self.inverted { most - duty } else { duty })
            }
            Driver::Strip(strip) => {
                strip.set(self.color.map(|part| (u16::from(part) * u16::from(percent) / 100) as u8))
            }
        }
    }
}

fn place(pin: &PinConfig) -> AnyIOPin<'static> {
    // SAFETY: the application only gives the free pins of the board, each once, and nothing else uses them. The
    // drivers of the settings before were dropped.
    unsafe { AnyIOPin::steal(pin.number) }
}

fn dimmer(
    timer: &'static LedcTimerDriver<'static, LowSpeed>,
    rank: usize,
    pin: AnyIOPin<'static>,
) -> Result<LedcDriver<'static>, EspError> {
    // SAFETY: the camera and the lamp of the board only use the channels 0 and 1. Each of these is
    // used once, and the drivers of the settings before were dropped.
    unsafe {
        match rank {
            1 => LedcDriver::new(CHANNEL2::steal(), timer, pin),
            2 => LedcDriver::new(CHANNEL3::steal(), timer, pin),
            3 => LedcDriver::new(CHANNEL4::steal(), timer, pin),
            4 => LedcDriver::new(CHANNEL5::steal(), timer, pin),
            5 => LedcDriver::new(CHANNEL6::steal(), timer, pin),
            6 => LedcDriver::new(CHANNEL7::steal(), timer, pin),
            _ => Err(EspError::from_infallible::<{ esp_idf_svc::sys::ESP_ERR_NOT_FOUND }>()),
        }
    }
}

fn input(config: &PinConfig) -> Result<Watch, String> {
    let pull = match config.pull {
        meter_app::Pull::Up => Pull::Up,
        meter_app::Pull::Down => Pull::Down,
        meter_app::Pull::None => Pull::Floating,
    };
    let pin = PinDriver::input(place(config), pull).map_err(|e| e.to_string())?;
    Ok(Watch { number: config.number, inverted: config.inverted, pin, on: None, different: 0 })
}

fn watch(
    mut inputs: Vec<Watch>,
    mut lights: Vec<Status>,
    light: &AtomicU8,
    stop: &AtomicBool,
    changes: &Sender<(u8, bool)>,
    wake: &SyncSender<Work>,
) {
    let mut time = 0_u32;
    while !stop.load(Ordering::Relaxed) {
        let lit = is_lit(light.load(Ordering::Relaxed), time);
        time = time.wrapping_add(1);
        for Status { pin, inverted } in &mut lights {
            let _ = pin.set_level(Level::from(lit != *inverted));
        }
        for input in &mut inputs {
            let on = input.pin.is_high() != input.inverted;
            input.different = if input.on == Some(on) { 0 } else { input.different + 1 };
            if input.different == STEADY {
                (input.on, input.different) = (Some(on), 0);
                let _ = changes.send((input.number, on));
                // When it is full, the main thread is awake already.
                let _ = wake.try_send(Work::Wake);
            }
        }
        thread::sleep(EVERY);
    }
}
