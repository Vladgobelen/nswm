//! Преобразование Lua-таблицы `field { ... }` в дерево `nstk::Field` для декораций и диалогов.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use mlua::{Function, Lua, Table, Value};
use nstk::button::{Button, ButtonStyle};
use nstk::color::Color;
use nstk::field::{Anchor, Field, TextAnchor};
use nstk::geometry::Rect;
use nstk::img::{Filter, ImageLoader};

pub fn parse_color(v: u32) -> Color {
    if v == 0 {
        Color::TRANSPARENT
    } else if v > 0x00FF_FFFF {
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

fn read_u32_color(spec: &Table, key: &str) -> Option<Color> {
    match spec.get::<Value>(key).ok()? {
        Value::Integer(i) => Some(parse_color(i as u32)),
        Value::Number(n) => Some(parse_color(n as i64 as u32)),
        _ => None,
    }
}

pub fn build_field(
    lua: &Rc<Lua>,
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

    let bg = read_u32_color(spec, "bg");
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
        let hover_bg = read_u32_color(spec, "bg_hover")
            .or(bg)
            .unwrap_or(Color::TRANSPARENT);
        let style = ButtonStyle {
            bg: bg.unwrap_or(Color::TRANSPARENT),
            bg_hover: hover_bg,
            bg_pressed: hover_bg,
            text: read_u32_color(spec, "text_color").unwrap_or(Color::WHITE),
            border: None,
            border_hover: None,
            border_pressed: None,
            border_width: 0,
            border_radius: (rad, rad, rad, rad),
        };
        let mut btn = Button::new(x, y, w, h, text.as_deref().unwrap_or(""), style).into_field();
        if text.is_some() {
            btn.set_text_anchor(TextAnchor::TopLeft {
                padding: spec.get::<i32>("text_padding").unwrap_or(8),
            });
            btn.set_text_size(spec.get::<f32>("text_size").unwrap_or(12.0));
            btn.set_text_one_line(true);
        } else {
            btn.clear_text();
        }
        btn
    } else {
        let mut plain = Field::new(x, y, w, h);
        if let Some(c) = bg {
            plain.set_bg(Some(c));
        }
        if rad > 0 {
            plain.set_border_radius(rad);
        }
        if let Some(t) = text {
            plain.set_text(&t);
            let anchor = match spec.get::<String>("text_anchor").as_deref() {
                Ok("center") => TextAnchor::Center {
                    padding: spec.get::<i32>("text_padding").unwrap_or(4),
                },
                _ => TextAnchor::TopLeft {
                    padding: spec.get::<i32>("text_padding").unwrap_or(8),
                },
            };
            plain.set_text_anchor(anchor);
            plain.set_text_size(spec.get::<f32>("text_size").unwrap_or(12.0));
            plain.set_text_color(read_u32_color(spec, "text_color").unwrap_or(Color::WHITE));
            plain.set_text_one_line(true);
        }
        plain
    };

    if let Ok(img_path) = spec.get::<String>("image") {
        if !img_path.is_empty() {
            let sz = spec.get::<u32>("image_size").unwrap_or(w.min(h).max(16) as u32);
            let loader = ImageLoader::new();
            if let Some(pixels) = loader.load(Path::new(&img_path), sz, Filter::Bilinear) {
                f.set_image(sz as i32, sz as i32, pixels);
            }
        }
    }

    f.set_anchor(Anchor::TOP_LEFT);
    f.set_offset_px(x, y);

    let left_cb = on_press.or(on_click);
    if left_cb.is_some() || on_right_click.is_some() {
        let q = Rc::clone(&cb_queue);
        let key_left = left_cb.and_then(|fn_l| lua.create_registry_value(fn_l).ok());
        let key_right = on_right_click.and_then(|fn_r| lua.create_registry_value(fn_r).ok());
        let lua_rc = Rc::clone(lua);

        f.set_on_click(move |_, _, _, button| {
            if button == 1 {
                if let Some(ref k) = key_left {
                    if let Ok(func_val) = lua_rc.registry_value::<Function>(k) {
                        q.borrow_mut().push(func_val);
                    }
                }
            } else if button == 3 {
                if let Some(ref k) = key_right {
                    if let Ok(func_val) = lua_rc.registry_value::<Function>(k) {
                        q.borrow_mut().push(func_val);
                    }
                }
            }
        });
    }

    if let Ok(bw) = spec.get::<i32>("border_width") {
        f.set_border_width(bw);
    }
    if let Some(bc) = read_u32_color(spec, "border_color") {
        f.set_border(Some(bc));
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
