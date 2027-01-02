//! Goes back to how it was before: only for who may open the pages, or completely.

use log::{info, warn};

use super::App;
use super::reading::meters;
use crate::records::history::History;
use crate::{AccessConfig, Board, Config, Reset, WifiConfig, recognition::models};

impl<B: Board> App<B> {
    /// What someone asked for at the device itself, where nobody can be asked for a password.
    pub(super) fn reset(&mut self, asked: Reset) {
        let result = match asked {
            Reset::Access => self.open_up(),
            Reset::Everything => self.erase(false),
        };
        match result {
            Ok(()) => {
                let what = match asked {
                    Reset::Access => "Access",
                    Reset::Everything => "Everything",
                };
                info!("{what} reset at the device");
            }
            Err(e) => warn!("reset: {e}"),
        }
    }

    /// Removes what can keep the user out. The next start then also opens the network of the device.
    fn open_up(&mut self) -> Result<(), String> {
        self.set_config(Config { access: AccessConfig::default(), ..self.config.clone() })?;
        let mut wifi = WifiConfig { password: String::new(), ..self.board.wifi() };
        // Whoever holds the button owns the device.
        wifi.prove();
        self.board.set_wifi(&wifi)?;
        self.board.welcome()?;
        self.board.restart();
        Ok(())
    }

    /// Forgets everything, as if the firmware had just been installed. What is on the memory card stays.
    pub(crate) fn erase(&mut self, keep_wifi: bool) -> Result<(), String> {
        // First, so that a full memory does not prevent the rest.
        self.remove_files()?;
        // Also takes the meter out of Home Assistant, and leaves no place to read.
        self.set_config(Config::default())?;
        self.meters = meters(&self.config, |_| None);
        (self.demo, self.example, self.testing, self.reference) = (None, None, false, None);
        (self.last, self.last_photo, self.history) = (Vec::new(), Vec::new(), History::default());
        if !keep_wifi {
            self.board.set_wifi(&WifiConfig::default())?;
        }
        // The settings, that were just stored again.
        self.remove_files()?;
        self.models = models::names(&self.board);
        self.board.restart();
        Ok(())
    }

    fn remove_files(&mut self) -> Result<(), String> {
        // One that cannot be removed must not keep the others.
        let mut result = Ok(());
        for name in self.board.files() {
            result = self.board.remove(&name).and(result);
        }
        result
    }
}
