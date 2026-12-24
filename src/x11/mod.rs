//! Подключение к X11, захват управления WM и атомы EWMH/ICCCM.

pub mod actions;
pub mod cursors;
pub mod ewmh;
pub mod frame;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, GrabMode, ModMask, Window,
};
use x11rb::rust_connection::RustConnection;

use cursors::Cursors;

#[derive(Debug, Clone, Copy)]
pub struct Atoms {
    pub net_supported: u32,
    pub net_supporting_wm_check: u32,
    pub net_client_list: u32,
    pub net_active_window: u32,
    pub net_close_window: u32,
    pub net_workarea: u32,
    pub net_wm_name: u32,
    pub net_wm_pid: u32,
    pub net_wm_state: u32,
    pub net_wm_state_hidden: u32,
    pub net_wm_state_focused: u32,
    pub net_wm_state_maximized_vert: u32,
    pub net_wm_state_maximized_horz: u32,
    pub net_wm_state_fullscreen: u32,
    pub net_wm_state_above: u32,
    pub net_wm_window_type: u32,
    pub net_wm_window_type_normal: u32,
    pub net_wm_window_type_dock: u32,
    pub net_wm_window_type_desktop: u32,
    pub net_wm_window_type_dialog: u32,
    pub net_wm_window_type_utility: u32,
    pub net_wm_window_type_splash: u32,
    pub net_wm_window_type_popup_menu: u32,
    pub net_wm_window_type_dropdown_menu: u32,
    pub net_wm_window_type_tooltip: u32,
    pub net_wm_window_type_notification: u32,
    pub net_wm_strut_partial: u32,
    pub net_wm_strut: u32,
    pub wm_protocols: u32,
    pub wm_delete_window: u32,
    pub wm_take_focus: u32,
    pub wm_change_state: u32,
    pub wm_state: u32,
    pub wm_name: u32,
    pub wm_class: u32,
    pub utf8_string: u32,
}

pub struct X11Wm {
    pub conn: RustConnection,
    pub screen_num: usize,
    pub root: Window,
    pub screen_w: i32,
    pub screen_h: i32,
    pub atoms: Atoms,
    pub cursors: Cursors,
}

impl X11Wm {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let (conn, screen_num) = x11rb::connect(None)?;
        let screen = &conn.setup().roots[screen_num];
        let root = screen.root;
        let screen_w = screen.width_in_pixels as i32;
        let screen_h = screen.height_in_pixels as i32;

        let mask = EventMask::SUBSTRUCTURE_REDIRECT
            | EventMask::SUBSTRUCTURE_NOTIFY
            | EventMask::PROPERTY_CHANGE
            | EventMask::STRUCTURE_NOTIFY;

        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new()
                .event_mask(mask)
                .background_pixel(0x181820),
        )?
        .check()
        .map_err(|_| "Another window manager is already running on this display")?;
        let _ = conn.clear_area(false, root, 0, 0, 0, 0);

        let intern = |name: &[u8]| -> Result<u32, Box<dyn std::error::Error>> {
            Ok(conn.intern_atom(false, name)?.reply()?.atom)
        };

        let atoms = Atoms {
            net_supported: intern(b"_NET_SUPPORTED")?,
            net_supporting_wm_check: intern(b"_NET_SUPPORTING_WM_CHECK")?,
            net_client_list: intern(b"_NET_CLIENT_LIST")?,
            net_active_window: intern(b"_NET_ACTIVE_WINDOW")?,
            net_close_window: intern(b"_NET_CLOSE_WINDOW")?,
            net_workarea: intern(b"_NET_WORKAREA")?,
            net_wm_name: intern(b"_NET_WM_NAME")?,
            net_wm_pid: intern(b"_NET_WM_PID")?,
            net_wm_state: intern(b"_NET_WM_STATE")?,
            net_wm_state_hidden: intern(b"_NET_WM_STATE_HIDDEN")?,
            net_wm_state_focused: intern(b"_NET_WM_STATE_FOCUSED")?,
            net_wm_state_maximized_vert: intern(b"_NET_WM_STATE_MAXIMIZED_VERT")?,
            net_wm_state_maximized_horz: intern(b"_NET_WM_STATE_MAXIMIZED_HORZ")?,
            net_wm_state_fullscreen: intern(b"_NET_WM_STATE_FULLSCREEN")?,
            net_wm_state_above: intern(b"_NET_WM_STATE_ABOVE")?,
            net_wm_window_type: intern(b"_NET_WM_WINDOW_TYPE")?,
            net_wm_window_type_normal: intern(b"_NET_WM_WINDOW_TYPE_NORMAL")?,
            net_wm_window_type_dock: intern(b"_NET_WM_WINDOW_TYPE_DOCK")?,
            net_wm_window_type_desktop: intern(b"_NET_WM_WINDOW_TYPE_DESKTOP")?,
            net_wm_window_type_dialog: intern(b"_NET_WM_WINDOW_TYPE_DIALOG")?,
            net_wm_window_type_utility: intern(b"_NET_WM_WINDOW_TYPE_UTILITY")?,
            net_wm_window_type_splash: intern(b"_NET_WM_WINDOW_TYPE_SPLASH")?,
            net_wm_window_type_popup_menu: intern(b"_NET_WM_WINDOW_TYPE_POPUP_MENU")?,
            net_wm_window_type_dropdown_menu: intern(b"_NET_WM_WINDOW_TYPE_DROPDOWN_MENU")?,
            net_wm_window_type_tooltip: intern(b"_NET_WM_WINDOW_TYPE_TOOLTIP")?,
            net_wm_window_type_notification: intern(b"_NET_WM_WINDOW_TYPE_NOTIFICATION")?,
            net_wm_strut_partial: intern(b"_NET_WM_STRUT_PARTIAL")?,
            net_wm_strut: intern(b"_NET_WM_STRUT")?,
            wm_protocols: intern(b"WM_PROTOCOLS")?,
            wm_delete_window: intern(b"WM_DELETE_WINDOW")?,
            wm_take_focus: intern(b"WM_TAKE_FOCUS")?,
            wm_change_state: intern(b"WM_CHANGE_STATE")?,
            wm_state: intern(b"WM_STATE")?,
            wm_name: intern(b"WM_NAME")?,
            wm_class: intern(b"WM_CLASS")?,
            utf8_string: intern(b"UTF8_STRING")?,
        };

        let cursors = Cursors::load(&conn)?;
        cursors.apply(&conn, root, cursors.normal);

        for &mod_extra in &[ModMask::from(0u16), ModMask::M2] {
            let _ = conn.grab_key(
                false,
                root,
                ModMask::M1 | mod_extra,
                23,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
            let _ = conn.grab_key(
                false,
                root,
                ModMask::M1 | ModMask::SHIFT | mod_extra,
                23,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
            let _ = conn.grab_key(
                false,
                root,
                ModMask::M1 | mod_extra,
                69,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
            let _ = conn.grab_key(
                false,
                root,
                ModMask::M1 | mod_extra,
                70,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
            let _ = conn.grab_key(
                false,
                root,
                ModMask::M1 | mod_extra,
                65,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
            let _ = conn.grab_key(
                false,
                root,
                ModMask::M1 | mod_extra,
                56,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
        }

        conn.flush()?;

        Ok(Self {
            conn,
            screen_num,
            root,
            screen_w,
            screen_h,
            atoms,
            cursors,
        })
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

    pub fn prop_u32(&self, win: Window, atom: u32) -> Option<u32> {
        let r = self
            .conn
            .get_property(false, win, atom, AtomEnum::CARDINAL, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        if r.value_len == 0 || r.value.len() < 4 {
            return None;
        }
        Some(u32::from_ne_bytes([
            r.value[0], r.value[1], r.value[2], r.value[3],
        ]))
    }

    pub fn prop_u32_vec(&self, win: Window, atom: u32, max_len: u32) -> Vec<u32> {
        let r = self
            .conn
            .get_property(false, win, atom, AtomEnum::CARDINAL, 0, max_len)
            .ok()
            .and_then(|c| c.reply().ok());
        if let Some(r) = r {
            r.value32().map(|it| it.collect()).unwrap_or_default()
        } else {
            Vec::new()
        }
    }

    pub fn prop_string(&self, win: Window, atom: u32) -> Option<String> {
        let r = self
            .conn
            .get_property(false, win, atom, AtomEnum::ANY, 0, 1024)
            .ok()?
            .reply()
            .ok()?;
        if r.value_len == 0 {
            return None;
        }
        let s = String::from_utf8_lossy(&r.value)
            .trim_matches('\0')
            .trim()
            .to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    pub fn prop_wm_class(&self, win: Window) -> (String, String) {
        let r = self
            .conn
            .get_property(false, win, self.atoms.wm_class, AtomEnum::STRING, 0, 64)
            .ok()
            .and_then(|c| c.reply().ok());
        if let Some(r) = r {
            if r.value_len > 0 {
                let parts: Vec<String> = r
                    .value
                    .split(|&b| b == 0)
                    .filter(|s| !s.is_empty())
                    .map(|s| String::from_utf8_lossy(s).to_string())
                    .collect();
                let instance = parts.first().cloned().unwrap_or_default();
                let class = parts.get(1).cloned().unwrap_or_default();
                return (instance, class);
            }
        }
        (String::new(), String::new())
    }

    pub fn prop_atoms(&self, win: Window, atom: u32) -> Vec<u32> {
        let r = self
            .conn
            .get_property(false, win, atom, AtomEnum::ATOM, 0, 32)
            .ok()
            .and_then(|c| c.reply().ok());
        if let Some(r) = r {
            r.value32().map(|it| it.collect()).unwrap_or_default()
        } else {
            Vec::new()
        }
    }
}
