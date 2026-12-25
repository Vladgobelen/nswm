//! Движок Lua-виджетов для `nswm` поверх единого `nstk::lua`.

pub mod api;
pub mod convert;
pub mod dispatch;
pub mod types;

pub use types::{Padding, PopupItemSpec, RuleSnapshot, WinSnapshot, WmCommand};

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use mlua::{Function, Lua, RegistryKey, Table, Value};
use nstk::field::Field;
use nstk::geometry::Rect;
use nstk::lua::{build_field, create_engine, create_isolated_env, load_chunk_isolated, BuildContext};
use nstk::popup_window::PopupWindow;
use nstk::DeTheme;
use x11rb::protocol::xproto::Window;

use convert::{build_theme_table, win_to_lua};

pub struct LuaWidgetEngine {
    pub lua: Rc<Lua>,
    pub widgets: Vec<(String, Table)>,
    pub queue: Rc<RefCell<Vec<WmCommand>>>,
    pub rules_cache: Rc<RefCell<HashMap<Window, RuleSnapshot>>>,
}

impl LuaWidgetEngine {
    pub fn new(workarea: Rect, screen: (i32, i32)) -> Result<Self, Box<dyn std::error::Error>> {
        let wdir = widgets_dir();
        let lua = create_engine(&[wdir.as_path()])?;
        let queue = Rc::new(RefCell::new(Vec::new()));
        let rules_cache = Rc::new(RefCell::new(HashMap::new()));

        api::install_wm_api(
            &lua,
            Rc::clone(&queue),
            Rc::clone(&rules_cache),
            workarea,
            screen,
        )?;

        let mut engine = Self {
            lua,
            widgets: Vec::new(),
            queue,
            rules_cache,
        };
        engine.load_all_widgets();
        Ok(engine)
    }

    pub fn reload_theme(&self, th: &DeTheme) {
        if let Ok(wm) = self.lua.globals().get::<Table>("wm") {
            if let Ok(tbl) = build_theme_table(&self.lua, th) {
                let _ = wm.set("_theme", tbl);
            }
        }
    }

    pub fn update_metrics(&self, workarea: Rect, screen: (i32, i32)) {
        if let Ok(wm) = self.lua.globals().get::<Table>("wm") {
            let _ = wm.set("_wa_x", workarea.x);
            let _ = wm.set("_wa_y", workarea.y);
            let _ = wm.set("_wa_w", workarea.w);
            let _ = wm.set("_wa_h", workarea.h);
            let _ = wm.set("_scr_w", screen.0);
            let _ = wm.set("_scr_h", screen.1);
        }
    }

    pub fn update_cursor(&self, x: i32, y: i32) {
        if let Ok(wm) = self.lua.globals().get::<Table>("wm") {
            let _ = wm.set("_ptr_x", x);
            let _ = wm.set("_ptr_y", y);
        }
    }

    pub fn sync_windows(&self, wins: &[WinSnapshot], rules: HashMap<Window, RuleSnapshot>) {
        *self.rules_cache.borrow_mut() = rules;
        let Ok(wm) = self.lua.globals().get::<Table>("wm") else {
            return;
        };
        let Ok(tbl) = self.lua.create_table() else {
            return;
        };
        for (i, w) in wins.iter().enumerate() {
            if let Ok(wt) = win_to_lua(&self.lua, w) {
                let _ = tbl.set(i + 1, wt);
            }
        }
        let _ = wm.set("_windows", tbl);
    }

    pub fn load_all_widgets(&mut self) {
        self.widgets.clear();
        let dir = widgets_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        paths.sort();

        for p in paths {
            let id = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("widget")
                .to_string();
            let script = p.join("widget.lua");
            if !script.exists() {
                continue;
            }
            let Ok(env) = create_isolated_env(&self.lua) else {
                continue;
            };
            match load_chunk_isolated(&self.lua, &script, &id, env) {
                Ok(Value::Table(tbl)) => {
                    eprintln!("[nswm][lua] loaded widget '{}'", id);
                    self.widgets.push((id, tbl));
                }
                Ok(_) => {
                    eprintln!("[nswm][lua] widget '{}' did not return a table", id);
                }
                Err(e) => {
                    eprintln!("[nswm][lua] error loading '{}': {e}", id);
                }
            }
        }
    }

    pub fn build_window_decorations(
        &self,
        win: &WinSnapshot,
        container: &mut Field,
    ) -> Vec<(Rect, String)> {
        if win.borderless || win.fullscreen {
            return Vec::new();
        }
        let Ok(wt) = win_to_lua(&self.lua, win) else {
            return Vec::new();
        };

        let mut ctx = BuildContext {
            origin: (0, 0),
            parent_size: Some((win.w, win.h)),
            state: None,
            use_anchor: true,
            update_existing: false,
            cursor_zones: Vec::new(),
        };

        for (id, tbl) in &self.widgets {
            let Ok(func) = tbl.get::<Function>("render_window") else {
                continue;
            };
            match func.call::<Value>(wt.clone()) {
                Ok(Value::Table(spec)) => {
                    let child = build_field(&spec, &mut ctx);
                    container.add_child(child);
                }
                Ok(_) => {}
                Err(e) => {
                    eprintln!("[nswm][lua:{}] render_window error: {e}", id);
                }
            }
        }
        ctx.cursor_zones
    }

    pub fn build_dialog_from_key(
        &self,
        key: RegistryKey,
        w: i32,
        h: i32,
        dlg: &mut PopupWindow,
    ) -> Option<(i32, i32, i32, i32)> {
        let spec: Table = self.lua.registry_value(&key).ok()?;
        let x = spec.get::<i32>("x").unwrap_or(-1);
        let y = spec.get::<i32>("y").unwrap_or(-1);
        let dw = spec.get::<i32>("w").unwrap_or(w).max(100);
        let dh = spec.get::<i32>("h").unwrap_or(h).max(80);

        if let Ok(grab_kbd) = spec.get::<bool>("grab_keyboard") {
            dlg.set_grab_keyboard(grab_kbd);
        }
        if let Ok(close_out) = spec.get::<bool>("close_on_outside_click") {
            dlg.set_close_on_outside_click(close_out);
        }

        let mut ctx = BuildContext {
            origin: (0, 0),
            parent_size: Some((dw, dh)),
            state: None,
            use_anchor: true,
            update_existing: false,
            cursor_zones: Vec::new(),
        };

        let mut root_field = build_field(&spec, &mut ctx);
        root_field.set_position(0, 0);
        dlg.add_child(root_field);

        let _ = self.lua.remove_registry_value(key);
        let _ = self.lua.gc_step();
        Some((x, y, dw, dh))
    }

    pub fn drain_commands(&self) -> Vec<WmCommand> {
        std::mem::take(&mut *self.queue.borrow_mut())
    }
}

fn widgets_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".config/nswm/widgets")
}
