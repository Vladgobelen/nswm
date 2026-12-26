//! Диспетчер команд из Lua-виджетов (`WmCommand`) и управление расширенными правилами окон.

use nstk::geometry::Rect;
use x11rb::protocol::xproto::Window;

use crate::wm::wm_api::WmCommand;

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

    pub fn apply_saved_rule_to_client(&mut self, id: Window) {
        if self.is_dialog_window(id) {
            return;
        }
        let Some((app_key, class, cur_rect)) = self
            .clients
            .get(&id)
            .map(|mc| (mc.app_key.clone(), mc.class.clone(), mc.rect))
        else {
            return;
        };

        let Some(rule) = self.store.find_rule(&app_key, &class).cloned() else {
            return;
        };

        self.set_borderless(id, rule.borderless);
        self.set_fullscreen(id, rule.fullscreen);

        if !rule.fullscreen {
            if rule.maximized {
                self.set_maximized(id, true);
            } else {
                self.set_maximized(id, false);
                let mut target = cur_rect;
                if rule.remember_geometry || rule.lock_size {
                    if let (Some(sw), Some(sh)) = (rule.w, rule.h) {
                        if sw >= 100 && sh >= 80 {
                            target.w = sw;
                            target.h = sh;
                        }
                    }
                }
                if rule.remember_geometry || rule.lock_position {
                    if let (Some(sx), Some(sy)) = (rule.x, rule.y) {
                        target.x = sx;
                        target.y = sy;
                    }
                }
                target = self.clamp_rect_to_rules(id, target);
                target.w = target.w.min(self.workarea.w);
                target.h = target.h.min(self.workarea.h);
                target.x = target.x.clamp(
                    self.workarea.x,
                    (self.workarea.x + self.workarea.w - target.w).max(self.workarea.x),
                );
                target.y = target.y.clamp(
                    self.workarea.y,
                    (self.workarea.y + self.workarea.h - target.h).max(self.workarea.y),
                );
                self.apply_client_geometry_force(id, target);
            }
        }

        if rule.above {
            self.apply_runtime_above(id, true);
        } else if rule.below {
            self.apply_runtime_below(id, true);
        } else {
            self.apply_runtime_above(id, false);
            self.apply_runtime_below(id, false);
        }

        self.apply_runtime_skip_taskbar(id, rule.skip_taskbar);
        self.sync_lua_state();
        if let Some(mc) = self.clients.get_mut(&id) {
            mc.rebuild_decorations(
                &self.wm,
                &self.lua_engine,
                &self.theme,
                &mut self.scratch_buf,
            );
        }
    }

    pub fn set_rule_bool(&mut self, id: Window, key: &str, val: bool) {
        let Some((app_key, class)) = self
            .clients
            .get(&id)
            .map(|mc| (mc.app_key.clone(), mc.class.clone()))
        else {
            return;
        };
        if let Some((entry, slug)) = self.store.entry_mut_for(&app_key, &class) {
            match key {
                "remember_geometry" => entry.remember_geometry = val,
                "lock_position" => entry.lock_position = val,
                "lock_size" => entry.lock_size = val,
                "maximized" => entry.maximized = val,
                "fullscreen" => entry.fullscreen = val,
                "borderless" => entry.borderless = val,
                "above" => {
                    entry.above = val;
                    if val {
                        entry.below = false;
                    }
                }
                "below" => {
                    entry.below = val;
                    if val {
                        entry.above = false;
                    }
                }
                "skip_taskbar" => entry.skip_taskbar = val,
                "no_focus_on_open" => entry.no_focus_on_open = val,
                "focus_stealing_prevention" => entry.focus_stealing_prevention = val,
                "focus_follows_mouse" => entry.focus_follows_mouse = val,
                _ => {}
            }
            let _ = self.store.save_slug(&slug);
        }
        match key {
            "maximized" => self.set_maximized(id, val),
            "fullscreen" => self.set_fullscreen(id, val),
            "borderless" => self.set_borderless(id, val),
            "above" => self.set_above(id, val),
            "below" => self.set_below(id, val),
            "skip_taskbar" => self.set_skip_taskbar(id, val),
            _ => {}
        }
        self.sync_lua_state();
        self.rebuild_all_decorations();
    }

    pub fn set_rule_int(&mut self, id: Window, key: &str, val: Option<i32>) {
        let Some((app_key, class, mut cur_rect)) = self
            .clients
            .get(&id)
            .map(|mc| (mc.app_key.clone(), mc.class.clone(), mc.rect))
        else {
            return;
        };
        if let Some((entry, slug)) = self.store.entry_mut_for(&app_key, &class) {
            match key {
                "x" => {
                    entry.x = val;
                    if let Some(v) = val {
                        cur_rect.x = v;
                    }
                }
                "y" => {
                    entry.y = val;
                    if let Some(v) = val {
                        cur_rect.y = v;
                    }
                }
                "w" => {
                    entry.w = val;
                    if let Some(v) = val {
                        cur_rect.w = v.max(100);
                    }
                }
                "h" => {
                    entry.h = val;
                    if let Some(v) = val {
                        cur_rect.h = v.max(80);
                    }
                }
                "min_w" => entry.min_w = val,
                "min_h" => entry.min_h = val,
                "max_w" => entry.max_w = val,
                "max_h" => entry.max_h = val,
                _ => {}
            }
            let _ = self.store.save_slug(&slug);
        }
        if matches!(key, "x" | "y" | "w" | "h" | "min_w" | "min_h" | "max_w" | "max_h") {
            let clamped = self.clamp_rect_to_rules(id, cur_rect);
            self.apply_client_geometry_force(id, clamped);
        }
        self.sync_lua_state();
    }

    pub fn reset_rule(&mut self, id: Window) {
        let Some((app_key, class)) = self
            .clients
            .get(&id)
            .map(|mc| (mc.app_key.clone(), mc.class.clone()))
        else {
            return;
        };
        self.store.remove_rule(&app_key, &class);
        if self.clients.get(&id).map(|c| c.above).unwrap_or(false) {
            self.set_above(id, false);
        }
        if self.clients.get(&id).map(|c| c.below).unwrap_or(false) {
            self.set_below(id, false);
        }
        if self.clients.get(&id).map(|c| c.skip_taskbar).unwrap_or(false) {
            self.set_skip_taskbar(id, false);
        }
        if self.clients.get(&id).map(|c| c.borderless).unwrap_or(false) {
            self.set_borderless(id, false);
        }
        if self.clients.get(&id).map(|c| c.fullscreen).unwrap_or(false) {
            self.set_fullscreen(id, false);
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
                self.lua_engine.invoke_registry_fn(key);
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
                            let app_key = mc.app_key.clone();
                            let class = mc.class.clone();
                            let nr = mc.normal_rect;
                            let max = mc.maximized;
                            if let Some((entry, slug)) = self.store.entry_mut_for(&app_key, &class) {
                                entry.x = Some(nr.x);
                                entry.y = Some(nr.y);
                                entry.w = Some(nr.w);
                                entry.h = Some(nr.h);
                                entry.maximized = max;
                                let _ = self.store.save_slug(&slug);
                            }
                            self.sync_lua_state();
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
                    WmCommand::SetRuleInt(id, k, v) => self.set_rule_int(id, &k, v),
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
                            let had_dlg_kbd = dlg.grabs_keyboard();
                            dlg.close();
                            if had_dlg_kbd {
                                self.keyboard_grabbed = false;
                            }
                        }
                        let _ = self.x11_tk.ungrab_pointer();
                    }
                }
            }
        }
    }
}
