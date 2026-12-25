//! Обработка указателя: клики по декорациям, нативный drag/resize, курсоры, автофокус и граб Lua.

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Allow, ButtonPressEvent, ButtonReleaseEvent, ConnectionExt as _, EnterNotifyEvent,
    MotionNotifyEvent, Window,
};

use crate::wm::WindowManager;

impl WindowManager {
    fn client_at_point(&self, rx: i32, ry: i32) -> Option<Window> {
        for &id in self.order.iter().rev() {
            if let Some(mc) = self.clients.get(&id) {
                if !mc.hidden && mc.rect.contains(rx, ry) {
                    return Some(id);
                }
            }
        }
        None
    }

    pub(super) fn on_enter_notify(&mut self, e: EnterNotifyEvent) {
        if self.pointer_grabbed || self.drag_op.is_some() {
            return;
        }
        let Some(client) = self.resolve_client(e.event) else {
            return;
        };
        if self.active == Some(client) {
            return;
        }
        let Some(mc) = self.clients.get(&client) else {
            return;
        };
        if mc.hidden {
            return;
        }
        let ffm = self
            .store
            .get(&mc.app_key)
            .map(|r| r.focus_follows_mouse)
            .unwrap_or(false);
        if ffm {
            self.focus_window(client);
        }
    }

    pub(super) fn on_button_press(&mut self, e: ButtonPressEvent) {
        let rx = e.root_x as i32;
        let ry = e.root_y as i32;
        self.last_ptr = (rx, ry);
        self.lua_engine.update_cursor(rx, ry);

        let by_event = self.resolve_client(e.event);
        let by_child = if e.child != x11rb::NONE {
            self.resolve_client(e.child)
        } else {
            None
        };
        let by_pt = self.client_at_point(rx, ry);
        let resolved = by_child.or(by_event).or(by_pt);

        let Some(client) = resolved else {
            {
                let conn = self.wm.conn();
                let _ = conn.allow_events(Allow::REPLAY_POINTER, e.time);
                let _ = conn.flush();
            }
            self.wm.update_active_window(self.active.unwrap_or(x11rb::NONE));
            return;
        };

        let was_active = self.active == Some(client);

        let (in_padding, lx, ly) = if let Some(mc) = self.clients.get(&client) {
            let lx = rx - mc.rect.x;
            let ly = ry - mc.rect.y;
            let p = mc.padding;
            let inside_client = !mc.fullscreen
                && !mc.borderless
                && lx >= p.left
                && lx < mc.rect.w - p.right
                && ly >= p.top
                && ly < mc.rect.h - p.bottom;
            (!mc.fullscreen && !mc.borderless && !inside_client, lx, ly)
        } else {
            (false, 0, 0)
        };

        if !was_active {
            self.focus_window(client);
        } else {
            self.wm.update_active_window(client);
        }

        {
            let mode = if !was_active && !in_padding {
                Allow::REPLAY_POINTER
            } else {
                Allow::ASYNC_POINTER
            };
            let conn = self.wm.conn();
            let _ = conn.allow_events(mode, e.time);
            let _ = conn.flush();
        }

        if !in_padding {
            return;
        }

        if e.detail == 1 || e.detail == 3 {
            if let Some(mc) = self.clients.get_mut(&client) {
                let _ = mc.container.handle_press(lx, ly, e.detail);
                let _ = mc.container.handle_click(lx, ly, e.detail);
                if mc.container.is_dirty() {
                    mc.render_frame(&self.wm, &self.theme, &mut self.scratch_buf);
                }
            }
            self.flush_lua_commands();
        }
    }

    pub(super) fn on_motion_notify(&mut self, e: MotionNotifyEvent) {
        let rx = e.root_x as i32;
        let ry = e.root_y as i32;
        self.last_ptr = (rx, ry);
        self.lua_engine.update_cursor(rx, ry);

        if self.drag_op.is_some() {
            if self.last_motion.elapsed() < Duration::from_millis(8) {
                return;
            }
            self.last_motion = Instant::now();
            self.update_window_drag(rx, ry);
            return;
        }

        if self.pointer_grabbed {
            if self.last_motion.elapsed() < Duration::from_millis(16) {
                return;
            }
            self.last_motion = Instant::now();
            self.lua_engine.on_pointer_motion(rx, ry);
            self.flush_lua_commands();
            return;
        }

        if let Some(&client) = self.frame_to_client.get(&e.event) {
            let mut target_cursor = self.wm.cursors.normal;
            let mut fid = x11rb::NONE;

            let lock_size = self
                .clients
                .get(&client)
                .and_then(|mc| self.store.get(&mc.app_key))
                .map(|r| r.lock_size)
                .unwrap_or(false);

            if let Some(mc) = self.clients.get_mut(&client) {
                let lx = e.event_x as i32;
                let ly = e.event_y as i32;
                fid = mc.frame_win;

                if !lock_size {
                    for (zone, cname) in mc.cursor_zones.iter().rev() {
                        if zone.contains(lx, ly) {
                            target_cursor = self.wm.cursors.by_name(cname);
                            break;
                        }
                    }
                }

                if mc.container.handle_hover(lx, ly) {
                    mc.render_frame(&self.wm, &self.theme, &mut self.scratch_buf);
                }
            }

            if fid != x11rb::NONE {
                self.wm.set_frame_cursor(fid, target_cursor);
                let _ = self.wm.conn().flush();
            }
        }
    }

    pub(super) fn on_button_release(&mut self, e: ButtonReleaseEvent) {
        let rx = e.root_x as i32;
        let ry = e.root_y as i32;
        self.last_ptr = (rx, ry);
        self.lua_engine.update_cursor(rx, ry);

        if self.drag_op.is_some() {
            self.update_window_drag(rx, ry);
            self.finish_window_drag();
            return;
        }

        if self.pointer_grabbed {
            self.lua_engine.on_pointer_motion(rx, ry);
            self.lua_engine.on_pointer_release(rx, ry, e.detail);
            self.flush_lua_commands();
            self.ungrab_pointer();
            return;
        }

        if let Some(&client) = self.frame_to_client.get(&e.event) {
            if let Some(mc) = self.clients.get_mut(&client) {
                mc.container
                    .handle_release(e.detail, rx, ry, Some(&self.theme));
                if mc.container.is_dirty() {
                    mc.render_frame(&self.wm, &self.theme, &mut self.scratch_buf);
                }
            }
        }
    }

    pub(super) fn on_leave_notify(&mut self, e: x11rb::protocol::xproto::LeaveNotifyEvent) {
        if self.pointer_grabbed {
            return;
        }
        if let Some(&client) = self.frame_to_client.get(&e.event) {
            if let Some(mc) = self.clients.get_mut(&client) {
                let fid = mc.frame_win;
                self.wm.set_frame_cursor(fid, self.wm.cursors.normal);
                if mc.container.handle_hover(-1, -1) {
                    mc.render_frame(&self.wm, &self.theme, &mut self.scratch_buf);
                }
                let _ = self.wm.conn().flush();
            }
        }
    }
}
