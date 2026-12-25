//! Конвертация снимков окон (`WinSnapshot`) и темы (`DeTheme`) в Lua-таблицы для `nswm`.

use mlua::{Lua, Table};
use nstk::DeTheme;

use super::types::WinSnapshot;

pub fn win_to_lua(lua: &Lua, w: &WinSnapshot) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("id", w.id)?;
    t.set("title", w.title.as_str())?;
    t.set("class", w.class.as_str())?;
    t.set("exe_path", w.exe_path.as_str())?;
    t.set("x", w.x)?;
    t.set("y", w.y)?;
    t.set("w", w.w)?;
    t.set("h", w.h)?;
    t.set("focused", w.focused)?;
    t.set("hidden", w.hidden)?;
    t.set("maximized", w.maximized)?;
    t.set("fullscreen", w.fullscreen)?;
    t.set("above", w.above)?;
    t.set("below", w.below)?;
    t.set("skip_taskbar", w.skip_taskbar)?;
    t.set("borderless", w.borderless)?;

    let pad = lua.create_table()?;
    pad.set("left", w.padding.left)?;
    pad.set("top", w.padding.top)?;
    pad.set("right", w.padding.right)?;
    pad.set("bottom", w.padding.bottom)?;
    t.set("padding", pad)?;
    Ok(t)
}

pub fn build_theme_table(lua: &Lua, th: &DeTheme) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("use_kde", th.use_kde)?;
    t.set("panel_bg", th.panel_bg)?;
    t.set("panel_fg", th.panel_fg)?;
    t.set("button_bg", th.button_bg)?;
    t.set("button_hover", th.button_hover)?;
    t.set("accent", th.accent)?;
    t.set("border", th.border)?;
    t.set("titlebar_active", th.titlebar_active)?;
    t.set("titlebar_inactive", th.titlebar_inactive)?;
    Ok(t)
}
