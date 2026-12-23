//! Создание окна-рамки напрямую в `X11Wm` и X11-репарентинг клиента.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _, EventMask, MapState,
    SetMode, Window,
};

use crate::wm::WindowManager;
use crate::x11::frame::FrameSurface;

use super::probe::ClientSpec;

impl WindowManager {
    pub(super) fn reparent_into_frame(
        &mut self,
        client: Window,
        spec: &ClientSpec,
    ) -> Option<(FrameSurface, u32)> {
        let r = spec.frame_rect;
        let frame = match self.wm.create_frame_window(r) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("[nswm] frame create error: {e}");
                return None;
            }
        };

        self.frame_to_client.insert(frame.win, client);
        self.wm.map_frame_above(frame.win, r);

        let _ = self.wm.conn.change_window_attributes(
            client,
            &ChangeWindowAttributesAux::new().event_mask(
                EventMask::PROPERTY_CHANGE
                    | EventMask::FOCUS_CHANGE
                    | EventMask::ENTER_WINDOW
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        );

        let was_viewable = self
            .wm
            .conn
            .get_window_attributes(client)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|a| a.map_state == MapState::VIEWABLE)
            .unwrap_or(false);
        let ignore_unmap = if was_viewable { 1 } else { 0 };

        let init_pad_l = if spec.start_borderless { 0 } else { 5 };
        let init_pad_t = if spec.start_borderless { 0 } else { 33 };
        let init_cw = (r.w - if spec.start_borderless { 0 } else { 10 }).max(1) as u32;
        let init_ch = (r.h - if spec.start_borderless { 0 } else { 38 }).max(1) as u32;

        // Временно отключаем SUBSTRUCTURE_NOTIFY на root на время reparent_window
        let _ = self.wm.conn.change_window_attributes(
            self.wm.root,
            &ChangeWindowAttributesAux::new().event_mask(
                EventMask::SUBSTRUCTURE_REDIRECT
                    | EventMask::PROPERTY_CHANGE
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        );

        let _ = self.wm.conn.change_save_set(SetMode::INSERT, client);
        let _ = self.wm.conn.configure_window(
            client,
            &ConfigureWindowAux::new()
                .x(init_pad_l)
                .y(init_pad_t)
                .width(init_cw)
                .height(init_ch)
                .border_width(0),
        );
        let _ = self
            .wm
            .conn
            .reparent_window(client, frame.win, init_pad_l as i16, init_pad_t as i16);
        let _ = self.wm.conn.map_window(client);

        // Возвращаем SUBSTRUCTURE_NOTIFY на root обратно
        let _ = self.wm.conn.change_window_attributes(
            self.wm.root,
            &ChangeWindowAttributesAux::new().event_mask(
                EventMask::SUBSTRUCTURE_REDIRECT
                    | EventMask::SUBSTRUCTURE_NOTIFY
                    | EventMask::PROPERTY_CHANGE
                    | EventMask::STRUCTURE_NOTIFY,
            ),
        );

        self.wm.grab_frame_click(frame.win);
        self.wm.set_client_wm_state(client, 1);
        let _ = self.wm.conn.flush();

        Some((frame, ignore_unmap))
    }
}
