//! Глобальные горячие клавиши WM (`nstk::Hotkeys`) и перехват кликов по неактивным рамкам.

use std::collections::HashMap;

use nstk::x11::Hotkeys;
use x11rb::protocol::xproto::{ConnectionExt as _, EventMask, GrabMode, ModMask, Window};

use super::X11Wm;

impl X11Wm {
    pub fn bind_default_hotkeys(&mut self) {
        let mut defaults = HashMap::new();
        defaults.insert("alt_tab".to_string(), "Alt+Tab".to_string());
        defaults.insert("alt_shift_tab".to_string(), "Alt+Shift+Tab".to_string());
        defaults.insert("alt_f3".to_string(), "Alt+F3".to_string());
        defaults.insert("alt_f4".to_string(), "Alt+F4".to_string());
        defaults.insert("alt_space".to_string(), "Alt+Space".to_string());
        defaults.insert("alt_b".to_string(), "Alt+B".to_string());
        self.hotkeys.bind_owner(&self.conn, self.root, (), &defaults);
    }

    pub fn grab_frame_click(&self, frame_win: Window) {
        for btn in [1u8, 2u8, 3u8] {
            let _ = self.conn.grab_button(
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
        for btn in [1u8, 2u8, 3u8] {
            let _ = self
                .conn
                .ungrab_button(btn.into(), frame_win, ModMask::ANY);
        }
    }
}

pub type WmHotkeys = Hotkeys<()>;
