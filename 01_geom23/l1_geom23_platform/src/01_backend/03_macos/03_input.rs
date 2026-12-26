//! macOS 输入后端：`NSEvent`（鼠标 / 触控笔 / 滚轮 / 键盘）→ [`RawInput`](crate::backend::RawInput)。
//!
//! 事件来源是本后端自己申请的 `NSView` 子类：用 objc runtime 建类 + `class_addMethod`
//! 挂 `mouseDown:` 等覆写，`[NSApp sendEvent:]` 派发到这些 IMP。坐标从逻辑单位换成物理像素，
//! 归一化（px → vp）仍归 [`normalize`](crate::normalize)（§8）。
//!
//! 触控笔走 `NSEventSubtypeTabletPoint`：压感取 `pressure`，倾角取 `tilt`，设备号按笔算（§6）。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Point2D;
use geom23_contracts::input::{DeviceId, KeyCode, KeyState, Modifiers, PointerId, PointerKind};

use crate::backend::{InputBackend, RawInput, RawKey, RawPointer};

use super::objc::{
    self, class, selector, send_bool_sel, send_f64, send_i64, send_point, send_point_point,
    send_u16, send_u64, send_unit_id, Class, NSPoint, ObjcId, Sel,
};
use super::{lock, MacosState};

/// 鼠标设备号（与 Windows / 鸿蒙同一套：触摸 1、笔 2、鼠标 3）。
pub(crate) const DEVICE_PEN: u32 = 2;
/// 鼠标设备号。
pub(crate) const DEVICE_MOUSE: u32 = 3;

/// `NSEvent` 修饰键位（`modifierFlags`）。
mod flags {
    /// Caps Lock。
    pub const CAPS_LOCK: u64 = 1 << 16;
    /// Shift。
    pub const SHIFT: u64 = 1 << 17;
    /// Control。
    pub const CONTROL: u64 = 1 << 18;
    /// Option / Alt。
    pub const OPTION: u64 = 1 << 19;
    /// Command。
    pub const COMMAND: u64 = 1 << 20;
}

/// `NSEvent` 子类型：触控笔点。
const SUBTYPE_TABLET_POINT: i64 = 1;

/// macOS 输入后端句柄。
#[derive(Clone)]
pub struct MacosInput {
    /// 与宿主共享的状态。
    pub(crate) state: Arc<Mutex<MacosState>>,
}

impl InputBackend for MacosInput {
    fn poll_input(&mut self) -> Option<RawInput> {
        lock(&self.state).raw_input.pop_front()
    }
}

/// `modifierFlags` → 契约修饰键。
pub(crate) fn modifiers(raw: u64) -> Modifiers {
    Modifiers {
        shift: raw & flags::SHIFT != 0,
        ctrl: raw & flags::CONTROL != 0,
        alt: raw & flags::OPTION != 0,
        meta: raw & flags::COMMAND != 0,
        caps_lock: raw & flags::CAPS_LOCK != 0,
    }
}

/// 按键入队。
pub(crate) fn push_key(
    state: &mut MacosState,
    key: u32,
    key_state: KeyState,
    modifiers: Modifiers,
    stamp: f64,
) {
    state.raw_input.push_back(RawInput::Key(RawKey {
        key: KeyCode(key),
        modifiers,
        state: key_state,
        stamp,
    }));
}

/// 指针入队（坐标已是物理像素）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_pointer(
    state: &mut MacosState,
    device: u32,
    pointer: i32,
    kind: PointerKind,
    pos_px: Point2D,
    pressure: f32,
    tilt: Point2D,
    stamp: f64,
) {
    state.raw_input.push_back(RawInput::Pointer(RawPointer {
        device: DeviceId(device),
        pointer: PointerId(pointer as u32),
        kind,
        pos_px,
        pressure,
        tilt,
        wheel_delta: Point2D::default(),
        button: geom23_contracts::input::PointerButton::None,
        stamp,
    }));
}

/// 滚轮入队：增量随契约 `PointerEvent.wheel_delta` 下发（正为向上 / 向右）。
pub(crate) fn push_wheel(state: &mut MacosState, pos_px: Point2D, delta: Point2D, stamp: f64) {
    state.raw_input.push_back(RawInput::Pointer(RawPointer {
        device: DeviceId(DEVICE_MOUSE),
        pointer: PointerId(0),
        kind: PointerKind::Wheel,
        pos_px,
        pressure: 0.5,
        tilt: Point2D::default(),
        wheel_delta: delta,
        button: geom23_contracts::input::PointerButton::None,
        stamp,
    }));
}

/// 事件时间戳（秒，开机基准）。
fn stamp_of(event: ObjcId) -> f64 {
    // SAFETY: event 活着；`timestamp` 返回 NSTimeInterval（f64 秒）。
    let stamp = unsafe { send_f64(event, selector(c"timestamp")) };
    if stamp > 0.0 {
        stamp
    } else {
        objc::monotonic_seconds()
    }
}

/// 事件位置 → 视图内的物理像素（AppKit 原点在左下，契约 Y 向下）。
fn position_px(view: ObjcId, event: ObjcId) -> Point2D {
    // SAFETY: view / event 都活着；`convertPoint:fromView:` 传 nil 表示窗口坐标。
    unsafe {
        let in_window = send_point(event, selector(c"locationInWindow"));
        let local = send_point_point(view, selector(c"convertPoint:fromView:"), in_window);
        let bounds = objc::send_rect(view, selector(c"bounds"));
        let density = f64::from(super::surface::view_density(view));
        Point2D {
            x: local.x * density,
            y: (bounds.size.height - local.y) * density,
        }
    }
}

/// 事件是否来自触控笔（`subtype == NSEventSubtypeTabletPoint`）。
fn is_pen(event: ObjcId) -> bool {
    // SAFETY: event 活着；`subtype` 返回 short。
    unsafe { send_i64(event, selector(c"subtype")) == SUBTYPE_TABLET_POINT }
}

/// 压感：笔给真值，其余设备给契约要求的 0.5。
fn pressure_of(event: ObjcId, pen: bool) -> f32 {
    if !pen {
        return 0.5;
    }
    // SAFETY: event 活着；`pressure` 返回 0…1 的 f64。
    let value = unsafe { send_f64(event, selector(c"pressure")) };
    if value > 0.0 {
        value as f32
    } else {
        0.5
    }
}

/// 倾角：只有笔有，单位与契约一致（点，无单位）；非笔给零。
fn tilt_of(event: ObjcId, pen: bool) -> Point2D {
    if !pen {
        return Point2D::default();
    }
    // SAFETY: event 活着；`tilt` 返回 NSPoint。
    unsafe {
        let tilt: NSPoint = send_point(event, selector(c"tilt"));
        Point2D {
            x: tilt.x,
            y: tilt.y,
        }
    }
}

/// 指针事件公共处理。
fn handle_pointer(event: ObjcId, kind: PointerKind) {
    let Some(state) = super::lookup(view_of(event)) else {
        return;
    };
    let view = view_of(event);
    let pen = is_pen(event);
    let pos = position_px(view, event);
    let pressure = pressure_of(event, pen);
    let tilt = tilt_of(event, pen);
    let stamp = stamp_of(event);
    let mut guard = lock(&state);
    push_pointer(
        &mut guard,
        if pen { DEVICE_PEN } else { DEVICE_MOUSE },
        0,
        kind,
        pos,
        pressure,
        tilt,
        stamp,
    );
}

/// 取事件所属的视图（`[event window]` → 第一响应者不一定是视图，故用 `[NSEvent window]` 的
/// `contentView` 反查；本后端只有一个视图，直接从静态槽拿）。
fn view_of(_event: ObjcId) -> ObjcId {
    super::current_view()
}

/// 按键事件公共处理。
fn handle_key(event: ObjcId, key_state: KeyState) {
    let Some(state) = super::lookup(view_of(event)) else {
        return;
    };
    // SAFETY: event 活着；`keyCode` 是 u16，`modifierFlags` 是 NSUInteger。
    let (key, raw_flags) = unsafe {
        (
            send_u16(event, selector(c"keyCode")),
            send_u64(event, selector(c"modifierFlags")),
        )
    };
    let stamp = stamp_of(event);
    let mut guard = lock(&state);
    push_key(
        &mut guard,
        u32::from(key),
        key_state,
        modifiers(raw_flags),
        stamp,
    );
}

/// `mouseDown:`。
unsafe extern "C" fn on_mouse_down(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    handle_pointer(event, PointerKind::Down);
}

/// `mouseUp:`。
unsafe extern "C" fn on_mouse_up(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    handle_pointer(event, PointerKind::Up);
}

/// `mouseDragged:` / `mouseMoved:`。
unsafe extern "C" fn on_mouse_move(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    handle_pointer(event, PointerKind::Move);
}

/// `rightMouseDown:`。
unsafe extern "C" fn on_right_mouse_down(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    handle_pointer(event, PointerKind::Down);
}

/// `rightMouseUp:`。
unsafe extern "C" fn on_right_mouse_up(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    handle_pointer(event, PointerKind::Up);
}

/// `scrollWheel:`：`scrollingDeltaX/Y` 是点，正为向右 / 向上（与契约同向）。
unsafe extern "C" fn on_scroll_wheel(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    let view = view_of(event);
    let Some(state) = super::lookup(view) else {
        return;
    };
    // SAFETY: event 活着；两个 delta 都返回 f64。
    let delta = unsafe {
        Point2D {
            x: send_f64(event, selector(c"scrollingDeltaX")),
            y: send_f64(event, selector(c"scrollingDeltaY")),
        }
    };
    let pos = position_px(view, event);
    let stamp = stamp_of(event);
    let mut guard = lock(&state);
    push_wheel(&mut guard, pos, delta, stamp);
}

/// `keyDown:`。
unsafe extern "C" fn on_key_down(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    handle_key(event, KeyState::Pressed);
}

/// `keyUp:`。
unsafe extern "C" fn on_key_up(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    handle_key(event, KeyState::Released);
}

/// `flagsChanged:`：只按修饰键，按下 / 抬起由位变化判定。
unsafe extern "C" fn on_flags_changed(_this: ObjcId, _cmd: Sel, event: ObjcId) {
    let view = view_of(event);
    let Some(state) = super::lookup(view) else {
        return;
    };
    // SAFETY: event 活着。
    let (key, raw_flags) = unsafe {
        (
            send_u16(event, selector(c"keyCode")),
            send_u64(event, selector(c"modifierFlags")),
        )
    };
    let stamp = stamp_of(event);
    let mut guard = lock(&state);
    let now = modifier_bits(raw_flags);
    let pressed = match key {
        56 | 60 => now.contains(flags::SHIFT),
        58 | 61 => now.contains(flags::OPTION),
        59 | 62 => now.contains(flags::CONTROL),
        55 | 54 => now.contains(flags::COMMAND),
        57 => now.contains(flags::CAPS_LOCK),
        _ => false,
    };
    push_key(
        &mut guard,
        u32::from(key),
        if pressed {
            KeyState::Pressed
        } else {
            KeyState::Released
        },
        modifiers(raw_flags),
        stamp,
    );
}

/// 取修饰键里与「按/放」相关的位。
fn modifier_bits(raw: u64) -> ModifierBits {
    ModifierBits(raw)
}

/// 让 `contains` 读起来像集合。
struct ModifierBits(u64);

impl ModifierBits {
    /// 某一位是否置位。
    fn contains(&self, bit: u64) -> bool {
        self.0 & bit != 0
    }
}

/// `acceptsFirstResponder`：返回 `YES`，否则收不到键盘与输入法。
unsafe extern "C" fn accepts_first_responder(_this: ObjcId, _cmd: Sel) -> i8 {
    1
}

/// `viewDidChangeBackingProperties`：缩放 / 换屏，同步层并上报 `Changed`。
unsafe extern "C" fn view_did_change_backing(this: ObjcId, _cmd: Sel) {
    super::surface_changed(this);
}

/// 给视图子类挂上输入相关的方法与选择器。
///
/// # Safety
///
/// `cls` 必须是尚未注册的、继承 `NSView` 的类。
pub(crate) unsafe fn register_view_methods(cls: Class) {
    let table: [(&core::ffi::CStr, usize, &core::ffi::CStr); 11] = [
        (
            c"acceptsFirstResponder",
            accepts_first_responder as *const () as usize,
            c"c@:",
        ),
        (c"mouseDown:", on_mouse_down as *const () as usize, c"v@:@"),
        (c"mouseUp:", on_mouse_up as *const () as usize, c"v@:@"),
        (
            c"mouseDragged:",
            on_mouse_move as *const () as usize,
            c"v@:@",
        ),
        (c"mouseMoved:", on_mouse_move as *const () as usize, c"v@:@"),
        (
            c"rightMouseDown:",
            on_right_mouse_down as *const () as usize,
            c"v@:@",
        ),
        (
            c"rightMouseUp:",
            on_right_mouse_up as *const () as usize,
            c"v@:@",
        ),
        (
            c"scrollWheel:",
            on_scroll_wheel as *const () as usize,
            c"v@:@",
        ),
        (c"keyDown:", on_key_down as *const () as usize, c"v@:@"),
        (c"keyUp:", on_key_up as *const () as usize, c"v@:@"),
        (
            c"flagsChanged:",
            on_flags_changed as *const () as usize,
            c"v@:@",
        ),
    ];
    for (name, imp, types) in table {
        objc::add_method(cls, selector(name), imp as *const core::ffi::c_void, types);
    }
    // `viewDidChangeBackingProperties` 单独一条，避免表里的长度写错。
    objc::add_method(
        cls,
        selector(c"viewDidChangeBackingProperties"),
        view_did_change_backing as *const () as *const core::ffi::c_void,
        c"v@:",
    );
}

/// 视图是否可以成为第一响应者（诊断用）。
pub(crate) fn accepts_key(view: ObjcId) -> bool {
    if view.is_null() {
        return false;
    }
    // SAFETY: view 活着；`canBecomeKeyView` 返回 BOOL。
    unsafe {
        send_bool_sel(
            view,
            selector(c"respondsToSelector:"),
            selector(c"keyDown:"),
        ) != 0
    }
}

/// 让视图成为窗口第一响应者（键盘 / 输入法的前提）。
pub(crate) fn make_first_responder(window: ObjcId, view: ObjcId) {
    if window.is_null() || view.is_null() {
        return;
    }
    // SAFETY: 两个对象都活着。
    unsafe {
        send_unit_id(window, selector(c"makeFirstResponder:"), view);
    }
}

/// 类对象（`NSEvent`），诊断用。
pub fn event_class() -> usize {
    class(c"NSEvent") as usize
}
