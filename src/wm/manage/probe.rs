//! Сбор свойств клиента, чтение правил из `WindowStore` и расчёт начальной геометрии.

use nstk::geometry::Rect;
use x11rb::protocol::xproto::{ConnectionExt as _, Window};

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
    pub start_below: bool,
    pub start_skip_taskbar: bool,
    pub no_focus_on_open: bool,
}

fn resolve_exe_by_pid(pid: u32) -> Option<String> {
    if let Ok(env_bytes) = std::fs::read(format!("/proc/{pid}/environ")) {
        for entry in env_bytes.split(|&b| b == 0) {
            if let Some(val) = entry.strip_prefix(b"APPIMAGE=") {
                let s = String::from_utf8_lossy(val).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
    }
    let link = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let path_str = link.to_string_lossy().to_string();
    if path_str.is_empty() {
        return None;
    }
    let base = path_str.rsplit('/').next().unwrap_or("");
    if matches!(
        base,
        "wine" | "wine64" | "wine-preloader" | "wine64-preloader" | "bwrap"
    ) || path_str.starts_with("/tmp/.mount_")
    {
        return None;
    }
    Some(path_str)
}

impl WindowManager {
    pub fn is_dialog_window(&self, client: Window) -> bool {
        let types = self.wm.prop_atoms(client, self.wm.atoms.net_wm_window_type);
        if types.contains(&self.wm.atoms.net_wm_window_type_dialog) {
            return true;
        }
        if types.contains(&self.wm.atoms.net_wm_window_type_normal) {
            return false;
        }
        types.contains(&self.wm.atoms.net_wm_window_type_utility)
    }

    pub(super) fn probe_client(&self, client: Window, _is_existing: bool) -> Option<ClientSpec> {
        let geom = self
            .wm
            .conn()
            .get_geometry(client)
            .ok()
            .and_then(|c| c.reply().ok())?;

        let (_inst, class) = self.wm.prop_wm_class(client);
        let bridge_key = self.wm.prop_string(client, self.wm.atoms.nsde_app_key);
        let pid_exe = self
            .wm
            .prop_u32(client, self.wm.atoms.net_wm_pid)
            .and_then(resolve_exe_by_pid);

        let app_key = match bridge_key {
            Some(k) if !k.is_empty() => k,
            _ => match pid_exe {
                Some(exe) => exe,
                None if !class.is_empty() => format!("class:{class}"),
                None => format!("id:{client}"),
            },
        };

        let exe_path = if app_key.starts_with('/') {
            app_key.clone()
        } else {
            String::new()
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

        let is_dialog = self.is_dialog_window(client);
        let states = self.wm.prop_atoms(client, self.wm.atoms.net_wm_state);
        let saved = if is_dialog {
            None
        } else {
            self.store.find_rule(&app_key, &class).cloned()
        };

        let start_fs = states.contains(&self.wm.atoms.net_wm_state_fullscreen)
            || saved.as_ref().map(|r| r.fullscreen).unwrap_or(false);
        let start_max = !start_fs
            && !is_dialog
            && saved.as_ref().map(|r| r.maximized).unwrap_or(false);
        let start_borderless = saved.as_ref().map(|r| r.borderless).unwrap_or(false);
        let start_above = saved.as_ref().map(|r| r.above).unwrap_or(false);
        let start_below = !start_above && saved.as_ref().map(|r| r.below).unwrap_or(false);
        let start_skip_taskbar = states.contains(&self.wm.atoms.net_wm_state_skip_taskbar)
            || saved.as_ref().map(|r| r.skip_taskbar).unwrap_or(false);
        let no_focus_on_open = saved.as_ref().map(|r| r.no_focus_on_open).unwrap_or(false);

        let mut fw = (geom.width as i32).max(160);
        let mut fh = (geom.height as i32).max(90);
        let mut has_saved_size = false;

        if let Some(ref r) = saved {
            if r.remember_geometry || r.lock_size {
                if let (Some(sw), Some(sh)) = (r.w, r.h) {
                    if sw >= 100 && sh >= 80 {
                        fw = sw;
                        fh = sh;
                        has_saved_size = true;
                    }
                }
            }
            if let Some(mw) = r.min_w {
                fw = fw.max(mw);
            }
            if let Some(mh) = r.min_h {
                fh = fh.max(mh);
            }
            if let Some(xw) = r.max_w {
                fw = fw.min(xw);
            }
            if let Some(xh) = r.max_h {
                fh = fh.min(xh);
            }
        }

        let expand_by_padding = !start_borderless && !has_saved_size;

        let mut has_saved_pos = false;
        let (mut fx, mut fy) = if let Some(ref r) = saved {
            if r.remember_geometry || r.lock_position {
                if let (Some(sx), Some(sy)) = (r.x, r.y) {
                    has_saved_pos = true;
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

        if !has_saved_pos {
            fx = fx.clamp(
                self.workarea.x,
                (self.workarea.x + self.workarea.w - fw).max(self.workarea.x),
            );
            fy = fy.clamp(
                self.workarea.y,
                (self.workarea.y + self.workarea.h - fh).max(self.workarea.y),
            );
        } else {
            fx = fx.clamp(0, (self.wm.screen_w - fw).max(0));
            fy = fy.clamp(0, (self.wm.screen_h - fh).max(0));
        }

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
            start_below,
            start_skip_taskbar,
            no_focus_on_open,
        })
    }
}
