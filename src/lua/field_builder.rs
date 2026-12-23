//! Преобразование Lua-таблицы `field { ... }` в дерево `nstk::Field` для декораций окон.

use std::cell::RefCell;
use std::rc::Rc;

use mlua::{Function, Lua, Table, Value};
use nstk::button::{Button, ButtonStyle};
use nstk::color::Color;
use nstk::field::{Anchor, Field, TextAnchor};
use nstk::geometry::Rect;

pub fn parse_color(v: u32) -> Color {
    if v > 0x00FF_FFFF {
        let a = ((v >> 24) & 0xFF) as u8;
        let r = ((v >> 16) & 0xFF) as u8;
        let g = ((v >> 8) & 0xFF) as u8;
        let b = (v & 0xFF) as u8;
        Color::rgba(r, g, b, a)
    } else {
        let r = ((v >> 16) & 0xFF) as u8;
        let g = ((v >> 8) & 0xFF) as u8;
        let b = (v & 0xFF) as u8;
        Color::rgb(r, g, b)
    }
}

pub fn build_field(
    lua: &Lua,
    spec: &Table,
    parent_origin: (i32, i32),
    parent_w: i32,
    parent_h: i32,
    cb_queue: Rc<RefCell<Vec<Function>>>,
    cursor_zones: &mut Vec<(Rect, String)>,
) -> Option<Field> {
    let x = spec.get::<i32>("x").unwrap_or(0);
    let y = spec.get::<i32>("y").unwrap_or(0);
    let w = spec.get::<i32>("w").unwrap_or(parent_w).max(1);
    let h = spec.get::<i32>("h").unwrap_or(parent_h).max(1);

    let abs_x = parent_origin.0 + x;
    let abs_y = parent_origin.1 + y;

    let bg = spec.get::<u32>("bg").ok().map(parse_color);
    let text = spec.get::<String>("text").ok();
    let on_press = spec.get::<Function>("on_press").ok();
    let on_click = spec.get::<Function>("on_click").ok();
    let on_right_click = spec.get::<Function>("on_right_click").ok();

    if let Ok(cursor) = spec.get::<String>("cursor") {
        if !cursor.is_empty() {
            cursor_zones.push((Rect::new(abs_x, abs_y, w, h), cursor));
        }
    }

    let rad = spec.get::<i32>("radius").unwrap_or(0);
    let has_interactive = on_press.is_some() || on_click.is_some() || on_right_click.is_some();

    let mut f = if has_interactive {
        let hover_bg = spec
            .get::<u32>("bg_hover")
            .ok()
            .map(parse_color)
            .or(bg)
            .unwrap_or(Color::TRANSPARENT);
        let style = ButtonStyle {
            bg: bg.unwrap_or(Color::TRANSPARENT),
            bg_hover: hover_bg,
            bg_pressed: hover_bg,
            text: spec
                .get::<u32>("text_color")
                .ok()
                .map(parse_color)
                .unwrap_or(Color::WHITE),
            border: None,
            border_hover: None,
            border_pressed: None,
            border_width: 0,
            border_radius: (rad, rad, rad, rad),
        };
        let btn = Button::new(x, y, w, h, text.as_deref().unwrap_or(""), style);
        btn.into_field()
    } else {
        let mut plain = Field::new(x, y, w, h);
        if let Some(c) = bg {
            plain.set_bg(Some(c));
        }
        if let Some(t) = text {
            plain.set_text(&t);
            plain.set_text_anchor(TextAnchor::TopLeft {
                padding: spec.get::<i32>("text_padding").unwrap_or(8),
            });
            plain.set_text_size(spec.get::<f32>("text_size").unwrap_or(12.0));
            plain.set_text_color(
                spec.get::<u32>("text_color")
                    .ok()
                    .map(parse_color)
                    .unwrap_or(Color::WHITE),
            );
            plain.set_text_one_line(true);
        }
        plain
    };

    f.set_anchor(Anchor::TOP_LEFT);
    f.set_offset_px(x, y);

    let left_cb = on_press.or(on_click);
    if left_cb.is_some() || on_right_click.is_some() {
        let q = Rc::clone(&cb_queue);
        let key_left = left_cb.and_then(|fn_l| lua.create_registry_value(fn_l).ok());
        let key_right = on_right_click.and_then(|fn_r| lua.create_registry_value(fn_r).ok());
        let lua_ptr = lua as *const Lua;

        f.set_on_click(move |_, _, _, button| {
            let lua_ref = unsafe { &*lua_ptr };
            if button == 1 {
                if let Some(ref k) = key_left {
                    if let Ok(func_val) = lua_ref.registry_value::<Function>(k) {
                        q.borrow_mut().push(func_val);
                    }
                }
            } else if button == 3 {
                if let Some(ref k) = key_right {
                    if let Ok(func_val) = lua_ref.registry_value::<Function>(k) {
                        q.borrow_mut().push(func_val);
                    }
                }
            }
        });
    }

    if let Ok(bw) = spec.get::<i32>("border_width") {
        f.set_border_width(bw);
    }
    if let Ok(bc) = spec.get::<u32>("border_color") {
        f.set_border(Some(parse_color(bc)));
    }
    if let Ok(layer) = spec.get::<u8>("layer") {
        f.set_layer(layer);
    }

    if let Ok(children) = spec.get::<Table>("children") {
        for pair in children.pairs::<i64, Value>() {
            if let Ok((_, Value::Table(child_spec))) = pair {
                if let Some(child_field) = build_field(
                    lua,
                    &child_spec,
                    (abs_x, abs_y),
                    w,
                    h,
                    Rc::clone(&cb_queue),
                    cursor_zones,
                ) {
                    f.add_child(child_field);
                }
            }
        }
    }

    Some(f)
}
