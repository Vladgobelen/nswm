//! Маршрутизация X11-событий в открытые контекстные меню и диалоги `nswm`.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Allow, ConnectionExt as _};
use x11rb::protocol::Event;

use crate::wm::WindowManager;

impl WindowManager {
    pub(super) fn handle_overlay_event(&mut self, ev: &Event) -> bool {
        if self.active_popup.is_some() {
            if let Event::ButtonPress(e) = ev {
                let rx = e.root_x as i32;
                let ry = e.root_y as i32;
                let inside = self
                    .active_popup
                    .as_ref()
                    .map(|m| m.contains(rx, ry))
                    .unwrap_or(false);
                if !inside {
                    if let Some(mut m) = self.active_popup.take() {
                        m.close();
                    }
                    self.clear_popup_keys();
                    let _ = self.x11_tk.ungrab_pointer();
                    {
                        let conn = self.wm.conn();
                        let _ = conn.allow_events(Allow::REPLAY_POINTER, e.time);
                        let _ = conn.flush();
                    }
                    self.flush_lua_commands();
                    self.lua_engine.gc_step();
                    return true;
                }
            }

            let mut handled = false;
            let mut closed = false;
            if let Some(menu) = self.active_popup.as_mut() {
                if menu.handle_event(ev, &self.theme) {
                    handled = true;
                    closed = !menu.is_open();
                }
            }
            if handled {
                if closed {
                    self.active_popup = None;
                    let _ = self.x11_tk.ungrab_pointer();
                    {
                        let conn = self.wm.conn();
                        let _ = conn.allow_events(Allow::ASYNC_POINTER, x11rb::CURRENT_TIME);
                        let _ = conn.flush();
                    }
                }
                self.flush_lua_commands();
                if closed {
                    self.clear_popup_keys();
                    self.lua_engine.gc_step();
                }
                return true;
            }
        }

        if !self.dialogs.is_empty() {
            if self.keyboard_grabbed
                && matches!(ev, Event::KeyPress(_) | Event::KeyRelease(_))
            {
                return false;
            }

            let mut matched_key = None;
            let mut outside_close_keys = Vec::new();
            match ev {
                Event::ButtonPress(e) => {
                    let (ax, ay) = (e.root_x as i32, e.root_y as i32);
                    for (k, dlg) in &self.dialogs {
                        if dlg.window_id() == Some(e.event) || dlg.contains(ax, ay) {
                            matched_key = Some(k.clone());
                            break;
                        }
                    }
                    if matched_key.is_none() {
                        for (k, dlg) in &self.dialogs {
                            if dlg.closes_on_outside_click() {
                                outside_close_keys.push(k.clone());
                            }
                        }
                    }
                }
                Event::ButtonRelease(e) => {
                    let (ax, ay) = (e.root_x as i32, e.root_y as i32);
                    for (k, dlg) in &self.dialogs {
                        if dlg.window_id() == Some(e.event) || dlg.contains(ax, ay) {
                            matched_key = Some(k.clone());
                            break;
                        }
                    }
                }
                Event::MotionNotify(e) => {
                    let (ax, ay) = (e.root_x as i32, e.root_y as i32);
                    for (k, dlg) in &self.dialogs {
                        if dlg.window_id() == Some(e.event) || dlg.contains(ax, ay) {
                            matched_key = Some(k.clone());
                            break;
                        }
                    }
                }
                Event::KeyPress(_) | Event::KeyRelease(_) => {
                    matched_key = self.dialogs.keys().next().cloned();
                }
                Event::Expose(e) => {
                    for (k, dlg) in &self.dialogs {
                        if dlg.window_id() == Some(e.window) {
                            matched_key = Some(k.clone());
                            break;
                        }
                    }
                }
                Event::LeaveNotify(e) => {
                    for (k, dlg) in &self.dialogs {
                        if dlg.window_id() == Some(e.event) {
                            matched_key = Some(k.clone());
                            break;
                        }
                    }
                }
                _ => {}
            }

            if !outside_close_keys.is_empty() {
                for k in outside_close_keys {
                    if let Some(mut dlg) = self.dialogs.remove(&k) {
                        if dlg.grabs_keyboard() {
                            self.keyboard_grabbed = false;
                            let _ = self.x11_tk.ungrab_keyboard();
                        }
                        dlg.close();
                    }
                }
                self.lua_engine.gc_step();
            }

            if let Some(k) = matched_key {
                if let Event::ButtonPress(e) = ev {
                    let conn = self.wm.conn();
                    let _ = conn.allow_events(Allow::ASYNC_POINTER, e.time);
                    let _ = conn.flush();
                }
                let mut should_remove = false;
                if let Some(dlg) = self.dialogs.get_mut(&k) {
                    dlg.handle_event(ev, &self.theme);
                    dlg.render_if_dirty(&self.theme);
                    if !dlg.is_open() {
                        should_remove = true;
                    }
                }
                if should_remove {
                    if let Some(mut dlg) = self.dialogs.remove(&k) {
                        if dlg.grabs_keyboard() {
                            self.keyboard_grabbed = false;
                            let _ = self.x11_tk.ungrab_keyboard();
                        }
                        dlg.close();
                    }
                    self.lua_engine.gc_step();
                }
                self.flush_lua_commands();
                return true;
            }
        }

        false
    }
}
