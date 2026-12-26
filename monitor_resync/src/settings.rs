use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Pl,
    En,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hotkey {
    pub vk: u32,
    pub modifiers: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub off_duration_secs: u64,
    pub hotkey: Option<Hotkey>,
    pub autostart: bool,
    pub run_on_start: bool,
    pub monitor_index: usize,
    pub language: Lang,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            off_duration_secs: 5,
            hotkey: None,
            autostart: false,
            run_on_start: false,
            monitor_index: 0,
            language: Lang::Pl,
        }
    }
}

impl Settings {
    pub fn path() -> PathBuf {
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
        let dir = PathBuf::from(appdata).join("monitor_resync");
        let _ = fs::create_dir_all(&dir);
        dir.join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::path();
        if path.exists() {
            if let Ok(data) = fs::read_to_string(&path) {
                if let Ok(s) = serde_json::from_str::<Settings>(&data) {
                    return s;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        let data = serde_json::to_string_pretty(self)?;
        fs::write(path, data)
    }
}