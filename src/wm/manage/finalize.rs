//! Регистрация `ManagedClient`, начальные режимы окна, Lua-хуки и выдача фокуса.

use nstk::color::Color;
use nstk::field::Field;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::Window;

use crate::lua::Padding;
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
        eprintln!(
            "[MPV-FOCUS-TRACE:MANAGE] finalize client=0x{:x} frame=0x{:x} class='{}' title='{}' rect=({},{},{}x{}) borderless={}",
            client,
            frame.win,
            spec.class,
            spec.title,
            spec.frame_rect.x,
            spec.frame_rect.y,
            spec.frame_rect.w,
            spec.frame_rect.h,
            spec.start_borderless
        );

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

        if spec.start_fs {
            self.set_fullscreen(client, true);
        } else if spec.start_max {
            self.set_maximized(client, true);
        } else {
            self.apply_client_geometry_force(client, normal_rect);
        }

        if spec.start_above {
            self.set_above(client, true);
        }

        if !spec.start_borderless {
            for idx in 0..self.lua_engine.widgets.len() {
                if let Some(snap) = self.clients.get(&client).map(|c| c.snapshot()) {
                    self.lua_engine.on_window_open_single(idx, &snap);
                    self.flush_lua_commands();
                }
            }
        }

        if let Some(mc) = self.clients.get_mut(&client) {
            mc.expand_by_padding = false;
        }

        self.focus_window(client);
        self.wm.update_client_list(&self.order);
        self.sync_lua_state();
        let _ = self.wm.conn.flush();
    }
}
