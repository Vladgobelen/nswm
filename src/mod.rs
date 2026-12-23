//! Хранилище правил и геометрии окон (`~/.config/nswm/windows.json`).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowRule {
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    #[serde(default)]
    pub w: Option<i32>,
    #[serde(default)]
    pub h: Option<i32>,
    #[serde(default)]
    pub maximized: bool,
    #[serde(default)]
    pub borderless: bool,
    #[serde(default = "default_true")]
    pub remember_geometry: bool,
}

fn default_true() -> bool {
    true
}

impl Default for WindowRule {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            w: None,
            h: None,
            maximized: false,
            borderless: false,
            remember_geometry: true,
        }
    }
}

pub struct WindowStore {
    pub path: PathBuf,
    pub rules: HashMap<String, WindowRule>,
}

impl WindowStore {
    pub fn load_default() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let path = home.join(".config/nswm/windows.json");
        let rules = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| match serde_json::from_str(&s) {
                Ok(map) => Some(map),
                Err(e) => {
                    eprintln!("[nswm][store] JSON parse error in {:?}: {e}", path);
                    None
                }
            })
            .unwrap_or_default();
        eprintln!(
            "[nswm][store] loaded {} rules from {:?}",
            rules.len(),
            path
        );
        Self { path, rules }
    }

    pub fn save(&self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.rules)?;
        std::fs::write(&self.path, json)?;
        eprintln!(
            "[nswm][store] saved {} rules to {:?}",
            self.rules.len(),
            self.path
        );
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&WindowRule> {
        self.rules.get(key)
    }

    pub fn update_geometry(
        &mut self,
        key: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        maximized: bool,
    ) {
        if key.is_empty() || key.starts_with("id:") {
            eprintln!("[nswm][store] skip save for volatile key='{}'", key);
            return;
        }
        let entry = self.rules.entry(key.to_string()).or_default();
        if !entry.remember_geometry {
            eprintln!(
                "[nswm][store] skip save key='{}': remember_geometry=false",
                key
            );
            return;
        }
        entry.maximized = maximized;
        if !maximized {
            entry.x = Some(x);
            entry.y = Some(y);
            entry.w = Some(w);
            entry.h = Some(h);
        }
        eprintln!(
            "[nswm][store] update_geometry key='{}' -> x={} y={} w={} h={} max={} borderless={}",
            key, x, y, w, h, entry.maximized, entry.borderless
        );
        let _ = self.save();
    }
}
