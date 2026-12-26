//! Режимы окна: максимизация, полноэкранный режим, поверх всех, позади всех, пропуск в панели задач, без рамки.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureNotifyEvent, ConnectionExt as _, EventMask, Window};

use crate::wm::wm_api::Padding;
use crate::wm::WindowManager;

impl WindowManager {
    fn send_synthetic_configure(&self, client: Window) {
        let Some(mc) = self.clients.get(&client) else {
            return;
        };
        let pad = if mc.fullscreen || mc.borderless {
            Padding::ZERO
        } else {
            mc.padding
        };
        let cw = (mc.rect.w - pad.left - pad.right).max(1) as u16;
        let ch = (mc.rect.h - pad.top - pad.bottom).max(1) as u16;
        let ev = ConfigureNotifyEvent {
            response_type: x11rb::protocol::xproto::CONFIGURE_NOTIFY_EVENT,
            sequence: 0,
            event: client,
            window: client,
            above_sibling: x11rb::NONE,
            x: (mc.rect.x + pad.left) as i16,
            y: (mc.rect.y + pad.top) as i16,
            width: cw,
            height: ch,
            border_width: 0,
            override_redirect: false,
        };
        let conn = self.wm.conn();
        let _ = conn.send_event(false, client, EventMask::STRUCTURE_NOTIFY, ev);
        let _ = conn.flush();
    }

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
        let hidden = mc.hidden;
        let above = mc.above;
        let below = mc.below;
        let skip = mc.skip_taskbar;
        let focused = self.active == Some(client);

        self.wm.update_client_net_state(
            client, focused, hidden, max, false, above, below, skip,
        );
        self.apply_client_geometry_force(client, target);
        self.send_synthetic_configure(client);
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
        let below = mc.below;
        let skip = mc.skip_taskbar;
        let focused = self.active == Some(client);

        self.wm.update_client_net_state(
            client, focused, hidden, maximized, fs, above, below, skip,
        );
        self.apply_client_geometry_force(client, target);
        self.send_synthetic_configure(client);
        self.restack_all();
        if fs {
            self.wm.focus_client(client);
        }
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

    pub fn apply_runtime_above(&mut self, client: Window, above: bool) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.above == above {
            return;
        }
        mc.above = above;
        if above {
            mc.below = false;
        }
        let hidden = mc.hidden;
        let maximized = mc.maximized;
        let fullscreen = mc.fullscreen;
        let below = mc.below;
        let skip = mc.skip_taskbar;
        let focused = self.active == Some(client);

        self.restack_all();
        let _ = self.wm.conn().flush();
        self.wm.update_client_net_state(
            client, focused, hidden, maximized, fullscreen, above, below, skip,
        );
        self.sync_lua_state();
    }

    pub fn set_above(&mut self, client: Window, above: bool) {
        if let Some(mc) = self.clients.get(&client) {
            let app_key = mc.app_key.clone();
            let class = mc.class.clone();
            if let Some((entry, slug)) = self.store.entry_mut_for(&app_key, &class) {
                entry.above = above;
                if above {
                    entry.below = false;
                }
                let _ = self.store.save_slug(&slug);
            }
        }
        self.apply_runtime_above(client, above);
    }

    pub fn apply_runtime_below(&mut self, client: Window, below: bool) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.below == below {
            return;
        }
        mc.below = below;
        if below {
            mc.above = false;
        }
        let hidden = mc.hidden;
        let maximized = mc.maximized;
        let fullscreen = mc.fullscreen;
        let above = mc.above;
        let skip = mc.skip_taskbar;
        let focused = self.active == Some(client);

        self.restack_all();
        let _ = self.wm.conn().flush();
        self.wm.update_client_net_state(
            client, focused, hidden, maximized, fullscreen, above, below, skip,
        );
        self.sync_lua_state();
    }

    pub fn set_below(&mut self, client: Window, below: bool) {
        if let Some(mc) = self.clients.get(&client) {
            let app_key = mc.app_key.clone();
            let class = mc.class.clone();
            if let Some((entry, slug)) = self.store.entry_mut_for(&app_key, &class) {
                entry.below = below;
                if below {
                    entry.above = false;
                }
                let _ = self.store.save_slug(&slug);
            }
        }
        self.apply_runtime_below(client, below);
    }

    pub fn apply_runtime_skip_taskbar(&mut self, client: Window, skip: bool) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.skip_taskbar == skip {
            return;
        }
        mc.skip_taskbar = skip;
        let hidden = mc.hidden;
        let maximized = mc.maximized;
        let fullscreen = mc.fullscreen;
        let above = mc.above;
        let below = mc.below;
        let focused = self.active == Some(client);

        self.wm.update_client_net_state(
            client, focused, hidden, maximized, fullscreen, above, below, skip,
        );
        self.sync_lua_state();
    }

    pub fn set_skip_taskbar(&mut self, client: Window, skip: bool) {
        self.apply_runtime_skip_taskbar(client, skip);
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
        let class = mc.class.clone();
        if let Some((entry, slug)) = self.store.entry_mut_for(&app_key, &class) {
            entry.borderless = borderless;
            let _ = self.store.save_slug(&slug);
        }
        if borderless {
            mc.padding = Padding::ZERO;
            let rect = mc.rect;
            self.apply_client_geometry_force(client, rect);
        } else {
            mc.padding = Padding::ZERO;
            for idx in 0..self.lua_engine.widget_count() {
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
