//! Фокус окон, порядок MRU (`focus_next`) и сворачивание (`minimize_window`).

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ConfigureWindowAux, ConnectionExt as _, InputFocus, StackMode, Window,
};

use crate::wm::WindowManager;

impl WindowManager {
    pub fn raise_docks(&self) {
        if let Some(tree) = self
            .wm
            .conn
            .query_tree(self.wm.root)
            .ok()
            .and_then(|c| c.reply().ok())
        {
            for &w in &tree.children {
                let types = self.wm.prop_atoms(w, self.wm.atoms.net_wm_window_type);
                if types.contains(&self.wm.atoms.net_wm_window_type_dock) {
                    let _ = self.wm.conn.configure_window(
                        w,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    );
                }
            }
            for &w in &tree.children {
                let types = self.wm.prop_atoms(w, self.wm.atoms.net_wm_window_type);
                if types.contains(&self.wm.atoms.net_wm_window_type_tooltip)
                    || types.contains(&self.wm.atoms.net_wm_window_type_popup_menu)
                    || types.contains(&self.wm.atoms.net_wm_window_type_dropdown_menu)
                {
                    let _ = self.wm.conn.configure_window(
                        w,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    );
                }
            }
        }
    }

    pub fn focus_window(&mut self, client: Window) {
        let Some(info) = self.clients.get(&client).map(|c| (c.class.clone(), c.hidden, c.rect)) else {
            eprintln!("[wm-focus] focus_window: client 0x{:x} NOT FOUND in clients", client);
            return;
        };

        eprintln!(
            "[wm-focus] focus_window win=0x{:x} class='{}' was_hidden={} rect=({},{},{}x{}) prev_active={:?}",
            client,
            info.0,
            info.1,
            info.2.x,
            info.2.y,
            info.2.w,
            info.2.h,
            self.active.map(|w| format!("0x{:x}", w))
        );

        self.order.retain(|&w| w != client);
        self.order.push(client);

        if let Some(mc) = self.clients.get_mut(&client) {
            if mc.hidden {
                mc.hidden = false;
                let _ = self.wm.conn.map_window(mc.frame_win);
                let _ = self.wm.conn.map_window(client);
                self.wm.set_client_wm_state(client, 1);
            }
            let _ = self.wm.conn.configure_window(
                mc.frame_win,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
        }

        let prev = self.active;
        self.active = Some(client);

        if let Some(prev_win) = prev {
            if prev_win != client {
                if let Some(pmc) = self.clients.get_mut(&prev_win) {
                    pmc.focused = false;
                    self.wm.grab_frame_click(pmc.frame_win);
                    pmc.rebuild_decorations(
                        &self.wm,
                        &self.lua_engine,
                        &self.theme,
                        &mut self.scratch_buf,
                    );
                    self.wm.update_client_net_state(
                        prev_win,
                        false,
                        pmc.hidden,
                        pmc.maximized,
                        pmc.fullscreen,
                        pmc.above,
                    );
                }
            }
        }

        if let Some(mc) = self.clients.get_mut(&client) {
            mc.focused = true;
            self.wm.ungrab_frame_click(mc.frame_win);
            mc.rebuild_decorations(
                &self.wm,
                &self.lua_engine,
                &self.theme,
                &mut self.scratch_buf,
            );
            self.wm.update_client_net_state(
                client,
                true,
                mc.hidden,
                mc.maximized,
                mc.fullscreen,
                mc.above,
            );
        }

        let cur_fs = self.clients.get(&client).map(|c| c.fullscreen).unwrap_or(false);
        if !cur_fs {
            for mc in self.clients.values() {
                if mc.above && !mc.hidden && mc.client != client {
                    let _ = self.wm.conn.configure_window(
                        mc.frame_win,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    );
                }
            }
            self.raise_docks();
        }

        self.wm.focus_client(client);
        self.sync_lua_state();
        let _ = self.wm.conn.flush();
    }

    pub fn focus_next(&mut self) {
        let visible: Vec<Window> = self
            .order
            .iter()
            .rev()
            .copied()
            .filter(|id| self.clients.get(id).map(|c| !c.hidden).unwrap_or(false))
            .collect();
        if visible.len() >= 2 {
            self.focus_window(visible[1]);
        } else if let Some(&only) = self.order.first() {
            if self.clients.get(&only).map(|c| !c.hidden).unwrap_or(false) {
                self.focus_window(only);
            }
        }
    }

    pub fn minimize_window(&mut self, client: Window) {
        let Some(mc) = self.clients.get_mut(&client) else {
            eprintln!("[wm-focus] minimize_window: client 0x{:x} NOT FOUND", client);
            return;
        };
        eprintln!(
            "[wm-focus] minimize_window win=0x{:x} class='{}' already_hidden={}",
            client, mc.class, mc.hidden
        );
        if mc.hidden {
            return;
        }
        mc.hidden = true;
        mc.focused = false;
        self.wm.grab_frame_click(mc.frame_win);
        let _ = self.wm.conn.unmap_window(client);
        let _ = self.wm.conn.unmap_window(mc.frame_win);
        self.wm.set_client_wm_state(client, 3);
        self.wm.update_client_net_state(
            client,
            false,
            true,
            mc.maximized,
            mc.fullscreen,
            mc.above,
        );

        if self.active == Some(client) {
            self.active = None;
            let next = self.order.iter().rev().copied().find(|&w| {
                w != client && self.clients.get(&w).map(|c| !c.hidden).unwrap_or(false)
            });
            if let Some(nw) = next {
                self.focus_window(nw);
            } else {
                let _ = self.wm.conn.set_input_focus(
                    InputFocus::POINTER_ROOT,
                    self.wm.root,
                    x11rb::CURRENT_TIME,
                );
                self.wm.update_active_window(x11rb::NONE);
            }
        }
        self.sync_lua_state();
        let _ = self.wm.conn.flush();
    }
}
