//! Захват/освобождение указателя и клавиатуры через единый `X11Wm`.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, EventMask, GrabMode};

use super::WindowManager;

impl WindowManager {
    pub fn grab_pointer(&mut self, cursor_name: &str) {
        let cursor = self.wm.cursors.by_name(cursor_name);
        let conn = self.wm.conn();
        let _ = conn.grab_pointer(
            false,
            self.wm.root,
            EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            cursor,
            x11rb::CURRENT_TIME,
        );
        let _ = conn.flush();
        self.pointer_grabbed = true;
    }

    pub fn ungrab_pointer(&mut self) {
        if self.pointer_grabbed {
            let conn = self.wm.conn();
            let _ = conn.ungrab_pointer(x11rb::CURRENT_TIME);
            let _ = conn.flush();
            self.pointer_grabbed = false;
        }
    }

    pub fn grab_keyboard(&mut self) {
        let conn = self.wm.conn();
        let _ = conn.grab_keyboard(
            false,
            self.wm.root,
            x11rb::CURRENT_TIME,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        );
        let _ = conn.flush();
        self.keyboard_grabbed = true;
    }

    pub fn ungrab_keyboard(&mut self) {
        if self.keyboard_grabbed {
            let conn = self.wm.conn();
            let _ = conn.ungrab_keyboard(x11rb::CURRENT_TIME);
            let _ = conn.flush();
            self.keyboard_grabbed = false;
        }
    }
}
