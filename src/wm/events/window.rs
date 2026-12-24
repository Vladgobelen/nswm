//! События жизненного цикла, конфигурации, свойств и EWMH ClientMessage окон.

use nstk::field::Invalidate;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ClientMessageEvent, ConfigWindow, ConfigureNotifyEvent, ConfigureRequestEvent,
    ConfigureWindowAux, ConnectionExt as _, DestroyNotifyEvent, EventMask, ExposeEvent,
    PropertyNotifyEvent, UnmapNotifyEvent,
};

use crate::lua::Padding;
use crate::wm::WindowManager;

impl WindowManager {
    pub(super) fn on_unmap_notify(&mut self, e: UnmapNotifyEvent) {
        let Some(mc) = self.clients.get_mut(&e.window) else {
            return;
        };
        if e.event == e.window && e.event != mc.frame_win && e.event != self.wm.root {
            return;
        }
        if mc.ignore_unmap > 0 {
            mc.ignore_unmap -= 1;
            return;
        }
        if !mc.hidden {
            eprintln!(
                "[wm-msg] UnmapNotify -> unmanage win=0x{:x} class='{}'",
                e.window, mc.class
            );
            self.unmanage_window(e.window, false);
        }
    }

    pub(super) fn on_destroy_notify(&mut self, e: DestroyNotifyEvent) {
        if self.clients.contains_key(&e.window) {
            eprintln!("[wm-msg] DestroyNotify -> unmanage win=0x{:x}", e.window);
            self.unmanage_window(e.window, true);
        }
    }

    pub(super) fn on_configure_request(&mut self, e: ConfigureRequestEvent) {
        if let Some(mc) = self.clients.get(&e.window) {
            eprintln!(
                "[MPV-MULTI-TRACE:CFG-REQ] win=0x{:x} class='{}' req=({},{},{}x{}) mask={:?} stack_mode={:?} cur=({},{},{}x{})",
                e.window,
                mc.class,
                e.x,
                e.y,
                e.width,
                e.height,
                e.value_mask,
                e.stack_mode,
                mc.rect.x,
                mc.rect.y,
                mc.rect.w,
                mc.rect.h
            );

            let pad = if mc.fullscreen || mc.borderless {
                Padding::ZERO
            } else {
                mc.padding
            };
            let rule_opt = self.store.get(&mc.app_key);
            let lock_pos = rule_opt
                .map(|r| r.remember_geometry && r.x.is_some() && r.y.is_some())
                .unwrap_or(false);
            let lock_size = rule_opt
                .map(|r| r.remember_geometry && r.w.is_some() && r.h.is_some())
                .unwrap_or(false);

            let mut r = mc.rect;
            if !lock_pos {
                if e.value_mask.contains(ConfigWindow::X) {
                    r.x = e.x as i32;
                }
                if e.value_mask.contains(ConfigWindow::Y) {
                    r.y = e.y as i32;
                }
            }
            if !lock_size {
                if e.value_mask.contains(ConfigWindow::WIDTH) {
                    r.w = (e.width as i32 + pad.left + pad.right).max(100);
                }
                if e.value_mask.contains(ConfigWindow::HEIGHT) {
                    r.h = (e.height as i32 + pad.top + pad.bottom).max(80);
                }
            }

            r.w = r.w.min(self.workarea.w);
            r.h = r.h.min(self.workarea.h);
            r.x = r.x.clamp(
                self.workarea.x,
                (self.workarea.x + self.workarea.w - r.w).max(self.workarea.x),
            );
            r.y = r.y.clamp(
                self.workarea.y,
                (self.workarea.y + self.workarea.h - r.h).max(self.workarea.y),
            );

            if !mc.maximized && !mc.fullscreen && !self.pointer_grabbed {
                self.apply_client_geometry(e.window, r);
            }

            if let Some(mc_after) = self.clients.get(&e.window) {
                let p = if mc_after.fullscreen || mc_after.borderless {
                    Padding::ZERO
                } else {
                    mc_after.padding
                };
                let cw = (mc_after.rect.w - p.left - p.right).max(1) as u16;
                let ch = (mc_after.rect.h - p.top - p.bottom).max(1) as u16;
                let ev = ConfigureNotifyEvent {
                    response_type: x11rb::protocol::xproto::CONFIGURE_NOTIFY_EVENT,
                    sequence: 0,
                    event: e.window,
                    window: e.window,
                    above_sibling: x11rb::NONE,
                    x: (mc_after.rect.x + p.left) as i16,
                    y: (mc_after.rect.y + p.top) as i16,
                    width: cw,
                    height: ch,
                    border_width: 0,
                    override_redirect: false,
                };
                let _ = self
                    .wm
                    .conn
                    .send_event(false, e.window, EventMask::STRUCTURE_NOTIFY, ev);
                let _ = self.wm.conn.flush();
            }
        } else {
            let mut aux = ConfigureWindowAux::new();
            if e.value_mask.contains(ConfigWindow::X) {
                aux = aux.x(e.x as i32);
            }
            if e.value_mask.contains(ConfigWindow::Y) {
                aux = aux.y(e.y as i32);
            }
            if e.value_mask.contains(ConfigWindow::WIDTH) {
                aux = aux.width(e.width as u32);
            }
            if e.value_mask.contains(ConfigWindow::HEIGHT) {
                aux = aux.height(e.height as u32);
            }
            let _ = self.wm.conn.configure_window(e.window, &aux);
            let _ = self.wm.conn.flush();
        }
    }

    pub(super) fn on_property_notify(&mut self, e: PropertyNotifyEvent) {
        if e.atom == self.wm.atoms.net_wm_strut_partial || e.atom == self.wm.atoms.net_wm_strut {
            let new_wa = self.wm.compute_workarea();
            if new_wa != self.workarea {
                self.workarea = new_wa;
                self.lua_engine
                    .update_metrics(new_wa, (self.wm.screen_w, self.wm.screen_h));
                let max_clients: Vec<_> = self
                    .clients
                    .values()
                    .filter(|c| c.maximized && !c.fullscreen)
                    .map(|c| c.client)
                    .collect();
                for c in max_clients {
                    self.apply_client_geometry(c, new_wa);
                }
            }
        } else if self.clients.contains_key(&e.window)
            && (e.atom == self.wm.atoms.net_wm_name || e.atom == self.wm.atoms.wm_name)
        {
            let title = self
                .wm
                .prop_string(e.window, self.wm.atoms.net_wm_name)
                .or_else(|| self.wm.prop_string(e.window, self.wm.atoms.wm_name));
            if let (Some(t), Some(mc)) = (title, self.clients.get_mut(&e.window)) {
                mc.title = t;
                mc.rebuild_decorations(
                    &self.wm,
                    &self.lua_engine,
                    &self.theme,
                    &mut self.scratch_buf,
                );
            }
        }
    }

    pub(super) fn on_client_message(&mut self, e: ClientMessageEvent) {
        let state_info = self
            .clients
            .get(&e.window)
            .map(|c| format!("class='{}' hidden={} focused={}", c.class, c.hidden, c.focused))
            .unwrap_or_else(|| "UNMANAGED".to_string());

        eprintln!(
            "[MPV-MULTI-TRACE:CMSG] type={} win=0x{:x} ({}) data={:?}",
            e.type_,
            e.window,
            state_info,
            e.data.as_data32()
        );

        if e.type_ == self.wm.atoms.net_active_window {
            self.focus_window(e.window);
        } else if e.type_ == self.wm.atoms.net_close_window {
            self.wm.close_client(e.window);
        } else if e.type_ == self.wm.atoms.wm_change_state {
            let data = e.data.as_data32();
            if data[0] == 3 {
                self.minimize_window(e.window);
            }
        } else if e.type_ == self.wm.atoms.net_wm_state {
            let data = e.data.as_data32();
            let action = data[0];
            let prop1 = data[1];
            let prop2 = data[2];
            let has_fs = prop1 == self.wm.atoms.net_wm_state_fullscreen
                || prop2 == self.wm.atoms.net_wm_state_fullscreen;
            let has_max = prop1 == self.wm.atoms.net_wm_state_maximized_vert
                || prop1 == self.wm.atoms.net_wm_state_maximized_horz
                || prop2 == self.wm.atoms.net_wm_state_maximized_vert
                || prop2 == self.wm.atoms.net_wm_state_maximized_horz;
            let has_above = prop1 == self.wm.atoms.net_wm_state_above
                || prop2 == self.wm.atoms.net_wm_state_above;

            if has_fs {
                let cur = self
                    .clients
                    .get(&e.window)
                    .map(|c| c.fullscreen)
                    .unwrap_or(false);
                let next = match action {
                    0 => false,
                    1 => true,
                    _ => !cur,
                };
                self.set_fullscreen(e.window, next);
            } else if has_max {
                let cur = self
                    .clients
                    .get(&e.window)
                    .map(|c| c.maximized)
                    .unwrap_or(false);
                let next = match action {
                    0 => false,
                    1 => true,
                    _ => !cur,
                };
                self.set_maximized(e.window, next);
            } else if has_above {
                let cur = self
                    .clients
                    .get(&e.window)
                    .map(|c| c.above)
                    .unwrap_or(false);
                let next = match action {
                    0 => false,
                    1 => true,
                    _ => !cur,
                };
                self.set_above(e.window, next);
            }
        }
    }

    pub(super) fn on_expose(&mut self, e: ExposeEvent) {
        if let Some(&client) = self.frame_to_client.get(&e.window) {
            if let Some(mc) = self.clients.get_mut(&client) {
                mc.container.invalidate(Invalidate::Recursive);
                mc.render_frame(&self.wm, &self.theme, &mut self.scratch_buf);
            }
        }
    }
}
