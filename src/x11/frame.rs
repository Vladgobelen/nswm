//! Прямое создание, отрисовка и уничтожение X11-окон рамок в едином `X11Wm`.

use nstk::buffer::PixelBuffer;
use nstk::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _, CreateGCAux,
    CreateWindowAux, EventMask, Gcontext, ImageFormat, StackMode, Window, WindowClass,
};

use super::X11Wm;

pub struct FrameSurface {
    pub win: Window,
    pub gc: Gcontext,
    pub depth: u8,
}

impl X11Wm {
    pub fn create_frame_window(
        &self,
        rect: Rect,
    ) -> Result<FrameSurface, Box<dyn std::error::Error>> {
        let conn = self.conn();
        let win = conn.generate_id()?;
        let gc = conn.generate_id()?;

        let screen = &conn.setup().roots[self.screen_num];
        let depth = screen.root_depth;
        let visual = screen.root_visual;

        let mask = EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION
            | EventMask::ENTER_WINDOW
            | EventMask::LEAVE_WINDOW
            | EventMask::EXPOSURE
            | EventMask::SUBSTRUCTURE_REDIRECT
            | EventMask::SUBSTRUCTURE_NOTIFY;

        let aux = CreateWindowAux::new()
            .background_pixmap(x11rb::NONE)
            .border_pixel(0)
            .override_redirect(1)
            .event_mask(mask);

        conn.create_window(
            depth,
            win,
            self.root,
            rect.x as i16,
            rect.y as i16,
            rect.w.max(1) as u16,
            rect.h.max(1) as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &aux,
        )?;
        conn.create_gc(gc, win, &CreateGCAux::new())?;
        conn.flush()?;

        Ok(FrameSurface { win, gc, depth })
    }

    pub fn map_frame_above(&self, win: Window, rect: Rect) {
        let conn = self.conn();
        let _ = conn.configure_window(
            win,
            &ConfigureWindowAux::new()
                .x(rect.x)
                .y(rect.y)
                .width(rect.w.max(1) as u32)
                .height(rect.h.max(1) as u32)
                .stack_mode(StackMode::ABOVE),
        );
        let _ = conn.map_window(win);
    }

    pub fn destroy_frame_window(&self, win: Window, gc: Gcontext) {
        let conn = self.conn();
        let _ = conn.unmap_window(win);
        let _ = conn.free_gc(gc);
        let _ = conn.destroy_window(win);
    }

    pub fn set_frame_cursor(&self, win: Window, cursor: u32) {
        let conn = self.conn();
        let _ =
            conn.change_window_attributes(win, &ChangeWindowAttributesAux::new().cursor(cursor));
    }

    /// Отправить готовую полосу декораций напрямую в X11 без промежуточных аллокаций.
    pub fn present_band_buffer(
        &self,
        win: Window,
        gc: Gcontext,
        depth: u8,
        dst_x: i32,
        dst_y: i32,
        w: u32,
        h: u32,
        buf: &PixelBuffer,
    ) {
        let len = (w * h) as usize;
        if w == 0 || h == 0 || buf.data.len() < len {
            return;
        }
        let slice = &buf.data[..len];
        let bytes: &[u8] = bytemuck::cast_slice(slice);
        let conn = self.conn();
        let _ = conn.put_image(
            ImageFormat::Z_PIXMAP,
            win,
            gc,
            w as u16,
            h as u16,
            dst_x as i16,
            dst_y as i16,
            0,
            depth,
            bytes,
        );
    }

    pub fn flush(&self) {
        let _ = self.conn().flush();
    }
}
