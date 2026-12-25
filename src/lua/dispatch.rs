//! Вызов хуков и событий в загруженных Lua-виджетах `nswm`.

use mlua::{Function, MultiValue, RegistryKey, Value};

use super::convert::win_to_lua;
use super::types::WinSnapshot;
use super::LuaWidgetEngine;

impl LuaWidgetEngine {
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
        let Ok(wt) = win_to_lua(&self.lua, win) else {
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
}
