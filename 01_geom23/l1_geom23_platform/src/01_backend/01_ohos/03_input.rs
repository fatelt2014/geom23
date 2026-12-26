//! 鸿蒙输入后端：XComponent 触摸 / 鼠标回调（C ABI）+ 胶水喂入的按键与滚轮。
//!
//! 只把原生输入翻成 [`RawInput`](crate::backend::RawInput)（XComponent 坐标即像素 + 开机纳秒），
//! 归一化在 [`normalize`](crate::normalize) 做，本文件不做算术（§8）。
//!
//! 分工（§6）：
//!
//! - 触摸 / 触控笔：`DispatchTouchEvent` 回调，一个事件里可能带多点，逐点入队；
//! - 鼠标：`RegisterMouseEventCallback` 回调；
//! - 按键 / 滚轮：鸿蒙把这两路交给 ArkUI（`onKeyEvent` / `onMouse`），没有稳定 C ABI，
//!   由 napi 胶水经 [`OhosHost::push_key`](super::OhosHost::push_key) 等接口喂进来。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Point2D;
use geom23_contracts::input::{DeviceId, KeyCode, KeyState, Modifiers, PointerId, PointerKind};

use crate::backend::{InputBackend, RawInput, RawKey, RawPointer};

use super::ndk::{self, OH_NativeXComponent};
use super::{lock, OhosState};

/// 鸿蒙输入后端句柄。
#[derive(Clone)]
pub struct OhosInput {
    /// 与宿主共享的状态。
    pub(crate) state: Arc<Mutex<OhosState>>,
}

impl InputBackend for OhosInput {
    fn poll_input(&mut self) -> Option<RawInput> {
        lock(&self.state).raw_input.pop_front()
    }
}

/// 触摸设备号（与 Windows 侧同一套：触摸 1、鼠标 3）。
///
/// XComponent 的触摸事件结构不区分手指与触控笔（只给 `force` / `size`），
/// 所以笔和手指共用这个设备号，压感由 `force` 体现。
pub(crate) const DEVICE_TOUCH: u32 = 1;
/// 鼠标设备号。
pub(crate) const DEVICE_MOUSE: u32 = 3;

/// 指针事件入队（坐标已是像素）。
pub(crate) fn push_pointer(
    state: &mut OhosState,
    kind: PointerKind,
    pointer: i32,
    pos_px: Point2D,
    force: f32,
    stamp: f64,
) {
    state.raw_input.push_back(RawInput::Pointer(RawPointer {
        device: DeviceId(DEVICE_TOUCH),
        pointer: PointerId(pointer as u32),
        kind,
        pos_px,
        // 鸿蒙只为触控笔 / 压感屏给 `force`；契约要求无压感设备填 0.5。
        pressure: if force > 0.0 { force } else { 0.5 },
        tilt: Point2D::default(),
        wheel_delta: Point2D::default(),
        button: geom23_contracts::input::PointerButton::None,
        stamp,
    }));
}

/// 按键事件入队（键码原样透传给契约，契约层不解释语义）。
///
/// 修饰键在 ArkUI 层已经合成进最终按键结果，native 侧没有稳定查询口，故给空修饰键。
pub(crate) fn push_key(state: &mut OhosState, key: KeyCode, key_state: KeyState, stamp: f64) {
    state.raw_input.push_back(RawInput::Key(RawKey {
        key,
        modifiers: Modifiers::default(),
        state: key_state,
        stamp,
    }));
}

/// 滚轮入队：增量随事件走契约 `PointerEvent.wheel_delta`（y 分量，正为向上）；
/// 句柄里的累计量只为兼容旧调用方保留。
pub(crate) fn push_wheel(state: &mut OhosState, pointer: i32, pos_px: Point2D, delta: f32) {
    state.wheel_delta += delta;
    state.raw_input.push_back(RawInput::Pointer(RawPointer {
        device: DeviceId(DEVICE_MOUSE),
        pointer: PointerId(pointer as u32),
        kind: PointerKind::Wheel,
        pos_px,
        pressure: 0.5,
        tilt: Point2D::default(),
        wheel_delta: Point2D {
            x: 0.0,
            y: f64::from(delta),
        },
        button: geom23_contracts::input::PointerButton::None,
        stamp: ndk::monotonic_seconds(),
    }));
}

/// `DispatchTouchEvent`：把本帧全部触摸点逐条入队。
pub(crate) fn on_touch(
    state: &Mutex<OhosState>,
    component: *mut OH_NativeXComponent,
    window: *mut core::ffi::c_void,
) {
    let mut event = ndk::OH_NativeXComponent_TouchEvent::default();
    // SAFETY: component / window 由系统回调给出；event 是本地零值结构。
    let status = unsafe { ndk::OH_NativeXComponent_GetTouchEvent(component, window, &mut event) };
    if status != 0 {
        return;
    }
    let fallback = ndk::monotonic_seconds();
    let stamp = if event.time_stamp > 0 {
        ndk::nanos_to_seconds(event.time_stamp)
    } else {
        fallback
    };
    let mut guard = lock(state);
    let points = event.num_points.min(ndk::MAX_TOUCH_POINTS as u32) as usize;
    if points == 0 {
        // 没带点也仍是一次事件：部分设备只在主字段里给坐标。
        push_pointer(
            &mut guard,
            kind_of(event.kind),
            event.id,
            Point2D {
                x: f64::from(event.x),
                y: f64::from(event.y),
            },
            event.force,
            stamp,
        );
        return;
    }
    for point in event.touch_points.iter().take(points) {
        let point = *point;
        push_pointer(
            &mut guard,
            kind_of(point.kind),
            point.id,
            Point2D {
                x: f64::from(point.x),
                y: f64::from(point.y),
            },
            point.force,
            if point.time_stamp > 0 {
                ndk::nanos_to_seconds(point.time_stamp)
            } else {
                stamp
            },
        );
    }
}

/// 鼠标回调：按下 / 抬起 / 移动 / 取消。
pub(crate) fn on_mouse(
    state: &Mutex<OhosState>,
    component: *mut OH_NativeXComponent,
    window: *mut core::ffi::c_void,
) {
    let mut event = ndk::OH_NativeXComponent_MouseEvent::default();
    // SAFETY: 同上，出参是本地零值结构。
    let status = unsafe { ndk::OH_NativeXComponent_GetMouseEvent(component, window, &mut event) };
    if status != 0 {
        return;
    }
    let kind = match event.action {
        ndk::mouse_action::PRESS => PointerKind::Down,
        ndk::mouse_action::RELEASE => PointerKind::Up,
        ndk::mouse_action::MOVE => PointerKind::Move,
        _ => PointerKind::Cancel,
    };
    let stamp = if event.time_stamp > 0 {
        ndk::nanos_to_seconds(event.time_stamp)
    } else {
        ndk::monotonic_seconds()
    };
    let mut guard = lock(state);
    // 鼠标不是多点设备，指针号固定 0。
    guard.raw_input.push_back(RawInput::Pointer(RawPointer {
        device: DeviceId(DEVICE_MOUSE),
        pointer: PointerId(0),
        kind,
        pos_px: Point2D {
            x: f64::from(event.x),
            y: f64::from(event.y),
        },
        pressure: 0.5,
        tilt: Point2D::default(),
        // 鼠标不是滚轮事件：增量恒为零（滚轮走 `push_wheel`）。
        wheel_delta: Point2D::default(),
        button: geom23_contracts::input::PointerButton::None,
        stamp,
    }));
}

/// 触摸类型 → 契约类型。
fn kind_of(kind: u32) -> PointerKind {
    match kind {
        ndk::touch::DOWN => PointerKind::Down,
        ndk::touch::UP => PointerKind::Up,
        ndk::touch::MOVE => PointerKind::Move,
        _ => PointerKind::Cancel,
    }
}
