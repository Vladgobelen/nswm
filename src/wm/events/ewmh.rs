//! Обработка EWMH/ICCCM `ClientMessage` от клиентов и панели (без перезаписи правил в `windows.json`).

use x11rb::protocol::xproto::ClientMessageEvent;

use crate::wm::WindowManager;

impl WindowManager {
    pub(super) fn on_client_message(&mut self, e: ClientMessageEvent) {
        if e.type_ == self.wm.atoms.net_active_window {
            let data = e.data.as_data32();
            let source_indication = data[0];
            if source_indication != 2 {
                if let Some(mc) = self.clients.get(&e.window) {
                    let prevent = self
                        .store
                        .get(&mc.app_key)
                        .map(|r| r.focus_stealing_prevention)
                        .unwrap_or(false);
                    if prevent && self.active.is_some() && self.active != Some(e.window) {
                        return;
                    }
                }
            }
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

            let match_atom = |atom: u32| prop1 == atom || prop2 == atom;
            let resolve_next = |cur: bool| match action {
                0 => false,
                1 => true,
                _ => !cur,
            };

            if match_atom(self.wm.atoms.net_wm_state_fullscreen) {
                let cur = self
                    .clients
                    .get(&e.window)
                    .map(|c| c.fullscreen)
                    .unwrap_or(false);
                self.set_fullscreen(e.window, resolve_next(cur));
            }

            if match_atom(self.wm.atoms.net_wm_state_maximized_vert)
                || match_atom(self.wm.atoms.net_wm_state_maximized_horz)
            {
                let cur = self
                    .clients
                    .get(&e.window)
                    .map(|c| c.maximized)
                    .unwrap_or(false);
                self.set_maximized(e.window, resolve_next(cur));
            }

            if match_atom(self.wm.atoms.net_wm_state_above) {
                let cur = self
                    .clients
                    .get(&e.window)
                    .map(|c| c.above)
                    .unwrap_or(false);
                self.apply_runtime_above(e.window, resolve_next(cur));
            }

            if match_atom(self.wm.atoms.net_wm_state_below) {
                let cur = self
                    .clients
                    .get(&e.window)
                    .map(|c| c.below)
                    .unwrap_or(false);
                self.apply_runtime_below(e.window, resolve_next(cur));
            }

            if match_atom(self.wm.atoms.net_wm_state_skip_taskbar) {
                let cur = self
                    .clients
                    .get(&e.window)
                    .map(|c| c.skip_taskbar)
                    .unwrap_or(false);
                self.apply_runtime_skip_taskbar(e.window, resolve_next(cur));
            }
        }
    }
}
