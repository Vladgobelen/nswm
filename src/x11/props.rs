//! Чтение X11-свойств окон поверх `nstk::x11::props`.

use nstk::x11::props as tk_props;
use x11rb::protocol::xproto::Window;

use super::X11Wm;

impl X11Wm {
    pub fn prop_u32(&self, win: Window, atom: u32) -> Option<u32> {
        tk_props::get_u32(&self.conn(), win, atom)
    }

    pub fn prop_u32_vec(&self, win: Window, atom: u32, max_len: u32) -> Vec<u32> {
        tk_props::get_u32_vec(&self.conn(), win, atom, max_len)
    }

    pub fn prop_string(&self, win: Window, atom: u32) -> Option<String> {
        tk_props::get_string(&self.conn(), win, atom)
    }

    pub fn prop_wm_class(&self, win: Window) -> (String, String) {
        tk_props::get_wm_class(&self.conn(), win, self.atoms.wm_class)
    }

    pub fn prop_atoms(&self, win: Window, atom: u32) -> Vec<u32> {
        tk_props::get_atoms(&self.conn(), win, atom)
    }
}
