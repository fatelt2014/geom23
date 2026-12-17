// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Win32 FFI 声明（只含事件翻译需要的部分）。
//! 参数和返回：extern 声明与常量，不链接额外库。
//! 一般用法：本 crate 其他 Win32 文件共用，业务层不直接引用。
//! 用在案例：win 后端各文件间接使用

// 类型名照抄 Win32 头文件（`HWND`、`DWORD`…），连同 clippy 的缩略词规则一起放行。
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type HWND = *mut c_void;
pub type UINT = u32;
pub type DWORD = u32;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type BOOL = i32;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

// ---------------------------------------------------------------- 消息常量

pub const WM_NULL: UINT = 0x0000;
pub const WM_CREATE: UINT = 0x0001;
pub const WM_DESTROY: UINT = 0x0002;
pub const WM_SIZE: UINT = 0x0005;
pub const WM_SETFOCUS: UINT = 0x0007;
pub const WM_KILLFOCUS: UINT = 0x0008;
pub const WM_PAINT: UINT = 0x000F;
pub const WM_CLOSE: UINT = 0x0010;
pub const WM_ERASEBKGND: UINT = 0x0014;
pub const WM_TIMER: UINT = 0x0113;
pub const WM_MOUSEMOVE: UINT = 0x0200;
pub const WM_LBUTTONDOWN: UINT = 0x0201;
pub const WM_LBUTTONUP: UINT = 0x0202;
pub const WM_LBUTTONDBLCLK: UINT = 0x0203;
pub const WM_RBUTTONDOWN: UINT = 0x0204;
pub const WM_RBUTTONUP: UINT = 0x0205;
pub const WM_RBUTTONDBLCLK: UINT = 0x0206;
pub const WM_MBUTTONDOWN: UINT = 0x0207;
pub const WM_MBUTTONUP: UINT = 0x0208;
pub const WM_MBUTTONDBLCLK: UINT = 0x0209;
pub const WM_MOUSEWHEEL: UINT = 0x020A;
pub const WM_XBUTTONDOWN: UINT = 0x020B;
pub const WM_XBUTTONUP: UINT = 0x020C;
pub const WM_MOUSEHWHEEL: UINT = 0x020E;
pub const WM_CAPTURECHANGED: UINT = 0x0215;
pub const WM_MOUSELEAVE: UINT = 0x02A3;
pub const WM_DPICHANGED: UINT = 0x02E0;
pub const WM_KEYDOWN: UINT = 0x0100;
pub const WM_KEYUP: UINT = 0x0101;
pub const WM_CHAR: UINT = 0x0102;
pub const WM_SYSKEYDOWN: UINT = 0x0104;
pub const WM_SYSKEYUP: UINT = 0x0105;
pub const WM_UNICHAR: UINT = 0x0109;

/// `WM_UNICHAR` 里 `wParam` 等于这个值是「你支持 UTF-16 吗」的探测，不是字符。
pub const UNICODE_NOCHAR: WPARAM = 0xFFFF;

/// 消息窗口专用：`WM_MOUSELEAVE` 的目标句柄替代值。
pub const HOVER_DEFAULT: DWORD = 0xFFFF_FFFF;

// ---------------------------------------------------------------- 系统度量

/// 拖拽阈值（水平）：按下后横向移动超过它才算拖动。
pub const SM_CXDRAG: i32 = 68;
/// 拖拽阈值（垂直）。
pub const SM_CYDRAG: i32 = 69;

// ---------------------------------------------------------------- 虚拟键码

pub const VK_SHIFT: i32 = 0x10;
pub const VK_CONTROL: i32 = 0x11;
pub const VK_MENU: i32 = 0x12;
pub const VK_CAPITAL: i32 = 0x14;
pub const VK_LWIN: i32 = 0x5B;
pub const VK_RWIN: i32 = 0x5C;
pub const VK_NUMLOCK: i32 = 0x90;
pub const VK_LSHIFT: i32 = 0xA0;
pub const VK_RSHIFT: i32 = 0xA1;
pub const VK_LCONTROL: i32 = 0xA2;
pub const VK_RCONTROL: i32 = 0xA3;
pub const VK_LMENU: i32 = 0xA4;
pub const VK_RMENU: i32 = 0xA5;

/// `GetKeyState` / `GetAsyncKeyState` 的高位：当前是否按着。
pub const KEY_DOWN_MASK: i16 = 0x8000u16 as i16;
/// `GetKeyState(VK_CAPITAL)` 的最低位：锁定状态。
pub const KEY_TOGGLED_MASK: i16 = 0x0001;

// ---------------------------------------------------------------- 鼠标离开跟踪

pub const TME_LEAVE: DWORD = 0x0000_0002;
pub const TME_NONCLIENT: DWORD = 0x0000_0010;

/// `TrackMouseEvent` 的入参。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: DWORD,
    pub dwFlags: DWORD,
    pub hwndTrack: HWND,
    pub dwHoverTime: DWORD,
}

impl TRACKMOUSEEVENT {
    pub fn new(hwnd: HWND, flags: DWORD) -> Self {
        Self {
            cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as DWORD,
            dwFlags: flags,
            hwndTrack: hwnd,
            dwHoverTime: HOVER_DEFAULT,
        }
    }
}

// ---------------------------------------------------------------- 函数

#[link(name = "user32")]
unsafe extern "system" {
    /// 线程消息队列里的键状态（在处理消息时用这个，不是全局异步状态）。
    pub fn GetKeyState(nVirtKey: i32) -> i16;
    /// 全局异步键状态：焦点不在本窗口时也能查到「物理上按着」。
    pub fn GetAsyncKeyState(vKey: i32) -> i16;

    pub fn ScreenToClient(hWnd: HWND, lpPoint: *mut POINT) -> BOOL;
    pub fn ClientToScreen(hWnd: HWND, lpPoint: *mut POINT) -> BOOL;
    pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;

    /// 申请一次 `WM_MOUSELEAVE`。**一次有效**，收到后需要重新申请。
    pub fn TrackMouseEvent(lpEventTrack: *mut TRACKMOUSEEVENT) -> BOOL;

    pub fn SetCapture(hWnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> BOOL;
    pub fn GetCapture() -> HWND;

    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn GetDoubleClickTime() -> UINT;

    /// `MAPVK_VSC_TO_VK_EX`：扫描码 → 虚拟键，能区分左右 Shift / Ctrl / Alt。
    pub fn MapVirtualKeyW(uCode: UINT, uMapType: UINT) -> UINT;

    pub fn GetDpiForWindow(hWnd: HWND) -> UINT;
    /// 系统级 DPI（**建窗之前**也要能用；窗口建好之后用 `GetDpiForWindow` 取它自己的）。
    pub fn GetDpiForSystem() -> UINT;
    pub fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        uFlags: UINT,
    ) -> BOOL;
    pub fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: BOOL) -> BOOL;
    pub fn PostMessageW(hWnd: HWND, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
}

/// `MapVirtualKeyW` 的转换类型：扫描码 → 虚拟键（区分左右）。
pub const MAPVK_VSC_TO_VK_EX: UINT = 3;

// ---------------------------------------------------------------- 小工具

/// `lParam` 低 16 位当有符号数取（客户区坐标）。
pub const fn lo_word_signed(value: LPARAM) -> i32 {
    (value as u16 as i16) as i32
}

/// `lParam` 高 16 位当有符号数取（滚轮增量）。
pub const fn hi_word_signed(value: WPARAM) -> i32 {
    ((value >> 16) as u16 as i16) as i32
}

/// `wParam` 高 16 位（`WM_XBUTTON*` 的按钮号）。
pub const fn hi_word_unsigned(value: WPARAM) -> u16 {
    (value >> 16) as u16
}

/// 键消息 `lParam` 的第 16–23 位：扫描码。
pub const fn scan_code(lparam: LPARAM) -> u8 {
    ((lparam >> 16) & 0xFF) as u8
}

/// 键消息 `lParam` 的第 24 位：是否带 `E0` 前缀（扩展键）。
pub const fn is_extended(lparam: LPARAM) -> bool {
    lparam & (1 << 24) != 0
}

/// 键消息 `lParam` 的第 30 位：是否系统自动重复。
pub const fn is_repeat(lparam: LPARAM) -> bool {
    lparam & (1 << 30) != 0
}

/// 键消息 `lParam` 的第 31 位：是「松开」还是「按下」。
pub const fn is_transition(lparam: LPARAM) -> bool {
    lparam < 0
}
