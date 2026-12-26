//! X11 / XRandR / XIM 手写绑定（Linux 后端专用）。
//!
//! 只声明本项目真正调用的符号与结构体；字段顺序按 `X11/Xlib.h`、`X11/extensions/Xrandr.h`、
//! `X11/Xlibint.h`（`XIMCallback`）的公开 ABI 抄写，改动前对照系统头文件。
//!
//! 口径说明：
//! - 按键走 `XLookupKeysym`：Xlib 内部的 keymap 就是 XKB 维护的那份，所以不额外链 `libxkbcommon`，
//!   键码语义仍是 keysym。
//! - 不链 `xcb`：`libxkbcommon-x11` 需要 `xcb_connection_t`，为一张 keymap 多拉一条 xcb 连接不划算。
//! - 窗口尺寸用 `XGetGeometry`（而不是 `XGetWindowAttributes`）：后者结构体字段多、ABI 更脆。
//! - 事件按覆盖结构体读：`XEvent` 在 LP64 上是 24 个 `long` = 192 字节，各事件前 7 个字段同形。

#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use core::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

/// `Display *`。
pub type Display = c_void;
/// `XID` / `Window`。
pub type Window = c_ulong;
/// `Atom`。
pub type Atom = c_ulong;
/// `Time`。
pub type Time = c_ulong;
/// `KeySym`。
pub type KeySym = c_ulong;
/// `XIM`。
pub type Xim = *mut c_void;
/// `XIC`。
pub type Xic = *mut c_void;
/// `XPointer`。
pub type XPointer = *mut c_void;

// ---------------------------------------------------------------- 事件类型

/// `KeyPress`。
pub const KEY_PRESS: c_int = 2;
/// `KeyRelease`。
pub const KEY_RELEASE: c_int = 3;
/// `ButtonPress`。
pub const BUTTON_PRESS: c_int = 4;
/// `ButtonRelease`。
pub const BUTTON_RELEASE: c_int = 5;
/// `MotionNotify`。
pub const MOTION_NOTIFY: c_int = 6;
/// `FocusIn`。
pub const FOCUS_IN: c_int = 9;
/// `FocusOut`。
pub const FOCUS_OUT: c_int = 10;
/// `DestroyNotify`。
pub const DESTROY_NOTIFY: c_int = 17;
/// `ConfigureNotify`。
pub const CONFIGURE_NOTIFY: c_int = 22;
/// `ClientMessage`。
pub const CLIENT_MESSAGE: c_int = 33;

// ---------------------------------------------------------------- 事件掩码

/// `KeyPressMask`。
pub const KEY_PRESS_MASK: c_long = 1 << 0;
/// `KeyReleaseMask`。
pub const KEY_RELEASE_MASK: c_long = 1 << 1;
/// `ButtonPressMask`。
pub const BUTTON_PRESS_MASK: c_long = 1 << 2;
/// `ButtonReleaseMask`。
pub const BUTTON_RELEASE_MASK: c_long = 1 << 3;
/// `EnterWindowMask`。
pub const ENTER_WINDOW_MASK: c_long = 1 << 4;
/// `LeaveWindowMask`。
pub const LEAVE_WINDOW_MASK: c_long = 1 << 5;
/// `PointerMotionMask`。
pub const POINTER_MOTION_MASK: c_long = 1 << 6;
/// `ExposureMask`。
pub const EXPOSURE_MASK: c_long = 1 << 15;
/// `StructureNotifyMask`。
pub const STRUCTURE_NOTIFY_MASK: c_long = 1 << 17;
/// `FocusChangeMask`。
pub const FOCUS_CHANGE_MASK: c_long = 1 << 21;
/// `PropertyChangeMask`。
pub const PROPERTY_CHANGE_MASK: c_long = 1 << 22;

// ---------------------------------------------------------------- 修饰键掩码

/// `ShiftMask`。
pub const SHIFT_MASK: c_uint = 1 << 0;
/// `LockMask`（CapsLock）。
pub const LOCK_MASK: c_uint = 1 << 1;
/// `ControlMask`。
pub const CONTROL_MASK: c_uint = 1 << 2;
/// `Mod1Mask`（Alt）。
pub const MOD1_MASK: c_uint = 1 << 3;
/// `Mod4Mask`（Super / Command）。
pub const MOD4_MASK: c_uint = 1 << 6;

// ---------------------------------------------------------------- XIM 常量

/// `XIMPreeditCallbacks`。
pub const XIM_PREEDIT_CALLBACKS: c_ulong = 0x0002;
/// `XIMStatusCallbacks`。
pub const XIM_STATUS_CALLBACKS: c_ulong = 0x0200;
/// `XLookupChars`。
pub const X_LOOKUP_CHARS: c_int = 2;
/// `XLookupBoth`。
pub const X_LOOKUP_BOTH: c_int = 4;

/// `LP64` 上 `XEvent` 的字节数（24 个 `long`）。
pub const XEVENT_SIZE: usize = 192;

// ---------------------------------------------------------------- 事件结构

/// 事件公共头（7 个字段，所有事件同形；测试与 ABI 对照用）。
#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XAnyEvent {
    /// 事件类型。
    pub kind: c_int,
    /// 对齐填充。
    pub _pad0: c_int,
    /// 序号。
    pub serial: c_ulong,
    /// 是否合成事件。
    pub send_event: c_int,
    /// 对齐填充。
    pub _pad1: c_int,
    /// `Display *`。
    pub display: *mut Display,
    /// 目标窗口。
    pub window: Window,
}

/// 按键 / 按钮 / 运动事件（三者前段同形）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XInputEvent {
    /// 事件类型。
    pub kind: c_int,
    /// 对齐填充。
    pub _pad0: c_int,
    /// 序号。
    pub serial: c_ulong,
    /// 是否合成事件。
    pub send_event: c_int,
    /// 对齐填充。
    pub _pad1: c_int,
    /// `Display *`。
    pub display: *mut Display,
    /// 目标窗口。
    pub window: Window,
    /// 根窗口。
    pub root: Window,
    /// 子窗口。
    pub subwindow: Window,
    /// 时间戳（毫秒）。
    pub time: Time,
    /// 窗口内 x。
    pub x: c_int,
    /// 窗口内 y。
    pub y: c_int,
    /// 根窗口内 x。
    pub x_root: c_int,
    /// 根窗口内 y。
    pub y_root: c_int,
    /// 修饰键 / 按钮状态。
    pub state: c_uint,
    /// 按钮号或键码（运动事件里是 `is_hint`）。
    pub button: c_uint,
    /// 是否同一屏。
    pub same_screen: c_int,
}

/// `XConfigureEvent`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XConfigureEvent {
    /// 事件类型。
    pub kind: c_int,
    /// 对齐填充。
    pub _pad0: c_int,
    /// 序号。
    pub serial: c_ulong,
    /// 是否合成事件。
    pub send_event: c_int,
    /// 对齐填充。
    pub _pad1: c_int,
    /// `Display *`。
    pub display: *mut Display,
    /// 事件窗口。
    pub event: Window,
    /// 目标窗口。
    pub window: Window,
    /// 窗口 x。
    pub x: c_int,
    /// 窗口 y。
    pub y: c_int,
    /// 宽。
    pub width: c_int,
    /// 高。
    pub height: c_int,
    /// 边框宽。
    pub border_width: c_int,
    /// 上方窗口。
    pub above: Window,
    /// 是否被重定向。
    pub override_redirect: c_int,
}

/// `XClientMessageEvent`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XClientMessageEvent {
    /// 事件类型。
    pub kind: c_int,
    /// 对齐填充。
    pub _pad0: c_int,
    /// 序号。
    pub serial: c_ulong,
    /// 是否合成事件。
    pub send_event: c_int,
    /// 对齐填充。
    pub _pad1: c_int,
    /// `Display *`。
    pub display: *mut Display,
    /// 目标窗口。
    pub window: Window,
    /// 消息类型原子。
    pub message_type: Atom,
    /// 数据格式（8 / 16 / 32）。
    pub format: c_int,
    /// 对齐填充。
    pub _pad2: c_int,
    /// 数据（`long data[5]`）。
    pub data: [c_long; 5],
}

/// `XEvent` 的字节缓冲：按具体事件类型强制转换后再读。
#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub struct XEvent {
    /// 原始字节。
    pub raw: [u8; XEVENT_SIZE],
}

impl XEvent {
    /// 新建一个空事件。
    pub const fn zeroed() -> Self {
        Self {
            raw: [0; XEVENT_SIZE],
        }
    }

    /// 事件类型。
    pub fn kind(&self) -> c_int {
        // SAFETY: 头部第一个字段就是 `type`（int）。
        unsafe { *(self.raw.as_ptr() as *const c_int) }
    }

    /// 当成公共头读（ABI 对照用）。
    ///
    /// # Safety
    ///
    /// 事件类型必须是含公共头的 X11 事件。
    #[allow(dead_code)]
    pub unsafe fn any(&self) -> XAnyEvent {
        // SAFETY: 调用方保证事件类型匹配。
        unsafe { *(self.raw.as_ptr() as *const XAnyEvent) }
    }

    /// 当成按键 / 按钮 / 运动事件读。
    ///
    /// # Safety
    ///
    /// 事件类型必须是 `KeyPress` / `KeyRelease` / `ButtonPress` / `ButtonRelease` / `MotionNotify`。
    pub unsafe fn input(&self) -> XInputEvent {
        // SAFETY: 调用方保证事件类型匹配。
        unsafe { *(self.raw.as_ptr() as *const XInputEvent) }
    }

    /// 当成 `ConfigureNotify` 读。
    ///
    /// # Safety
    ///
    /// 事件类型必须是 `ConfigureNotify`。
    pub unsafe fn configure(&self) -> XConfigureEvent {
        // SAFETY: 调用方保证事件类型匹配。
        unsafe { *(self.raw.as_ptr() as *const XConfigureEvent) }
    }

    /// 当成 `ClientMessage` 读。
    ///
    /// # Safety
    ///
    /// 事件类型必须是 `ClientMessage`。
    pub unsafe fn client_message(&self) -> XClientMessageEvent {
        // SAFETY: 调用方保证事件类型匹配。
        unsafe { *(self.raw.as_ptr() as *const XClientMessageEvent) }
    }
}

// ---------------------------------------------------------------- XRandR 结构

/// `XRRScreenResources`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XrrScreenResources {
    /// 时间戳。
    pub timestamp: Time,
    /// 配置时间戳。
    pub config_timestamp: Time,
    /// CRTC 数。
    pub ncrtc: c_int,
    /// CRTC 列表。
    pub crtcs: *mut c_ulong,
    /// 输出数。
    pub noutput: c_int,
    /// 输出列表。
    pub outputs: *mut c_ulong,
    /// 模式数。
    pub nmode: c_int,
    /// 模式列表。
    pub modes: *mut XrrModeInfo,
}

/// `XRRModeInfo`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XrrModeInfo {
    /// 模式 id。
    pub id: c_ulong,
    /// 宽（像素）。
    pub width: c_uint,
    /// 高（像素）。
    pub height: c_uint,
    /// 点时钟（像素/秒）。
    pub dot_clock: c_ulong,
    /// 行同步起点。
    pub h_sync_start: c_uint,
    /// 行同步终点。
    pub h_sync_end: c_uint,
    /// 行总长。
    pub h_total: c_uint,
    /// 行偏移。
    pub h_skew: c_uint,
    /// 场同步起点。
    pub v_sync_start: c_uint,
    /// 场同步终点。
    pub v_sync_end: c_uint,
    /// 场总行数。
    pub v_total: c_uint,
    /// 名字长度。
    pub name_len: c_uint,
    /// 名字。
    pub name: *mut c_char,
    /// 模式标志。
    pub mode_flags: c_ulong,
}

/// `XRROutputInfo`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XrrOutputInfo {
    /// 时间戳。
    pub timestamp: Time,
    /// 关联的 CRTC。
    pub crtc: c_ulong,
    /// 名字。
    pub name: *mut c_char,
    /// 名字长度。
    pub name_len: c_int,
    /// 物理宽（毫米）。
    pub mm_width: c_ulong,
    /// 物理高（毫米）。
    pub mm_height: c_ulong,
    /// 连接状态（`RR_Connected` = 0）。
    pub connection: c_int,
    /// 子像素排布。
    pub subpixel_order: c_int,
    /// 可用 CRTC 数。
    pub ncrtc: c_int,
    /// 可用 CRTC 列表。
    pub crtcs: *mut c_ulong,
    /// 克隆数。
    pub nclone: c_int,
    /// 克隆列表。
    pub clones: *mut c_ulong,
    /// 模式数。
    pub nmode: c_int,
    /// 首选模式下标。
    pub npreferred: c_int,
    /// 模式列表。
    pub modes: *mut c_ulong,
}

/// `XRRCrtcInfo`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XrrCrtcInfo {
    /// 时间戳。
    pub timestamp: Time,
    /// 左上角 x。
    pub x: c_int,
    /// 左上角 y。
    pub y: c_int,
    /// 宽。
    pub width: c_uint,
    /// 高。
    pub height: c_uint,
    /// 模式。
    pub mode: c_ulong,
    /// 旋转（`RR_Rotate_*`）。
    pub rotation: u16,
    /// 输出数。
    pub noutput: c_int,
    /// 输出列表。
    pub outputs: *mut c_ulong,
    /// 支持的全部旋转。
    pub rotations: u16,
    /// 可用 CRTC 数。
    pub npossible: c_int,
    /// 可用 CRTC 列表。
    pub possible: *mut c_ulong,
}

// ---------------------------------------------------------------- XIM 结构

/// `XIMProc`：输入法回调（Xlib 声明为 `void`，实际实现都按 `int` 返回，ABI 上一致）。
pub type XimProc = Option<unsafe extern "C" fn(Xim, XPointer, XPointer) -> c_int>;

/// `XIMCallback`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XimCallback {
    /// 回调函数。
    pub callback: XimProc,
    /// 用户数据。
    pub client_data: XPointer,
}

/// `XIMText`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XimText {
    /// 长度（字符数 / 宽字符数）。
    pub length: u16,
    /// 对齐填充。
    pub _pad: [u8; 6],
    /// 反馈信息。
    pub feedback: *mut c_void,
    /// 是否宽字符。
    pub encoding_is_wchar: c_int,
    /// 对齐填充。
    pub _pad2: c_int,
    /// 字符串（`char *` / `wchar_t *` 的联合）。
    pub string: *mut c_void,
}

/// `XIMPreeditDrawCallbackStruct`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XimPreeditDraw {
    /// 光标位置（字符偏移）。
    pub caret: c_int,
    /// 改动起点（字符偏移）。
    pub chg_first: c_int,
    /// 替换长度（字符数，`0` 为插入）。
    pub chg_length: c_int,
    /// 新文本；空表示删除。
    pub text: *mut XimText,
}

/// `XIMPreeditCaretCallbackStruct`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct XimPreeditCaret {
    /// 光标位置（字符偏移）。
    pub position: c_int,
    /// 移动方向（`XIMCaretDirection`）。
    pub direction: c_int,
    /// 光标样式。
    pub style: c_int,
}

/// `XPoint`。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct XPoint {
    /// x。
    pub x: i16,
    /// y。
    pub y: i16,
}

/// `XIMCaretDirection::XIMAbsolutePosition`。
pub const XIM_ABSOLUTE_POSITION: c_int = 10;
/// `XIMCaretDirection::XIMDontChange`。
pub const XIM_DONT_CHANGE: c_int = 11;

/// `XNInputStyle`。
pub const XN_INPUT_STYLE: &core::ffi::CStr = c"inputStyle";
/// `XNClientWindow`。
pub const XN_CLIENT_WINDOW: &core::ffi::CStr = c"clientWindow";
/// `XNFocusWindow`。
pub const XN_FOCUS_WINDOW: &core::ffi::CStr = c"focusWindow";
/// `XNFilterEvents`。
pub const XN_FILTER_EVENTS: &core::ffi::CStr = c"filterEvents";
/// `XNPreeditStartCallback`。
pub const XN_PREEDIT_START_CALLBACK: &core::ffi::CStr = c"preeditStartCallback";
/// `XNPreeditDoneCallback`。
pub const XN_PREEDIT_DONE_CALLBACK: &core::ffi::CStr = c"preeditDoneCallback";
/// `XNPreeditDrawCallback`。
pub const XN_PREEDIT_DRAW_CALLBACK: &core::ffi::CStr = c"preeditDrawCallback";
/// `XNPreeditCaretCallback`。
pub const XN_PREEDIT_CARET_CALLBACK: &core::ffi::CStr = c"preeditCaretCallback";
/// `XNStatusStartCallback`。
pub const XN_STATUS_START_CALLBACK: &core::ffi::CStr = c"statusStartCallback";
/// `XNStatusDoneCallback`。
pub const XN_STATUS_DONE_CALLBACK: &core::ffi::CStr = c"statusDoneCallback";
/// `XNPreeditAttributes`。
pub const XN_PREEDIT_ATTRIBUTES: &core::ffi::CStr = c"preeditAttributes";
/// `XNSpotLocation`。
pub const XN_SPOT_LOCATION: &core::ffi::CStr = c"spotLocation";

#[link(name = "X11")]
extern "C" {
    /// 打开显示。
    pub fn XOpenDisplay(name: *const c_char) -> *mut Display;
    /// 关闭显示。
    pub fn XCloseDisplay(display: *mut Display) -> c_int;
    /// 默认屏号。
    pub fn XDefaultScreen(display: *mut Display) -> c_int;
    /// 根窗口。
    pub fn XRootWindow(display: *mut Display, screen: c_int) -> Window;
    /// 建窗口（简单属性版）。
    pub fn XCreateSimpleWindow(
        display: *mut Display,
        parent: Window,
        x: c_int,
        y: c_int,
        width: c_uint,
        height: c_uint,
        border_width: c_uint,
        border: c_ulong,
        background: c_ulong,
    ) -> Window;
    /// 销毁窗口。
    pub fn XDestroyWindow(display: *mut Display, window: Window) -> c_int;
    /// 显示窗口。
    pub fn XMapWindow(display: *mut Display, window: Window) -> c_int;
    /// 送出一批请求。
    pub fn XFlush(display: *mut Display) -> c_int;
    /// 设置窗口名。
    pub fn XStoreName(display: *mut Display, window: Window, name: *const c_char) -> c_int;
    /// 取原子。
    pub fn XInternAtom(display: *mut Display, name: *const c_char, only_if_exists: c_int) -> Atom;
    /// 声明 WM 协议。
    pub fn XSetWMProtocols(
        display: *mut Display,
        window: Window,
        protocols: *mut Atom,
        count: c_int,
    ) -> c_int;
    /// 选择要收的事件。
    pub fn XSelectInput(display: *mut Display, window: Window, mask: c_long) -> c_int;
    /// 队列里还有几条。
    pub fn XPending(display: *mut Display) -> c_int;
    /// 取下一条事件。
    pub fn XNextEvent(display: *mut Display, event: *mut XEvent) -> c_int;
    /// 取几何。
    pub fn XGetGeometry(
        display: *mut Display,
        drawable: Window,
        root: *mut Window,
        x: *mut c_int,
        y: *mut c_int,
        width: *mut c_uint,
        height: *mut c_uint,
        border_width: *mut c_uint,
        depth: *mut c_uint,
    ) -> c_int;
    /// 读窗口属性。
    pub fn XGetWindowProperty(
        display: *mut Display,
        window: Window,
        property: Atom,
        long_offset: c_long,
        long_length: c_long,
        delete: c_int,
        req_type: Atom,
        actual_type: *mut Atom,
        actual_format: *mut c_int,
        nitems: *mut c_ulong,
        bytes_after: *mut c_ulong,
        prop: *mut *mut u8,
    ) -> c_int;
    /// 释放 Xlib 返回的内存。
    pub fn XFree(data: *mut c_void) -> c_int;
    /// 键码 → keysym（Xlib 内部的 XKB keymap）。
    pub fn XLookupKeysym(event: *mut XInputEvent, index: c_int) -> KeySym;
    /// 过滤事件（输入法要先过一道）。
    pub fn XFilterEvent(event: *mut XEvent, window: Window) -> c_int;
    /// 设置本地化修饰（输入法需要）。
    pub fn XSetLocaleModifiers(modifiers: *const c_char) -> *mut c_char;
    /// 打开输入法。
    pub fn XOpenIM(
        display: *mut Display,
        rdb: *mut c_void,
        res_name: *mut c_char,
        res_class: *mut c_char,
    ) -> Xim;
    /// 关闭输入法。
    pub fn XCloseIM(im: Xim) -> c_int;
    /// 建输入上下文（变参：名字 / 值成对，`NULL` 结尾）。
    pub fn XCreateIC(im: Xim, ...) -> Xic;
    /// 销毁输入上下文。
    pub fn XDestroyIC(ic: Xic) -> c_int;
    /// 设置输入上下文属性（变参）。
    pub fn XSetICValues(ic: Xic, ...) -> *mut c_char;
    /// 给输入上下文焦点。
    pub fn XSetICFocus(ic: Xic);
    /// 撤输入上下文焦点。
    pub fn XUnsetICFocus(ic: Xic);
    /// 取输入法提交的 UTF-8 文本。
    pub fn Xutf8LookupString(
        ic: Xic,
        event: *mut XInputEvent,
        buffer: *mut c_char,
        bytes: c_int,
        keysym: *mut KeySym,
        status: *mut c_int,
    ) -> c_int;
}

#[link(name = "Xrandr")]
extern "C" {
    /// 查询扩展是否存在。
    pub fn XRRQueryExtension(
        display: *mut Display,
        event_base: *mut c_int,
        error_base: *mut c_int,
    ) -> c_int;
    /// 取屏幕资源。
    pub fn XRRGetScreenResourcesCurrent(
        display: *mut Display,
        window: Window,
    ) -> *mut XrrScreenResources;
    /// 释放屏幕资源。
    pub fn XRRFreeScreenResources(resources: *mut XrrScreenResources);
    /// 取输出信息。
    pub fn XRRGetOutputInfo(
        display: *mut Display,
        resources: *mut XrrScreenResources,
        output: c_ulong,
    ) -> *mut XrrOutputInfo;
    /// 释放输出信息。
    pub fn XRRFreeOutputInfo(info: *mut XrrOutputInfo);
    /// 取 CRTC 信息。
    pub fn XRRGetCrtcInfo(
        display: *mut Display,
        resources: *mut XrrScreenResources,
        crtc: c_ulong,
    ) -> *mut XrrCrtcInfo;
    /// 释放 CRTC 信息。
    pub fn XRRFreeCrtcInfo(info: *mut XrrCrtcInfo);
    /// 主输出。
    pub fn XRRGetOutputPrimary(display: *mut Display, window: Window) -> c_ulong;
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    #[test]
    fn event_structs_stay_inside_the_buffer() {
        // LP64：各事件覆盖结构都不该超过 192 字节。
        assert!(size_of::<XEvent>() == XEVENT_SIZE);
        assert!(size_of::<XInputEvent>() <= XEVENT_SIZE);
        assert!(size_of::<XConfigureEvent>() <= XEVENT_SIZE);
        assert!(size_of::<XClientMessageEvent>() <= XEVENT_SIZE);
    }

    #[test]
    fn event_overlays_share_the_header() {
        // 前 7 个字段（type / serial / send_event / display / window）偏移必须一致，
        // 这是「一个缓冲按类型强转」的前提。
        assert_eq!(size_of::<XAnyEvent>(), 40);
        assert_eq!(
            core::mem::offset_of!(XInputEvent, window),
            core::mem::offset_of!(XAnyEvent, window)
        );
        assert_eq!(
            core::mem::offset_of!(XConfigureEvent, window),
            core::mem::offset_of!(XAnyEvent, window)
        );
        assert_eq!(
            core::mem::offset_of!(XClientMessageEvent, window),
            core::mem::offset_of!(XAnyEvent, window)
        );
    }

    #[test]
    fn xrandr_structs_match_lp64_layout() {
        // 头文件顺序：timestamp, configTimestamp, ncrtc, crtcs, noutput, outputs, nmode, modes。
        assert_eq!(size_of::<XrrScreenResources>(), 64);
        assert_eq!(
            core::mem::offset_of!(XrrScreenResources, ncrtc),
            size_of::<Time>() * 2
        );
        assert_eq!(core::mem::offset_of!(XrrScreenResources, modes), 56);
        assert_eq!(size_of::<XrrModeInfo>(), 72);
        assert_eq!(size_of::<XrrCrtcInfo>(), 64);
        assert_eq!(size_of::<XrrOutputInfo>(), 104);
    }

    #[test]
    fn xim_structs_match_lp64_layout() {
        assert_eq!(size_of::<XimText>(), 32);
        assert_eq!(size_of::<XimPreeditDraw>(), 24);
        assert_eq!(size_of::<XimPreeditCaret>(), 12);
        assert_eq!(size_of::<XimCallback>(), 16);
    }
}
