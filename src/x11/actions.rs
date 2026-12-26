//! Действия WM над клиентскими окнами поверх `nstk::x11::ewmh`.

use nstk::x11::ewmh as tk_ewmh;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, PropMode, Window};
use x11rb::wrapper::ConnectionExt as _;

use super::X11Wm;

impl X11Wm {
    pub fn focus_client(&self, win: Window) {
        tk_ewmh::focus_client(&self.conn(), &self.tk.atoms, win);
        self.update_active_window(win);
        let _ = self.conn().flush();
    }

    pub fn set_client_wm_state(&self, win: Window, state: u32) {
        tk_ewmh::set_client_wm_state(&self.conn(), &self.tk.atoms, win, state);
    }

    pub fn update_client_net_state(
        &self,
        win: Window,
        focused: bool,
        hidden: bool,
        maximized: bool,
        fullscreen: bool,
        above: bool,
        below: bool,
        skip_taskbar: bool,
    ) {
        let mut atoms = Vec::with_capacity(8);
        if focused {
            atoms.push(self.atoms.net_wm_state_focused);
        }
        if hidden {
            atoms.push(self.atoms.net_wm_state_hidden);
        }
        if maximized {
            atoms.push(self.atoms.net_wm_state_maximized_vert);
            atoms.push(self.atoms.net_wm_state_maximized_horz);
        }
        if fullscreen {
            atoms.push(self.atoms.net_wm_state_fullscreen);
        }
        if above {
            atoms.push(self.atoms.net_wm_state_above);
        }
        if below {
            atoms.push(self.atoms.net_wm_state_below);
        }
        if skip_taskbar {
            atoms.push(self.atoms.net_wm_state_skip_taskbar);
        }
        let conn = self.conn();
        let _ = conn.change_property32(
            PropMode::REPLACE,
            win,
            self.atoms.net_wm_state,
            AtomEnum::ATOM,
            &atoms,
        );
        let _ = conn.flush();
    }

    pub fn close_client(&self, win: Window) {
        tk_ewmh::close_client_direct(&self.conn(), &self.tk.atoms, win);
    }
}
