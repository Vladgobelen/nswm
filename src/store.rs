//! Сохранение и загрузка расширенных правил окон (`~/.config/nswm/windows.json`).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedWindowRule {
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    #[serde(default)]
    pub w: Option<i32>,
    #[serde(default)]
    pub h: Option<i32>,
    #[serde(default)]
    pub min_w: Option<i32>,
    #[serde(default)]
    pub min_h: Option<i32>,
    #[serde(default)]
    pub max_w: Option<i32>,
    #[serde(default)]
    pub max_h: Option<i32>,
    #[serde(default)]
    pub maximized: bool,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub borderless: bool,
    #[serde(default)]
    pub above: bool,
    #[serde(default)]
    pub below: bool,
    #[serde(default)]
    pub skip_taskbar: bool,
    #[serde(default = "default_true")]
    pub remember_geometry: bool,
    #[serde(default)]
    pub lock_position: bool,
    #[serde(default)]
    pub lock_size: bool,
    #[serde(default)]
    pub no_focus_on_open: bool,
    #[serde(default)]
    pub focus_stealing_prevention: bool,
    #[serde(default)]
    pub focus_follows_mouse: bool,
}

fn default_true() -> bool {
    true
}

impl Default for SavedWindowRule {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            w: None,
            h: None,
            min_w: None,
            min_h: None,
            max_w: None,
            max_h: None,
            maximized: false,
            fullscreen: false,
            borderless: false,
            above: false,
            below: false,
            skip_taskbar: false,
            remember_geometry: true,
            lock_position: false,
            lock_size: false,
            no_focus_on_open: false,
            focus_stealing_prevention: false,
            focus_follows_mouse: false,
        }
    }
}

#[derive(Debug, Default)]
pub struct WindowStore {
    path: PathBuf,
    pub rules: HashMap<String, SavedWindowRule>,
}

impl WindowStore {
    pub fn load_default() -> Self {
        let path = config_path();
        let rules = if let Ok(data) = std::fs::read_to_string(&path) {
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            HashMap::new()
        };
        Self { path, rules }
    }

    pub fn get(&self, app_key: &str) -> Option<&SavedWindowRule> {
        self.rules.get(app_key)
    }

    pub fn update_geometry(
        &mut self,
        app_key: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        maximized: bool,
    ) {
        if app_key.is_empty() || app_key.starts_with("id:") {
            return;
        }
        let entry = self.rules.entry(app_key.to_string()).or_default();
        if !entry.remember_geometry {
            return;
        }
        if !maximized {
            if !entry.lock_position {
                entry.x = Some(x);
                entry.y = Some(y);
            }
            if !entry.lock_size {
                entry.w = Some(w);
                entry.h = Some(h);
            }
        }
        entry.maximized = maximized;
        let _ = self.save();
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(&self.rules)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(&self.path, json)
    }
}

fn config_path() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("nswm/windows.json");
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".config/nswm/windows.json")
}
