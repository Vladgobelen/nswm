//! Публикация абстрактного API `wm` для Lua-виджетов поверх `nstk::lua::AppWidgetHost`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use nstk::field::Field;
use nstk::geometry::Rect;
use nstk::lua::{
    create_engine, set_host_prop, AppWidgetHost, HostArg, HostObject, ScriptValueKey,
};
use nstk::popup_window::PopupWindow;
use nstk::DeTheme;
use serde::Serialize;
use serde_json::json;
use x11rb::protocol::xproto::Window;

use crate::wm::WindowPolicy;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Padding {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Padding {
    pub const ZERO: Self = Self {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
}

#[derive(Debug)]
pub struct PopupItemSpec {
    pub label: String,
    pub shortcut: Option<String>,
    pub is_separator: bool,
    pub on_click: Option<ScriptValueKey>,
}

#[derive(Debug)]
pub enum WmCommand {
    Focus(Window),
    FocusNext,
    Close(Window),
    Minimize(Window),
    SetMaximized(Window, bool),
    ToggleMaximize(Window),
    SetFullscreen(Window, bool),
    SetAbove(Window, bool),
    ToggleAbove(Window),
    SetBelow(Window, bool),
    SetSkipTaskbar(Window, bool),
    SetBorderless(Window, bool),
    SetPadding(Window, Padding),
    SetPolicy(Window, WindowPolicy),
    MoveResize(Window, Rect),
    BeginMove(Window),
    BeginResize(Window, String),
    GrabPointer(String),
    UngrabPointer,
    GrabKeyboard,
    UngrabKeyboard,
    BindHotkeys(HashMap<String, String>),
    RefreshDecorations(Window),
    EmitEvent(String, Vec<ScriptValueKey>),
    OpenPopup(i32, i32, Vec<PopupItemSpec>),
    OpenDialog(String, ScriptValueKey),
    CloseDialog(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct WinSnapshot {
    pub id: Window,
    pub app_key: String,
    pub title: String,
    pub class: String,
    pub exe_path: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub focused: bool,
    pub hidden: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub above: bool,
    pub below: bool,
    pub skip_taskbar: bool,
    pub borderless: bool,
    pub padding: Padding,
}

struct WmApiState {
    workarea: Cell<Rect>,
    screen: Cell<(i32, i32)>,
    cursor: Cell<(i32, i32)>,
}

fn theme_to_json(th: &DeTheme) -> serde_json::Value {
    json!({
        "use_kde": th.use_kde,
        "panel_bg": th.panel_bg,
        "panel_fg": th.panel_fg,
        "button_bg": th.button_bg,
        "button_hover": th.button_hover,
        "accent": th.accent,
        "border": th.border,
        "titlebar_active": th.titlebar_active,
        "titlebar_inactive": th.titlebar_inactive,
    })
}

fn parse_opt_i32(val: Option<&serde_json::Value>) -> Option<i32> {
    let v = val?;
    v.as_i64()
        .map(|i| i as i32)
        .or_else(|| v.as_f64().map(|f| f.round() as i32))
}

fn parse_policy_json(v: &serde_json::Value) -> WindowPolicy {
    WindowPolicy {
        min_w: parse_opt_i32(v.get("min_w")),
        min_h: parse_opt_i32(v.get("min_h")),
        max_w: parse_opt_i32(v.get("max_w")),
        max_h: parse_opt_i32(v.get("max_h")),
        lock_position: v
            .get("lock_position")
            .and_then(|b| b.as_bool())
            .unwrap_or(false),
        lock_size: v
            .get("lock_size")
            .and_then(|b| b.as_bool())
            .unwrap_or(false),
        focus_stealing_prevention: v
            .get("focus_stealing_prevention")
            .and_then(|b| b.as_bool())
            .unwrap_or(false),
        focus_follows_mouse: v
            .get("focus_follows_mouse")
            .and_then(|b| b.as_bool())
            .unwrap_or(false),
    }
}

pub struct WmHost {
    host: AppWidgetHost,
    api_state: Rc<WmApiState>,
    queue: Rc<RefCell<Vec<WmCommand>>>,
}

impl WmHost {
    pub fn new(workarea: Rect, screen: (i32, i32)) -> Result<Self, Box<dyn std::error::Error>> {
        let wdir = widgets_dir();
        let engine = create_engine(&[wdir.as_path()])?;
        let queue = Rc::new(RefCell::new(Vec::new()));

        let api_state = Rc::new(WmApiState {
            workarea: Cell::new(workarea),
            screen: Cell::new(screen),
            cursor: Cell::new((0, 0)),
        });

        let wm = HostObject::new(&engine, "wm")?;
        wm.set_prop("_windows", HostArg::Json(json!([])));
        wm.set_prop("_theme", HostArg::Json(theme_to_json(&DeTheme::load_current())));

        {
            let st = Rc::clone(&api_state);
            wm.add_fn_ret_json("workarea", move || {
                let wa = st.workarea.get();
                json!({ "x": wa.x, "y": wa.y, "w": wa.w, "h": wa.h })
            })?;
        }
        {
            let st = Rc::clone(&api_state);
            wm.add_fn_ret_json("screen", move || {
                let (w, h) = st.screen.get();
                json!({ "w": w, "h": h })
            })?;
        }
        {
            let st = Rc::clone(&api_state);
            wm.add_fn_ret_i32_pair("cursor_pos", move || st.cursor.get())?;
        }

        wm.eval_snippet(
            "function wm:theme() return self._theme end\n\
             function wm:windows() return self._windows end",
        )?;

        {
            let q = Rc::clone(&queue);
            wm.add_fn_map_str("bind_hotkeys", move |map| {
                q.borrow_mut().push(WmCommand::BindHotkeys(map));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn0("focus_next", move || {
                q.borrow_mut().push(WmCommand::FocusNext);
            })?;
        }

        macro_rules! push_id_cmd {
            ($name:expr, $variant:expr) => {{
                let q = Rc::clone(&queue);
                wm.add_fn1_u32($name, move |id| {
                    q.borrow_mut().push($variant(id));
                })?;
            }};
        }

        push_id_cmd!("focus", WmCommand::Focus);
        push_id_cmd!("close", WmCommand::Close);
        push_id_cmd!("minimize", WmCommand::Minimize);
        push_id_cmd!("toggle_maximize", WmCommand::ToggleMaximize);
        push_id_cmd!("toggle_above", WmCommand::ToggleAbove);
        push_id_cmd!("refresh_decorations", WmCommand::RefreshDecorations);
        push_id_cmd!("begin_move", WmCommand::BeginMove);

        {
            let q = Rc::clone(&queue);
            wm.add_fn2_u32_str("begin_resize", move |id, edges| {
                q.borrow_mut().push(WmCommand::BeginResize(id, edges));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn2_u32_bool("set_maximized", move |id, v| {
                q.borrow_mut().push(WmCommand::SetMaximized(id, v));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn2_u32_bool("set_fullscreen", move |id, v| {
                q.borrow_mut().push(WmCommand::SetFullscreen(id, v));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn2_u32_bool("set_above", move |id, v| {
                q.borrow_mut().push(WmCommand::SetAbove(id, v));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn2_u32_bool("set_below", move |id, v| {
                q.borrow_mut().push(WmCommand::SetBelow(id, v));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn2_u32_bool("set_skip_taskbar", move |id, v| {
                q.borrow_mut().push(WmCommand::SetSkipTaskbar(id, v));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn2_u32_bool("set_borderless", move |id, v| {
                q.borrow_mut().push(WmCommand::SetBorderless(id, v));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn3_u32_str_json("set_policy", move |id, _tag, val| {
                q.borrow_mut()
                    .push(WmCommand::SetPolicy(id, parse_policy_json(&val)));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn1_opt_str("grab_pointer", move |cursor| {
                q.borrow_mut()
                    .push(WmCommand::GrabPointer(cursor.unwrap_or_default()));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn0("ungrab_pointer", move || {
                q.borrow_mut().push(WmCommand::UngrabPointer);
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn0("grab_keyboard", move || {
                q.borrow_mut().push(WmCommand::GrabKeyboard);
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn0("ungrab_keyboard", move || {
                q.borrow_mut().push(WmCommand::UngrabKeyboard);
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn5_u32_i32x4("set_padding", move |id, l, t, r, b| {
                q.borrow_mut().push(WmCommand::SetPadding(
                    id,
                    Padding {
                        left: l,
                        top: t,
                        right: r,
                        bottom: b,
                    },
                ));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn5_u32_i32x4("move_resize", move |id, x, y, w, h| {
                q.borrow_mut()
                    .push(WmCommand::MoveResize(id, Rect::new(x, y, w, h)));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn_emit("emit", move |name, keys| {
                q.borrow_mut().push(WmCommand::EmitEvent(name, keys));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn_open_popup("open_popup", move |x, y, raw_items| {
                let items = raw_items
                    .into_iter()
                    .map(|(label, shortcut, is_separator, on_click)| PopupItemSpec {
                        label,
                        shortcut,
                        is_separator,
                        on_click,
                    })
                    .collect();
                q.borrow_mut().push(WmCommand::OpenPopup(x, y, items));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn_store_spec("open_dialog", move |name, key| {
                q.borrow_mut().push(WmCommand::OpenDialog(name, key));
            })?;
        }
        {
            let q = Rc::clone(&queue);
            wm.add_fn1_str("close_dialog", move |name| {
                q.borrow_mut().push(WmCommand::CloseDialog(name));
            })?;
        }

        let mut host = AppWidgetHost::new(engine);
        host.load_dir(&wdir);

        Ok(Self {
            host,
            api_state,
            queue,
        })
    }

    pub fn widget_count(&self) -> usize {
        self.host.widget_count()
    }

    pub fn reload_theme(&self, th: &DeTheme) {
        set_host_prop(
            &self.host.engine,
            "wm",
            "_theme",
            HostArg::Json(theme_to_json(th)),
        );
    }

    pub fn update_metrics(&self, workarea: Rect, screen: (i32, i32)) {
        self.api_state.workarea.set(workarea);
        self.api_state.screen.set(screen);
    }

    pub fn update_cursor(&self, x: i32, y: i32) {
        self.api_state.cursor.set((x, y));
    }

    pub fn sync_windows(&self, wins: &[WinSnapshot]) {
        let arr: Vec<serde_json::Value> = wins
            .iter()
            .map(|w| serde_json::to_value(w).unwrap_or_else(|_| json!({})))
            .collect();
        set_host_prop(
            &self.host.engine,
            "wm",
            "_windows",
            HostArg::Json(serde_json::Value::Array(arr)),
        );
    }

    pub fn build_window_decorations(
        &self,
        win: &WinSnapshot,
        container: &mut Field,
    ) -> Vec<(Rect, String)> {
        if win.borderless || win.fullscreen {
            return Vec::new();
        }
        let val = serde_json::to_value(win).unwrap_or_else(|_| json!({}));
        self.host
            .render_into_container("render_window", &val, win.w, win.h, container)
    }

    pub fn build_dialog_from_key(
        &self,
        key: ScriptValueKey,
        w: i32,
        h: i32,
        dlg: &mut PopupWindow,
    ) -> Option<(i32, i32, i32, i32)> {
        self.host.build_dialog_from_key(key, w, h, dlg)
    }

    pub fn on_window_open_single(&self, widget_idx: usize, win: &WinSnapshot) {
        let val = serde_json::to_value(win).unwrap_or_else(|_| json!({}));
        self.host
            .call_hook_json_single(widget_idx, "on_window_open", &val);
    }

    pub fn on_window_updated_single(&self, widget_idx: usize, win: &WinSnapshot) {
        let val = serde_json::to_value(win).unwrap_or_else(|_| json!({}));
        self.host
            .call_hook_json_single(widget_idx, "on_window_updated", &val);
    }

    pub fn on_pointer_motion(&self, rx: i32, ry: i32) {
        self.host.call_hook_i32_pair("on_pointer_motion", rx, ry);
    }

    pub fn on_pointer_release(&self, rx: i32, ry: i32, button: u8) {
        self.host
            .call_hook_i32_pair_u8("on_pointer_release", rx, ry, button);
    }

    pub fn on_hotkey(&self, name: &str) -> bool {
        self.host.call_hook_str_bool("on_hotkey", name)
    }

    pub fn on_key_press(&self, keycode: u8, state: u16) -> bool {
        self.host.call_hook_u8_u16_bool("on_key_press", keycode, state)
    }

    pub fn on_key_release(&self, keycode: u8, state: u16) -> bool {
        self.host
            .call_hook_u8_u16_bool("on_key_release", keycode, state)
    }

    pub fn dispatch_custom_event(&self, name: &str, keys: Vec<ScriptValueKey>) {
        self.host.dispatch_custom_event(name, keys);
    }

    pub fn invoke_registry_fn(&self, key: ScriptValueKey) {
        self.host.invoke_callback(key);
    }

    pub fn remove_registry_key(&self, key: ScriptValueKey) {
        self.host.remove_key(key);
    }

    pub fn gc_step(&self) {
        self.host.gc_step();
    }

    pub fn drain_commands(&self) -> Vec<WmCommand> {
        std::mem::take(&mut *self.queue.borrow_mut())
    }
}

fn widgets_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".config/nswm/widgets")
}
