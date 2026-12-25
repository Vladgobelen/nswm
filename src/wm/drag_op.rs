//! Нативное интерактивное перемещение и изменение размера окна с учётом правил блокировок и лимитов.

use nstk::geometry::Rect;
use x11rb::protocol::xproto::Window;

use super::WindowManager;

#[derive(Debug, Clone, Copy)]
pub enum DragKind {
    Move,
    Resize {
        left: bool,
        right: bool,
        top: bool,
        bottom: bool,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct WindowDragOp {
    pub client: Window,
    pub kind: DragKind,
    pub start_ptr: (i32, i32),
    pub start_rect: Rect,
}

impl WindowManager {
    pub fn begin_window_move(&mut self, client: Window) {
        let Some(mc) = self.clients.get(&client) else {
            return;
        };
        if mc.fullscreen || mc.maximized {
            return;
        }
        if self
            .store
            .get(&mc.app_key)
            .map(|r| r.lock_position)
            .unwrap_or(false)
        {
            return;
        }
        let start_rect = mc.rect;
        self.drag_op = Some(WindowDragOp {
            client,
            kind: DragKind::Move,
            start_ptr: self.last_ptr,
            start_rect,
        });
        self.grab_pointer("normal");
    }

    pub fn begin_window_resize(&mut self, client: Window, edges: &str) {
        let Some(mc) = self.clients.get(&client) else {
            return;
        };
        if mc.fullscreen || mc.maximized {
            return;
        }
        if self
            .store
            .get(&mc.app_key)
            .map(|r| r.lock_size)
            .unwrap_or(false)
        {
            return;
        }
        let left = edges.contains("left");
        let right = edges.contains("right");
        let top = edges.contains("top");
        let bottom = edges.contains("bottom");
        if !(left || right || top || bottom) {
            return;
        }

        let cursor = match (top, bottom, left, right) {
            (true, false, true, false) => "top_left",
            (true, false, false, true) => "top_right",
            (false, true, true, false) => "bottom_left",
            (false, true, false, true) => "bottom_right",
            (true, false, false, false) => "top",
            (false, true, false, false) => "bottom",
            (false, false, true, false) => "left",
            (false, false, false, true) => "right",
            _ => "normal",
        };

        let start_rect = mc.rect;
        self.drag_op = Some(WindowDragOp {
            client,
            kind: DragKind::Resize {
                left,
                right,
                top,
                bottom,
            },
            start_ptr: self.last_ptr,
            start_rect,
        });
        self.grab_pointer(cursor);
    }

    pub fn update_window_drag(&mut self, rx: i32, ry: i32) -> bool {
        let Some(op) = self.drag_op else {
            return false;
        };
        let dx = rx - op.start_ptr.0;
        let dy = ry - op.start_ptr.1;
        let sr = op.start_rect;

        let (min_w, min_h, max_w, max_h, lock_pos) = if let Some(mc) = self.clients.get(&op.client) {
            if let Some(r) = self.store.get(&mc.app_key) {
                (
                    r.min_w.unwrap_or(160).max(60),
                    r.min_h.unwrap_or(100).max(40),
                    r.max_w.unwrap_or(self.wm.screen_w * 4),
                    r.max_h.unwrap_or(self.wm.screen_h * 4),
                    r.lock_position,
                )
            } else {
                (160, 100, self.wm.screen_w * 4, self.wm.screen_h * 4, false)
            }
        } else {
            (160, 100, self.wm.screen_w * 4, self.wm.screen_h * 4, false)
        };

        let next = match op.kind {
            DragKind::Move => {
                if lock_pos {
                    sr
                } else {
                    Rect::new(sr.x + dx, sr.y + dy, sr.w, sr.h)
                }
            }
            DragKind::Resize {
                left,
                right,
                top,
                bottom,
            } => {
                let mut x = sr.x;
                let mut y = sr.y;
                let mut w = sr.w;
                let mut h = sr.h;

                if right {
                    w = (sr.w + dx).clamp(min_w, max_w.max(min_w));
                }
                if left {
                    if lock_pos {
                        w = (sr.w - dx).clamp(min_w, max_w.max(min_w));
                    } else {
                        let nw = (sr.w - dx).clamp(min_w, max_w.max(min_w));
                        x = sr.x + (sr.w - nw);
                        w = nw;
                    }
                }
                if bottom {
                    h = (sr.h + dy).clamp(min_h, max_h.max(min_h));
                }
                if top {
                    if lock_pos {
                        h = (sr.h - dy).clamp(min_h, max_h.max(min_h));
                    } else {
                        let nh = (sr.h - dy).clamp(min_h, max_h.max(min_h));
                        y = sr.y + (sr.h - nh);
                        h = nh;
                    }
                }
                Rect::new(x, y, w, h)
            }
        };

        self.apply_client_geometry(op.client, next);
        true
    }

    pub fn finish_window_drag(&mut self) -> bool {
        let Some(op) = self.drag_op.take() else {
            return false;
        };
        self.ungrab_pointer();
        if let Some(mc) = self.clients.get(&op.client) {
            self.store.update_geometry(
                &mc.app_key,
                mc.normal_rect.x,
                mc.normal_rect.y,
                mc.normal_rect.w,
                mc.normal_rect.h,
                mc.maximized,
            );
        }
        true
    }
}
