//! Жизненный цикл клиентского окна: фильтрация, захват существующих окон и unmanage.

mod finalize;
mod probe;
mod reparent;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt as _, EventMask, MapState, SetMode, Window,
};

use crate::wm::WindowManager;

impl WindowManager {
    pub fn should_manage(&self, win: Window) -> bool {
        if self.clients.contains_key(&win) || self.frame_to_client.contains_key(&win) {
            return false;
        }
        let override_redirect = self
            .wm
            .conn()
            .get_window_attributes(win)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|a| a.override_redirect)
            .unwrap_or(false);
        if override_redirect {
            return false;
        }

        let types = self.wm.prop_atoms(win, self.wm.atoms.net_wm_window_type);
        let ignored = [
            self.wm.atoms.net_wm_window_type_dock,
            self.wm.atoms.net_wm_window_type_desktop,
            self.wm.atoms.net_wm_window_type_popup_menu,
            self.wm.atoms.net_wm_window_type_dropdown_menu,
            self.wm.atoms.net_wm_window_type_tooltip,
            self.wm.atoms.net_wm_window_type_notification,
            self.wm.atoms.net_wm_window_type_splash,
        ];
        !types.iter().any(|t| ignored.contains(t))
    }

    pub fn manage_existing_windows(&mut self) {
        let children = self
            .wm
            .conn()
            .query_tree(self.wm.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|t| t.children)
            .unwrap_or_default();

        eprintln!(
            "[nswm][manage] scanning {} root children",
            children.len()
        );

        for win in children {
            let attr = self
                .wm
                .conn()
                .get_window_attributes(win)
                .ok()
                .and_then(|c| c.reply().ok());
            let Some(attr) = attr else {
                continue;
            };

            if attr.override_redirect || !self.should_manage(win) {
                continue;
            }

            let geom = self
                .wm
                .conn()
                .get_geometry(win)
                .ok()
                .and_then(|c| c.reply().ok());
            let (gw, gh) = geom
                .map(|g| (g.width as i32, g.height as i32))
                .unwrap_or((0, 0));

            if gw < 10 || gh < 10 {
                continue;
            }

            let wm_state = self.wm.prop_u32(win, self.wm.atoms.wm_state).unwrap_or(0);
            let is_client_win =
                attr.map_state == MapState::VIEWABLE || wm_state == 1 || wm_state == 3;
            if !is_client_win {
                continue;
            }

            let (_inst, class) = self.wm.prop_wm_class(win);
            let has_title = self
                .wm
                .prop_string(win, self.wm.atoms.net_wm_name)
                .or_else(|| self.wm.prop_string(win, self.wm.atoms.wm_name))
                .is_some();
            if class.is_empty() && !has_title {
                continue;
            }

            self.manage_window_inner(win, true);

            if wm_state == 3 {
                self.minimize_window(win);
            }
        }

        let top_visible = self
            .order
            .iter()
            .rev()
            .copied()
            .find(|id| self.clients.get(id).map(|c| !c.hidden).unwrap_or(false));

        if let Some(top_win) = top_visible {
            self.focus_window(top_win);
        } else {
            self.raise_docks();
            self.wm.update_client_list(&self.order);
            self.sync_lua_state();
        }
    }

    pub fn manage_window(&mut self, client: Window) {
        self.manage_window_inner(client, false);
    }

    pub(super) fn manage_window_inner(&mut self, client: Window, is_existing: bool) {
        if !self.should_manage(client) {
            return;
        }

        self.workarea = self.wm.compute_workarea();
        self.lua_engine
            .update_metrics(self.workarea, (self.wm.screen_w, self.wm.screen_h));

        let Some(spec) = self.probe_client(client, is_existing) else {
            return;
        };

        let Some((frame, ignore_unmap)) = self.reparent_into_frame(client, &spec) else {
            return;
        };

        self.finalize_managed_client(client, frame, ignore_unmap, spec);
    }

    pub fn unmanage_window(&mut self, client: Window, destroyed: bool) {
        let Some(mc) = self.clients.remove(&client) else {
            return;
        };

        let old_rect = mc.rect;
        self.frame_to_client.remove(&mc.frame_win);
        self.order.retain(|&w| w != client);

        self.wm.set_client_wm_state(client, 0);
        self.wm.update_client_list(&self.order);

        if mc.normal_rect.w >= 200 && mc.normal_rect.h >= 120 {
            self.store.update_geometry(
                &mc.app_key,
                mc.normal_rect.x,
                mc.normal_rect.y,
                mc.normal_rect.w,
                mc.normal_rect.h,
                mc.maximized,
            );
        }

        if !destroyed {
            let conn = self.wm.conn();
            let _ = conn.change_window_attributes(
                self.wm.root,
                &ChangeWindowAttributesAux::new().event_mask(
                    EventMask::SUBSTRUCTURE_REDIRECT
                        | EventMask::PROPERTY_CHANGE
                        | EventMask::STRUCTURE_NOTIFY,
                ),
            );
            let _ = conn.unmap_window(client);
            let _ = conn.reparent_window(
                client,
                self.wm.root,
                mc.rect.x as i16,
                mc.rect.y as i16,
            );
            let _ = conn.change_save_set(SetMode::DELETE, client);
            let _ = conn.change_window_attributes(
                self.wm.root,
                &ChangeWindowAttributesAux::new().event_mask(
                    EventMask::SUBSTRUCTURE_REDIRECT
                        | EventMask::SUBSTRUCTURE_NOTIFY
                        | EventMask::PROPERTY_CHANGE
                        | EventMask::STRUCTURE_NOTIFY,
                ),
            );
        }

        self.wm.destroy_frame_window(mc.frame_win, mc.frame_gc);

        {
            let conn = self.wm.conn();
            let _ = conn.clear_area(
                false,
                self.wm.root,
                old_rect.x.max(0) as i16,
                old_rect.y.max(0) as i16,
                old_rect.w.max(1) as u16,
                old_rect.h.max(1) as u16,
            );
        }

        if self.active == Some(client) {
            self.active = None;
            if let Some(&next) = self.order.last() {
                self.focus_window(next);
            } else {
                self.wm.update_active_window(x11rb::NONE);
            }
        }

        self.sync_lua_state();
        let _ = self.wm.conn().flush();
    }
}
