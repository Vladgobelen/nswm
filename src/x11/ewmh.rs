//! Инициализация и обновление атомов EWMH (`_NET_*`).

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode, Window};
use x11rb::wrapper::ConnectionExt as _;

use nstk::geometry::Rect;

use super::X11Wm;

impl X11Wm {
    pub fn init_ewmh(&self, check_win: Window) -> Result<(), Box<dyn std::error::Error>> {
        let supported = [
            self.atoms.net_supported,
            self.atoms.net_supporting_wm_check,
            self.atoms.net_client_list,
            self.atoms.net_active_window,
            self.atoms.net_close_window,
            self.atoms.net_workarea,
            self.atoms.net_wm_name,
            self.atoms.net_wm_pid,
            self.atoms.net_wm_state,
            self.atoms.net_wm_state_hidden,
            self.atoms.net_wm_state_focused,
            self.atoms.net_wm_state_maximized_vert,
            self.atoms.net_wm_state_maximized_horz,
            self.atoms.net_wm_state_fullscreen,
            self.atoms.net_wm_state_above,
            self.atoms.net_wm_state_below,
            self.atoms.net_wm_state_skip_taskbar,
            self.atoms.net_wm_window_type,
            self.atoms.net_wm_window_type_normal,
            self.atoms.net_wm_window_type_dock,
            self.atoms.net_wm_window_type_desktop,
            self.atoms.net_wm_window_type_dialog,
            self.atoms.net_wm_window_type_utility,
        ];

        {
            let conn = self.conn();
            conn.change_property32(
                PropMode::REPLACE,
                self.root,
                self.atoms.net_supported,
                AtomEnum::ATOM,
                &supported,
            )?;

            for &w in &[self.root, check_win] {
                conn.change_property32(
                    PropMode::REPLACE,
                    w,
                    self.atoms.net_supporting_wm_check,
                    AtomEnum::WINDOW,
                    &[check_win],
                )?;
                conn.change_property8(
                    PropMode::REPLACE,
                    w,
                    self.atoms.net_wm_name,
                    self.atoms.utf8_string,
                    b"nswm",
                )?;
            }
        }

        self.update_client_list(&[]);
        self.update_active_window(x11rb::NONE);
        let wa = self.compute_workarea();
        self.update_workarea(wa);
        self.conn().flush()?;
        Ok(())
    }

    pub fn update_client_list(&self, clients: &[Window]) {
        let conn = self.conn();
        let _ = conn.change_property32(
            PropMode::REPLACE,
            self.root,
            self.atoms.net_client_list,
            AtomEnum::WINDOW,
            clients,
        );
        let _ = conn.flush();
    }

    pub fn update_active_window(&self, active: Window) {
        let conn = self.conn();
        let _ = conn.change_property32(
            PropMode::REPLACE,
            self.root,
            self.atoms.net_active_window,
            AtomEnum::WINDOW,
            &[active],
        );
        let _ = conn.flush();
    }

    pub fn compute_workarea(&self) -> Rect {
        let mut left = 0i32;
        let mut right = 0i32;
        let mut top = 0i32;
        let mut bottom = 0i32;

        let children = self
            .conn()
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|t| t.children)
            .unwrap_or_default();

        for win in children {
            let sp = self.prop_u32_vec(win, self.atoms.net_wm_strut_partial, 12);
            if sp.len() >= 4 {
                left = left.max(sp[0] as i32);
                right = right.max(sp[1] as i32);
                top = top.max(sp[2] as i32);
                bottom = bottom.max(sp[3] as i32);
                continue;
            }
            let s = self.prop_u32_vec(win, self.atoms.net_wm_strut, 4);
            if s.len() >= 4 {
                left = left.max(s[0] as i32);
                right = right.max(s[1] as i32);
                top = top.max(s[2] as i32);
                bottom = bottom.max(s[3] as i32);
            }
        }

        Rect::new(
            left,
            top,
            (self.screen_w - left - right).max(100),
            (self.screen_h - top - bottom).max(100),
        )
    }

    pub fn update_workarea(&self, wa: Rect) {
        let data = [
            wa.x.max(0) as u32,
            wa.y.max(0) as u32,
            wa.w.max(1) as u32,
            wa.h.max(1) as u32,
        ];
        let conn = self.conn();
        let _ = conn.change_property32(
            PropMode::REPLACE,
            self.root,
            self.atoms.net_workarea,
            AtomEnum::CARDINAL,
            &data,
        );
        let _ = conn.flush();
    }
}
