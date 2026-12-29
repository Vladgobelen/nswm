//! Регистрация `ManagedClient`, начальные режимы окна, Lua-хуки и выдача фокуса.

use nstk::color::Color;
use nstk::field::Field;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::Window;

use crate::wm::wm_api::Padding;
use crate::wm::{ManagedClient, WindowManager};
use crate::x11::frame::FrameSurface;

use super::probe::ClientSpec;

impl WindowManager {
    pub(super) fn finalize_managed_client(
        &mut self,
        client: Window,
        frame: FrameSurface,
        ignore_unmap: u32,
        spec: ClientSpec,
    ) {
        let normal_rect = spec.frame_rect;
        let mut container = Field::new(0, 0, normal_rect.w, normal_rect.h);
        container.set_bg(Some(Color::rgb(0x20, 0x20, 0x28)));

        let mut mc = ManagedClient {
            client,
            frame_win: frame.win,
            frame_gc: frame.gc,
            frame_depth: frame.depth,
            container,
            app_key: spec.app_key,
            class: spec.class,
            exe_path: spec.exe_path,
            title: spec.title,
            rect: normal_rect,
            normal_rect,
            padding: Padding::ZERO,
            expand_by_padding: spec.expand_by_padding,
            cursor_zones: Vec::new(),
            focused: false,
            hidden: false,
            maximized: false,
            fullscreen: false,
            above: false,
            below: false,
            skip_taskbar: false,
            borderless: spec.start_borderless,
            ignore_unmap,
        };

        mc.rebuild_decorations(
            &self.wm,
            &self.lua_engine,
            &self.theme,
            &mut self.scratch_buf,
        );

        self.clients.insert(client, mc);
        self.order.push(client);

        if !spec.start_borderless {
            for idx in 0..self.lua_engine.widget_count() {
                if let Some(snap) = self.clients.get(&client).map(|c| c.snapshot()) {
                    self.lua_engine.on_window_open_single(idx, &snap);
                    self.flush_lua_commands();
                }
            }
        }

        if let Some(mc) = self.clients.get_mut(&client) {
            mc.expand_by_padding = false;
        }

        let after_pad_rect = self
            .clients
            .get(&client)
            .map(|c| c.rect)
            .unwrap_or(normal_rect);

        if spec.start_fs {
            self.set_fullscreen(client, true);
        } else if spec.start_max {
            self.set_maximized(client, true);
        } else {
            self.apply_client_geometry_force(client, after_pad_rect);
        }

        if spec.start_above {
            self.set_above(client, true);
        } else if spec.start_below {
            self.set_below(client, true);
        }

        if spec.start_skip_taskbar {
            self.set_skip_taskbar(client, true);
        }

        // Контрольная проверка _NSDE_APP_KEY после установки EventMask::PROPERTY_CHANGE,
        // чтобы не пропустить запись от nsbridge во время reparent_into_frame.
        if let Some(latest_key) = self.wm.prop_string(client, self.wm.atoms.nsde_app_key) {
            if !latest_key.is_empty() {
                let mut key_updated = false;
                if let Some(mc) = self.clients.get_mut(&client) {
                    if mc.app_key != latest_key {
                        mc.app_key = latest_key.clone();
                        mc.exe_path = if latest_key.starts_with('/') {
                            latest_key
                        } else {
                            String::new()
                        };
                        key_updated = true;
                    }
                }
                if key_updated {
                    self.apply_saved_rule_to_client(client);
                }
            }
        }

        if !spec.no_focus_on_open || self.active.is_none() {
            self.focus_window(client);
        } else {
            self.wm.grab_frame_click(frame.win);
            if let Some(mc) = self.clients.get(&client) {
                self.wm.update_client_net_state(
                    client,
                    false,
                    mc.hidden,
                    mc.maximized,
                    mc.fullscreen,
                    mc.above,
                    mc.below,
                    mc.skip_taskbar,
                );
            }
            if let Some(act_id) = self.active {
                self.focus_window(act_id);
            }
        }

        self.wm.update_client_list(&self.order);
        self.sync_lua_state();
        let _ = self.wm.conn().flush();
    }
}
