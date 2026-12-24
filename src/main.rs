#![forbid(unsafe_code)]
//! nswm — минимальный репарентинг-WM для NSDE на базе nstk и Lua-виджетов.

mod lua;
mod proc;
mod store;
mod theme;
mod wm;
mod x11;

use std::os::fd::AsFd;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify};
use nstk::color::Color;
use nstk::field::{Field, Theme};
use nstk::font::Font;
use nstk::x11::window::WindowType;
use nstk::x11::X11Backend;
use x11rb::connection::Connection;

use lua::LuaWidgetEngine;
use theme::WmTheme;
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
    let wm_th = WmTheme::load_current();
    Ok(Theme {
        bg: Color(wm_th.panel_bg),
        fg: Color(wm_th.panel_fg),
        font,
        font_size: 12.0,
    })
}

fn setup_theme_watcher() -> Option<Inotify> {
    let cfg_path = theme::settings_path();
    let dir = cfg_path.parent()?;
    let _ = std::fs::create_dir_all(dir);

    let inotify = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC).ok()?;
    let flags = AddWatchFlags::IN_CLOSE_WRITE
        | AddWatchFlags::IN_MOVED_TO
        | AddWatchFlags::IN_CREATE
        | AddWatchFlags::IN_DELETE;
    inotify.add_watch(dir, flags).ok()?;
    Some(inotify)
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

    let theme_watcher = setup_theme_watcher();

    while RUNNING.load(Ordering::SeqCst) {
        let (wm_ready, tk_ready, theme_changed) = {
            let tk_conn = tk_x11.conn.borrow();
            let mut fds = Vec::with_capacity(3);
            fds.push(PollFd::new(
                manager.wm.conn.stream().as_fd(),
                PollFlags::POLLIN,
            ));
            fds.push(PollFd::new(tk_conn.stream().as_fd(), PollFlags::POLLIN));

            let watcher_idx = if let Some(ref ino) = theme_watcher {
                let idx = fds.len();
                fds.push(PollFd::new(ino.as_fd(), PollFlags::POLLIN));
                Some(idx)
            } else {
                None
            };

            match poll(&mut fds, PollTimeout::NONE) {
                Ok(_) => {}
                Err(nix::errno::Errno::EINTR) => continue,
                Err(e) => return Err(format!("poll failed: {e}").into()),
            }

            let w_r = fds[0]
                .revents()
                .map(|r| r.contains(PollFlags::POLLIN))
                .unwrap_or(false);
            let t_r = fds[1]
                .revents()
                .map(|r| r.contains(PollFlags::POLLIN))
                .unwrap_or(false);
            let th_r = watcher_idx
                .and_then(|idx| fds.get(idx))
                .and_then(|fd| fd.revents())
                .map(|r| r.contains(PollFlags::POLLIN))
                .unwrap_or(false);

            (w_r, t_r, th_r)
        };

        if theme_changed {
            if let Some(ref ino) = theme_watcher {
                let _ = ino.read_events();
            }
            let wm_th = WmTheme::load_current();
            manager.theme.bg = Color(wm_th.panel_bg);
            manager.theme.fg = Color(wm_th.panel_fg);
            manager.lua_engine.reload_theme(&wm_th);
            let ids: Vec<_> = manager.clients.keys().copied().collect();
            for id in ids {
                if let Some(mc) = manager.clients.get_mut(&id) {
                    mc.rebuild_decorations(
                        &manager.wm,
                        &manager.lua_engine,
                        &manager.theme,
                        &mut manager.scratch_buf,
                    );
                }
            }
        }

        if wm_ready {
            loop {
                let ev = match manager.wm.conn.poll_for_event() {
                    Ok(Some(ev)) => ev,
                    Ok(None) => break,
                    Err(e) => return Err(format!("x11 poll_for_event: {e}").into()),
                };
                manager.handle_event(ev);
            }
        }

        if tk_ready {
            while let Ok(Some(ev)) = tk_x11.poll_event() {
                manager.handle_event(ev);
            }
        }
    }

    eprintln!("[nswm] shutting down cleanly, restoring windows...");
    Ok(())
}
