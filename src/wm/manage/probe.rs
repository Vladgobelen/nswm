//! Сбор свойств клиента, чтение правил из `WindowStore` и расчёт начальной геометрии.

use nstk::geometry::Rect;
use x11rb::protocol::xproto::{ConnectionExt as _, Window};

use crate::proc;
use crate::wm::WindowManager;

pub(super) struct ClientSpec {
    pub app_key: String,
    pub class: String,
    pub exe_path: String,
    pub title: String,
    pub frame_rect: Rect,
    pub expand_by_padding: bool,
    pub start_fs: bool,
    pub start_max: bool,
    pub start_borderless: bool,
    pub start_above: bool,
}

impl WindowManager {
    pub(super) fn probe_client(&self, client: Window, _is_existing: bool) -> Option<ClientSpec> {
        let Some(geom) = self
            .wm
            .conn
            .get_geometry(client)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            eprintln!("[nswm][manage] get_geometry failed for win=0x{:x}", client);
            return None;
        };

        let pid = self.wm.prop_u32(client, self.wm.atoms.net_wm_pid);
        let (exe_path, _) = match pid {
            Some(p) => proc::resolve_exe(p),
            None => (String::new(), proc::BinaryKind::Unknown),
        };
        let (_inst, class) = self.wm.prop_wm_class(client);
        let app_key = if !exe_path.is_empty() {
            exe_path.clone()
        } else if !class.is_empty() {
            format!("class:{class}")
        } else {
            format!("id:{client}")
        };

        let title = self
            .wm
            .prop_string(client, self.wm.atoms.net_wm_name)
            .or_else(|| self.wm.prop_string(client, self.wm.atoms.wm_name))
            .unwrap_or_else(|| {
                if class.is_empty() {
                    "Window".into()
                } else {
                    class.clone()
                }
            });

        let types = self.wm.prop_atoms(client, self.wm.atoms.net_wm_window_type);
        let is_dialog = types.contains(&self.wm.atoms.net_wm_window_type_dialog)
            || types.contains(&self.wm.atoms.net_wm_window_type_utility);

        let states = self.wm.prop_atoms(client, self.wm.atoms.net_wm_state);
        let start_fs = states.contains(&self.wm.atoms.net_wm_state_fullscreen);

        let saved = self.store.get(&app_key).cloned();
        let start_max = !start_fs
            && !is_dialog
            && saved.as_ref().map(|r| r.maximized).unwrap_or(false);
        let start_borderless = saved.as_ref().map(|r| r.borderless).unwrap_or(false);
        let start_above = states.contains(&self.wm.atoms.net_wm_state_above)
            || saved.as_ref().map(|r| r.above).unwrap_or(false);

        let mut fw = (geom.width as i32).max(200);
        let mut fh = (geom.height as i32).max(120);
        let mut has_saved_size = false;

        if let Some(ref r) = saved {
            if r.remember_geometry {
                if let (Some(sw), Some(sh)) = (r.w, r.h) {
                    if sw >= 200 && sh >= 120 {
                        fw = sw;
                        fh = sh;
                        has_saved_size = true;
                    }
                }
            }
        }

        let expand_by_padding = !start_borderless && !has_saved_size;

        let (mut fx, mut fy) = if let Some(ref r) = saved {
            if r.remember_geometry {
                if let (Some(sx), Some(sy)) = (r.x, r.y) {
                    (sx, sy)
                } else if geom.x != 0 || geom.y != 0 {
                    (geom.x as i32, geom.y as i32)
                } else {
                    (
                        self.workarea.x + (self.workarea.w - fw).max(0) / 2,
                        self.workarea.y + (self.workarea.h - fh).max(0) / 2,
                    )
                }
            } else if geom.x != 0 || geom.y != 0 {
                (geom.x as i32, geom.y as i32)
            } else {
                (
                    self.workarea.x + (self.workarea.w - fw).max(0) / 2,
                    self.workarea.y + (self.workarea.h - fh).max(0) / 2,
                )
            }
        } else if geom.x != 0 || geom.y != 0 {
            (geom.x as i32, geom.y as i32)
        } else {
            (
                self.workarea.x + (self.workarea.w - fw).max(0) / 2,
                self.workarea.y + (self.workarea.h - fh).max(0) / 2,
            )
        };

        fx = fx.clamp(
            self.workarea.x,
            (self.workarea.x + self.workarea.w - fw).max(self.workarea.x),
        );
        fy = fy.clamp(
            self.workarea.y,
            (self.workarea.y + self.workarea.h - fh).max(self.workarea.y),
        );

        eprintln!(
            "[nswm][manage] win=0x{:x} class='{}' app_key='{}' geom=({},{},{}x{}) -> frame=({},{},{}x{}) saved={:?}",
            client, class, app_key, geom.x, geom.y, geom.width, geom.height, fx, fy, fw, fh, saved
        );

        Some(ClientSpec {
            app_key,
            class,
            exe_path,
            title,
            frame_rect: Rect::new(fx, fy, fw, fh),
            expand_by_padding,
            start_fs,
            start_max,
            start_borderless,
            start_above,
        })
    }
}
