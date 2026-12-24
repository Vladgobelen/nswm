//! Захват/освобождение указателя, клавиатуры и выбор X11-курсоров для ресайза и перетаскивания.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, EventMask, GrabMode};

use super::WindowManager;

impl WindowManager {
    pub fn grab_pointer(&mut self, cursor_name: &str) {
        let cursor = self.cursor_by_name(cursor_name);
        let _ = self.wm.conn.grab_pointer(
            false,
            self.wm.root,
            EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            cursor,
            x11rb::CURRENT_TIME,
        );
        let _ = self.wm.conn.flush();
        self.pointer_grabbed = true;
    }

    pub fn ungrab_pointer(&mut self) {
        if self.pointer_grabbed {
            let _ = self.wm.conn.ungrab_pointer(x11rb::CURRENT_TIME);
            let _ = self.wm.conn.flush();
            self.pointer_grabbed = false;
        }
    }

    pub fn grab_keyboard(&mut self) {
        let _ = self.wm.conn.grab_keyboard(
            false,
            self.wm.root,
            x11rb::CURRENT_TIME,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        );
        let _ = self.wm.conn.flush();
        self.keyboard_grabbed = true;
    }

    pub fn ungrab_keyboard(&mut self) {
        if self.keyboard_grabbed {
            let _ = self.wm.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
            let _ = self.wm.conn.flush();
            self.keyboard_grabbed = false;
        }
    }

    pub fn cursor_by_name(&self, name: &str) -> u32 {
        match name {
            "left" => self.wm.cursors.left,
            "right" => self.wm.cursors.right,
            "top" => self.wm.cursors.top,
            "bottom" => self.wm.cursors.bottom,
            "top_left" => self.wm.cursors.top_left,
            "top_right" => self.wm.cursors.top_right,
            "bottom_left" => self.wm.cursors.bottom_left,
            "bottom_right" => self.wm.cursors.bottom_right,
            _ => self.wm.cursors.normal,
        }
    }
}
