//! События жизненного цикла, геометрии (`ConfigureRequest`), свойств и перерисовки окон.

use nstk::field::Invalidate;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ConfigWindow, ConfigureNotifyEvent, ConfigureRequestEvent, ConfigureWindowAux,
    ConnectionExt as _, DestroyNotifyEvent, EventMask, ExposeEvent, PropertyNotifyEvent,
    UnmapNotifyEvent, Window,
};

use crate::wm::wm_api::Padding;
use crate::wm::WindowManager;

impl WindowManager {
    fn resync_app_key_if_fallback(&mut self, win: Window) -> bool {
        let is_fallback = self
            .clients
            .get(&win)
            .map(|mc| mc.app_key.starts_with("id:") || mc.app_key.starts_with("class:"))
            .unwrap_or(false);
        if !is_fallback {
            return false;
        }
        let Some(latest_key) = self.wm.prop_string(win, self.wm.atoms.nsde_app_key) else {
            return false;
        };
        if latest_key.is_empty() {
            return false;
        }
        let mut changed = false;
        if let Some(mc) = self.clients.get_mut(&win) {
            if mc.app_key != latest_key {
                mc.app_key = latest_key.clone();
                mc.exe_path = if latest_key.starts_with('/') {
                    latest_key
                } else {
                    String::new()
                };
                changed = true;
            }
        }
        if changed {
            self.apply_saved_rule_to_client(win);
        }
        changed
    }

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
            self.unmanage_window(e.window, false);
        }
    }

    pub(super) fn on_destroy_notify(&mut self, e: DestroyNotifyEvent) {
        if self.clients.contains_key(&e.window) {
            self.unmanage_window(e.window, true);
        }
    }

    pub(super) fn on_configure_request(&mut self, e: ConfigureRequestEvent) {
        if let Some(mc) = self.clients.get(&e.window) {
            let pad = if mc.fullscreen || mc.borderless {
                Padding::ZERO
            } else {
                mc.padding
            };
            let is_dialog = self.is_dialog_window(e.window);
            let rule_opt = if is_dialog {
                None
            } else {
                self.store.find_rule(&mc.app_key, &mc.class)
            };
            let lock_pos = rule_opt
                .map(|r| r.lock_position || (r.remember_geometry && r.x.is_some() && r.y.is_some()))
                .unwrap_or(false);
            let lock_size = rule_opt
                .map(|r| r.lock_size || (r.remember_geometry && r.w.is_some() && r.h.is_some()))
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

            if !is_dialog {
                r = self.clamp_rect_to_rules(e.window, r);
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

            if !mc.maximized && !mc.fullscreen && !self.pointer_grabbed && (!lock_pos || !lock_size) {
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
                let conn = self.wm.conn();
                let _ = conn.send_event(false, e.window, EventMask::STRUCTURE_NOTIFY, ev);
                let _ = conn.flush();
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
            let conn = self.wm.conn();
            let _ = conn.configure_window(e.window, &aux);
            let _ = conn.flush();
        }
    }

    pub(super) fn on_property_notify(&mut self, e: PropertyNotifyEvent) {
        if e.atom == self.wm.atoms.net_wm_strut_partial || e.atom == self.wm.atoms.net_wm_strut {
            let new_wa = self.wm.compute_workarea();
            if new_wa != self.workarea {
                self.workarea = new_wa;
                self.wm.update_workarea(new_wa);
                self.lua_engine
                    .update_metrics(new_wa, (self.wm.screen_w, self.wm.screen_h));

                let all_ids: Vec<_> = self.clients.keys().copied().collect();
                for c in all_ids {
                    let Some(mc) = self.clients.get(&c) else {
                        continue;
                    };
                    if mc.fullscreen {
                        continue;
                    }
                    if mc.maximized {
                        self.apply_client_geometry(c, new_wa);
                    } else {
                        let mut r = mc.rect;
                        r.w = r.w.min(new_wa.w);
                        r.h = r.h.min(new_wa.h);
                        r.x = r
                            .x
                            .clamp(new_wa.x, (new_wa.x + new_wa.w - r.w).max(new_wa.x));
                        r.y = r
                            .y
                            .clamp(new_wa.y, (new_wa.y + new_wa.h - r.h).max(new_wa.y));
                        if r != mc.rect {
                            self.apply_client_geometry(c, r);
                        }
                    }
                }
                self.raise_docks();
            }
        } else if self.clients.contains_key(&e.window) && e.atom == self.wm.atoms.nsde_app_key {
            if let Some(new_key) = self.wm.prop_string(e.window, self.wm.atoms.nsde_app_key) {
                if !new_key.is_empty() {
                    let mut changed = false;
                    if let Some(mc) = self.clients.get_mut(&e.window) {
                        if mc.app_key != new_key {
                            mc.app_key = new_key.clone();
                            mc.exe_path = if new_key.starts_with('/') {
                                new_key
                            } else {
                                String::new()
                            };
                            changed = true;
                        }
                    }
                    if changed {
                        self.apply_saved_rule_to_client(e.window);
                    }
                }
            }
        } else if self.clients.contains_key(&e.window) && e.atom == self.wm.atoms.wm_class {
            let (_inst, new_class) = self.wm.prop_wm_class(e.window);
            if !new_class.is_empty() {
                let mut changed = false;
                if let Some(mc) = self.clients.get_mut(&e.window) {
                    if mc.class != new_class {
                        mc.class = new_class.clone();
                        if mc.app_key.starts_with("id:") || mc.app_key.starts_with("class:") {
                            mc.app_key = format!("class:{new_class}");
                        }
                        changed = true;
                    }
                }
                if !self.resync_app_key_if_fallback(e.window) && changed {
                    self.apply_saved_rule_to_client(e.window);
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
            self.resync_app_key_if_fallback(e.window);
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
