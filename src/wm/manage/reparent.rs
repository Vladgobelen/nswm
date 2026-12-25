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

        let ignore_unmap = {
            let conn = self.wm.conn();
            let _ = conn.change_window_attributes(
                client,
                &ChangeWindowAttributesAux::new().event_mask(
                    EventMask::PROPERTY_CHANGE
                        | EventMask::FOCUS_CHANGE
                        | EventMask::ENTER_WINDOW
                        | EventMask::STRUCTURE_NOTIFY,
                ),
            );

            let was_viewable = conn
                .get_window_attributes(client)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|a| a.map_state == MapState::VIEWABLE)
                .unwrap_or(false);
            let ignore = if was_viewable { 1 } else { 0 };

            let _ = conn.change_window_attributes(
                self.wm.root,
                &ChangeWindowAttributesAux::new().event_mask(
                    EventMask::SUBSTRUCTURE_REDIRECT
                        | EventMask::PROPERTY_CHANGE
                        | EventMask::STRUCTURE_NOTIFY,
                ),
            );

            let _ = conn.change_save_set(SetMode::INSERT, client);
            let _ = conn.configure_window(
                client,
                &ConfigureWindowAux::new()
                    .x(0)
                    .y(0)
                    .width(r.w.max(1) as u32)
                    .height(r.h.max(1) as u32)
                    .border_width(0),
            );
            let _ = conn.reparent_window(client, frame.win, 0, 0);
            let _ = conn.map_window(client);

            let _ = conn.change_window_attributes(
                self.wm.root,
                &ChangeWindowAttributesAux::new().event_mask(
                    EventMask::SUBSTRUCTURE_REDIRECT
                        | EventMask::SUBSTRUCTURE_NOTIFY
                        | EventMask::PROPERTY_CHANGE
                        | EventMask::STRUCTURE_NOTIFY,
                ),
            );
            ignore
        };

        self.wm.grab_frame_click(frame.win);
        self.wm.set_client_wm_state(client, 1);
        let _ = self.wm.conn().flush();

        Some((frame, ignore_unmap))
    }
}
