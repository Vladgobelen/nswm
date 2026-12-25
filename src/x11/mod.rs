//! Подключение к X11 и захват управления WM поверх единого `Rc<X11Backend>`.

pub mod actions;
pub mod atoms;
pub mod ewmh;
pub mod frame;
pub mod grab;
pub mod props;

use std::collections::HashMap;
use std::rc::Rc;

use nstk::x11::{Cursors, X11Backend};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt as _, EventMask, Window,
};
use x11rb::rust_connection::RustConnection;

pub use atoms::Atoms;
use grab::WmHotkeys;

pub struct X11Wm {
    pub tk: Rc<X11Backend>,
    pub screen_num: usize,
    pub root: Window,
    pub screen_w: i32,
    pub screen_h: i32,
    pub atoms: Atoms,
    pub cursors: Cursors,
    pub hotkeys: WmHotkeys,
    pub hotkey_bindings: HashMap<String, String>,
}

impl X11Wm {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let (conn, screen_num) = x11rb::connect(None)?;
        let screen = &conn.setup().roots[screen_num];
        let root = screen.root;
        let screen_w = screen.width_in_pixels as i32;
        let screen_h = screen.height_in_pixels as i32;

        let mask = EventMask::SUBSTRUCTURE_REDIRECT
            | EventMask::SUBSTRUCTURE_NOTIFY
            | EventMask::PROPERTY_CHANGE
            | EventMask::STRUCTURE_NOTIFY;

        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new()
                .event_mask(mask)
                .background_pixel(0x181820),
        )?
        .check()
        .map_err(|_| "Another window manager is already running on this display")?;
        let _ = conn.clear_area(false, root, 0, 0, 0, 0);

        let atoms = Atoms::intern(&conn)?;
        conn.flush()?;

        let tk = Rc::new(X11Backend::from_connection(conn, screen_num)?);
        let cursors = tk.cursors;
        {
            let conn_ref = tk.conn.borrow();
            cursors.apply(&conn_ref, root, cursors.normal);
            let _ = conn_ref.flush();
        }

        Ok(Self {
            tk,
            screen_num,
            root,
            screen_w,
            screen_h,
            atoms,
            cursors,
            hotkeys: WmHotkeys::default(),
            hotkey_bindings: HashMap::new(),
        })
    }

    #[inline]
    pub fn conn(&self) -> std::cell::Ref<'_, RustConnection> {
        self.tk.conn.borrow()
    }
}
