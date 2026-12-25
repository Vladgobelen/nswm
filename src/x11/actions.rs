//! Действия WM над клиентскими окнами.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageData, ClientMessageEvent, ConnectionExt as _, EventMask, InputFocus,
    PropMode, Window,
};
use x11rb::wrapper::ConnectionExt as _;

use super::X11Wm;

impl X11Wm {
    pub fn focus_client(&self, win: Window) {
        {
            let conn = self.conn();
            let _ = conn.set_input_focus(InputFocus::POINTER_ROOT, win, x11rb::CURRENT_TIME);
        }

        let protocols = self.prop_atoms(win, self.atoms.wm_protocols);
        if protocols.contains(&self.atoms.wm_take_focus) {
            let ev = ClientMessageEvent {
                response_type: x11rb::protocol::xproto::CLIENT_MESSAGE_EVENT,
                format: 32,
                sequence: 0,
                window: win,
                type_: self.atoms.wm_protocols,
                data: ClientMessageData::from([
                    self.atoms.wm_take_focus,
                    x11rb::CURRENT_TIME,
                    0,
                    0,
                    0,
                ]),
            };
            let conn = self.conn();
            let _ = conn.send_event(false, win, EventMask::NO_EVENT, ev);
        }

        self.update_active_window(win);
        let _ = self.conn().flush();
    }

    pub fn set_client_wm_state(&self, win: Window, state: u32) {
        let conn = self.conn();
        let _ = conn.change_property32(
            PropMode::REPLACE,
            win,
            self.atoms.wm_state,
            self.atoms.wm_state,
            &[state, x11rb::NONE],
        );
        let _ = conn.flush();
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
        let protocols = self.prop_atoms(win, self.atoms.wm_protocols);
        if protocols.contains(&self.atoms.wm_delete_window) {
            let ev = ClientMessageEvent {
                response_type: x11rb::protocol::xproto::CLIENT_MESSAGE_EVENT,
                format: 32,
                sequence: 0,
                window: win,
                type_: self.atoms.wm_protocols,
                data: ClientMessageData::from([
                    self.atoms.wm_delete_window,
                    x11rb::CURRENT_TIME,
                    0,
                    0,
                    0,
                ]),
            };
            let conn = self.conn();
            let _ = conn.send_event(false, win, EventMask::NO_EVENT, ev);
            let _ = conn.flush();
        } else {
            let conn = self.conn();
            let _ = conn.kill_client(win);
            let _ = conn.flush();
        }
    }
}
