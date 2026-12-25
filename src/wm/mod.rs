//! Ядро оконного менеджера `nswm`: структура `WindowManager` и жизненный цикл.

pub mod client;
pub mod commands;
pub mod drag_op;
pub mod events;
pub mod grab;
pub mod manage;
pub mod overlays;
pub mod state;

pub use client::ManagedClient;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use mlua::RegistryKey;
use nstk::buffer::PixelBuffer;
use nstk::field::Theme;
use nstk::geometry::Rect;
use nstk::popup_menu::PopupMenu;
use nstk::popup_window::PopupWindow;
use nstk::x11::X11Backend;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, Window};

use crate::lua::{LuaWidgetEngine, RuleSnapshot, WinSnapshot};
use crate::store::WindowStore;
use crate::x11::X11Wm;

use drag_op::WindowDragOp;

pub struct WindowManager {
    pub wm: X11Wm,
    pub x11_tk: Rc<X11Backend>,
    pub theme: Theme,
    pub scratch_buf: PixelBuffer,
    pub store: WindowStore,
    pub lua_engine: LuaWidgetEngine,
    pub clients: HashMap<Window, ManagedClient>,
    pub frame_to_client: HashMap<Window, Window>,
    pub order: Vec<Window>,
    pub active: Option<Window>,
    pub pointer_grabbed: bool,
    pub keyboard_grabbed: bool,
    pub last_motion: Instant,
    pub last_ptr: (i32, i32),
    pub drag_op: Option<WindowDragOp>,
    pub workarea: Rect,
    pub active_popup: Option<PopupMenu>,
    pub popup_fired_key: Rc<RefCell<Option<RegistryKey>>>,
    pub popup_keys: Vec<RegistryKey>,
    pub dialogs: HashMap<String, PopupWindow>,
}

impl WindowManager {
    pub fn new(
        wm: X11Wm,
        x11_tk: Rc<X11Backend>,
        theme: Theme,
        lua_engine: LuaWidgetEngine,
    ) -> Self {
        let store = WindowStore::load_default();
        let workarea = wm.compute_workarea();
        lua_engine.update_metrics(workarea, (wm.screen_w, wm.screen_h));
        let init_w = wm.screen_w.max(1) as u32;
        Self {
            wm,
            x11_tk,
            theme,
            scratch_buf: PixelBuffer::new(init_w, 32),
            store,
            lua_engine,
            clients: HashMap::new(),
            frame_to_client: HashMap::new(),
            order: Vec::new(),
            active: None,
            pointer_grabbed: false,
            keyboard_grabbed: false,
            last_motion: Instant::now(),
            last_ptr: (0, 0),
            drag_op: None,
            workarea,
            active_popup: None,
            popup_fired_key: Rc::new(RefCell::new(None)),
            popup_keys: Vec::new(),
            dialogs: HashMap::new(),
        }
    }

    pub fn resolve_client(&self, win: Window) -> Option<Window> {
        if self.clients.contains_key(&win) {
            Some(win)
        } else {
            self.frame_to_client.get(&win).copied()
        }
    }

    pub fn sync_lua_state(&self) {
        let list: Vec<WinSnapshot> = self
            .order
            .iter()
            .rev()
            .filter_map(|id| self.clients.get(id).map(|c| c.snapshot()))
            .collect();
        let mut rules = HashMap::new();
        for (&id, mc) in &self.clients {
            if let Some(r) = self.store.get(&mc.app_key) {
                rules.insert(
                    id,
                    RuleSnapshot {
                        app_key: mc.app_key.clone(),
                        x: r.x,
                        y: r.y,
                        w: r.w,
                        h: r.h,
                        maximized: r.maximized,
                        borderless: r.borderless,
                        above: r.above,
                        remember_geometry: r.remember_geometry,
                    },
                );
            } else {
                rules.insert(
                    id,
                    RuleSnapshot {
                        app_key: mc.app_key.clone(),
                        x: None,
                        y: None,
                        w: None,
                        h: None,
                        maximized: mc.maximized,
                        borderless: mc.borderless,
                        above: mc.above,
                        remember_geometry: true,
                    },
                );
            }
        }
        self.lua_engine.sync_windows(&list, rules);
    }
}

impl Drop for WindowManager {
    fn drop(&mut self) {
        self.ungrab_pointer();
        self.ungrab_keyboard();
        if let Some(mut popup) = self.active_popup.take() {
            popup.close();
        }
        self.clear_popup_keys();
        for (_, mut dlg) in self.dialogs.drain() {
            dlg.close();
        }

        let all_clients: Vec<Window> = self.order.clone();
        for client in all_clients {
            if let Some(mc) = self.clients.remove(&client) {
                {
                    let conn = self.wm.conn();
                    let _ = conn.reparent_window(
                        client,
                        self.wm.root,
                        mc.rect.x as i16,
                        mc.rect.y as i16,
                    );
                }
                self.wm.set_client_wm_state(client, 1);
                {
                    let conn = self.wm.conn();
                    let _ = conn.map_window(client);
                }
                self.wm.destroy_frame_window(mc.frame_win, mc.frame_gc);
            }
        }

        let _ = self.wm.conn().flush();
    }
}
