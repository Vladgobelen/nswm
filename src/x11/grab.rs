//! Глобальные горячие клавиши WM (`nstk::Hotkeys`) и перехват кликов по неактивным рамкам.

use std::collections::HashMap;

use nstk::x11::Hotkeys;
use x11rb::protocol::xproto::{ConnectionExt as _, EventMask, GrabMode, ModMask, Window};

use super::X11Wm;

pub type WmHotkeys = Hotkeys<()>;

impl X11Wm {
    pub fn set_hotkeys(&mut self, bindings: &HashMap<String, String>) {
        for (k, v) in bindings {
            if v.trim().is_empty() {
                self.hotkey_bindings.remove(k);
            } else {
                self.hotkey_bindings.insert(k.clone(), v.clone());
            }
        }
        let conn = self.tk.conn.borrow();
        self.hotkeys.clear(&conn, self.root);
        if !self.hotkey_bindings.is_empty() {
            self.hotkeys
                .bind_owner(&conn, self.root, (), &self.hotkey_bindings);
        }
    }

    pub fn grab_frame_click(&self, frame_win: Window) {
        let conn = self.conn();
        for btn in [1u8, 2u8, 3u8] {
            let _ = conn.grab_button(
                false,
                frame_win,
                EventMask::BUTTON_PRESS,
                GrabMode::SYNC,
                GrabMode::ASYNC,
                x11rb::NONE,
                x11rb::NONE,
                btn.into(),
                ModMask::ANY,
            );
        }
    }

    pub fn ungrab_frame_click(&self, frame_win: Window) {
        let conn = self.conn();
        for btn in [1u8, 2u8, 3u8] {
            let _ = conn.ungrab_button(btn.into(), frame_win, ModMask::ANY);
        }
    }
}
