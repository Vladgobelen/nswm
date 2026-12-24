//! Обработка указателя: клики по декорациям, курсоры и маршрутизация граба в Lua.

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Allow, ButtonPressEvent, ButtonReleaseEvent, ConnectionExt as _, MotionNotifyEvent, Window,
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

    pub(super) fn on_button_press(&mut self, e: ButtonPressEvent) {
        let rx = e.root_x as i32;
        let ry = e.root_y as i32;
        self.lua_engine.update_cursor(rx, ry);

        let hit_win = if e.event == self.wm.root && e.child != x11rb::NONE {
            e.child
        } else {
            e.event
        };

        let by_event = self.resolve_client(e.event);
        let by_child = if e.child != x11rb::NONE {
            self.resolve_client(e.child)
        } else {
            None
        };
        let by_pt = self.client_at_point(rx, ry);
        let resolved = by_child.or(by_event).or(by_pt);

        eprintln!(
            "[MPV-MULTI-TRACE:PRESS] time={} btn={} root=({},{}) e.event=0x{:x} e.child=0x{:x} hit_win=0x{:x} | by_event={:?} by_child={:?} by_pt={:?} -> resolved={:?} | active={:?}",
            e.time,
            e.detail,
            rx,
            ry,
            e.event,
            e.child,
            hit_win,
            by_event.map(|w| format!("0x{:x}", w)),
            by_child.map(|w| format!("0x{:x}", w)),
            by_pt.map(|w| format!("0x{:x}", w)),
            resolved.map(|w| format!("0x{:x}", w)),
            self.active.map(|w| format!("0x{:x}", w)),
        );

        for (idx, &wid) in self.order.iter().enumerate() {
            if let Some(c) = self.clients.get(&wid) {
                eprintln!(
                    "[MPV-MULTI-TRACE:STACK]   order[{}] win=0x{:x} frame=0x{:x} class='{}' rect=({},{},{}x{}) focused={} above={} borderless={} hidden={}",
                    idx,
                    wid,
                    c.frame_win,
                    c.class,
                    c.rect.x,
                    c.rect.y,
                    c.rect.w,
                    c.rect.h,
                    c.focused,
                    c.above,
                    c.borderless,
                    c.hidden
                );
            }
        }

        let Some(client) = resolved else {
            eprintln!("[MPV-MULTI-TRACE:PRESS] resolved=None -> Allow::REPLAY_POINTER");
            let _ = self.wm.conn.allow_events(Allow::REPLAY_POINTER, e.time);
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
            eprintln!(
                "[MPV-MULTI-TRACE:PRESS] switching focus {:?} -> 0x{:x} (in_padding={})",
                self.active.map(|w| format!("0x{:x}", w)),
                client,
                in_padding
            );
            self.focus_window(client);
            let mode = if in_padding {
                Allow::ASYNC_POINTER
            } else {
                Allow::REPLAY_POINTER
            };
            eprintln!(
                "[MPV-MULTI-TRACE:PRESS] allow_events({:?}, time={})",
                mode, e.time
            );
            let _ = self.wm.conn.allow_events(mode, e.time);
            let _ = self.wm.conn.flush();
        } else {
            eprintln!(
                "[MPV-MULTI-TRACE:PRESS] already active 0x{:x} -> Allow::ASYNC_POINTER",
                client
            );
            let _ = self.wm.conn.allow_events(Allow::ASYNC_POINTER, e.time);
            let _ = self.wm.conn.flush();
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
                let _ = self.wm.conn.flush();
            }
        }
    }
}
