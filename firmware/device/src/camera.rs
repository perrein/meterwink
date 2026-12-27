//! The camera.
#![allow(unsafe_code)]

use std::ffi::CStr;
use std::time::Duration;
use std::{ptr, thread};

use esp_idf_svc::sys::{ESP_FAIL, EspError, camera, esp, free, gpio_reset_pin};
use log::warn;
use meter_app::Rect;

use crate::boards::{CameraPins, Wiring};

fn pins(CameraPins { power_down, reset, clock, talk, data, sync }: &CameraPins) -> camera::camera_config_t {
    let optional = |pin: &Option<u8>| pin.map_or(-1, i32::from);
    let [d7, d6, d5, d4, d3, d2, d1, d0] = data.map(i32::from);
    let [vsync, href, pclk] = sync.map(i32::from);
    camera::camera_config_t {
        pin_pwdn: optional(power_down),
        pin_reset: optional(reset),
        pin_xclk: (*clock).into(),
        __bindgen_anon_1: camera::camera_config_t__bindgen_ty_1 { pin_sccb_sda: talk[0].into() },
        __bindgen_anon_2: camera::camera_config_t__bindgen_ty_2 { pin_sccb_scl: talk[1].into() },
        pin_d7: d7,
        pin_d6: d6,
        pin_d5: d5,
        pin_d4: d4,
        pin_d3: d3,
        pin_d2: d2,
        pin_d1: d1,
        pin_d0: d0,
        pin_vsync: vsync,
        pin_href: href,
        pin_pclk: pclk,
        ..Default::default()
    }
}

/// What the driver knows of a sensor, to read only a part of it (`ratio_table` in its settings).
struct Sensor {
    /// In 4:3.
    width: u16,
    height: u16,
    /// Unused columns and rows before the picture.
    margin: (i32, i32),
    /// With the time between rows and between photos.
    total: (i32, i32),
    most_zoom: u16,
}

/// Size of the photos, or the other way round for those that stand.
const WIDTH: u16 = 640;
const HEIGHT: u16 = 480;

/// The camera driver. There is only one camera, so only one of these can exist.
pub struct Camera {
    /// The part of the sensor in use, or None for the whole.
    window: Option<Rect>,
    /// Between the photos, the sensor stops filming: it takes as much power as the Wi-Fi.
    resting: bool,
}

/// What the sensor needs after its rest, before it is told anything else.
const WAKING: Duration = Duration::from_millis(20);

impl Camera {
    /// Looks for the camera on the pins of these boards, and tells on which it is.
    pub fn find(boards: &[&'static Wiring]) -> Result<(&'static Wiring, Self), EspError> {
        let mut failure = EspError::from_infallible::<ESP_FAIL>();
        // Nearly all sensors make JPEG files by themselves. The driver refuses the others until asked for something else.
        for format in [camera::pixformat_t_PIXFORMAT_JPEG, camera::pixformat_t_PIXFORMAT_YUV422] {
            for board in boards {
                match Self::start(&board.camera, format) {
                    Ok(camera) => return Ok((board, camera)),
                    Err(e) => failure = e,
                }
            }
        }
        Err(failure)
    }

    fn start(place: &CameraPins, format: camera::pixformat_t) -> Result<Self, EspError> {
        let config = camera::camera_config_t {
            xclk_freq_hz: 10_000_000,
            ledc_timer: camera::ledc_timer_t_LEDC_TIMER_0,
            ledc_channel: camera::ledc_channel_t_LEDC_CHANNEL_0,
            pixel_format: format,
            frame_size: camera::framesize_t_FRAMESIZE_VGA,
            jpeg_quality: 12,
            fb_count: 1,
            fb_location: camera::camera_fb_location_t_CAMERA_FB_IN_PSRAM,
            grab_mode: camera::camera_grab_mode_t_CAMERA_GRAB_LATEST,
            ..pins(place)
        };
        // SAFETY: the driver copies the configuration, and refuses to start twice.
        let started = esp!(unsafe { camera::esp_camera_init(&config) });
        if started.is_err() {
            // On another board, these are for something else.
            let driven =
                [Some(place.clock), Some(place.talk[0]), Some(place.talk[1]), place.power_down, place.reset];
            for pin in driven.into_iter().flatten() {
                // SAFETY: the driver has left these pins, and nothing else uses them before the camera is found.
                unsafe { gpio_reset_pin(pin.into()) };
            }
        }
        started.map(|()| Self { window: None, resting: false })
    }

    /// Stops or starts the sensor, which keeps its settings. The photo that waits in the driver becomes old.
    pub fn rest(&mut self, rest: bool) {
        if rest == self.resting {
            return;
        }
        let (register, bit) = match self.sensor().map(u32::from) {
            // The second bank, which has the settings of the sensor.
            Some(camera::camera_pid_t_OV2640_PID) => (0x109, 0x10),
            Some(camera::camera_pid_t_OV3660_PID | camera::camera_pid_t_OV5640_PID) => (0x3008, 0x40),
            _ => return,
        };
        // SAFETY: the driver is running, its sensor lives as long, and nothing else uses it.
        let Some(sensor) = (unsafe { camera::esp_camera_sensor_get().as_mut() }) else { return };
        let Some(write) = sensor.set_reg else { return };
        // SAFETY: a function of the driver, called with its own sensor.
        if unsafe { write(sensor, register, bit, if rest { bit } else { 0 }) } != 0 {
            warn!("camera: it did not {}", if rest { "rest" } else { "wake up" });
            return;
        }
        self.resting = rest;
        if !rest {
            thread::sleep(WAKING);
        }
    }

    /// Applies the settings chosen by the user. A sensor may lack some of them.
    pub fn set(&mut self, settings: &meter_app::Camera) {
        // SAFETY: the driver is running, its sensor lives as long, and nothing else uses it.
        let Some(sensor) = (unsafe { camera::esp_camera_sensor_get().as_mut() }) else { return };
        let fixed = settings.fixed_exposure > 0;
        let mut functions = vec![
            // The two ways for the camera to adapt to the light.
            (sensor.set_exposure_ctrl, (!fixed).into()),
            (sensor.set_gain_ctrl, (!fixed).into()),
            (sensor.set_contrast, settings.contrast.into()),
            (sensor.set_saturation, settings.saturation.into()),
            (sensor.set_sharpness, settings.sharpness.into()),
            (sensor.set_hmirror, settings.mirror.into()),
            (sensor.set_vflip, settings.flip.into()),
        ];
        if fixed {
            functions.push((sensor.set_aec_value, settings.fixed_exposure.into()));
            functions.push((sensor.set_agc_gain, settings.fixed_gain.into()));
        } else {
            functions.push((sensor.set_ae_level, settings.exposure.into()));
        }
        for (function, value) in functions {
            if let Some(function) = function {
                // SAFETY: a function of the driver, called with its own sensor.
                unsafe { function(sensor, value) };
            }
        }
        if sensor.id.PID == camera::camera_pid_t_OV2640_PID as u16 {
            tune_ov2640(sensor, settings.sharpness);
        }
        self.zoom(settings);
    }

    /// Reads only a part of the sensor, with more detail. After `mirror` and `flip`, on which the
    /// place of this part depends.
    fn zoom(&mut self, settings: &meter_app::Camera) {
        let Some(known) = self.known() else { return };
        let window = (settings.zoom > 100 || settings.portrait)
            .then(|| settings.window(known.width, known.height, known.most_zoom));
        // The sensor needs some time after a change.
        if window == self.window {
            return;
        }
        // SAFETY: as in `set`. The functions are those of the driver, called with its own sensor.
        let result = unsafe {
            let Some(sensor) = camera::esp_camera_sensor_get().as_mut() else { return };
            match (window, sensor.set_res_raw, sensor.set_framesize) {
                (None, _, Some(whole)) => whole(sensor, camera::framesize_t_FRAMESIZE_VGA),
                (Some(Rect { x, y, width, height }), Some(raw), _) => {
                    let (x, y, w, h) = (x.into(), y.into(), i32::from(width), i32::from(height));
                    let (out_w, out_h) = if settings.portrait { (HEIGHT, WIDTH) } else { (WIDTH, HEIGHT) };
                    let (out_w, out_h) = (out_w.into(), out_h.into());
                    let ((left, top), (all_w, all_h)) = (known.margin, known.total);
                    if sensor.id.PID == camera::camera_pid_t_OV2640_PID as u16 {
                        // This one counts from the start of the picture. The first 0 is its full size.
                        raw(sensor, 0, 0, 0, 0, x, y, w, h, out_w, out_h, false, false)
                    } else {
                        let (end_x, end_y) = (x + w + 2 * left - 1, y + h + 2 * top - 1);
                        raw(sensor, x, y, end_x, end_y, left, top, all_w, all_h, out_w, out_h, true, false)
                    }
                }
                _ => -1,
            }
        };
        if result == 0 { self.window = window } else { warn!("camera: no zoom ({result})") }
    }

    fn known(&self) -> Option<Sensor> {
        let known =
            |width, height, margin, total, most_zoom| Sensor { width, height, margin, total, most_zoom };
        match self.sensor()?.into() {
            camera::camera_pid_t_OV2640_PID => Some(known(1600, 1200, (0, 0), (0, 0), 250)),
            camera::camera_pid_t_OV3660_PID => Some(known(2048, 1536, (16, 6), (2300, 1564), 320)),
            camera::camera_pid_t_OV5640_PID => Some(known(2560, 1920, (32, 16), (2844, 1968), 400)),
            _ => None,
        }
    }

    /// In percent.
    pub fn most_zoom(&self) -> u16 {
        self.known().map_or(100, |sensor| sensor.most_zoom)
    }

    /// The model of the sensor, such as 0x26 for an OV2640.
    fn sensor(&self) -> Option<u16> {
        // SAFETY: the driver is running, and its sensor lives as long.
        unsafe { camera::esp_camera_sensor_get().as_ref() }.map(|sensor| sensor.id.PID)
    }

    /// The name of the sensor, such as `OV2640`.
    pub fn name(&self) -> Option<&'static str> {
        // SAFETY: the driver is running. It finds the name in a table that never changes.
        unsafe {
            let sensor = camera::esp_camera_sensor_get().as_mut()?;
            let details = camera::esp_camera_sensor_get_info(&mut sensor.id).as_ref()?;
            CStr::from_ptr(details.name).to_str().ok()
        }
    }

    /// Takes a photo and leaves it.
    pub fn skip(&mut self) {
        drop(Frame::take());
    }

    /// Takes a photo, as a JPEG file.
    pub fn capture(&mut self) -> Result<Vec<u8>, EspError> {
        let frame = Frame::take()?;
        if frame.0.format != camera::pixformat_t_PIXFORMAT_JPEG {
            return frame.compressed();
        }
        // SAFETY: the driver leaves `len` valid bytes at `buf` until the photo is returned.
        let file = unsafe { std::slice::from_raw_parts(frame.0.buf, frame.0.len) };
        // When the driver misses the end of a photo, the next ones follow it. The last is the newest.
        let start = file.windows(3).rposition(|start| start == [0xFF, 0xD8, 0xFF]).unwrap_or(0);
        Ok(file[start..].to_vec())
    }
}

/// What the driver leaves out for this sensor.
fn tune_ov2640(sensor: &mut camera::sensor_t, sharpness: i8) {
    let Some(write) = sensor.set_reg else { return };
    let level = [0xC1, 0xC2, 0xC4, 0xC8, 0xD0][usize::from((sharpness.clamp(-2, 2) + 2) as u8)];
    for (register, mask, value) in [
        // Contrast and saturation: the driver turns each one off when it sets the other.
        (0x7C, 0xFF, 0x00),
        (0x7D, 0x5E, 0x06),
        // The sharpness, not automatic, then its level.
        (0x92, 0xFF, 0x01),
        (0x93, 0x20, 0x00),
        (0x92, 0xFF, 0x01),
        (0x93, 0x1F, level),
    ] {
        // SAFETY: a function of the driver, called with its own sensor.
        unsafe { write(sensor, register, mask, value) };
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: the driver is running and no photo is left: `Frame` never leaves the functions above.
        unsafe { camera::esp_camera_deinit() };
    }
}

/// A photo in the memory of the driver, given back when dropped.
struct Frame(&'static mut camera::camera_fb_t);

impl Frame {
    /// The driver must be running, and have no other photo out.
    fn take() -> Result<Self, EspError> {
        // SAFETY: only called by `Camera`, which exists while the driver runs. The driver leaves the photo as it is
        // until it is returned.
        let frame = unsafe { camera::esp_camera_fb_get().as_mut() };
        frame.map(Self).ok_or_else(EspError::from_infallible::<ESP_FAIL>)
    }

    /// For the sensors that do not do it themselves.
    fn compressed(&self) -> Result<Vec<u8>, EspError> {
        const QUALITY: u8 = 90;
        let (mut file, mut len) = (ptr::null_mut(), 0);
        // SAFETY: the driver only reads the photo, and gives a file of `len` bytes that is freed once copied.
        unsafe {
            if !camera::frame2jpg(ptr::from_ref(self.0).cast_mut(), QUALITY, &mut file, &mut len) {
                return Err(EspError::from_infallible::<ESP_FAIL>());
            }
            let copy = std::slice::from_raw_parts(file, len).to_vec();
            free(file.cast());
            Ok(copy)
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: the photo comes from the driver and is returned once.
        unsafe { camera::esp_camera_fb_return(self.0) };
    }
}
