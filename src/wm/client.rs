//! Клиентское окно в WM: состояние, runtime-политика, полосный рендеринг рамки и сборка декораций из Lua.

use nstk::buffer::PixelBuffer;
use nstk::field::{Field, Invalidate, Theme};
use nstk::geometry::Rect;
use x11rb::protocol::xproto::{Gcontext, Window};

use crate::wm::wm_api::{Padding, WinSnapshot, WmHost};
use crate::x11::X11Wm;

#[derive(Debug, Clone, Copy, Default)]
pub struct WindowPolicy {
    pub min_w: Option<i32>,
    pub min_h: Option<i32>,
    pub max_w: Option<i32>,
    pub max_h: Option<i32>,
    pub lock_position: bool,
    pub lock_size: bool,
    pub focus_stealing_prevention: bool,
    pub focus_follows_mouse: bool,
}

pub struct ManagedClient {
    pub client: Window,
    pub frame_win: Window,
    pub frame_gc: Gcontext,
    pub frame_depth: u8,
    pub container: Field,
    pub app_key: String,
    pub class: String,
    pub exe_path: String,
    pub title: String,
    pub rect: Rect,
    pub normal_rect: Rect,
    pub padding: Padding,
    pub expand_by_padding: bool,
    pub policy: WindowPolicy,
    pub cursor_zones: Vec<(Rect, String)>,
    pub focused: bool,
    pub hidden: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub above: bool,
    pub below: bool,
    pub skip_taskbar: bool,
    pub borderless: bool,
    pub ignore_unmap: u32,
}

impl ManagedClient {
    pub fn snapshot(&self) -> WinSnapshot {
        WinSnapshot {
            id: self.client,
            app_key: self.app_key.clone(),
            title: self.title.clone(),
            class: self.class.clone(),
            exe_path: self.exe_path.clone(),
            x: self.rect.x,
            y: self.rect.y,
            w: self.rect.w,
            h: self.rect.h,
            focused: self.focused,
            hidden: self.hidden,
            maximized: self.maximized,
            fullscreen: self.fullscreen,
            above: self.above,
            below: self.below,
            skip_taskbar: self.skip_taskbar,
            borderless: self.borderless,
            padding: self.padding,
        }
    }

    pub fn render_frame(&mut self, wm: &X11Wm, theme: &Theme, scratch_buf: &mut PixelBuffer) {
        if self.fullscreen || self.borderless {
            self.container.clear_dirty();
            return;
        }

        let w = self.rect.w;
        let h = self.rect.h;
        if w <= 0 || h <= 0 {
            self.container.clear_dirty();
            return;
        }

        let hx0 = self.padding.left.clamp(0, w);
        let hy0 = self.padding.top.clamp(0, h);
        let hx1 = (w - self.padding.right).clamp(hx0, w);
        let hy1 = (h - self.padding.bottom).clamp(hy0, h);

        let mut render_band = |bx: i32, by: i32, bw: i32, bh: i32| {
            if bw <= 0 || bh <= 0 {
                return;
            }
            let uw = bw as u32;
            let uh = bh as u32;
            let needed = (uw * uh) as usize;
            scratch_buf.width = uw;
            scratch_buf.height = uh;
            if scratch_buf.data.len() < needed {
                scratch_buf.data.resize(needed, 0);
            } else {
                scratch_buf.data[..needed].fill(0);
            }

            self.container.draw_into(scratch_buf, -bx, -by, 1.0, theme);
            wm.present_band_buffer(
                self.frame_win,
                self.frame_gc,
                self.frame_depth,
                bx,
                by,
                uw,
                uh,
                scratch_buf,
            );
        };

        render_band(0, 0, w, hy0);
        render_band(0, hy1, w, h - hy1);
        render_band(0, hy0, hx0, hy1 - hy0);
        render_band(hx1, hy0, w - hx1, hy1 - hy0);

        wm.flush();
        self.container.clear_dirty();
    }

    pub fn rebuild_decorations(
        &mut self,
        wm: &X11Wm,
        lua: &WmHost,
        theme: &Theme,
        scratch_buf: &mut PixelBuffer,
    ) {
        self.container.clear_children();
        self.cursor_zones.clear();
        self.container.set_position(0, 0);
        self.container.set_size(self.rect.w, self.rect.h);
        if !self.fullscreen && !self.borderless {
            let snap = self.snapshot();
            self.cursor_zones = lua.build_window_decorations(&snap, &mut self.container);
        }
        self.container.layout(Rect::new(0, 0, self.rect.w, self.rect.h));
        self.container.invalidate(Invalidate::Recursive);
        self.render_frame(wm, theme, scratch_buf);
    }
}
