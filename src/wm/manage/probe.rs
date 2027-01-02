//! Чтение сырых X11-свойств клиента без прикладной логики позиционирования.

use nstk::geometry::Rect;
use x11rb::protocol::xproto::{ConnectionExt as _, Window};

use crate::wm::WindowManager;

pub(super) struct ClientSpec {
    pub app_key: String,
    pub class: String,
    pub exe_path: String,
    pub title: String,
    pub raw_rect: Rect,
    pub start_fs: bool,
    pub start_skip_taskbar: bool,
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

        let states = self.wm.prop_atoms(client, self.wm.atoms.net_wm_state);
        let start_fs = states.contains(&self.wm.atoms.net_wm_state_fullscreen);
        let start_skip_taskbar = states.contains(&self.wm.atoms.net_wm_state_skip_taskbar);

        let raw_rect = Rect::new(
            geom.x as i32,
            geom.y as i32,
            (geom.width as i32).max(1),
            (geom.height as i32).max(1),
        );

        Some(ClientSpec {
            app_key,
            class,
            exe_path,
            title,
            raw_rect,
            start_fs,
            start_skip_taskbar,
        })
    }
}
