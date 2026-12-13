use crate::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Destination {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    #[serde(default)]
    pub online: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub destinations: Vec<Destination>,
    pub last_destination_id: Option<String>,
    pub language: String,
    pub autostart: bool,
    pub eject_after: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            destinations: Vec::new(),
            last_destination_id: None,
            language: "auto".to_string(),
            autostart: true,
            eject_after: true,
        }
    }
}

impl Settings {
    pub fn with_online_status(mut self) -> Self {
        for d in &mut self.destinations {
            d.online = d.path.exists() && d.path.is_dir();
        }
        self
    }
}

pub fn load_settings(path: &Path) -> Result<Settings> {
    if !path.exists() {
        return Ok(Settings::default());
    }
    let content = fs::read_to_string(path)?;
    let settings: Settings = serde_json::from_str(&content)?;
    Ok(settings.with_online_status())
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut to_save = settings.clone();
    for d in &mut to_save.destinations {
        d.online = false;
    }
    let json = serde_json::to_string_pretty(&to_save)?;
    fs::write(path, json)?;
    Ok(())
}
