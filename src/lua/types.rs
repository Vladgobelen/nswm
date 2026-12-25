//! Типы команд, снимков окон и правил для обмена между ядром `nswm` и Lua-виджетами.

use mlua::RegistryKey;
use nstk::geometry::Rect;
use x11rb::protocol::xproto::Window;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone)]
pub struct RuleSnapshot {
    pub app_key: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub w: Option<i32>,
    pub h: Option<i32>,
    pub min_w: Option<i32>,
    pub min_h: Option<i32>,
    pub max_w: Option<i32>,
    pub max_h: Option<i32>,
    pub maximized: bool,
    pub fullscreen: bool,
    pub borderless: bool,
    pub above: bool,
    pub below: bool,
    pub skip_taskbar: bool,
    pub remember_geometry: bool,
    pub lock_position: bool,
    pub lock_size: bool,
    pub no_focus_on_open: bool,
    pub focus_stealing_prevention: bool,
    pub focus_follows_mouse: bool,
}

#[derive(Debug)]
pub struct PopupItemSpec {
    pub label: String,
    pub shortcut: Option<String>,
    pub is_separator: bool,
    pub on_click: Option<RegistryKey>,
}

#[derive(Debug)]
pub enum WmCommand {
    Focus(Window),
    FocusNext,
    Close(Window),
    Minimize(Window),
    ToggleMaximize(Window),
    SetFullscreen(Window, bool),
    ToggleAbove(Window),
    SetBorderless(Window, bool),
    SetPadding(Window, Padding),
    MoveResize(Window, Rect),
    BeginMove(Window),
    BeginResize(Window, String),
    GrabPointer(String),
    UngrabPointer,
    GrabKeyboard,
    UngrabKeyboard,
    BindHotkeys(std::collections::HashMap<String, String>),
    SaveGeometry(Window),
    RefreshDecorations(Window),
    SetRuleBool(Window, String, bool),
    SetRuleInt(Window, String, Option<i32>),
    ResetRule(Window),
    EmitEvent(String, Vec<RegistryKey>),
    OpenPopup(i32, i32, Vec<PopupItemSpec>),
    OpenDialog(String, RegistryKey),
    CloseDialog(String),
}

#[derive(Debug, Clone)]
pub struct WinSnapshot {
    pub id: Window,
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
