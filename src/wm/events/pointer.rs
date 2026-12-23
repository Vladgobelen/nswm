//! Обработка указателя: клики по декорациям, курсоры и маршрутизация граба в Lua.

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Allow, ButtonPressEvent, ButtonReleaseEvent, ConnectionExt as _, MotionNotifyEvent,
};

use crate::wm::WindowManager;

impl WindowManager {
    pub(super) fn on_button_press(&mut self, e: ButtonPressEvent) {
        let rx = e.root_x as i32;
        let ry = e.root_y as i32;
        self.lua_engine.update_cursor(rx, ry);

        let hit_win = if e.event == self.wm.root && e.child != x11rb::NONE {
            e.child
        } else {
            e.event
        };

        let resolved = self.resolve_client(hit_win);
        eprintln!(
            "[wm-ptr] PRESS btn={} event=0x{:x} child=0x{:x} hit=0x{:x} resolved={:?} active={:?} grabbed={} root=({},{})",
            e.detail,
            e.event,
            e.child,
            hit_win,
            resolved.map(|w| format!("0x{:x}", w)),
            self.active.map(|w| format!("0x{:x}", w)),
            self.pointer_grabbed,
            rx,
            ry,
        );

        let Some(client) = resolved else {
            let _ = self.wm.conn.allow_events(Allow::REPLAY_POINTER, x11rb::CURRENT_TIME);
            let _ = self.wm.conn.flush();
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
            let mode = if in_padding {
                Allow::ASYNC_POINTER
            } else {
                Allow::REPLAY_POINTER
            };
            eprintln!(
                "[wm-ptr]   focusing 0x{:x} in_padding={} allow_events={:?}",
                client, in_padding, mode
            );
            let _ = self.wm.conn.allow_events(mode, x11rb::CURRENT_TIME);
            let _ = self.wm.conn.flush();
            self.focus_window(client);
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
        self.lua_engine.update_cursor(rx, ry);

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

            if let Some(mc) = self.clients.get_mut(&client) {
                let lx = e.event_x as i32;
                let ly = e.event_y as i32;
                fid = mc.frame_win;

                for (zone, cname) in mc.cursor_zones.iter().rev() {
                    if zone.contains(lx, ly) {
                        target_cursor = match cname.as_str() {
                            "left" => self.wm.cursors.left,
                            "right" => self.wm.cursors.right,
                            "top" => self.wm.cursors.top,
                            "bottom" => self.wm.cursors.bottom,
                            "top_left" => self.wm.cursors.top_left,
                            "top_right" => self.wm.cursors.top_right,
                            "bottom_left" => self.wm.cursors.bottom_left,
                            "bottom_right" => self.wm.cursors.bottom_right,
                            _ => self.wm.cursors.normal,
                        };
                        break;
                    }
                }

                if mc.container.handle_hover(lx, ly) {
                    mc.render_frame(&self.wm, &self.theme, &mut self.scratch_buf);
                }
            }

            if fid != x11rb::NONE {
                self.wm.set_frame_cursor(fid, target_cursor);
                let _ = self.wm.conn.flush();
            }
        }
    }

    pub(super) fn on_button_release(&mut self, e: ButtonReleaseEvent) {
        let rx = e.root_x as i32;
        let ry = e.root_y as i32;
        self.lua_engine.update_cursor(rx, ry);

        if self.pointer_grabbed {
            eprintln!(
                "[wm-ptr] RELEASE while grabbed btn={} root=({},{})",
                e.detail, rx, ry
            );
            self.lua_engine.on_pointer_motion(rx, ry);
            self.lua_engine.on_pointer_release(rx, ry, e.detail);
            self.flush_lua_commands();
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
}

impl WindowManager {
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
                let _ = self.wm.conn.flush();
            }
        }
    }
}
