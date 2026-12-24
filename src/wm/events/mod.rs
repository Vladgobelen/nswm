//! Диспетчер событий X11 для оконного менеджера.

pub mod keyboard;
pub mod pointer;
pub mod window;

use nstk::field::Invalidate;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Allow, ConnectionExt as _};
use x11rb::protocol::Event;

use crate::wm::WindowManager;

impl WindowManager {
    pub fn handle_event(&mut self, ev: Event) {
        // 1. Всплывающее меню (PopupMenu)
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
                    let _ = self.wm.conn.allow_events(Allow::REPLAY_POINTER, x11rb::CURRENT_TIME);
                    let _ = self.wm.conn.flush();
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
                    let _ = self.wm.conn.allow_events(Allow::ASYNC_POINTER, x11rb::CURRENT_TIME);
                    let _ = self.wm.conn.flush();
                }
                self.flush_lua_commands();
                return;
            }
        }

        // 2. Диалоговые окна виджетов (например, Настройки окна)
        if !self.dialogs.is_empty() {
            let ev_win = match &ev {
                Event::ButtonPress(e) => Some(e.event),
                Event::ButtonRelease(e) => Some(e.event),
                Event::MotionNotify(e) => Some(e.event),
                Event::Expose(e) => Some(e.window),
                _ => None,
            };
            if let Some(w) = ev_win {
                let mut matched_key = None;
                for (k, dlg) in &self.dialogs {
                    if dlg.window_id() == Some(w) {
                        matched_key = Some(k.clone());
                        break;
                    }
                }
                if let Some(k) = matched_key {
                    if let Event::ButtonPress(_) = &ev {
                        let _ = self.wm.conn.allow_events(Allow::ASYNC_POINTER, x11rb::CURRENT_TIME);
                        let _ = self.wm.conn.flush();
                    }
                    if let Some(dlg) = self.dialogs.get_mut(&k) {
                        match &ev {
                            Event::ButtonPress(e) => {
                                let (ax, ay) = (e.root_x as i32, e.root_y as i32);
                                let (lx, ly) = (ax - dlg.x, ay - dlg.y);
                                let _ = dlg.handle_press(lx, ly, e.detail);
                                let _ = dlg.handle_click(lx, ly, e.detail);
                            }
                            Event::MotionNotify(e) => {
                                let (ax, ay) = (e.root_x as i32, e.root_y as i32);
                                let (lx, ly) = (ax - dlg.x, ay - dlg.y);
                                let _ = dlg.handle_hover(lx, ly);
                            }
                            Event::ButtonRelease(e) => {
                                let (ax, ay) = (e.root_x as i32, e.root_y as i32);
                                dlg.handle_release(e.detail, ax, ay, Some(&self.theme));
                            }
                            Event::Expose(_) => {
                                dlg.invalidate(Invalidate::Recursive);
                            }
                            _ => {}
                        }
                        if dlg.is_dirty() {
                            dlg.render(&self.theme);
                            dlg.clear_dirty();
                        }
                    }
                    self.flush_lua_commands();
                    return;
                }
            }
        }

        // 3. Основные события WM
        match ev {
            Event::MapRequest(e) => {
                if self.should_manage(e.window) {
                    self.manage_window(e.window);
                } else {
                    let _ = self.wm.conn.map_window(e.window);
                    let _ = self.wm.conn.flush();
                }
            }
            Event::UnmapNotify(e) => self.on_unmap_notify(e),
            Event::DestroyNotify(e) => self.on_destroy_notify(e),
            Event::ConfigureRequest(e) => self.on_configure_request(e),
            Event::PropertyNotify(e) => self.on_property_notify(e),
            Event::ClientMessage(e) => self.on_client_message(e),
            Event::Expose(e) => self.on_expose(e),
            Event::KeyPress(e) => self.on_key_press(e),
            Event::ButtonPress(e) => self.on_button_press(e),
            Event::MotionNotify(e) => self.on_motion_notify(e),
            Event::LeaveNotify(e) => self.on_leave_notify(e),
            Event::ButtonRelease(e) => self.on_button_release(e),
            _ => {}
        }
    }
}
