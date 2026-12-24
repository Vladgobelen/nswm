//! Обработка глобальных клавиатурных комбинаций.

use x11rb::protocol::xproto::{KeyButMask, KeyPressEvent, KeyReleaseEvent};

use crate::wm::WindowManager;

impl WindowManager {
    pub(super) fn on_key_press(&mut self, e: KeyPressEvent) {
        if self.keyboard_grabbed {
            if self.lua_engine.on_key_press(e.detail, u16::from(e.state)) {
                self.flush_lua_commands();
                return;
            }
        }

        let shift = e.state.contains(KeyButMask::SHIFT);
        if e.detail == 23 {
            let name = if shift { "alt_shift_tab" } else { "alt_tab" };
            if !self.lua_engine.on_hotkey(name) {
                self.focus_next();
            }
            self.flush_lua_commands();
        } else if e.detail == 70 {
            if !self.lua_engine.on_hotkey("alt_f4") {
                if let Some(active) = self.active {
                    self.wm.close_client(active);
                }
            }
            self.flush_lua_commands();
        } else if e.detail == 65 || e.detail == 69 {
            // Alt + Space или Alt + F3: открыть меню активного окна
            let hk = if e.detail == 69 { "alt_f3" } else { "alt_space" };
            if !self.lua_engine.on_hotkey(hk) {
                if let Some(active) = self.active {
                    if let Some(mc) = self.clients.get(&active) {
                        let cx = mc.rect.x + 16;
                        let cy = mc.rect.y + 16;
                        let id = mc.client;
                        let k1 = self.lua_engine.lua.create_registry_value(id).ok();
                        let k2 = self.lua_engine.lua.create_registry_value(cx).ok();
                        let k3 = self.lua_engine.lua.create_registry_value(cy).ok();
                        if let (Some(k1), Some(k2), Some(k3)) = (k1, k2, k3) {
                            self.lua_engine
                                .dispatch_custom_event("open_window_menu", vec![k1, k2, k3]);
                        }
                    }
                }
            }
            self.flush_lua_commands();
        } else if e.detail == 56 {
            // Alt + B: переключить borderless для активного окна
            if !self.lua_engine.on_hotkey("alt_b") {
                if let Some(active) = self.active {
                    let is_borderless = self
                        .clients
                        .get(&active)
                        .map(|c| c.borderless)
                        .unwrap_or(false);
                    self.set_borderless(active, !is_borderless);
                }
            }
            self.flush_lua_commands();
        }
    }

    pub(super) fn on_key_release(&mut self, e: KeyReleaseEvent) {
        if self.keyboard_grabbed {
            if self.lua_engine.on_key_release(e.detail, u16::from(e.state)) {
                self.flush_lua_commands();
            }
        }
    }
}
