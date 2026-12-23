//! Геометрия окна: отступы декораций и применение размеров к контейнеру и клиенту.

use nstk::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, Window};

use crate::lua::Padding;
use crate::wm::WindowManager;

impl WindowManager {
    pub fn set_window_padding(&mut self, client: Window, pad: Padding) {
        let Some(mc) = self.clients.get_mut(&client) else {
            return;
        };
        if mc.padding == pad {
            return;
        }
        mc.padding = pad;
        let rect = mc.rect;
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
        let _ = self.wm.conn.configure_window(mc.frame_win, &aux);

        if size_changed || force_client_reconfig {
            let _ = self.wm.conn.configure_window(
                client,
                &ConfigureWindowAux::new()
                    .x(pad.left)
                    .y(pad.top)
                    .width(cw)
                    .height(ch),
            );
            mc.rebuild_decorations(&self.wm, &self.lua_engine, &self.theme);
        }
        let _ = self.wm.conn.flush();
        self.sync_lua_state();
    }
}
