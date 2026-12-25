//! Диспетчер событий X11 для оконного менеджера.

pub mod ewmh;
pub mod keyboard;
pub mod overlays;
pub mod pointer;
pub mod window;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::protocol::Event;

use crate::wm::WindowManager;

impl WindowManager {
    pub fn handle_event(&mut self, ev: Event) {
        if self.handle_overlay_event(&ev) {
            return;
        }

        match ev {
            Event::MapRequest(e) => {
                if self.should_manage(e.window) {
                    self.manage_window(e.window);
                } else {
                    let conn = self.wm.conn();
                    let _ = conn.map_window(e.window);
                    let _ = conn.flush();
                }
            }
            Event::UnmapNotify(e) => self.on_unmap_notify(e),
            Event::DestroyNotify(e) => self.on_destroy_notify(e),
            Event::ConfigureRequest(e) => self.on_configure_request(e),
            Event::PropertyNotify(e) => self.on_property_notify(e),
            Event::ClientMessage(e) => self.on_client_message(e),
            Event::Expose(e) => self.on_expose(e),
            Event::KeyPress(e) => self.on_key_press(e),
            Event::KeyRelease(e) => self.on_key_release(e),
            Event::ButtonPress(e) => self.on_button_press(e),
            Event::MotionNotify(e) => self.on_motion_notify(e),
            Event::EnterNotify(e) => self.on_enter_notify(e),
            Event::LeaveNotify(e) => self.on_leave_notify(e),
            Event::ButtonRelease(e) => self.on_button_release(e),
            _ => {}
        }
    }
}
