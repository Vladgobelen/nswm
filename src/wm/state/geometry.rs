//! Геометрия окна: отступы декораций, ограничения min/max и применение размеров к контейнеру и клиенту.

use nstk::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, Window};

use crate::wm::wm_api::Padding;
use crate::wm::WindowManager;

impl WindowManager {
    pub fn clamp_rect_to_rules(&self, client: Window, mut rect: Rect) -> Rect {
        let Some(mc) = self.clients.get(&client) else {
            return rect;
        };
        if mc.fullscreen || mc.maximized {
            return rect;
        }
        if let Some(r) = self.store.get(&mc.app_key) {
            let min_w = r.min_w.unwrap_or(100).max(60);
            let min_h = r.min_h.unwrap_or(80).max(40);
            let max_w = r.max_w.unwrap_or(self.wm.screen_w * 4).max(min_w);
            let max_h = r.max_h.unwrap_or(self.wm.screen_h * 4).max(min_h);
            rect.w = rect.w.clamp(min_w, max_w);
            rect.h = rect.h.clamp(min_h, max_h);
            if r.lock_position {
                if let Some(lx) = r.x {
                    rect.x = lx;
                }
                if let Some(ly) = r.y {
                    rect.y = ly;
                }
            }
            if r.lock_size {
                if let Some(lw) = r.w {
                    rect.w = lw.clamp(min_w, max_w);
                }
                if let Some(lh) = r.h {
                    rect.h = lh.clamp(min_h, max_h);
                }
            }
        }
        rect
    }

    pub fn set_window_padding(&mut self, client: Window, pad: Padding) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.padding == pad {
            return;
        }
        let old_pad = mc.padding;
        mc.padding = pad;

        let mut rect = mc.rect;
        if mc.expand_by_padding && !mc.maximized && !mc.fullscreen {
            let dw = (pad.left + pad.right) - (old_pad.left + old_pad.right);
            let dh = (pad.top + pad.bottom) - (old_pad.top + old_pad.bottom);
            rect.w = (rect.w + dw).min(self.workarea.w);
            rect.h = (rect.h + dh).min(self.workarea.h);
            rect.x = rect.x.clamp(
                self.workarea.x,
                (self.workarea.x + self.workarea.w - rect.w).max(self.workarea.x),
            );
            rect.y = rect.y.clamp(
                self.workarea.y,
                (self.workarea.y + self.workarea.h - rect.h).max(self.workarea.y),
            );
        }

        self.apply_client_geometry_inner(client, rect, true);
    }

    pub fn apply_client_geometry(&mut self, client: Window, rect: Rect) {
        self.apply_client_geometry_inner(client, rect, false);
    }

    pub fn apply_client_geometry_force(&mut self, client: Window, rect: Rect) {
        self.apply_client_geometry_inner(client, rect, true);
    }

    fn apply_client_geometry_inner(
        &mut self,
        client: Window,
        rect: Rect,
        force_client_reconfig: bool,
    ) {
        let rect = self.clamp_rect_to_rules(client, rect);
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };

        let size_changed = mc.rect.w != rect.w || mc.rect.h != rect.h;
        let pos_changed = mc.rect.x != rect.x || mc.rect.y != rect.y;
        if !size_changed && !pos_changed && !force_client_reconfig {
            return;
        }

        mc.rect = rect;
        if !mc.maximized && !mc.fullscreen {
            mc.normal_rect = rect;
        }

        let pad = if mc.fullscreen || mc.borderless {
            Padding::ZERO
        } else {
            mc.padding
        };
        let cw = (rect.w - pad.left - pad.right).max(1) as u32;
        let ch = (rect.h - pad.top - pad.bottom).max(1) as u32;

        mc.container.set_position(0, 0);
        mc.container.set_size(rect.w, rect.h);

        let mut aux = ConfigureWindowAux::new();
        if pos_changed || force_client_reconfig {
            aux = aux.x(rect.x).y(rect.y);
        }
        if size_changed || force_client_reconfig {
            aux = aux.width(rect.w as u32).height(rect.h as u32);
        }
        {
            let conn = self.wm.conn();
            let _ = conn.configure_window(mc.frame_win, &aux);
        }

        if size_changed || force_client_reconfig {
            {
                let conn = self.wm.conn();
                let _ = conn.configure_window(
                    client,
                    &ConfigureWindowAux::new()
                        .x(pad.left)
                        .y(pad.top)
                        .width(cw)
                        .height(ch),
                );
            }
            mc.rebuild_decorations(
                &self.wm,
                &self.lua_engine,
                &self.theme,
                &mut self.scratch_buf,
            );
        }
        let _ = self.wm.conn().flush();
        self.sync_lua_state();
    }
}
