//! 鸿蒙 NDK 的原生绑定（手写 FFI，零第三方依赖，§10）。
//!
//! 覆盖四处系统库，都是 NDK 公开头文件里的 C ABI：
//!
//! | 库 | 头文件 | 用来做什么 |
//! | --- | --- | --- |
//! | `libace_ndk.z.so` | `ace/xcomponent/native_interface_xcomponent.h` | XComponent 的 Surface / 触摸 / 鼠标回调 |
//! | `libnative_window.so` | `native_window/external_window.h` | `OHNativeWindow` 的缓冲几何设置与 surfaceId |
//! | `libnative_vsync.so` | `native_vsync/native_vsync.h` | 帧节拍（OH_NativeVSync） |
//! | libc | `dlfcn.h` / `time.h` | 能力探测（dlopen）与单调时钟 |
//!
//! 平台类型一律 `c_void` 不透明指针，只在本目录内出现，不出 crate 边界（§10）。
//! 结构体布局按 NDK API 12 头文件逐字抄写；改动前请对照真机 SDK 头文件。

#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    clippy::upper_case_acronyms
)]

use core::ffi::{c_char, c_int, c_void};

/// 原生窗口（`OHNativeWindow`，即 `struct NativeWindow *`）。
pub type OHNativeWindow = c_void;
/// XComponent 实例（`OH_NativeXComponent *`）。
pub type OH_NativeXComponent = c_void;
/// 帧节拍对象（`OH_NativeVSync *`）。
pub type OH_NativeVSync = c_void;

/// XComponent 一次上报的最大触摸点数（`OH_MAX_TOUCH_POINTS_NUMBER`）。
pub const MAX_TOUCH_POINTS: usize = 10;

/// 触摸事件类型（`OH_NativeXComponent_TouchEventType`）。
pub mod touch {
    /// 按下。
    pub const DOWN: u32 = 0;
    /// 抬起。
    pub const UP: u32 = 1;
    /// 移动。
    pub const MOVE: u32 = 2;
    /// 取消。
    pub const CANCEL: u32 = 3;
}

/// 鼠标事件动作（`OH_NativeXComponent_MouseEventAction`）。
pub mod mouse_action {
    /// 按下。
    pub const PRESS: u32 = 0;
    /// 抬起。
    pub const RELEASE: u32 = 1;
    /// 移动。
    pub const MOVE: u32 = 2;
    /// 取消。
    pub const CANCEL: u32 = 3;
}

/// `OH_NativeWindow_NativeWindowHandleOpt` 的操作码。
pub mod window_opt {
    /// 设置缓冲几何（宽、高，像素）；`NativeWindowOperation` 的第一个枚举值。
    pub const SET_BUFFER_GEOMETRY: u32 = 0;
}

/// 单调时钟 id（`CLOCK_MONOTONIC`）。
pub const CLOCK_MONOTONIC: c_int = 1;
/// `dlopen` 立即解析。
pub const RTLD_NOW: c_int = 2;

/// 一个触摸点（`OH_NativeXComponent_TouchPoint`）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct OH_NativeXComponent_TouchPoint {
    /// 多指内部分配号。
    pub id: i32,
    /// X，相对 XComponent 左上，像素。
    pub x: f32,
    /// Y，相对 XComponent 左上，像素。
    pub y: f32,
    /// 屏幕 X，像素。
    pub screen_x: f32,
    /// 屏幕 Y，像素。
    pub screen_y: f32,
    /// 事件类型，见 [`touch`]。
    pub kind: u32,
    /// 触摸面积。
    pub size: f32,
    /// 压力，0..=1。
    pub force: f32,
    /// 设备号。
    pub device_id: i64,
    /// 时间戳，纳秒。
    pub time_stamp: i64,
}

/// 一次触摸事件（`OH_NativeXComponent_TouchEvent`）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct OH_NativeXComponent_TouchEvent {
    /// 主指针号。
    pub id: i32,
    /// X，像素。
    pub x: f32,
    /// Y，像素。
    pub y: f32,
    /// 屏幕 X，像素。
    pub screen_x: f32,
    /// 屏幕 Y，像素。
    pub screen_y: f32,
    /// 事件类型。
    pub kind: u32,
    /// 触摸面积。
    pub size: f32,
    /// 压力。
    pub force: f32,
    /// 设备号。
    pub device_id: i64,
    /// 时间戳，纳秒。
    pub time_stamp: i64,
    /// 本帧全部触摸点。
    pub touch_points: [OH_NativeXComponent_TouchPoint; MAX_TOUCH_POINTS],
    /// 有效点数。
    pub num_points: u32,
}

impl Default for OH_NativeXComponent_TouchEvent {
    fn default() -> Self {
        Self {
            id: 0,
            x: 0.0,
            y: 0.0,
            screen_x: 0.0,
            screen_y: 0.0,
            kind: touch::CANCEL,
            size: 0.0,
            force: 0.0,
            device_id: 0,
            time_stamp: 0,
            touch_points: [OH_NativeXComponent_TouchPoint::default(); MAX_TOUCH_POINTS],
            num_points: 0,
        }
    }
}

/// 一次鼠标事件（`OH_NativeXComponent_MouseEvent`）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct OH_NativeXComponent_MouseEvent {
    /// X，像素。
    pub x: f32,
    /// Y，像素。
    pub y: f32,
    /// 屏幕 X，像素。
    pub screen_x: f32,
    /// 屏幕 Y，像素。
    pub screen_y: f32,
    /// 时间戳，纳秒。
    pub time_stamp: i64,
    /// 动作，见 [`mouse_action`]。
    pub action: u32,
    /// 按钮。
    pub button: u32,
}

/// XComponent 生命周期与触摸回调（`OH_NativeXComponent_Callback`）。
///
/// 注意：NDK 的回调结构**没有** `userData` 字段，所以状态靠 `component` 指针在
/// [`REGISTRY`](self) 里查（见 `mod.rs`）。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OH_NativeXComponent_Callback {
    /// Surface 就绪（`window` 是 `OHNativeWindow *`）。
    pub on_surface_created: Option<unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void)>,
    /// Surface 尺寸变化。
    pub on_surface_changed: Option<unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void)>,
    /// Surface 销毁。
    pub on_surface_destroyed: Option<unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void)>,
    /// 触摸事件（`window` 同前）。
    pub dispatch_touch_event: Option<unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void)>,
}

/// 鼠标回调（`OH_NativeXComponent_MouseEvent_Callback`）。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OH_NativeXComponent_MouseEvent_Callback {
    /// 鼠标事件。
    pub mouse_event: Option<unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void)>,
}

/// 帧节拍回调（`OH_NativeVSync_FrameCallback`）。
pub type OH_NativeVSync_FrameCallback =
    Option<unsafe extern "C" fn(timestamp: i64, data: *mut c_void)>;

/// `struct timespec`（64 位 Linux ABI）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Timespec {
    /// 秒。
    pub tv_sec: i64,
    /// 纳秒。
    pub tv_nsec: i64,
}

#[link(name = "ace_ndk.z")]
extern "C" {
    /// 注册生命周期与触摸回调。
    pub fn OH_NativeXComponent_RegisterCallback(
        component: *mut OH_NativeXComponent,
        callback: *const OH_NativeXComponent_Callback,
    ) -> i32;
    /// 取 XComponent 尺寸（像素）。
    pub fn OH_NativeXComponent_GetXComponentSize(
        component: *mut OH_NativeXComponent,
        window: *const c_void,
        width: *mut u64,
        height: *mut u64,
    ) -> i32;
    /// 取本帧触摸事件。
    pub fn OH_NativeXComponent_GetTouchEvent(
        component: *mut OH_NativeXComponent,
        window: *const c_void,
        event: *mut OH_NativeXComponent_TouchEvent,
    ) -> i32;
    /// 注册鼠标回调。
    pub fn OH_NativeXComponent_RegisterMouseEventCallback(
        component: *mut OH_NativeXComponent,
        callback: *const OH_NativeXComponent_MouseEvent_Callback,
    ) -> i32;
    /// 取鼠标事件。
    pub fn OH_NativeXComponent_GetMouseEvent(
        component: *mut OH_NativeXComponent,
        window: *const c_void,
        event: *mut OH_NativeXComponent_MouseEvent,
    ) -> i32;
}

#[link(name = "native_window")]
extern "C" {
    /// 原生窗口属性读写；`SET_BUFFER_GEOMETRY` 时后面跟 `(uint32_t width, uint32_t height)`。
    pub fn OH_NativeWindow_NativeWindowHandleOpt(
        window: *mut OHNativeWindow,
        code: u32,
        ...
    ) -> i32;
    /// 取 surfaceId（给 Vulkan / GLES 的 WSI 用）。
    pub fn OH_NativeWindow_GetSurfaceId(window: *mut OHNativeWindow, surface_id: *mut u64) -> i32;
}

#[link(name = "native_vsync")]
extern "C" {
    /// 创建节拍对象；`name` 不需要 NUL 结尾，长度由 `length` 给出。
    pub fn OH_NativeVSync_Create(name: *const c_char, length: u32) -> *mut OH_NativeVSync;
    /// 销毁节拍对象。
    pub fn OH_NativeVSync_Destroy(vsync: *mut OH_NativeVSync);
    /// 请求下一帧回调。
    pub fn OH_NativeVSync_RequestFrame(
        vsync: *mut OH_NativeVSync,
        callback: OH_NativeVSync_FrameCallback,
        data: *mut c_void,
    ) -> i32;
    /// 取当前刷新周期（纳秒）。
    pub fn OH_NativeVSync_GetPeriod(vsync: *mut OH_NativeVSync, period: *mut i64) -> i32;
}

extern "C" {
    /// 取单调时钟。
    pub fn clock_gettime(clock_id: c_int, tp: *mut Timespec) -> c_int;
    /// 载入动态库。
    pub fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    /// 查符号。
    pub fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    /// 卸载动态库。
    pub fn dlclose(handle: *mut c_void) -> c_int;
}

/// 单调时间（秒，从开机算）。
pub fn monotonic_seconds() -> f64 {
    let mut ts = Timespec::default();
    // SAFETY: 出参是本地结构，`CLOCK_MONOTONIC` 恒可用。
    let ok = unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) };
    if ok != 0 {
        return 0.0;
    }
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
}

/// 纳秒时间戳 → 秒。
pub fn nanos_to_seconds(nanos: i64) -> f64 {
    nanos as f64 * 1e-9
}

/// 动态库是否存在且含指定符号（能力探测用）。
pub fn library_has_symbol(library: &str, symbol: &str) -> bool {
    let mut name: Vec<u8> = library.bytes().collect();
    name.push(0);
    let mut sym: Vec<u8> = symbol.bytes().collect();
    sym.push(0);
    // SAFETY: 两个缓冲都以 NUL 结尾且只在调用期间使用；句柄成对关闭。
    unsafe {
        let handle = dlopen(name.as_ptr().cast::<c_char>(), RTLD_NOW);
        if handle.is_null() {
            return false;
        }
        let found = !dlsym(handle, sym.as_ptr().cast::<c_char>()).is_null();
        dlclose(handle);
        found
    }
}

/// 把 `OHNativeWindow` 的缓冲几何设成客户区像素尺寸（Vulkan / GLES 的 WSI 依赖它）。
///
/// # Safety
///
/// `window` 必须是本进程有效的 `OHNativeWindow *`，且在调用期间不被销毁。
pub unsafe fn set_buffer_geometry(window: *mut OHNativeWindow, width: u32, height: u32) {
    if window.is_null() {
        return;
    }
    OH_NativeWindow_NativeWindowHandleOpt(window, window_opt::SET_BUFFER_GEOMETRY, width, height);
}
