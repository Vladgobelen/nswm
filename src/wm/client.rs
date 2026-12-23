//! Клиентское окно в WM: состояние, рендеринг буфера рамки и сборка декораций из Lua.

use nstk::buffer::PixelBuffer;
use nstk::field::{Field, Invalidate, Theme};
use nstk::geometry::Rect;
use x11rb::protocol::xproto::{Gcontext, Window};

use crate::lua::{LuaWidgetEngine, Padding, WinSnapshot};
use crate::x11::X11Wm;

pub struct ManagedClient {
    pub client: Window,
    pub frame_win: Window,
    pub frame_gc: Gcontext,
    pub frame_depth: u8,
    pub frame_buf: PixelBuffer,
    pub container: Field,
    pub app_key: String,
    pub class: String,
    pub exe_path: String,
    pub title: String,
    pub rect: Rect,
    pub normal_rect: Rect,
    pub padding: Padding,
    pub cursor_zones: Vec<(Rect, String)>,
    pub focused: bool,
    pub hidden: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub above: bool,
    pub borderless: bool,
    pub ignore_unmap: u32,
}

impl ManagedClient {
    pub fn snapshot(&self) -> WinSnapshot {
        WinSnapshot {
            id: self.client,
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
            borderless: self.borderless,
            padding: self.padding,
        }
    }

    pub fn render_frame(&mut self, wm: &X11Wm, theme: &Theme) {
        let w = self.rect.w.max(1) as u32;
        let h = self.rect.h.max(1) as u32;
        if self.frame_buf.width != w || self.frame_buf.height != h {
            self.frame_buf = PixelBuffer::new(w, h);
        }

        let hole = if self.fullscreen || self.borderless {
            Some(Rect::new(0, 0, self.rect.w, self.rect.h))
        } else {
            let cw = (self.rect.w - self.padding.left - self.padding.right).max(0);
            let ch = (self.rect.h - self.padding.top - self.padding.bottom).max(0);
            Some(Rect::new(self.padding.left, self.padding.top, cw, ch))
        };

        self.container.draw_into(&mut self.frame_buf, 0, 0, 1.0, theme);
        self.container.clear_dirty();
        wm.present_frame_buffer(
            self.frame_win,
            self.frame_gc,
            self.frame_depth,
            &self.frame_buf,
            hole,
        );
    }

    pub fn rebuild_decorations(&mut self, wm: &X11Wm, lua: &LuaWidgetEngine, theme: &Theme) {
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
        self.render_frame(wm, theme);
    }
}
