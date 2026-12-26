//! Linux 输入后端：X11 核心事件（`ButtonPress` / `ButtonRelease` / `MotionNotify` / `KeyPress` /
//! `KeyRelease`）翻成 [`RawInput`]。
//!
//! 口径：
//! - 按键走 `XLookupKeysym`，键码就是 X11 的 keysym（Xlib 内部的 keymap 即 XKB 维护的那份）；修饰键从
//!   `event.state` 的掩码位读，与 §8「修饰键由平台给、不做推断」一致。
//! - 滚轮是按钮 4/5（垂直）与 6/7（水平）：X11 的一格滚轮没有原生长度，这里按一档 ±120 填
//!   `wheel_delta`，与 Windows 的 `WM_MOUSEWHEEL` 单位同一口径（`PointerEvent.wheel_delta` 由后端
//!   定义单位，`normalize` 不做换算）。
//! - 坐标是 X11 的窗口内像素，X11 窗口尺寸本来就是物理像素。
//! - 压感：X11 核心协议只有按钮态，没有压感 / 倾角；笔在这条路径上按鼠标口径报（无压感设备 0.5）。
//!   XI2 的压感通道需要真机校验结构体布局，已写进协作看板。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Point2D;
use geom23_contracts::input::{DeviceId, KeyCode, KeyState, Modifiers, PointerId, PointerKind};

use crate::backend::{InputBackend, RawInput, RawKey, RawPointer};

use super::x11::{self, Display, Window, XEvent};
use super::{lock, LinuxState};

/// 鼠标设备号。
pub(crate) const DEVICE_MOUSE: u32 = 3;
/// 一档滚轮的增量（与 Windows 的 120 同口径）。
pub(crate) const WHEEL_NOTCH: f64 = 120.0;

/// Linux 输入后端句柄：与宿主共享同一份窗口状态。
#[derive(Clone)]
pub struct LinuxInput {
    /// 与宿主共享的窗口状态。
    pub(crate) state: Arc<Mutex<LinuxState>>,
}

impl InputBackend for LinuxInput {
    fn poll_input(&mut self) -> Option<RawInput> {
        lock(&self.state).raw_input.pop_front()
    }
}

/// X11 修饰键掩码 → 契约修饰键。
pub(crate) fn modifiers(state: u32) -> Modifiers {
    Modifiers {
        shift: state & x11::SHIFT_MASK != 0,
        ctrl: state & x11::CONTROL_MASK != 0,
        alt: state & x11::MOD1_MASK != 0,
        meta: state & x11::MOD4_MASK != 0,
        caps_lock: state & x11::LOCK_MASK != 0,
    }
}

/// 窗口内像素坐标 → 物理像素坐标。
///
/// X11 的窗口坐标就是像素；密度只影响 vp 换算，换算归 `normalize`。
pub(crate) fn position_px(x: i32, y: i32) -> Point2D {
    Point2D {
        x: f64::from(x),
        y: f64::from(y),
    }
}

/// 指针入队。
pub(crate) fn push_pointer(
    state: &mut LinuxState,
    kind: PointerKind,
    pos: Point2D,
    wheel: Point2D,
    stamp: f64,
) {
    state.raw_input.push_back(RawInput::Pointer(RawPointer {
        device: DeviceId(DEVICE_MOUSE),
        pointer: PointerId(0),
        kind,
        pos_px: pos,
        // 无压感设备：契约口径 0.5。
        pressure: 0.5,
        tilt: Point2D::default(),
        wheel_delta: wheel,
        button: geom23_contracts::input::PointerButton::None,
        stamp,
    }));
}

/// 按键入队。
pub(crate) fn push_key(
    state: &mut LinuxState,
    keysym: u64,
    mods: Modifiers,
    key_state: KeyState,
    button: geom23_contracts::input::PointerButton::None,
    stamp: f64,
) {
    state.raw_input.push_back(RawInput::Key(RawKey {
        key: KeyCode(keysym as u32),
        modifiers: mods,
        state: key_state,
        stamp,
    }));
}

/// 滚轮按钮（4/5/6/7）→ `wheel_delta`；不是滚轮按钮返回 `None`。
pub(crate) fn wheel_of(button: u32) -> Option<Point2D> {
    match button {
        4 => Some(Point2D {
            x: 0.0,
            y: WHEEL_NOTCH,
        }),
        5 => Some(Point2D {
            x: 0.0,
            y: -WHEEL_NOTCH,
        }),
        6 => Some(Point2D {
            x: -WHEEL_NOTCH,
            y: 0.0,
        }),
        7 => Some(Point2D {
            x: WHEEL_NOTCH,
            y: 0.0,
        }),
        _ => None,
    }
}

/// 把一条指针类事件翻成入队动作。
///
/// 返回 `true` 表示这条事件已被输入层消费。
pub(crate) fn translate(state: &mut LinuxState, event: &XEvent) -> bool {
    let kind = event.kind();
    if !matches!(
        kind,
        x11::BUTTON_PRESS | x11::BUTTON_RELEASE | x11::MOTION_NOTIFY
    ) {
        return false;
    }
    // SAFETY: 上面已确认是输入类事件。
    let input = unsafe { event.input() };
    let stamp = super::monotonic_seconds();
    match kind {
        x11::BUTTON_PRESS => {
            if let Some(wheel) = wheel_of(input.button) {
                push_pointer(
                    state,
                    PointerKind::Wheel,
                    position_px(input.x, input.y),
                    wheel,
                    stamp,
                );
                return true;
            }
            push_pointer(
                state,
                PointerKind::Down,
                position_px(input.x, input.y),
                Point2D::default(),
                stamp,
            );
            true
        }
        x11::BUTTON_RELEASE => {
            // 滚轮的 release 不重复上报。
            if wheel_of(input.button).is_some() {
                return true;
            }
            push_pointer(
                state,
                PointerKind::Up,
                position_px(input.x, input.y),
                Point2D::default(),
                stamp,
            );
            true
        }
        _ => {
            push_pointer(
                state,
                PointerKind::Move,
                position_px(input.x, input.y),
                Point2D::default(),
                stamp,
            );
            true
        }
    }
}

/// 按键事件：先让输入法拿提交串，再入队键事件。
///
/// 返回 `true` 表示事件已被输入法消费（此时不再上报裸键）。
pub(crate) fn translate_key(
    state: &mut LinuxState,
    event: &XEvent,
    display: *mut Display,
    window: Window,
) -> bool {
    let kind = event.kind();
    if kind != x11::KEY_PRESS && kind != x11::KEY_RELEASE {
        return false;
    }
    // SAFETY: 事件类型已确认。
    let input = unsafe { event.input() };
    let stamp = super::monotonic_seconds();
    let ic = state.ic();
    let mut consumed = false;

    if kind == x11::KEY_PRESS && !ic.is_null() {
        // 输入法先过一道：组词中的按键不进应用。
        // SAFETY: event 是有效 XEvent；window 是本后端窗口。
        let filtered = unsafe { x11::XFilterEvent(event as *const XEvent as *mut XEvent, window) };
        if filtered != 0 {
            consumed = true;
        }
        // 提交串：`Xutf8LookupString` 返回字节数，状态位说明是字符还是 keysym。
        let mut buffer = [0 as core::ffi::c_char; 128];
        let mut keysym: x11::KeySym = 0;
        let mut status: core::ffi::c_int = 0;
        // SAFETY: ic 有效；buffer / 出参都是本地变量。
        let written = unsafe {
            x11::Xutf8LookupString(
                ic,
                event as *const XEvent as *mut x11::XInputEvent,
                buffer.as_mut_ptr(),
                buffer.len() as core::ffi::c_int,
                &mut keysym,
                &mut status,
            )
        };
        if written > 0 && (status == x11::X_LOOKUP_CHARS || status == x11::X_LOOKUP_BOTH) {
            let text = String::from_utf8_lossy(unsafe {
                core::slice::from_raw_parts(buffer.as_ptr() as *const u8, written as usize)
            })
            .into_owned();
            state.commit_text(text);
            consumed = true;
        }
    }

    if consumed {
        return true;
    }

    // SAFETY: 事件类型是按键；index 0 取 group 0 的 keysym。
    let keysym = unsafe { x11::XLookupKeysym(event as *const XEvent as *mut x11::XInputEvent, 0) };
    let mods = modifiers(input.state);
    let key_state = if kind == x11::KEY_PRESS {
        KeyState::Pressed
    } else {
        KeyState::Released
    };
    push_key(state, keysym, mods, key_state, stamp);
    let _ = display;
    true
}
