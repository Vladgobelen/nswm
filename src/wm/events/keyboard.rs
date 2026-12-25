//! Диспетчеризация глобальных комбинаций клавиш в Lua-виджеты ВМ.

use x11rb::protocol::xproto::{KeyPressEvent, KeyReleaseEvent};

use crate::wm::WindowManager;

impl WindowManager {
    pub(super) fn on_key_press(&mut self, e: KeyPressEvent) {
        if self.keyboard_grabbed {
            if self.lua_engine.on_key_press(e.detail, u16::from(e.state)) {
                self.flush_lua_commands();
                return;
            }
        }

        if let Some((_, action)) = self.wm.hotkeys.match_event(e.detail, u16::from(e.state)) {
            self.lua_engine.on_hotkey(&action);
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
