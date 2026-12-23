//! Прямое создание, отрисовка и уничтожение X11-окон рамок в основном соединении `X11Wm`.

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
        let win = self.conn.generate_id()?;
        let gc = self.conn.generate_id()?;

        let screen = &self.conn.setup().roots[self.screen_num];
        let depth = screen.root_depth;
        let visual = screen.root_visual;

        let mask = EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION
            | EventMask::EXPOSURE
            | EventMask::SUBSTRUCTURE_REDIRECT
            | EventMask::SUBSTRUCTURE_NOTIFY;

        let aux = CreateWindowAux::new()
            .background_pixmap(x11rb::NONE)
            .border_pixel(0)
            .override_redirect(1)
            .event_mask(mask);

        self.conn.create_window(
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
        self.conn.create_gc(gc, win, &CreateGCAux::new())?;
        self.conn.flush()?;

        Ok(FrameSurface { win, gc, depth })
    }

    pub fn map_frame_above(&self, win: Window, rect: Rect) {
        let _ = self.conn.configure_window(
            win,
            &ConfigureWindowAux::new()
                .x(rect.x)
                .y(rect.y)
                .width(rect.w.max(1) as u32)
                .height(rect.h.max(1) as u32)
                .stack_mode(StackMode::ABOVE),
        );
        let _ = self.conn.map_window(win);
    }

    pub fn destroy_frame_window(&self, win: Window, gc: Gcontext) {
        let _ = self.conn.unmap_window(win);
        let _ = self.conn.free_gc(gc);
        let _ = self.conn.destroy_window(win);
    }

    pub fn set_frame_cursor(&self, win: Window, cursor: u32) {
        let _ = self
            .conn
            .change_window_attributes(win, &ChangeWindowAttributesAux::new().cursor(cursor));
    }

    pub fn present_frame_buffer(
        &self,
        win: Window,
        gc: Gcontext,
        depth: u8,
        buf: &PixelBuffer,
        hole: Option<Rect>,
    ) {
        let w = buf.width as i32;
        let h = buf.height as i32;
        if w <= 0 || h <= 0 {
            return;
        }

        let send_band = |rx: i32, ry: i32, rw: i32, rh: i32| {
            if rw <= 0 || rh <= 0 {
                return;
            }
            let mut strip = vec![0u32; (rw * rh) as usize];
            for row in 0..rh {
                let src_off = ((ry + row) * w + rx) as usize;
                let dst_off = (row * rw) as usize;
                strip[dst_off..dst_off + rw as usize]
                    .copy_from_slice(&buf.data[src_off..src_off + rw as usize]);
            }
            let bytes: &[u8] = unsafe {
                std::slice::from_raw_parts(strip.as_ptr() as *const u8, strip.len() * 4)
            };
            let _ = self.conn.put_image(
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                rw as u16,
                rh as u16,
                rx as i16,
                ry as i16,
                0,
                depth,
                bytes,
            );
        };

        if let Some(hole) = hole {
            let hx0 = hole.x.clamp(0, w);
            let hy0 = hole.y.clamp(0, h);
            let hx1 = hole.right().clamp(0, w);
            let hy1 = hole.bottom().clamp(0, h);

            send_band(0, 0, w, hy0);
            send_band(0, hy1, w, h - hy1);
            send_band(0, hy0, hx0, hy1 - hy0);
            send_band(hx1, hy0, w - hx1, hy1 - hy0);
        } else {
            send_band(0, 0, w, h);
        }
        let _ = self.conn.flush();
    }
}
