//! Всплывающие контекстные меню (`PopupMenu`) и диалоговые окна Lua-виджетов.

use std::rc::Rc;

use mlua::RegistryKey;
use nstk::color::Color;
use nstk::field::{Field, Invalidate};
use nstk::geometry::Rect;
use nstk::popup_menu::{MenuActionKind, PopupMenu, PopupMenuItem, PopupStyle};
use nstk::x11::window::WindowType;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, StackMode};

use crate::lua::PopupItemSpec;
use crate::theme::WmTheme;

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
        let mut key_slots: Vec<Option<RegistryKey>> = Vec::with_capacity(specs.len());

        for spec in specs {
            if spec.is_separator {
                items.push(PopupMenuItem::separator());
                continue;
            }
            let idx = key_slots.len();
            key_slots.push(spec.on_click);

            let mut item = PopupMenuItem::new(
                spec.label,
                MenuActionKind::Run(idx.to_string()),
            );
            if let Some(sc) = spec.shortcut {
                item = item.with_shortcut(sc);
            }
            items.push(item);
        }

        let fired_cell = Rc::clone(&self.popup_fired_key);
        let wm_th = WmTheme::load_current();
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
                        if let Some(slot) = key_slots.get_mut(idx) {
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
    }

    pub fn open_lua_dialog(&mut self, name: String, key: RegistryKey) {
        let wm_th = WmTheme::load_current();
        let mut is_new = false;

        let mut dlg = if let Some(mut existing) = self.dialogs.remove(&name) {
            existing.clear_children();
            existing
        } else {
            is_new = true;
            match Field::window_with_type(
                Rc::clone(&self.x11_tk),
                WindowType::PopupMenu,
                false,
                0,
                0,
                380,
                300,
            ) {
                Ok(f) => f,
                Err(_) => return,
            }
        };

        dlg.set_bg(Some(Color(wm_th.panel_bg)));
        dlg.set_border(Some(Color(wm_th.border)));
        dlg.set_border_width(1);
        dlg.set_border_radius(6);

        let Some((sx, sy, dw, dh)) = self
            .lua_engine
            .build_dialog_from_key(key, 380, 300, &mut dlg)
        else {
            return;
        };

        let (px, py) = self
            .wm
            .conn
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

        dlg.set_position(dx, dy);
        dlg.set_size(dw, dh);
        let _ = dlg.apply_geometry();
        dlg.layout(Rect::new(0, 0, dw, dh));
        dlg.invalidate(Invalidate::Recursive);

        if is_new {
            let _ = dlg.show();
        }

        if let Some(did) = dlg.window_id() {
            let _ = self.wm.conn.configure_window(
                did,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
            let _ = self.wm.conn.flush();
        }

        dlg.render(&self.theme);
        dlg.clear_dirty();

        self.dialogs.insert(name, dlg);
    }
}
