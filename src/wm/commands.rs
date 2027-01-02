//! Диспетчер абстрактных команд из Lua-виджетов (`WmCommand`).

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

    pub fn notify_lua_window_open(&mut self, id: Window) {
        for idx in 0..self.lua_engine.widget_count() {
            if let Some(snap) = self.clients.get(&id).map(|c| c.snapshot()) {
                self.lua_engine.on_window_open_single(idx, &snap);
                self.flush_lua_commands();
            }
        }
    }

    pub fn notify_lua_window_updated(&mut self, id: Window) {
        for idx in 0..self.lua_engine.widget_count() {
            if let Some(snap) = self.clients.get(&id).map(|c| c.snapshot()) {
                self.lua_engine.on_window_updated_single(idx, &snap);
                self.flush_lua_commands();
            }
        }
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
                    WmCommand::SetMaximized(id, v) => self.set_maximized(id, v),
                    WmCommand::ToggleMaximize(id) => self.toggle_maximize(id),
                    WmCommand::SetFullscreen(id, v) => self.set_fullscreen(id, v),
                    WmCommand::SetAbove(id, v) => self.set_above(id, v),
                    WmCommand::ToggleAbove(id) => self.toggle_above(id),
                    WmCommand::SetBelow(id, v) => self.set_below(id, v),
                    WmCommand::SetSkipTaskbar(id, v) => self.set_skip_taskbar(id, v),
                    WmCommand::SetBorderless(id, v) => self.set_borderless(id, v),
                    WmCommand::SetPadding(id, pad) => self.set_window_padding(id, pad),
                    WmCommand::SetPolicy(id, policy) => {
                        if let Some(mc) = self.clients.get_mut(&id) {
                            mc.policy = policy;
                            let r = mc.rect;
                            self.apply_client_geometry_force(id, r);
                        }
                    }
                    WmCommand::MoveResize(id, r) => self.apply_client_geometry_force(id, r),
                    WmCommand::BeginMove(id) => self.begin_window_move(id),
                    WmCommand::BeginResize(id, edges) => self.begin_window_resize(id, &edges),
                    WmCommand::GrabPointer(cursor) => self.grab_pointer(&cursor),
                    WmCommand::UngrabPointer => self.ungrab_pointer(),
                    WmCommand::GrabKeyboard => self.grab_keyboard(),
                    WmCommand::UngrabKeyboard => self.ungrab_keyboard(),
                    WmCommand::BindHotkeys(bindings) => self.wm.set_hotkeys(&bindings),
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
