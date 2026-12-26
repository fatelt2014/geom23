//! Windows 输入后端：`WM_POINTER`（触摸 / 触控笔 / 鼠标）、`WM_KEY*`、`WM_POINTERWHEEL`。
//!
//! 只把原生输入翻成 [`RawInput`]（物理像素 + QPC 秒），归一化在 [`normalize`](crate::normalize)。
//! 鼠标也走 `WM_POINTER`（`EnableMouseInPointer`），这样触摸板、触屏、笔、鼠标是同一套代码（§6）。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Point2D;
use geom23_contracts::input::{
    DeviceId, KeyCode, KeyState, Modifiers, PointerButton, PointerId, PointerKind,
};

use crate::backend::{InputBackend, RawInput, RawKey, RawPointer};

use super::win32::{self, GetKeyState, GetPointerInfo, GetPointerPenInfo, GetPointerType, POINT};
use super::{lock, WinState};

/// Windows 输入后端句柄。
#[derive(Clone)]
pub struct WindowsInput {
    /// 与宿主共享的窗口状态。
    pub(crate) state: Arc<Mutex<WinState>>,
}

impl InputBackend for WindowsInput {
    fn poll_input(&mut self) -> Option<RawInput> {
        lock(&self.state).raw_input.pop_front()
    }
}

/// 当前修饰键状态。
pub fn modifiers() -> Modifiers {
    // SAFETY: `GetKeyState` 只读线程输入状态，无副作用。
    unsafe {
        Modifiers {
            shift: GetKeyState(win32::VK_SHIFT) < 0,
            ctrl: GetKeyState(win32::VK_CONTROL) < 0,
            alt: GetKeyState(win32::VK_MENU) < 0,
            meta: GetKeyState(win32::VK_LWIN) < 0,
            caps_lock: GetKeyState(win32::VK_CAPITAL) & 1 != 0,
        }
    }
}

/// 按键事件入队。`virtual_key` 直接用 Win32 虚拟键码（契约不解释语义）。
pub(crate) fn push_key(state: &mut WinState, virtual_key: u32, key_state: KeyState, stamp: f64) {
    state.raw_input.push_back(RawInput::Key(RawKey {
        key: KeyCode(virtual_key),
        modifiers: modifiers(),
        state: key_state,
        stamp,
    }));
}

/// 指针事件入队：屏幕像素 → 客户区像素，压感 / 倾角按设备类型取。
pub(crate) fn push_pointer(
    state: &mut WinState,
    kind: PointerKind,
    pointer: u32,
    screen_point: POINT,
    stamp: f64,
) {
    let hwnd = state.hwnd();
    // 屏幕像素 → 客户区像素（客户区左上为原点，Y 向下，与契约同向）。
    let point = super::window::screen_to_client(hwnd, screen_point);

    let mut pointer_type = win32::PT_MOUSE;
    // SAFETY: 出参是本地变量；失败时保留默认类型。
    unsafe {
        GetPointerType(pointer, &mut pointer_type);
    }

    let mut pressure = 0.5f32;
    let mut tilt = Point2D::default();
    if pointer_type == win32::PT_PEN {
        let mut pen: win32::POINTER_PEN_INFO = unsafe { core::mem::zeroed() };
        // SAFETY: 出参是本地零值结构，尺寸与系统一致。
        let ok = unsafe { GetPointerPenInfo(pointer, &mut pen) };
        if ok != 0 {
            // 契约压感是 0..=1，Win32 给 0..=1024。
            pressure = (pen.pressure as f32 / 1024.0).clamp(0.0, 1.0);
            tilt = Point2D {
                x: f64::from(pen.tilt_x),
                y: f64::from(pen.tilt_y),
            };
        }
    }

    state.raw_input.push_back(RawInput::Pointer(RawPointer {
        device: DeviceId(device_of(pointer_type)),
        pointer: PointerId(pointer),
        kind,
        button: pointer_button(pointer_type, pointer),
        pos_px: Point2D {
            x: f64::from(point.x),
            y: f64::from(point.y),
        },
        pressure,
        tilt,
        wheel_delta: Point2D::default(),
        stamp,
    }));

    if kind == PointerKind::Down {
        // 按下时显式捕获，保证拖出客户区仍收到 Move / Up（§6 触摸与笔的行为一致）。
        // SAFETY: hwnd 有效。
        unsafe {
            win32::SetCapture(hwnd);
        }
    } else if kind == PointerKind::Up {
        // SAFETY: 与 SetCapture 配对。
        unsafe {
            win32::ReleaseCapture();
        }
    }
}

/// 滚轮入队：增量随事件走契约 `PointerEvent.wheel_delta`（y 分量，正为向上）；
/// 句柄里的累计量只为兼容旧调用方保留。
pub(crate) fn push_wheel(state: &mut WinState, pointer: u32, screen_point: POINT, delta: f32) {
    state.wheel_delta += delta;
    let hwnd = state.hwnd();
    let point = super::window::screen_to_client(hwnd, screen_point);
    state.raw_input.push_back(RawInput::Pointer(RawPointer {
        device: DeviceId(device_of(win32::PT_MOUSE)),
        pointer: PointerId(pointer),
        kind: PointerKind::Wheel,
        button: PointerButton::None,
        pos_px: Point2D {
            x: f64::from(point.x),
            y: f64::from(point.y),
        },
        pressure: 0.5,
        tilt: Point2D::default(),
        wheel_delta: Point2D {
            x: 0.0,
            y: f64::from(delta),
        },
        stamp: win32::qpc_seconds(),
    }));
}

/// 指针事件对应的按键：鼠标读 `POINTER_INFO.pointer_flags` 按钮位（0x10 主键 / 0x20 次键 / 0x40 中键），
/// 没有则查 `GetKeyState`；笔尖 = 主键；触摸 / 无按键 = `None`。
fn pointer_button(pointer_type: u32, pointer: u32) -> PointerButton {
    if pointer_type == win32::PT_PEN {
        return PointerButton::Primary;
    }
    if pointer_type != win32::PT_MOUSE {
        return PointerButton::None;
    }
    let mut info: win32::POINTER_INFO = unsafe { core::mem::zeroed() };
    // SAFETY: 出参是本地零值结构，尺寸与系统一致。
    let ok = unsafe { GetPointerInfo(pointer, &mut info) };
    if ok != 0 {
        let flags = info.pointer_flags;
        if flags & 0x0010 != 0 {
            return PointerButton::Primary;
        }
        if flags & 0x0020 != 0 {
            return PointerButton::Secondary;
        }
        if flags & 0x0040 != 0 {
            return PointerButton::Middle;
        }
    }
    // SAFETY: `GetKeyState` 无副作用；高位为 1 表示按下。
    let pressed = |vk: i32| (unsafe { GetKeyState(vk) } as u16 & 0x8000) != 0;
    if pressed(0x01) {
        PointerButton::Primary
    } else if pressed(0x02) {
        PointerButton::Secondary
    } else if pressed(0x04) {
        PointerButton::Middle
    } else {
        PointerButton::None
    }
}

/// 指针类型 → 设备号，保证同一种设备跨事件稳定。
pub fn device_of(pointer_type: u32) -> u32 {
    match pointer_type {
        win32::PT_TOUCH => 1,
        win32::PT_PEN => 2,
        win32::PT_MOUSE => 3,
        other => other,
    }
}

impl WindowsInput {
    /// 取走累计的滚轮增量（正为向上滚）；增量已随契约 `PointerEvent.wheel_delta` 下发，此口保留兼容。
    pub fn take_wheel_delta(&self) -> f32 {
        let mut state = lock(&self.state);
        core::mem::take(&mut state.wheel_delta)
    }

    /// 读指针信息但不入队，供 `mod.rs` 在 `WM_POINTER*` 里复用。
    pub(crate) fn pointer_location(pointer: u32) -> Option<POINT> {
        let mut info: win32::POINTER_INFO = unsafe { core::mem::zeroed() };
        // SAFETY: 出参是本地零值结构。
        let ok = unsafe { GetPointerInfo(pointer, &mut info) };
        (ok != 0).then_some(info.pixel_location)
    }
}
