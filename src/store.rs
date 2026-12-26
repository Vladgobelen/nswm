//! Сохранение и загрузка расширенных правил окон в отдельные файлы (`~/.config/nswm/rules/<app>.json`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedWindowRule {
    #[serde(default)]
    pub app_key: String,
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
            app_key: String::new(),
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
    dir: PathBuf,
    pub rules: HashMap<String, SavedWindowRule>,
}

impl WindowStore {
    pub fn load_default() -> Self {
        let dir = rules_dir();
        let _ = std::fs::create_dir_all(&dir);
        let mut store = Self {
            dir,
            rules: HashMap::new(),
        };

        let legacy_path = legacy_config_path();
        if legacy_path.is_file() {
            if let Ok(data) = std::fs::read_to_string(&legacy_path) {
                if let Ok(legacy_map) = serde_json::from_str::<HashMap<String, SavedWindowRule>>(&data)
                {
                    let mut paths_first: Vec<(String, SavedWindowRule)> =
                        legacy_map.into_iter().collect();
                    paths_first.sort_by_key(|(k, _)| if k.starts_with('/') { 0 } else { 1 });

                    for (k, mut rule) in paths_first {
                        rule.app_key = k.clone();
                        let slug = key_to_slug(&k);
                        if !store.rules.contains_key(&slug) {
                            store.rules.insert(slug.clone(), rule);
                            let _ = store.save_slug(&slug);
                        }
                    }
                    let backup = legacy_path.with_extension("json.bak");
                    let _ = std::fs::rename(&legacy_path, backup);
                }
            }
        }

        if let Ok(entries) = std::fs::read_dir(&store.dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if let Ok(data) = std::fs::read_to_string(&path) {
                    if let Ok(mut rule) = serde_json::from_str::<SavedWindowRule>(&data) {
                        if rule.app_key.is_empty() {
                            rule.app_key = stem.to_string();
                        }
                        store.rules.insert(stem.to_string(), rule);
                    }
                }
            }
        }

        store
    }

    pub fn get(&self, app_key: &str) -> Option<&SavedWindowRule> {
        if app_key.is_empty() {
            return None;
        }
        let slug = key_to_slug(app_key);
        self.rules.get(&slug).or_else(|| self.rules.get(app_key))
    }

    pub fn find_rule(&self, app_key: &str, class: &str) -> Option<&SavedWindowRule> {
        if !app_key.is_empty() {
            let slug = key_to_slug(app_key);
            if let Some(r) = self.rules.get(&slug) {
                return Some(r);
            }
            if let Some(r) = self.rules.get(app_key) {
                return Some(r);
            }
        }
        if !class.is_empty() {
            let cls_slug = key_to_slug(&format!("class:{class}"));
            if let Some(r) = self.rules.get(&cls_slug) {
                return Some(r);
            }
        }
        None
    }

    pub fn entry_mut(&mut self, app_key: &str) -> &mut SavedWindowRule {
        let slug = key_to_slug(app_key);
        let entry = self.rules.entry(slug).or_default();
        if entry.app_key.is_empty() || app_key.starts_with('/') {
            entry.app_key = app_key.to_string();
        }
        entry
    }

    pub fn remove_rule(&mut self, app_key: &str, class: &str) {
        for candidate in [app_key, &format!("class:{class}")] {
            if candidate.is_empty() {
                continue;
            }
            let slug = key_to_slug(candidate);
            self.rules.remove(&slug);
            self.rules.remove(candidate);
            let file_path = self.dir.join(format!("{slug}.json"));
            let _ = std::fs::remove_file(file_path);
        }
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
        let slug = key_to_slug(app_key);
        {
            let entry = self.rules.entry(slug.clone()).or_default();
            if entry.app_key.is_empty() || app_key.starts_with('/') {
                entry.app_key = app_key.to_string();
            }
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
        }
        let _ = self.save_slug(&slug);
    }

    pub fn save_key(&self, app_key: &str) -> Result<(), std::io::Error> {
        if app_key.is_empty() || app_key.starts_with("id:") {
            return Ok(());
        }
        self.save_slug(&key_to_slug(app_key))
    }

    fn save_slug(&self, slug: &str) -> Result<(), std::io::Error> {
        let Some(rule) = self.rules.get(slug) else {
            return Ok(());
        };
        std::fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(format!("{slug}.json"));
        let json = serde_json::to_string_pretty(rule)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(path, json)
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        std::fs::create_dir_all(&self.dir)?;
        for slug in self.rules.keys() {
            self.save_slug(slug)?;
        }
        Ok(())
    }
}

pub fn key_to_slug(app_key: &str) -> String {
    let stripped = app_key.strip_prefix("class:").unwrap_or(app_key);
    let base = Path::new(stripped)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(stripped);
    let mut out = String::with_capacity(base.len());
    for c in base.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
            out.push(c.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "window".to_string()
    } else {
        out
    }
}

fn base_nswm_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("nswm");
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".config/nswm")
}

fn rules_dir() -> PathBuf {
    base_nswm_dir().join("rules")
}

fn legacy_config_path() -> PathBuf {
    base_nswm_dir().join("windows.json")
}
