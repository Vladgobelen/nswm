//! Движок Lua-виджетов для `nswm`: единый `Rc<Lua>` + изоляция `_ENV` на каждый виджет.

pub mod api;
pub mod field_builder;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, RegistryKey, Table, Value};
use nstk::field::Field;
use nstk::geometry::Rect;
use x11rb::protocol::xproto::Window;

use crate::theme::WmTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Padding {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Padding {
    pub const ZERO: Self = Self { left: 0, top: 0, right: 0, bottom: 0 };
}

#[derive(Debug, Clone)]
pub struct RuleSnapshot {
    pub app_key: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub w: Option<i32>,
    pub h: Option<i32>,
    pub maximized: bool,
    pub borderless: bool,
    pub above: bool,
    pub remember_geometry: bool,
}

#[derive(Debug)]
pub struct PopupItemSpec {
    pub label: String,
    pub shortcut: Option<String>,
    pub is_separator: bool,
    pub on_click: Option<RegistryKey>,
}

#[derive(Debug)]
pub enum WmCommand {
    Focus(Window),
    Close(Window),
    Minimize(Window),
    ToggleMaximize(Window),
    SetFullscreen(Window, bool),
    ToggleAbove(Window),
    SetBorderless(Window, bool),
    SetPadding(Window, Padding),
    MoveResize(Window, Rect),
    GrabPointer(String),
    UngrabPointer,
    GrabKeyboard,
    UngrabKeyboard,
    SaveGeometry(Window),
    RefreshDecorations(Window),
    SetRuleBool(Window, String, bool),
    ResetRule(Window),
    EmitEvent(String, Vec<RegistryKey>),
    OpenPopup(i32, i32, Vec<PopupItemSpec>),
    OpenDialog(String, RegistryKey),
    CloseDialog(String),
}

#[derive(Debug, Clone)]
pub struct WinSnapshot {
    pub id: Window,
    pub title: String,
    pub class: String,
    pub exe_path: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub focused: bool,
    pub hidden: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub above: bool,
    pub borderless: bool,
    pub padding: Padding,
}

pub struct LuaWidgetEngine {
    pub lua: Rc<Lua>,
    pub widgets: Vec<(String, Table)>,
    pub queue: Rc<RefCell<Vec<WmCommand>>>,
    pub callback_queue: Rc<RefCell<Vec<Function>>>,
    pub rules_cache: Rc<RefCell<HashMap<Window, RuleSnapshot>>>,
}

impl LuaWidgetEngine {
    pub fn new(workarea: Rect, screen: (i32, i32)) -> Result<Self, Box<dyn std::error::Error>> {
        let lua = Rc::new(Lua::new());
        let queue = Rc::new(RefCell::new(Vec::new()));
        let callback_queue = Rc::new(RefCell::new(Vec::new()));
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
            callback_queue,
            rules_cache,
        };
        engine.load_all_widgets();
        Ok(engine)
    }

    pub fn reload_theme(&self, th: &WmTheme) {
        if let Ok(wm) = self.lua.globals().get::<Table>("wm") {
            if let Ok(tbl) = api::build_theme_table(&self.lua, th) {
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
            if let Ok(wt) = api::win_to_lua(&self.lua, w) {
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
            let Ok(code) = std::fs::read_to_string(&script) else {
                continue;
            };

            let Ok(env) = self.lua.create_table() else {
                continue;
            };
            if let Ok(meta) = self.lua.create_table() {
                let _ = meta.set("__index", self.lua.globals());
                env.set_metatable(Some(meta));
            }

            match self
                .lua
                .load(&code)
                .set_name(&id)
                .set_environment(env)
                .eval::<Table>()
            {
                Ok(tbl) => {
                    eprintln!("[nswm][lua] loaded widget '{}'", id);
                    self.widgets.push((id, tbl));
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
        let mut cursor_zones = Vec::new();
        if win.borderless || win.fullscreen {
            return cursor_zones;
        }
        let Ok(wt) = api::win_to_lua(&self.lua, win) else {
            return cursor_zones;
        };

        for (id, tbl) in &self.widgets {
            let Ok(func) = tbl.get::<Function>("render_window") else {
                continue;
            };
            match func.call::<Value>(wt.clone()) {
                Ok(Value::Table(spec)) => {
                    if let Some(child) = field_builder::build_field(
                        &self.lua,
                        &spec,
                        (0, 0),
                        win.w,
                        win.h,
                        Rc::clone(&self.callback_queue),
                        &mut cursor_zones,
                    ) {
                        container.add_child(child);
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    eprintln!("[nswm][lua:{}] render_window error: {e}", id);
                }
            }
        }
        cursor_zones
    }

    pub fn build_dialog_from_key(
        &self,
        key: RegistryKey,
        w: i32,
        h: i32,
        container: &mut Field,
    ) -> Option<(i32, i32, i32, i32)> {
        let spec: Table = self.lua.registry_value(&key).ok()?;
        let x = spec.get::<i32>("x").unwrap_or(-1);
        let y = spec.get::<i32>("y").unwrap_or(-1);
        let dw = spec.get::<i32>("w").unwrap_or(w).max(100);
        let dh = spec.get::<i32>("h").unwrap_or(h).max(80);
        let mut dummy_zones = Vec::new();
        if let Some(mut root_field) = field_builder::build_field(
            &self.lua,
            &spec,
            (0, 0),
            dw,
            dh,
            Rc::clone(&self.callback_queue),
            &mut dummy_zones,
        ) {
            // x/y в корневой таблице задают позицию самого окна на экране,
            // внутри окна диалога корневой контейнер должен быть в (0, 0)!
            root_field.set_position(0, 0);
            container.add_child(root_field);
        }
        let _ = self.lua.remove_registry_value(key);
        Some((x, y, dw, dh))
    }

    pub fn on_window_open_single(&self, widget_idx: usize, win: &WinSnapshot) {
        if win.borderless {
            return;
        }
        let Some((id, tbl)) = self.widgets.get(widget_idx) else {
            return;
        };
        let Ok(func) = tbl.get::<Function>("on_window_open") else {
            return;
        };
        let Ok(wt) = api::win_to_lua(&self.lua, win) else {
            return;
        };
        if let Err(e) = func.call::<()>(wt) {
            eprintln!("[nswm][lua:{}] on_window_open error: {e}", id);
        }
    }

    pub fn on_pointer_motion(&self, rx: i32, ry: i32) {
        for (id, tbl) in &self.widgets {
            if let Ok(func) = tbl.get::<Function>("on_pointer_motion") {
                if let Err(e) = func.call::<()>((rx, ry)) {
                    eprintln!("[nswm][lua:{}] on_pointer_motion error: {e}", id);
                }
            }
        }
    }

    pub fn on_pointer_release(&self, rx: i32, ry: i32, button: u8) {
        for (id, tbl) in &self.widgets {
            if let Ok(func) = tbl.get::<Function>("on_pointer_release") {
                if let Err(e) = func.call::<()>((rx, ry, button)) {
                    eprintln!("[nswm][lua:{}] on_pointer_release error: {e}", id);
                }
            }
        }
    }

    pub fn on_hotkey(&self, name: &str) -> bool {
        let mut handled = false;
        for (id, tbl) in &self.widgets {
            if let Ok(func) = tbl.get::<Function>("on_hotkey") {
                match func.call::<Value>(name) {
                    Ok(Value::Boolean(true)) => handled = true,
                    Err(e) => eprintln!("[nswm][lua:{}] on_hotkey error: {e}", id),
                    _ => {}
                }
            }
        }
        handled
    }

    pub fn on_key_press(&self, keycode: u8, state: u16) -> bool {
        let mut handled = false;
        for (id, tbl) in &self.widgets {
            if let Ok(func) = tbl.get::<Function>("on_key_press") {
                match func.call::<Value>((keycode, state)) {
                    Ok(Value::Boolean(true)) => handled = true,
                    Err(e) => eprintln!("[nswm][lua:{}] on_key_press error: {e}", id),
                    _ => {}
                }
            }
        }
        handled
    }

    pub fn on_key_release(&self, keycode: u8, state: u16) -> bool {
        let mut handled = false;
        for (id, tbl) in &self.widgets {
            if let Ok(func) = tbl.get::<Function>("on_key_release") {
                match func.call::<Value>((keycode, state)) {
                    Ok(Value::Boolean(true)) => handled = true,
                    Err(e) => eprintln!("[nswm][lua:{}] on_key_release error: {e}", id),
                    _ => {}
                }
            }
        }
        handled
    }

    pub fn dispatch_custom_event(&self, name: &str, keys: Vec<RegistryKey>) {
        let mut vals = Vec::with_capacity(keys.len());
        for k in &keys {
            if let Ok(v) = self.lua.registry_value::<Value>(k) {
                vals.push(v);
            }
        }
        for k in keys {
            let _ = self.lua.remove_registry_value(k);
        }

        for (id, tbl) in &self.widgets {
            if let Ok(func) = tbl.get::<Function>("on_event") {
                let mut mv = MultiValue::new();
                mv.push_back(Value::String(self.lua.create_string(name).unwrap()));
                for v in &vals {
                    mv.push_back(v.clone());
                }
                if let Err(e) = func.call::<()>(mv) {
                    eprintln!("[nswm][lua:{}] on_event('{}') error: {e}", id, name);
                }
            }
        }
    }

    pub fn invoke_registry_fn(&self, key: &RegistryKey) {
        if let Ok(func) = self.lua.registry_value::<Function>(key) {
            if let Err(e) = func.call::<()>(()) {
                eprintln!("[nswm][lua] popup item callback error: {e}");
            }
        }
    }

    pub fn drain_commands(&self) -> Vec<WmCommand> {
        let cbs: Vec<Function> = std::mem::take(&mut *self.callback_queue.borrow_mut());
        for cb in cbs {
            if let Err(e) = cb.call::<()>(()) {
                eprintln!("[nswm][lua] callback error: {e}");
            }
        }
        std::mem::take(&mut *self.queue.borrow_mut())
    }
}

fn widgets_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".config/nswm/widgets")
}
