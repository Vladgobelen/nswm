//! Системные X11-курсоры для ресайза за края и углы окна.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt as _, Cursor, Font, Window};
use x11rb::rust_connection::RustConnection;

// Стандартные индексы глифов шрифта "cursor" (X11/cursorfont.h)
const XC_LEFT_PTR: u16 = 68;
const XC_TOP_SIDE: u16 = 138;
const XC_BOTTOM_SIDE: u16 = 16;
const XC_LEFT_SIDE: u16 = 70;
const XC_RIGHT_SIDE: u16 = 96;
const XC_TOP_LEFT_CORNER: u16 = 134;
const XC_TOP_RIGHT_CORNER: u16 = 136;
const XC_BOTTOM_LEFT_CORNER: u16 = 12;
const XC_BOTTOM_RIGHT_CORNER: u16 = 14;

#[derive(Debug, Clone, Copy)]
pub struct Cursors {
    pub normal: Cursor,
    pub top: Cursor,
    pub bottom: Cursor,
    pub left: Cursor,
    pub right: Cursor,
    pub top_left: Cursor,
    pub top_right: Cursor,
    pub bottom_left: Cursor,
    pub bottom_right: Cursor,
}

impl Cursors {
    pub fn load(conn: &RustConnection) -> Result<Self, Box<dyn std::error::Error>> {
        let font: Font = conn.generate_id()?;
        conn.open_font(font, b"cursor")?;

        let make = |shape: u16| -> Result<Cursor, Box<dyn std::error::Error>> {
            let cid: Cursor = conn.generate_id()?;
            conn.create_glyph_cursor(
                cid,
                font,
                font,
                shape,
                shape + 1,
                0,
                0,
                0,
                0xFFFF,
                0xFFFF,
                0xFFFF,
            )?;
            Ok(cid)
        };

        let cursors = Self {
            normal: make(XC_LEFT_PTR)?,
            top: make(XC_TOP_SIDE)?,
            bottom: make(XC_BOTTOM_SIDE)?,
            left: make(XC_LEFT_SIDE)?,
            right: make(XC_RIGHT_SIDE)?,
            top_left: make(XC_TOP_LEFT_CORNER)?,
            top_right: make(XC_TOP_RIGHT_CORNER)?,
            bottom_left: make(XC_BOTTOM_LEFT_CORNER)?,
            bottom_right: make(XC_BOTTOM_RIGHT_CORNER)?,
        };

        let _ = conn.close_font(font);
        conn.flush()?;
        Ok(cursors)
    }

    pub fn apply(&self, conn: &RustConnection, win: Window, cursor: Cursor) {
        let _ = conn.change_window_attributes(
            win,
            &ChangeWindowAttributesAux::new().cursor(cursor),
        );
    }
}
