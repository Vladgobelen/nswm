//! Диспетчер событий X11 для оконного менеджера.

pub mod ewmh;
pub mod keyboard;
pub mod pointer;
pub mod window;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Allow, ConnectionExt as _};
use x11rb::protocol::Event;

use crate::wm::WindowManager;

impl WindowManager {
    pub fn handle_event(&mut self, ev: Event) {
        if self.active_popup.is_some() {
            if let Event::ButtonPress(e) = &ev {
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
                    let _ = self.x11_tk.ungrab_pointer();
                    {
                        let conn = self.wm.conn();
                        let _ = conn.allow_events(Allow::REPLAY_POINTER, e.time);
                        let _ = conn.flush();
                    }
                    self.flush_lua_commands();
                    return;
                }
            }

            let mut handled = false;
            let mut closed = false;
            if let Some(menu) = self.active_popup.as_mut() {
                if menu.handle_event(&ev, &self.theme) {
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
                return;
            }
        }

        if !self.dialogs.is_empty() {
            let mut matched_key = None;
            let mut outside_close_keys = Vec::new();
            match &ev {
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
                        }
                        dlg.close();
                    }
                }
                let _ = self.lua_engine.lua.gc_step();
            }

            if let Some(k) = matched_key {
                if let Event::ButtonPress(e) = &ev {
                    let conn = self.wm.conn();
                    let _ = conn.allow_events(Allow::ASYNC_POINTER, e.time);
                    let _ = conn.flush();
                }
                let mut should_remove = false;
                if let Some(dlg) = self.dialogs.get_mut(&k) {
                    dlg.handle_event(&ev, &self.theme);
                    if !dlg.is_open() {
                        should_remove = true;
                    }
                }
                if should_remove {
                    if let Some(mut dlg) = self.dialogs.remove(&k) {
                        if dlg.grabs_keyboard() {
                            self.keyboard_grabbed = false;
                        }
                        dlg.close();
                    }
                    let _ = self.lua_engine.lua.gc_step();
                }
                self.flush_lua_commands();
                return;
            }
        }

        match ev {
            Event::MapRequest(e) => {
                if self.should_manage(e.window) {
                    self.manage_window(e.window);
                } else {
                    let conn = self.wm.conn();
                    let _ = conn.map_window(e.window);
                    let _ = conn.flush();
                }
            }
            Event::UnmapNotify(e) => self.on_unmap_notify(e),
            Event::DestroyNotify(e) => self.on_destroy_notify(e),
            Event::ConfigureRequest(e) => self.on_configure_request(e),
            Event::PropertyNotify(e) => self.on_property_notify(e),
            Event::ClientMessage(e) => self.on_client_message(e),
            Event::Expose(e) => self.on_expose(e),
            Event::KeyPress(e) => self.on_key_press(e),
            Event::KeyRelease(e) => self.on_key_release(e),
            Event::ButtonPress(e) => self.on_button_press(e),
            Event::MotionNotify(e) => self.on_motion_notify(e),
            Event::LeaveNotify(e) => self.on_leave_notify(e),
            Event::ButtonRelease(e) => self.on_button_release(e),
            _ => {}
        }
    }
}
