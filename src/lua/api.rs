//! Lua API `wm` для виджетов оконного менеджера.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mlua::{Function, Lua, Table, Value, Variadic};
use nstk::geometry::Rect;
use nstk::DeTheme;

use super::convert::build_theme_table;
use super::types::{Padding, PopupItemSpec, RuleSnapshot, WmCommand};

pub fn install_wm_api(
    lua: &Lua,
    queue: Rc<RefCell<Vec<WmCommand>>>,
    rules_cache: Rc<RefCell<HashMap<u32, RuleSnapshot>>>,
    workarea: Rect,
    screen: (i32, i32),
) -> mlua::Result<()> {
    let wm = lua.create_table()?;
    wm.set("_wa_x", workarea.x)?;
    wm.set("_wa_y", workarea.y)?;
    wm.set("_wa_w", workarea.w)?;
    wm.set("_wa_h", workarea.h)?;
    wm.set("_scr_w", screen.0)?;
    wm.set("_scr_h", screen.1)?;
    wm.set("_ptr_x", 0)?;
    wm.set("_ptr_y", 0)?;
    wm.set("_windows", lua.create_table()?)?;
    wm.set("_theme", build_theme_table(lua, &DeTheme::load_current())?)?;

    wm.set(
        "theme",
        lua.create_function(|_, this: Table| this.get::<Table>("_theme"))?,
    )?;

    wm.set(
        "workarea",
        lua.create_function(|lua, this: Table| {
            let t = lua.create_table()?;
            t.set("x", this.get::<i32>("_wa_x")?)?;
            t.set("y", this.get::<i32>("_wa_y")?)?;
            t.set("w", this.get::<i32>("_wa_w")?)?;
            t.set("h", this.get::<i32>("_wa_h")?)?;
            Ok(t)
        })?,
    )?;

    wm.set(
        "screen",
        lua.create_function(|lua, this: Table| {
            let t = lua.create_table()?;
            t.set("w", this.get::<i32>("_scr_w")?)?;
            t.set("h", this.get::<i32>("_scr_h")?)?;
            Ok(t)
        })?,
    )?;

    wm.set(
        "cursor_pos",
        lua.create_function(|_, this: Table| {
            let x = this.get::<i32>("_ptr_x")?;
            let y = this.get::<i32>("_ptr_y")?;
            Ok((x, y))
        })?,
    )?;

    wm.set(
        "windows",
        lua.create_function(|_, this: Table| this.get::<Table>("_windows"))?,
    )?;

    {
        let rc = Rc::clone(&rules_cache);
        wm.set(
            "get_rule",
            lua.create_function(move |lua, (_this, id): (Table, u32)| {
                let t = lua.create_table()?;
                if let Some(r) = rc.borrow().get(&id) {
                    t.set("app_key", r.app_key.as_str())?;
                    t.set("remember_geometry", r.remember_geometry)?;
                    t.set("lock_position", r.lock_position)?;
                    t.set("lock_size", r.lock_size)?;
                    t.set("maximized", r.maximized)?;
                    t.set("fullscreen", r.fullscreen)?;
                    t.set("borderless", r.borderless)?;
                    t.set("above", r.above)?;
                    t.set("below", r.below)?;
                    t.set("skip_taskbar", r.skip_taskbar)?;
                    t.set("no_focus_on_open", r.no_focus_on_open)?;
                    t.set("focus_stealing_prevention", r.focus_stealing_prevention)?;
                    t.set("focus_follows_mouse", r.focus_follows_mouse)?;
                    if let Some(x) = r.x { t.set("x", x)?; }
                    if let Some(y) = r.y { t.set("y", y)?; }
                    if let Some(w) = r.w { t.set("w", w)?; }
                    if let Some(h) = r.h { t.set("h", h)?; }
                    if let Some(mw) = r.min_w { t.set("min_w", mw)?; }
                    if let Some(mh) = r.min_h { t.set("min_h", mh)?; }
                    if let Some(xw) = r.max_w { t.set("max_w", xw)?; }
                    if let Some(xh) = r.max_h { t.set("max_h", xh)?; }
                } else {
                    t.set("app_key", "")?;
                    t.set("remember_geometry", true)?;
                    t.set("lock_position", false)?;
                    t.set("lock_size", false)?;
                    t.set("maximized", false)?;
                    t.set("fullscreen", false)?;
                    t.set("borderless", false)?;
                    t.set("above", false)?;
                    t.set("below", false)?;
                    t.set("skip_taskbar", false)?;
                    t.set("no_focus_on_open", false)?;
                    t.set("focus_stealing_prevention", false)?;
                    t.set("focus_follows_mouse", false)?;
                }
                Ok(t)
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "set_rule",
            lua.create_function(move |_, (_this, id, key, val): (Table, u32, String, Value)| {
                match val {
                    Value::Boolean(b) => {
                        q.borrow_mut().push(WmCommand::SetRuleBool(id, key, b));
                    }
                    Value::Integer(i) => {
                        q.borrow_mut()
                            .push(WmCommand::SetRuleInt(id, key, Some(i as i32)));
                    }
                    Value::Number(n) => {
                        q.borrow_mut()
                            .push(WmCommand::SetRuleInt(id, key, Some(n.round() as i32)));
                    }
                    Value::Nil => {
                        q.borrow_mut().push(WmCommand::SetRuleInt(id, key, None));
                    }
                    _ => {}
                }
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "bind_hotkeys",
            lua.create_function(move |_, (_this, tbl): (Table, Table)| {
                let mut map = HashMap::new();
                for pair in tbl.pairs::<String, String>() {
                    if let Ok((action, combo)) = pair {
                        let a = action.trim();
                        let c = combo.trim();
                        if !a.is_empty() && !c.is_empty() {
                            map.insert(a.to_string(), c.to_string());
                        }
                    }
                }
                q.borrow_mut().push(WmCommand::BindHotkeys(map));
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "focus_next",
            lua.create_function(move |_, _this: Table| {
                q.borrow_mut().push(WmCommand::FocusNext);
                Ok(())
            })?,
        )?;
    }

    macro_rules! push_id_cmd {
        ($name:expr, $variant:expr) => {{
            let q = Rc::clone(&queue);
            wm.set(
                $name,
                lua.create_function(move |_, (_this, id): (Table, u32)| {
                    q.borrow_mut().push($variant(id));
                    Ok(())
                })?,
            )?;
        }};
    }

    push_id_cmd!("focus", WmCommand::Focus);
    push_id_cmd!("close", WmCommand::Close);
    push_id_cmd!("minimize", WmCommand::Minimize);
    push_id_cmd!("toggle_maximize", WmCommand::ToggleMaximize);
    push_id_cmd!("toggle_above", WmCommand::ToggleAbove);
    push_id_cmd!("refresh_decorations", WmCommand::RefreshDecorations);
    push_id_cmd!("save_geometry", WmCommand::SaveGeometry);
    push_id_cmd!("reset_rule", WmCommand::ResetRule);
    push_id_cmd!("begin_move", WmCommand::BeginMove);

    {
        let q = Rc::clone(&queue);
        wm.set(
            "begin_resize",
            lua.create_function(move |_, (_this, id, edges): (Table, u32, String)| {
                q.borrow_mut().push(WmCommand::BeginResize(id, edges));
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "set_borderless",
            lua.create_function(move |_, (_this, id, v): (Table, u32, bool)| {
                q.borrow_mut().push(WmCommand::SetBorderless(id, v));
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "grab_pointer",
            lua.create_function(move |_, (_this, cursor): (Table, Option<String>)| {
                q.borrow_mut()
                    .push(WmCommand::GrabPointer(cursor.unwrap_or_default()));
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "ungrab_pointer",
            lua.create_function(move |_, _this: Table| {
                q.borrow_mut().push(WmCommand::UngrabPointer);
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "grab_keyboard",
            lua.create_function(move |_, _this: Table| {
                q.borrow_mut().push(WmCommand::GrabKeyboard);
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "ungrab_keyboard",
            lua.create_function(move |_, _this: Table| {
                q.borrow_mut().push(WmCommand::UngrabKeyboard);
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "set_fullscreen",
            lua.create_function(move |_, (_this, id, v): (Table, u32, bool)| {
                q.borrow_mut().push(WmCommand::SetFullscreen(id, v));
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "set_padding",
            lua.create_function(
                move |_, (_this, id, l, t, r, b): (Table, u32, i32, i32, i32, i32)| {
                    q.borrow_mut().push(WmCommand::SetPadding(
                        id,
                        Padding {
                            left: l,
                            top: t,
                            right: r,
                            bottom: b,
                        },
                    ));
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "move_resize",
            lua.create_function(
                move |_, (_this, id, x, y, w, h): (Table, u32, i32, i32, i32, i32)| {
                    q.borrow_mut()
                        .push(WmCommand::MoveResize(id, Rect::new(x, y, w, h)));
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "emit",
            lua.create_function(
                move |lua, (_this, name, args): (Table, String, Variadic<Value>)| {
                    let mut keys = Vec::with_capacity(args.len());
                    for v in args {
                        keys.push(lua.create_registry_value(v)?);
                    }
                    q.borrow_mut().push(WmCommand::EmitEvent(name, keys));
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "open_popup",
            lua.create_function(
                move |lua, (_this, x, y, items_tbl): (Table, i32, i32, Table)| {
                    let mut items = Vec::new();
                    for pair in items_tbl.sequence_values::<Table>() {
                        let it = pair?;
                        let is_sep = it.get::<bool>("separator").unwrap_or(false);
                        let label = it.get::<String>("label").unwrap_or_default();
                        let shortcut = it.get::<String>("shortcut").ok();
                        let on_click = it
                            .get::<Function>("on_click")
                            .ok()
                            .and_then(|f| lua.create_registry_value(f).ok());
                        items.push(PopupItemSpec {
                            label,
                            shortcut,
                            is_separator: is_sep,
                            on_click,
                        });
                    }
                    q.borrow_mut().push(WmCommand::OpenPopup(x, y, items));
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "open_dialog",
            lua.create_function(move |lua, (_this, name, spec): (Table, String, Table)| {
                let key = lua.create_registry_value(spec)?;
                q.borrow_mut().push(WmCommand::OpenDialog(name, key));
                Ok(())
            })?,
        )?;
    }

    {
        let q = Rc::clone(&queue);
        wm.set(
            "close_dialog",
            lua.create_function(move |_, (_this, name): (Table, String)| {
                q.borrow_mut().push(WmCommand::CloseDialog(name));
                Ok(())
            })?,
        )?;
    }

    lua.globals().set("wm", wm)?;
    Ok(())
}
