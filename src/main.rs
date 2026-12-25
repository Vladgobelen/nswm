#![forbid(unsafe_code)]
//! nswm — минимальный репарентинг-WM для NSDE на базе единого X11-соединения, nstk и Lua-виджетов.

mod lua;
mod store;
mod wm;
mod x11;

use std::os::fd::AsFd;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use nstk::color::Color;
use nstk::field::{Field, Theme};
use nstk::font::Font;
use nstk::x11::window::WindowType;
use nstk::{DeTheme, DirWatcher};

use lua::LuaWidgetEngine;
use wm::WindowManager;
use x11::X11Wm;

static RUNNING: AtomicBool = AtomicBool::new(true);

fn main() {
    let _ = ctrlc::set_handler(|| {
        RUNNING.store(false, Ordering::SeqCst);
    });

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
    let wm_th = DeTheme::load_current();
    Ok(Theme {
        bg: Color(wm_th.panel_bg),
        fg: Color(wm_th.panel_fg),
        font,
        font_size: 12.0,
    })
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    eprintln!("[nswm] starting");

    let wm_x11 = X11Wm::connect()?;
    let tk_x11 = Rc::clone(&wm_x11.tk);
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
    manager.flush_lua_commands();
    manager.manage_existing_windows();

    let theme_watcher = nstk::de_theme::settings_path()
        .parent()
        .and_then(|dir| DirWatcher::new(dir).ok());

    while RUNNING.load(Ordering::SeqCst) {
        let (x11_ready, theme_changed) = {
            let conn = tk_x11.conn.borrow();
            let mut fds = Vec::with_capacity(2);
            fds.push(PollFd::new(conn.stream().as_fd(), PollFlags::POLLIN));

            let watcher_idx = if let Some(ref dw) = theme_watcher {
                let idx = fds.len();
                fds.push(PollFd::new(dw.as_fd(), PollFlags::POLLIN));
                Some(idx)
            } else {
                None
            };

            match poll(&mut fds, PollTimeout::NONE) {
                Ok(_) => {}
                Err(nix::errno::Errno::EINTR) => continue,
                Err(e) => return Err(format!("poll failed: {e}").into()),
            }

            let x_r = fds[0]
                .revents()
                .map(|r| r.contains(PollFlags::POLLIN))
                .unwrap_or(false);
            let th_r = watcher_idx
                .and_then(|idx| fds.get(idx))
                .and_then(|fd| fd.revents())
                .map(|r| r.contains(PollFlags::POLLIN))
                .unwrap_or(false);

            (x_r, th_r)
        };

        if theme_changed {
            if let Some(ref dw) = theme_watcher {
                dw.drain();
            }
            let wm_th = DeTheme::load_current();
            manager.theme.bg = Color(wm_th.panel_bg);
            manager.theme.fg = Color(wm_th.panel_fg);
            manager.lua_engine.reload_theme(&wm_th);
            manager.rebuild_all_decorations();
        }

        if x11_ready {
            while let Ok(Some(ev)) = tk_x11.poll_event() {
                manager.handle_event(ev);
            }
        }
    }

    eprintln!("[nswm] shutting down cleanly, restoring windows...");
    Ok(())
}
