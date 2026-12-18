//! `settings.json`: every field has a default, so a partial file is fine.
//! Only things that must be known before the database opens live here
//! (port, start with Windows, update folder, backups). Business settings
//! (company details, payment methods, numbering, stock rules) live in the
//! database, so they travel with backups.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const DEFAULT_PORT: u16 = 8787;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub port: u16,
    pub autostart: bool,
    pub open_browser_on_start: bool,
    /// Shown in the top bar and the window title.
    pub club_name: String,
    /// Logo of the top bar: a picture file, relative to the exe folder or
    /// absolute. See `logo.rs`.
    pub logo_path: String,
    /// A second folder to take updates from (a shared network folder); an
    /// `almacen.exe` put there replaces the program, like one put in
    /// `actualizar`. Empty: only `actualizar`.
    pub update_dir: String,
    pub currency: String,
    pub backup: Backup,
    pub mcp: Mcp,
    /// Address of the members program (`sparta.exe`) on this computer, used
    /// read-only to look a member up on a sale. Empty: no lookup.
    pub sparta_url: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            port: DEFAULT_PORT,
            autostart: true,
            open_browser_on_start: true,
            club_name: "Sparta Club".to_string(),
            logo_path: crate::logo::DEFAULT_PATH.to_string(),
            update_dir: String::new(),
            currency: "EUR".to_string(),
            backup: Backup::default(),
            mcp: Mcp::default(),
            sparta_url: "http://127.0.0.1:8777".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    /// Extra folders (a USB disk, a synced folder); `copias\` next to the
    /// exe is always used.
    pub dirs: Vec<String>,
    pub hour: u32,
    pub keep_daily: u32,
    pub keep_monthly: u32,
    /// Optional zip password (AES-256), settable in Ajustes.
    pub password: String,
}

impl Default for Backup {
    fn default() -> Self {
        Backup {
            dirs: Vec::new(),
            hour: 13,
            keep_daily: 30,
            keep_monthly: 12,
            password: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mcp {
    pub enabled: bool,
}

#[derive(Debug)]
pub enum LoadError {
    Io(std::io::Error),
    Parse(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "cannot read settings.json: {e}"),
            LoadError::Parse(e) => write!(f, "settings.json is not valid JSON: {e}"),
        }
    }
}

impl Settings {
    /// Parse the text of a settings file. A UTF-8 BOM (Notepad adds one) is
    /// accepted.
    pub fn parse(text: &str) -> Result<Settings, LoadError> {
        let text = text.trim_start_matches('\u{feff}');
        let mut settings: Settings = serde_json::from_str(text).map_err(|e| LoadError::Parse(e.to_string()))?;
        settings.normalize();
        Ok(settings)
    }

    /// Load the file; when it does not exist, write one with the defaults so
    /// the installer has something to edit.
    pub fn load_or_create(path: &Path) -> Result<Settings, LoadError> {
        if !path.exists() {
            let settings = Settings::default();
            if let Ok(text) = serde_json::to_string_pretty(&settings) {
                // Not fatal: the program can still run on defaults.
                let _ = fs::write(path, text);
            }
            return Ok(settings);
        }
        let bytes = fs::read(path).map_err(LoadError::Io)?;
        let text = String::from_utf8_lossy(&bytes);
        Settings::parse(&text)
    }

    /// `options.json` next to the exe, when present, says the port in a file
    /// of its own (`{ "port": 8790 }`), so the port of each copy of the
    /// program is plain to see. It wins over `port` in `settings.json`. A
    /// missing file changes nothing; a broken one or a port below 1024 is
    /// ignored with a line in the log.
    pub fn apply_options(&mut self, path: &Path) {
        let Ok(bytes) = fs::read(path) else { return };
        let text = String::from_utf8_lossy(&bytes);
        match serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) {
            Ok(value) => match value.get("port").and_then(|p| p.as_u64()) {
                Some(port) if (1024..=65535).contains(&port) => self.port = port as u16,
                Some(port) => log::warn!("options.json: port {port} ignored (1024-65535)"),
                None => {}
            },
            Err(err) => log::warn!("options.json is not valid JSON, ignored: {err}"),
        }
    }

    /// Keep out-of-range values from breaking the program.
    fn normalize(&mut self) {
        if self.port == 0 {
            self.port = DEFAULT_PORT;
        }
        if self.backup.hour > 23 {
            self.backup.hour = 13;
        }
        if self.backup.keep_daily == 0 {
            self.backup.keep_daily = 30;
        }
        if self.club_name.trim().is_empty() {
            self.club_name = "Sparta Club".to_string();
        }
        if self.logo_path.trim().is_empty() {
            self.logo_path = crate::logo::DEFAULT_PATH.to_string();
        }
        if self.currency.trim().is_empty() {
            self.currency = "EUR".to_string();
        }
        self.backup.dirs.retain(|d| !d.trim().is_empty());
    }
}

/// Change some fields of the settings file and leave everything else in it
/// as it is (fields this version does not know included). `changes` maps a
/// path such as `"port"` or `"backup.dirs"` to its new value. A missing or
/// unreadable file is written from `whole` with the changes applied.
#[allow(dead_code)] // no settings screen in the simple catalogue
pub fn save_fields(path: &Path, whole: &Settings, changes: &[(&str, Value)]) -> std::io::Result<()> {
    let current = fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let base = match serde_json::from_str::<Map<String, Value>>(current.trim_start_matches('\u{feff}')) {
        Ok(map) => map,
        Err(_) => match serde_json::to_value(whole) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        },
    };
    let text = patch(base, changes);
    // Write next to the file and swap, so a crash cannot leave half a file.
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

#[allow(dead_code)]
fn patch(mut root: Map<String, Value>, changes: &[(&str, Value)]) -> String {
    for (field, value) in changes {
        let mut parts: Vec<&str> = field.split('.').collect();
        let last = parts.pop().unwrap_or_default();
        let mut node = &mut root;
        for part in parts {
            let entry = node.entry(part.to_string()).or_insert_with(|| Value::Object(Map::new()));
            if !entry.is_object() {
                *entry = Value::Object(Map::new());
            }
            node = entry.as_object_mut().expect("just made an object");
        }
        node.insert(last.to_string(), value.clone());
    }
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn empty_object_gives_defaults() {
        let s = Settings::parse("{}").unwrap();
        assert_eq!(s.port, 8787);
        assert!(s.autostart);
        assert_eq!(s.club_name, "Sparta Club");
        assert_eq!(s.logo_path, "assets/logo.svg");
        assert!(s.backup.dirs.is_empty());
        assert!(!s.mcp.enabled);
        assert_eq!(Settings::parse(r#"{"port": 0, "club_name": " "}"#).unwrap().port, 8787);
    }

    #[test]
    fn bom_unknown_fields_and_partial_sections_are_accepted() {
        let s = Settings::parse("\u{feff}{\"club_name\": \"X\", \"future\": 1, \"backup\": {\"hour\": 9}}").unwrap();
        assert_eq!(s.club_name, "X");
        assert_eq!(s.backup.hour, 9);
        assert_eq!(s.backup.keep_daily, 30);
    }

    #[test]
    fn broken_json_is_an_error() {
        assert!(matches!(Settings::parse("{port: 1"), Err(LoadError::Parse(_))));
    }

    #[test]
    fn saving_fields_keeps_the_rest_of_the_file() {
        let dir = std::env::temp_dir().join(format!("almacen-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, "\u{feff}{\"future\": 7, \"backup\": {\"password\": \"x\", \"hour\": 3}}").unwrap();
        let whole = Settings::default();
        save_fields(&path, &whole, &[("port", json!(9000)), ("backup.hour", json!(20)), ("backup.dirs", json!(["E:\\Copias"]))]).unwrap();
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["future"], 7);
        assert_eq!(value["port"], 9000);
        assert_eq!(value["backup"]["hour"], 20);
        assert_eq!(value["backup"]["password"], "x");
        assert_eq!(value["backup"]["dirs"][0], "E:\\Copias");
        // A broken file is replaced by the whole settings plus the change.
        fs::write(&path, "{broken").unwrap();
        save_fields(&path, &whole, &[("club_name", json!("Y"))]).unwrap();
        let parsed = Settings::parse(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(parsed.club_name, "Y");
        assert_eq!(parsed.port, 8787);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn options_json_sets_the_port() {
        let dir = std::env::temp_dir().join(format!("almacen-options-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("options.json");
        let mut s = Settings::default();
        s.apply_options(&path);
        assert_eq!(s.port, 8787, "no file: settings.json decides");
        fs::write(&path, "\u{feff}{ \"port\": 8790 }").unwrap();
        s.apply_options(&path);
        assert_eq!(s.port, 8790);
        fs::write(&path, "{ \"port\": 80 }").unwrap();
        s.apply_options(&path);
        assert_eq!(s.port, 8790, "too low: ignored");
        fs::write(&path, "{ port").unwrap();
        s.apply_options(&path);
        assert_eq!(s.port, 8790, "broken: ignored");
        let _ = fs::remove_dir_all(&dir);
    }
}
