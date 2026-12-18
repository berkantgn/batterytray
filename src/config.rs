//! Settings and custom device names, stored in %APPDATA%\BatteryTray\config.json.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    /// Seconds between reads.
    pub refresh_seconds: u32,
    /// Warn when a device drops to or below this percentage.
    pub low_threshold: u8,
    /// How long (hours) to keep showing the last value of a device that stopped answering.
    pub keep_hours: u32,
    /// Custom names, keyed by device id.
    pub names: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            refresh_seconds: 60,
            low_threshold: 20,
            keep_hours: 2,
            names: BTreeMap::new(),
        }
    }
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("BatteryTray")
}

fn path() -> PathBuf {
    dir().join("config.json")
}

impl Config {
    pub fn load() -> Config {
        let cfg: Config = std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        // Write it back so the file exists and lists every option.
        cfg.save();
        cfg
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path(), s);
        }
    }
}
