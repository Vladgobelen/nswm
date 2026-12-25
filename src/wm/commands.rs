//! Диспетчер команд из Lua-виджетов (`WmCommand`) и управление правилами окон.

use nstk::geometry::Rect;
use x11rb::protocol::xproto::Window;

use crate::lua::WmCommand;

use super::WindowManager;

impl WindowManager {
    pub fn rebuild_all_decorations(&mut self) {
        let ids: Vec<Window> = self.clients.keys().copied().collect();
        for id in ids {
            if let Some(mc) = self.clients.get_mut(&id) {
                mc.rebuild_decorations(
                    &self.wm,
                    &self.lua_engine,
                    &self.theme,
                    &mut self.scratch_buf,
                );
            }
        }
    }

    pub fn set_rule_bool(&mut self, id: Window, key: &str, val: bool) {
        let Some(mc) = self.clients.get(&id) else {
            return;
        };
        let app_key = mc.app_key.clone();
        if !app_key.is_empty() && !app_key.starts_with("id:") {
            let entry = self.store.rules.entry(app_key).or_default();
            match key {
                "remember_geometry" => entry.remember_geometry = val,
                "maximized" => entry.maximized = val,
                "borderless" => entry.borderless = val,
                "above" => entry.above = val,
                _ => {}
            }
            let _ = self.store.save();
        }
        match key {
            "maximized" => self.set_maximized(id, val),
            "borderless" => self.set_borderless(id, val),
            "above" => self.set_above(id, val),
            _ => {}
        }
        self.sync_lua_state();
        self.rebuild_all_decorations();
    }

    pub fn reset_rule(&mut self, id: Window) {
        let Some(mc) = self.clients.get(&id) else {
            return;
        };
        let app_key = mc.app_key.clone();
        if !app_key.is_empty() {
            self.store.rules.remove(&app_key);
            let _ = self.store.save();
        }
        if self.clients.get(&id).map(|c| c.above).unwrap_or(false) {
            self.set_above(id, false);
        }
        if self.clients.get(&id).map(|c| c.borderless).unwrap_or(false) {
            self.set_borderless(id, false);
        }
        if self.clients.get(&id).map(|c| c.maximized).unwrap_or(false) {
            self.set_maximized(id, false);
        }
        if let Some(mc) = self.clients.get(&id) {
            let w = mc.rect.w;
            let h = mc.rect.h;
            let cx = self.workarea.x + (self.workarea.w - w).max(0) / 2;
            let cy = self.workarea.y + (self.workarea.h - h).max(0) / 2;
            self.apply_client_geometry(id, Rect::new(cx, cy, w, h));
        }
        self.sync_lua_state();
        self.rebuild_all_decorations();
    }

    pub fn flush_lua_commands(&mut self) {
        loop {
            if let Some(key) = self.popup_fired_key.borrow_mut().take() {
                self.lua_engine.invoke_registry_fn(&key);
                let _ = self.lua_engine.lua.remove_registry_value(key);
            }

            let cmds = self.lua_engine.drain_commands();
            if cmds.is_empty() {
                break;
            }
            for cmd in cmds {
                match cmd {
                    WmCommand::Focus(id) => self.focus_window(id),
                    WmCommand::FocusNext => self.focus_next(),
                    WmCommand::Close(id) => self.wm.close_client(id),
                    WmCommand::Minimize(id) => self.minimize_window(id),
                    WmCommand::ToggleMaximize(id) => self.toggle_maximize(id),
                    WmCommand::SetFullscreen(id, v) => self.set_fullscreen(id, v),
                    WmCommand::ToggleAbove(id) => self.toggle_above(id),
                    WmCommand::SetBorderless(id, v) => self.set_borderless(id, v),
                    WmCommand::SetPadding(id, pad) => self.set_window_padding(id, pad),
                    WmCommand::MoveResize(id, r) => self.apply_client_geometry(id, r),
                    WmCommand::BeginMove(id) => self.begin_window_move(id),
                    WmCommand::BeginResize(id, edges) => self.begin_window_resize(id, &edges),
                    WmCommand::GrabPointer(cursor) => self.grab_pointer(&cursor),
                    WmCommand::UngrabPointer => self.ungrab_pointer(),
                    WmCommand::GrabKeyboard => self.grab_keyboard(),
                    WmCommand::UngrabKeyboard => self.ungrab_keyboard(),
                    WmCommand::BindHotkeys(bindings) => self.wm.set_hotkeys(&bindings),
                    WmCommand::SaveGeometry(id) => {
                        if let Some(mc) = self.clients.get(&id) {
                            self.store.update_geometry(
                                &mc.app_key,
                                mc.normal_rect.x,
                                mc.normal_rect.y,
                                mc.normal_rect.w,
                                mc.normal_rect.h,
                                mc.maximized,
                            );
                        }
                    }
                    WmCommand::RefreshDecorations(id) => {
                        if let Some(mc) = self.clients.get_mut(&id) {
                            mc.rebuild_decorations(
                                &self.wm,
                                &self.lua_engine,
                                &self.theme,
                                &mut self.scratch_buf,
                            );
                        }
                    }
                    WmCommand::SetRuleBool(id, k, v) => self.set_rule_bool(id, &k, v),
                    WmCommand::ResetRule(id) => self.reset_rule(id),
                    WmCommand::EmitEvent(name, keys) => {
                        self.lua_engine.dispatch_custom_event(&name, keys);
                        self.rebuild_all_decorations();
                    }
                    WmCommand::OpenPopup(x, y, items) => {
                        self.open_popup_menu(x, y, items);
                    }
                    WmCommand::OpenDialog(name, key) => {
                        self.open_lua_dialog(name, key);
                    }
                    WmCommand::CloseDialog(name) => {
                        if let Some(mut dlg) = self.dialogs.remove(&name) {
                            if dlg.grabs_keyboard() {
                                self.keyboard_grabbed = false;
                            }
                            dlg.close();
                        }
                    }
                }
            }
        }
    }
}
