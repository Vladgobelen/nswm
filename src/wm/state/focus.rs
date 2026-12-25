//! Фокус окон, порядок MRU (`focus_next`), слои `above`/`below` и сворачивание (`minimize_window`).

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ConfigureWindowAux, ConnectionExt as _, InputFocus, StackMode, Window,
};

use crate::wm::WindowManager;

impl WindowManager {
    pub fn restack_all(&self) {
        for &wid in &self.order {
            if let Some(mc) = self.clients.get(&wid) {
                if mc.below && !mc.hidden && !mc.fullscreen {
                    let _ = self.wm.conn().configure_window(
                        mc.frame_win,
                        &ConfigureWindowAux::new().stack_mode(StackMode::BELOW),
                    );
                }
            }
        }

        for &wid in &self.order {
            if let Some(mc) = self.clients.get(&wid) {
                if !mc.below && !mc.above && !mc.hidden && !mc.fullscreen {
                    let _ = self.wm.conn().configure_window(
                        mc.frame_win,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    );
                }
            }
        }

        for &wid in &self.order {
            if let Some(mc) = self.clients.get(&wid) {
                if mc.above && !mc.hidden && !mc.fullscreen {
                    let _ = self.wm.conn().configure_window(
                        mc.frame_win,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    );
                }
            }
        }

        let has_fs = self
            .active
            .and_then(|id| self.clients.get(&id))
            .map(|c| c.fullscreen)
            .unwrap_or(false);

        if has_fs {
            if let Some(act_id) = self.active {
                if let Some(mc) = self.clients.get(&act_id) {
                    let _ = self.wm.conn().configure_window(
                        mc.frame_win,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    );
                }
            }
        } else {
            self.raise_docks();
        }
    }

    pub fn raise_docks(&self) {
        let children = self
            .wm
            .conn()
            .query_tree(self.wm.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|t| t.children)
            .unwrap_or_default();

        for &w in &children {
            let types = self.wm.prop_atoms(w, self.wm.atoms.net_wm_window_type);
            if types.contains(&self.wm.atoms.net_wm_window_type_dock) {
                let _ = self.wm.conn().configure_window(
                    w,
                    &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                );
            }
        }
        for &w in &children {
            let types = self.wm.prop_atoms(w, self.wm.atoms.net_wm_window_type);
            if types.contains(&self.wm.atoms.net_wm_window_type_tooltip)
                || types.contains(&self.wm.atoms.net_wm_window_type_popup_menu)
                || types.contains(&self.wm.atoms.net_wm_window_type_dropdown_menu)
            {
                let _ = self.wm.conn().configure_window(
                    w,
                    &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                );
            }
        }
    }

    pub fn focus_window(&mut self, client: Window) {
        if let Some(mut popup) = self.active_popup.take() {
            popup.close();
        }

        if !self.clients.contains_key(&client) {
            return;
        }

        self.order.retain(|&w| w != client);
        self.order.push(client);

        if let Some(mc) = self.clients.get_mut(&client) {
            if mc.hidden {
                mc.hidden = false;
                {
                    let conn = self.wm.conn();
                    let _ = conn.map_window(mc.frame_win);
                    let _ = conn.map_window(client);
                }
                self.wm.set_client_wm_state(client, 1);
            }
        }

        let prev = self.active;
        self.active = Some(client);

        let all_ids: Vec<Window> = self.clients.keys().copied().collect();
        for other_id in all_ids {
            if other_id == client {
                continue;
            }
            if let Some(omc) = self.clients.get_mut(&other_id) {
                self.wm.grab_frame_click(omc.frame_win);
                if omc.focused || prev == Some(other_id) {
                    omc.focused = false;
                    omc.rebuild_decorations(
                        &self.wm,
                        &self.lua_engine,
                        &self.theme,
                        &mut self.scratch_buf,
                    );
                    self.wm.update_client_net_state(
                        other_id,
                        false,
                        omc.hidden,
                        omc.maximized,
                        omc.fullscreen,
                        omc.above,
                        omc.below,
                        omc.skip_taskbar,
                    );
                }
            }
        }

        if let Some(mc) = self.clients.get_mut(&client) {
            let was_focused = mc.focused;
            mc.focused = true;
            self.wm.ungrab_frame_click(mc.frame_win);
            if !was_focused {
                mc.rebuild_decorations(
                    &self.wm,
                    &self.lua_engine,
                    &self.theme,
                    &mut self.scratch_buf,
                );
            }
            self.wm.update_client_net_state(
                client,
                true,
                mc.hidden,
                mc.maximized,
                mc.fullscreen,
                mc.above,
                mc.below,
                mc.skip_taskbar,
            );
        }

        self.restack_all();
        self.wm.focus_client(client);
        self.sync_lua_state();
        let _ = self.wm.conn().flush();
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
            return;
        };
        if mc.hidden {
            return;
        }
        mc.hidden = true;
        mc.focused = false;
        self.wm.grab_frame_click(mc.frame_win);
        {
            let conn = self.wm.conn();
            let _ = conn.unmap_window(client);
            let _ = conn.unmap_window(mc.frame_win);
        }
        self.wm.set_client_wm_state(client, 3);
        self.wm.update_client_net_state(
            client,
            false,
            true,
            mc.maximized,
            mc.fullscreen,
            mc.above,
            mc.below,
            mc.skip_taskbar,
        );

        if self.active == Some(client) {
            self.active = None;
            let next = self.order.iter().rev().copied().find(|&w| {
                w != client && self.clients.get(&w).map(|c| !c.hidden).unwrap_or(false)
            });
            if let Some(nw) = next {
                self.focus_window(nw);
            } else {
                {
                    let conn = self.wm.conn();
                    let _ = conn.set_input_focus(
                        InputFocus::POINTER_ROOT,
                        self.wm.root,
                        x11rb::CURRENT_TIME,
                    );
                }
                self.wm.update_active_window(x11rb::NONE);
            }
        }
        self.sync_lua_state();
        let _ = self.wm.conn().flush();
    }
}
