//! Shared application state.

use std::sync::{Arc, RwLock};

use crate::db::Db;
use crate::i18n::Dict;
use crate::paths::Paths;
use crate::settings::Settings;

pub struct App {
    pub paths: Paths,
    /// Read at start; Ajustes may change some fields while running.
    pub settings: RwLock<Settings>,
    pub db: Db,
    pub dict: Dict,
    /// Running on the demo database (`--demo`).
    pub demo: bool,
    /// Backup run state and folder checks.
    pub backup: crate::backup::BackupState,
    /// A new exe waiting in an update folder (shown in the top bar).
    pub update_waiting: std::sync::Mutex<Option<String>>,
}

pub type AppState = Arc<App>;

impl App {
    /// A copy of the current settings.
    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Change the settings in memory (the caller writes the file).
    #[allow(dead_code)] // no settings screen in the simple catalogue
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut guard = self.settings.write().unwrap_or_else(|p| p.into_inner());
        change(&mut guard);
    }
}

/// Today's date in the local time zone.
pub fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// Current local time as `YYYY-MM-DDTHH:MM:SS` (the gym has one time zone).
pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}
