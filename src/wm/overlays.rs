//! Всплывающие контекстные меню (`PopupMenu`) и диалоговые окна (`PopupWindow`) Lua-виджетов.

use std::cell::RefCell;
use std::rc::Rc;

use mlua::RegistryKey;
use nstk::color::Color;
use nstk::geometry::Rect;
use nstk::popup_menu::{MenuActionKind, PopupMenu, PopupMenuItem, PopupStyle};
use nstk::popup_window::{PopupWindow, PopupWindowStyle};
use nstk::DeTheme;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, StackMode};

use crate::lua::PopupItemSpec;

use super::WindowManager;

impl WindowManager {
    pub fn clear_popup_keys(&mut self) {
        for k in self.popup_keys.drain(..) {
            let _ = self.lua_engine.lua.remove_registry_value(k);
        }
    }

    pub fn open_popup_menu(&mut self, x: i32, y: i32, specs: Vec<PopupItemSpec>) {
        if let Some(mut old) = self.active_popup.take() {
            old.close();
        }
        let _ = self.x11_tk.ungrab_pointer();
        self.clear_popup_keys();
        *self.popup_fired_key.borrow_mut() = None;

        let mut items = Vec::with_capacity(specs.len());
        let slots: Rc<RefCell<Vec<Option<RegistryKey>>>> =
            Rc::new(RefCell::new(Vec::with_capacity(specs.len())));

        for spec in specs {
            if spec.is_separator {
                items.push(PopupMenuItem::separator());
                continue;
            }
            let idx = {
                let mut guard = slots.borrow_mut();
                let i = guard.len();
                guard.push(spec.on_click);
                i
            };

            let mut item = PopupMenuItem::new(spec.label, MenuActionKind::Run(idx.to_string()));
            if let Some(sc) = spec.shortcut {
                item = item.with_shortcut(sc);
            }
            items.push(item);
        }

        let fired_cell = Rc::clone(&self.popup_fired_key);
        let exec_slots = Rc::clone(&slots);
        let wm_th = DeTheme::load_current();
        let style = PopupStyle {
            bg: Color(wm_th.panel_bg),
            bg_hover: Color(wm_th.button_hover),
            bg_pressed: Color(wm_th.accent),
            border: Color(wm_th.border),
            border_hover: Color(wm_th.accent),
            text_color: Color(wm_th.panel_fg),
            window_radius: (6, 6, 6, 6),
            item_radius: (4, 4, 4, 4),
            ..Default::default()
        };

        let mut menu = PopupMenu::new(items)
            .with_width(220)
            .with_item_size(30, 4)
            .with_style(style)
            .with_executor(move |act| {
                if let MenuActionKind::Run(idx_str) = act {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if let Some(slot) = exec_slots.borrow_mut().get_mut(idx) {
                            if let Some(k) = slot.take() {
                                *fired_cell.borrow_mut() = Some(k);
                            }
                        }
                    }
                }
            });

        let screen_rect = Rect::new(0, 0, self.wm.screen_w, self.wm.screen_h);
        if menu.open(Rc::clone(&self.x11_tk), x, y, screen_rect).is_ok() {
            self.active_popup = Some(menu);
        }

        for k in slots.borrow_mut().drain(..).flatten() {
            self.popup_keys.push(k);
        }
    }

    pub fn open_lua_dialog(&mut self, name: String, key: RegistryKey) {
        if let Some(mut old) = self.dialogs.remove(&name) {
            old.close();
        }

        let wm_th = DeTheme::load_current();
        let win_style = PopupWindowStyle {
            bg: Color(wm_th.panel_bg),
            border: Color(wm_th.border),
            border_width: 1,
            radius: (6, 6, 6, 6),
        };

        let mut dlg = match PopupWindow::new(
            Rc::clone(&self.x11_tk),
            0,
            0,
            380,
            300,
            false,
            win_style,
        ) {
            Ok(w) => w,
            Err(_) => {
                let _ = self.lua_engine.lua.remove_registry_value(key);
                return;
            }
        };

        let Some((sx, sy, dw, dh)) = self
            .lua_engine
            .build_dialog_from_key(key, 380, 300, &mut dlg)
        else {
            return;
        };

        let (px, py) = self
            .wm
            .conn()
            .query_pointer(self.wm.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| (r.root_x as i32, r.root_y as i32))
            .unwrap_or((
                self.workarea.x + (self.workarea.w - dw).max(0) / 2,
                self.workarea.y + (self.workarea.h - dh).max(0) / 2,
            ));

        let raw_x = if sx >= 0 { sx } else { px - dw / 2 };
        let raw_y = if sy >= 0 { sy } else { py + 12 };

        let max_x = (self.workarea.x + self.workarea.w - dw).max(self.workarea.x);
        let max_y = (self.workarea.y + self.workarea.h - dh).max(self.workarea.y);
        let dx = raw_x.clamp(self.workarea.x, max_x);
        let dy = raw_y.clamp(self.workarea.y, max_y);

        dlg.field.set_position(dx, dy);
        dlg.field.set_size(dw, dh);
        let _ = dlg.open();

        if let Some(did) = dlg.window_id() {
            let conn = self.wm.conn();
            let _ = conn.configure_window(
                did,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
            let _ = conn.flush();
        }

        dlg.render_if_dirty(&self.theme);
        self.dialogs.insert(name, dlg);
    }
}
