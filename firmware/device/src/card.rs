//! The memory card, in FAT32.
#![allow(unsafe_code)]

use esp_idf_svc::fs::fatfs::Fatfs;
use esp_idf_svc::hal::gpio::AnyIOPin;
#[cfg(esp32)]
use esp_idf_svc::hal::gpio::{Gpio2, Gpio14, Gpio15};
use esp_idf_svc::hal::sd::mmc::{SDMMC1, SdMmcHostConfiguration, SdMmcHostDriver};
use esp_idf_svc::hal::sd::{SdCardConfiguration, SdCardDriver};
use esp_idf_svc::io::vfs::MountedFatfs;
use esp_idf_svc::sys::{
    EspError, FM_ANY, FRESULT_FR_OK, MKFS_PARM, esp, esp_vfs_fat_info, f_mkfs,
    gpio_pull_mode_t_GPIO_PULLUP_ONLY, gpio_set_pull_mode, sdmmc_card_t, sdmmc_get_status,
};

use crate::boards::CardPins;

const FOLDER: &str = "/card";
/// Open at the same time.
const FILES: usize = 4;

/// A larger one formats faster.
const FORMAT_BUFFER: usize = 16 * 1024;

pub struct Card {
    /// Of the driver below, which keeps it at the same place.
    details: *mut sdmmc_card_t,
    _mounted: MountedFatfs<Fatfs<SdCardDriver<SdMmcHostDriver<'static>>>>,
}

impl Card {
    /// Fails when there is no card. One in another format can still be formatted.
    pub fn open(slot: SDMMC1<'static>, pins: CardPins) -> Result<Self, EspError> {
        let none = Option::<AnyIOPin>::None;
        if let Some(select) = pins.select {
            // SAFETY: only pulls a pin that nothing drives yet.
            unsafe { gpio_set_pull_mode(select.into(), gpio_pull_mode_t_GPIO_PULLUP_ONLY) };
        }
        // SAFETY: nothing else uses the pins of the card of this board.
        #[cfg(esp32s3)]
        let host = unsafe {
            let [command, clock, data] =
                [pins.command, pins.clock, pins.data].map(|pin| AnyIOPin::steal(pin));
            SdMmcHostDriver::new_1bit(slot, command, clock, data, none, Option::<AnyIOPin>::None, &host())
        };
        #[cfg(esp32)]
        let host = unsafe {
            let (command, clock, data) = (Gpio15::steal(), Gpio14::steal(), Gpio2::steal());
            SdMmcHostDriver::new_slot1_1bit(
                slot,
                command,
                clock,
                data,
                none,
                Option::<AnyIOPin>::None,
                &host(),
            )
        };
        Self::mount(host?)
    }

    fn mount(host: SdMmcHostDriver<'static>) -> Result<Self, EspError> {
        let driver = SdCardDriver::new_mmc(host, &SdCardConfiguration::new())?;
        let details = std::ptr::from_ref(driver.card()).cast_mut();
        // The content of the card is only read when it is first used.
        Ok(Self { details, _mounted: MountedFatfs::mount(Fatfs::new_sdcard(0, driver)?, FOLDER, FILES)? })
    }

    /// Erases all of it. Must not be called while one of its files is open.
    pub fn format(&mut self) -> Result<(), String> {
        let settings = MKFS_PARM { fmt: FM_ANY as _, n_fat: 1, align: 0, n_root: 0, au_size: 0 };
        let mut buffer = vec![0_u8; FORMAT_BUFFER];
        // SAFETY: the card is the first drive as long as `self` exists. This forgets what was read of it, so
        // the next access starts with the new content.
        let result =
            unsafe { f_mkfs(c"0:".as_ptr(), &settings, buffer.as_mut_ptr().cast(), buffer.len() as _) };
        if result != FRESULT_FR_OK {
            return Err(format!("could not be formatted (error {result})"));
        }
        self.room().map(drop).map_err(|e| format!("formatted, but cannot be read: {e}"))
    }

    /// Size and free space, in bytes.
    fn room(&self) -> Result<(u64, u64), EspError> {
        let (mut size, mut free) = (0, 0);
        // SAFETY: the card is mounted in this folder as long as `self` exists.
        esp!(unsafe { esp_vfs_fat_info(c"/card".as_ptr(), &mut size, &mut free) })?;
        Ok((size, free))
    }

    /// None if it was taken out.
    pub fn state(&self) -> Option<meter_app::Card> {
        // SAFETY: the driver keeps the details as long as `self` exists.
        let size = unsafe {
            esp!(sdmmc_get_status(self.details)).ok()?;
            let layout = &(*self.details).csd;
            layout.capacity as u64 * layout.sector_size as u64
        };
        let room = self.room().ok();
        let (size, free) = room.unwrap_or((size, 0));
        Some(meter_app::Card { folder: FOLDER.into(), ready: room.is_some(), size, free })
    }
}

fn host() -> SdMmcHostConfiguration {
    let mut settings = SdMmcHostConfiguration::new();
    settings.enable_internal_pullups = true;
    settings
}
