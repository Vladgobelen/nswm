//! Режимы окна: максимизация, полноэкранный режим, поверх всех, без рамки.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, StackMode, Window};

use crate::lua::Padding;
use crate::wm::WindowManager;

impl WindowManager {
    pub fn toggle_maximize(&mut self, client: Window) {
        let cur = self
            .clients
            .get(&client)
            .map(|c| c.maximized)
            .unwrap_or(false);
        self.set_maximized(client, !cur);
    }

    pub fn set_maximized(&mut self, client: Window, max: bool) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.maximized == max || mc.fullscreen {
            return;
        }
        mc.maximized = max;
        let target = if max {
            mc.normal_rect = mc.rect;
            self.workarea
        } else {
            mc.normal_rect
        };
        let app_key = mc.app_key.clone();
        let nr = mc.normal_rect;
        let hidden = mc.hidden;
        let above = mc.above;
        let focused = self.active == Some(client);

        self.apply_client_geometry_force(client, target);
        self.wm
            .update_client_net_state(client, focused, hidden, max, false, above);
        self.store
            .update_geometry(&app_key, nr.x, nr.y, nr.w, nr.h, max);
        self.sync_lua_state();
    }

    pub fn set_fullscreen(&mut self, client: Window, fs: bool) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.fullscreen == fs {
            return;
        }
        mc.fullscreen = fs;
        let target = if fs {
            if !mc.maximized {
                mc.normal_rect = mc.rect;
            }
            nstk::geometry::Rect::new(0, 0, self.wm.screen_w, self.wm.screen_h)
        } else if mc.maximized {
            self.workarea
        } else {
            mc.normal_rect
        };
        let hidden = mc.hidden;
        let maximized = mc.maximized;
        let above = mc.above;
        let focused = self.active == Some(client);

        self.apply_client_geometry_force(client, target);
        self.wm
            .update_client_net_state(client, focused, hidden, maximized, fs, above);
        self.sync_lua_state();
    }

    pub fn toggle_above(&mut self, client: Window) {
        let cur = self
            .clients
            .get(&client)
            .map(|c| c.above)
            .unwrap_or(false);
        self.set_above(client, !cur);
    }

    pub fn set_above(&mut self, client: Window, above: bool) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.above == above {
            return;
        }
        mc.above = above;
        let app_key = mc.app_key.clone();
        let frame_win = mc.frame_win;
        let hidden = mc.hidden;
        let maximized = mc.maximized;
        let fullscreen = mc.fullscreen;
        let focused = self.active == Some(client);

        if !app_key.is_empty() && !app_key.starts_with("id:") {
            let entry = self.store.rules.entry(app_key).or_default();
            entry.above = above;
            let _ = self.store.save();
        }

        if above {
            let _ = self.wm.conn().configure_window(
                frame_win,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
            self.raise_docks();
        } else if let Some(active_id) = self.active {
            if active_id != client {
                if let Some(act_mc) = self.clients.get(&active_id) {
                    let _ = self.wm.conn().configure_window(
                        act_mc.frame_win,
                        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                    );
                }
                for other in self.clients.values() {
                    if other.above && !other.hidden {
                        let _ = self.wm.conn().configure_window(
                            other.frame_win,
                            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                        );
                    }
                }
                self.raise_docks();
            }
        }

        let _ = self.wm.conn().flush();
        self.wm
            .update_client_net_state(client, focused, hidden, maximized, fullscreen, above);
        self.sync_lua_state();
    }

    pub fn set_borderless(&mut self, client: Window, borderless: bool) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.borderless == borderless {
            return;
        }
        mc.borderless = borderless;
        let app_key = mc.app_key.clone();
        if !app_key.is_empty() && !app_key.starts_with("id:") {
            let entry = self.store.rules.entry(app_key).or_default();
            entry.borderless = borderless;
            let _ = self.store.save();
        }
        if borderless {
            mc.padding = Padding::ZERO;
            let rect = mc.rect;
            self.apply_client_geometry_force(client, rect);
        } else {
            mc.padding = Padding::ZERO;
            for idx in 0..self.lua_engine.widgets.len() {
                if let Some(snap) = self.clients.get(&client).map(|c| c.snapshot()) {
                    self.lua_engine.on_window_open_single(idx, &snap);
                    self.flush_lua_commands();
                }
            }
            if let Some(rect) = self.clients.get(&client).map(|c| c.rect) {
                self.apply_client_geometry_force(client, rect);
            }
        }
        self.sync_lua_state();
    }
}
