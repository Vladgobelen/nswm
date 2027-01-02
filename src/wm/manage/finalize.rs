//! Регистрация `ManagedClient`, передача управления в Lua `on_window_open` и отображение итоговой рамки.

use nstk::color::Color;
use nstk::field::Field;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::Window;

use crate::wm::wm_api::Padding;
use crate::wm::{ManagedClient, WindowManager, WindowPolicy};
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
        let initial_rect = spec.raw_rect;
        let frame_win = frame.win;
        let mut container = Field::new(0, 0, initial_rect.w, initial_rect.h);
        container.set_bg(Some(Color::rgb(0x20, 0x20, 0x28)));

        let mc = ManagedClient {
            client,
            frame_win,
            frame_gc: frame.gc,
            frame_depth: frame.depth,
            container,
            app_key: spec.app_key,
            class: spec.class,
            exe_path: spec.exe_path,
            title: spec.title,
            rect: initial_rect,
            normal_rect: initial_rect,
            padding: Padding::ZERO,
            expand_by_padding: true,
            policy: WindowPolicy::default(),
            cursor_zones: Vec::new(),
            focused: false,
            hidden: false,
            maximized: false,
            fullscreen: false,
            above: false,
            below: false,
            skip_taskbar: false,
            borderless: false,
            ignore_unmap,
        };

        self.clients.insert(client, mc);
        self.order.push(client);
        self.sync_lua_state();

        self.notify_lua_window_open(client);

        if let Some(mc) = self.clients.get_mut(&client) {
            mc.expand_by_padding = false;
        }

        if spec.start_fs {
            self.set_fullscreen(client, true);
        }

        if spec.start_skip_taskbar {
            self.set_skip_taskbar(client, true);
        }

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
                    self.sync_lua_state();
                    self.notify_lua_window_updated(client);
                }
            }
        }

        let final_rect = self
            .clients
            .get(&client)
            .map(|c| c.rect)
            .unwrap_or(initial_rect);

        self.wm.map_frame_above(frame_win, final_rect);
        if let Some(mc) = self.clients.get_mut(&client) {
            mc.rebuild_decorations(
                &self.wm,
                &self.lua_engine,
                &self.theme,
                &mut self.scratch_buf,
            );
        }

        self.focus_window(client);
        self.wm.update_client_list(&self.order);
        self.sync_lua_state();
        let _ = self.wm.conn().flush();
    }
}
