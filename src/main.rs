//! nswm — минимальный репарентинг-WM для NSDE на базе nstk и Lua-виджетов.

mod lua;
mod proc;
mod store;
mod wm;
mod x11;

use std::os::fd::{AsRawFd, BorrowedFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use nstk::color::Color;
use nstk::field::{Field, Theme};
use nstk::font::Font;
use nstk::x11::window::WindowType;
use nstk::x11::X11Backend;
use x11rb::connection::Connection;

use lua::LuaWidgetEngine;
use wm::WindowManager;
use x11::X11Wm;

static RUNNING: AtomicBool = AtomicBool::new(true);

extern "C" fn handle_signal(_sig: libc::c_int) {
    RUNNING.store(false, Ordering::SeqCst);
}

fn main() {
    unsafe {
        libc::signal(libc::SIGINT, handle_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_signal as *const () as libc::sighandler_t);
    }

    if let Err(e) = run() {
        eprintln!("nswm: fatal error: {e}");
        std::process::exit(1);
    }
}

fn load_theme() -> Result<Theme, Box<dyn std::error::Error>> {
    let candidates = [
        "/usr/share/fonts/corefonts/verdana.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    let mut font = None;
    for path in candidates {
        if let Ok(f) = Font::load(path) {
            font = Some(f);
            break;
        }
    }
    let font = font.ok_or("No suitable TTF font found for nswm titlebars")?;
    Ok(Theme {
        bg: Color::rgb(0x24, 0x24, 0x2C),
        fg: Color::WHITE,
        font,
        font_size: 12.0,
    })
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    eprintln!("[nswm] starting");

    let wm_x11 = X11Wm::connect()?;
    let tk_x11 = Rc::new(X11Backend::new()?);
    let theme = load_theme()?;

    let wm_check = Field::window_with_type(
        Rc::clone(&tk_x11),
        WindowType::Normal,
        false,
        -10,
        -10,
        1,
        1,
    )?;
    if let Some(check_id) = wm_check.window_id() {
        wm_x11.init_ewmh(check_id)?;
    }

    let workarea = wm_x11.compute_workarea();
    let lua_engine = LuaWidgetEngine::new(workarea, (wm_x11.screen_w, wm_x11.screen_h))?;

    let mut manager = WindowManager::new(wm_x11, Rc::clone(&tk_x11), theme, lua_engine);
    manager.manage_existing_windows();

    let wm_fd = manager.wm.conn.stream().as_raw_fd();
    let tk_fd = tk_x11.as_raw_fd();

    while RUNNING.load(Ordering::SeqCst) {
        let mut fds = [
            PollFd::new(unsafe { BorrowedFd::borrow_raw(wm_fd) }, PollFlags::POLLIN),
            PollFd::new(unsafe { BorrowedFd::borrow_raw(tk_fd) }, PollFlags::POLLIN),
        ];

        match poll(&mut fds, PollTimeout::from(200u16)) {
            Ok(_) => {}
            Err(nix::errno::Errno::EINTR) => continue,
            Err(e) => return Err(format!("poll failed: {e}").into()),
        }

        loop {
            let ev = match manager.wm.conn.poll_for_event() {
                Ok(Some(ev)) => ev,
                Ok(None) => break,
                Err(e) => return Err(format!("x11 poll_for_event: {e}").into()),
            };
            manager.handle_event(ev);
        }

        while let Ok(Some(ev)) = tk_x11.poll_event() {
            manager.handle_event(ev);
        }
    }

    eprintln!("[nswm] shutting down cleanly, restoring windows...");
    Ok(())
}
