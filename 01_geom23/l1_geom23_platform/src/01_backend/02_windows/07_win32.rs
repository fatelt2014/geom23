//! Win32 / DWM / IMM32 的原生绑定（手写 FFI，零第三方依赖，§10）。
//!
//! 只声明本后端真正被调用的符号与常量；类型一律是 `repr(C)` 结构与不透明指针，
//! 不出 `windows` 目录之外（§10：平台特有类型只在各自后端模块内出现）。

#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    clippy::upper_case_acronyms
)]

use core::ffi::c_void;

/// 窗口句柄。
pub type HWND = *mut c_void;
/// 实例句柄。
pub type HINSTANCE = *mut c_void;
/// 图标句柄。
pub type HICON = *mut c_void;
/// 光标句柄。
pub type HCURSOR = *mut c_void;
/// 画刷句柄。
pub type HBRUSH = *mut c_void;
/// 位图句柄（DIB section）。
pub type HBITMAP = *mut c_void;
/// GDI 对象句柄（`SelectObject` 的入参/返回）。
pub type HGDIOBJ = *mut c_void;
/// 显示器句柄。
pub type HMONITOR = *mut c_void;
/// 设备上下文句柄。
pub type HDC = *mut c_void;
/// 输入法上下文句柄。
pub type HIMC = *mut c_void;
/// 通用内核句柄。
pub type HANDLE = *mut c_void;
/// 菜单句柄。
pub type HMENU = *mut c_void;
/// 消息参数（指针宽度）。
pub type WPARAM = usize;
/// 消息参数（有符号指针宽度）。
pub type LPARAM = isize;
/// 消息返回值。
pub type LRESULT = isize;
/// 宽字符串指针。
pub type LPCWSTR = *const u16;
/// 窗口过程。
pub type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>;
/// 显示器枚举回调。
pub type MONITORENUMPROC =
    Option<unsafe extern "system" fn(HMONITOR, HDC, *mut RECT, LPARAM) -> i32>;

/// 二维整点（像素）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct POINT {
    /// X。
    pub x: i32,
    /// Y。
    pub y: i32,
}

/// 矩形（像素，右下为开区间）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RECT {
    /// 左。
    pub left: i32,
    /// 上。
    pub top: i32,
    /// 右。
    pub right: i32,
    /// 下。
    pub bottom: i32,
}

impl RECT {
    /// 宽（负值夹到 0）。
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    /// 高（负值夹到 0）。
    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

/// 消息结构。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MSG {
    /// 目标窗口。
    pub hwnd: HWND,
    /// 消息号。
    pub message: u32,
    /// 参数。
    pub w_param: WPARAM,
    /// 参数。
    pub l_param: LPARAM,
    /// 投递时间（毫秒）。
    pub time: u32,
    /// 光标位置（屏幕像素）。
    pub pt: POINT,
}

/// 窗口类描述（`WNDCLASSEXW`）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct WNDCLASSEXW {
    /// 结构大小，必须等于 `size_of::<WNDCLASSEXW>()`。
    pub cb_size: u32,
    /// 类风格。
    pub style: u32,
    /// 窗口过程。
    pub wnd_proc: WNDPROC,
    /// 类额外字节。
    pub cls_extra: i32,
    /// 窗口额外字节。
    pub wnd_extra: i32,
    /// 实例。
    pub instance: HINSTANCE,
    /// 大图标。
    pub icon: HICON,
    /// 光标。
    pub cursor: HCURSOR,
    /// 背景刷。
    pub background: HBRUSH,
    /// 菜单名。
    pub menu_name: LPCWSTR,
    /// 类名。
    pub class_name: LPCWSTR,
    /// 小图标。
    pub icon_small: HICON,
}

/// 创建结构（`WM_NCCREATE` 的 `l_param` 前 8 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CREATESTRUCTW {
    /// 用户数据（本后端放 `Mutex<WinState>` 的地址）。
    pub create_params: *mut c_void,
    /// 实例。
    pub instance: HINSTANCE,
    /// 菜单。
    pub menu: HMENU,
    /// 父窗口。
    pub parent: HWND,
    /// 高。
    pub cy: i32,
    /// 宽。
    pub cx: i32,
    /// Y。
    pub y: i32,
    /// X。
    pub x: i32,
    /// 风格。
    pub style: i32,
    /// 窗口名。
    pub name: LPCWSTR,
    /// 类名。
    pub class: LPCWSTR,
    /// 扩展风格。
    pub ex_style: u32,
}

/// 显示器信息（`MONITORINFOEXW`）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MONITORINFOEXW {
    /// 结构大小，必须等于 `size_of::<MONITORINFOEXW>()`。
    pub cb_size: u32,
    /// 显示器矩形（像素）。
    pub monitor: RECT,
    /// 工作区矩形（像素）。
    pub work: RECT,
    /// 标志。
    pub flags: u32,
    /// 设备名（`CCHDEVICENAME` = 32）。
    pub device: [u16; 32],
}

/// 指针信息（`POINTER_INFO`）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct POINTER_INFO {
    /// 输入类型（`PT_TOUCH` / `PT_PEN` / `PT_MOUSE`）。
    pub pointer_type: u32,
    /// 指针 id。
    pub pointer_id: u32,
    /// 帧 id。
    pub frame_id: u32,
    /// 标志。
    pub pointer_flags: u32,
    /// 源设备。
    pub source_device: HANDLE,
    /// 目标窗口。
    pub target: HWND,
    /// 位置（屏幕像素）。
    pub pixel_location: POINT,
    /// 位置（himetric）。
    pub himetric_location: POINT,
    /// 原始位置（像素）。
    pub pixel_location_raw: POINT,
    /// 原始位置（himetric）。
    pub himetric_location_raw: POINT,
    /// 时间（毫秒）。
    pub time: u32,
    /// 历史点数。
    pub history_count: u32,
    /// 输入状态。
    pub input_state: i32,
    /// 按键状态。
    pub key_states: u32,
    /// 性能计数。
    pub performance_count: u64,
    /// 按键变化类型。
    pub button_change: i32,
}

/// 笔指针信息（`POINTER_PEN_INFO`）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct POINTER_PEN_INFO {
    /// 公共部分。
    pub pointer: POINTER_INFO,
    /// 有效字段掩码。
    pub pen_mask: u32,
    /// 压力，0..=1024。
    pub pressure: u32,
    /// 旋转，0..=359。
    pub rotation: u32,
    /// X 倾角，−90..=90。
    pub tilt_x: i32,
    /// Y 倾角，−90..=90。
    pub tilt_y: i32,
}

/// 候选窗定位（`CANDIDATEFORM`）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CANDIDATEFORM {
    /// 索引。
    pub index: u32,
    /// 风格（`CFS_*`）。
    pub style: u32,
    /// 当前位置（客户区像素）。
    pub current: POINT,
    /// 区域。
    pub area: RECT,
}

/// 组词窗定位（`COMPOSITIONFORM`）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct COMPOSITIONFORM {
    /// 风格（`CFS_*`）。
    pub style: u32,
    /// 当前位置（客户区像素）。
    pub current: POINT,
    /// 区域。
    pub area: RECT,
}

// ---- 样式与消息常量 ----

/// 可缩放主窗口风格。
pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
/// 固定尺寸主窗口风格。
pub const WS_FIXEDWINDOW: u32 = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000;
/// 可见。
pub const WS_VISIBLE: u32 = 0x1000_0000;
/// 无边框（全屏判断用）。
pub const WS_POPUP: u32 = 0x8000_0000;
/// 类风格：水平 + 垂直重绘。
pub const CS_HREDRAW_VREDRAW: u32 = 0x0003;
/// 显示窗口。
pub const SW_SHOW: i32 = 5;
/// `PeekMessage` 取走消息。
pub const PM_REMOVE: u32 = 0x0001;
/// 窗口自定义数据槽。
pub const GWLP_USERDATA: i32 = -21;
/// 窗口风格槽。
pub const GWL_STYLE: i32 = -16;
/// 默认箭头光标。
pub const IDC_ARROW: LPCWSTR = 32512usize as LPCWSTR;
/// 默认应用图标。
pub const IDI_APPLICATION: LPCWSTR = 32512usize as LPCWSTR;
/// `MonitorFromWindow`：最近显示器。
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
/// 主显示器标志。
pub const MONITORINFOF_PRIMARY: u32 = 1;
/// 每屏 DPI 感知 v2。
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
/// 标题栏暗色模式属性号。
pub const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
/// `GetDpiForMonitor` 的有效 DPI。
pub const MDT_EFFECTIVE_DPI: i32 = 0;
/// `RegGetValueW` 只读 DWORD。
pub const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
/// `HKEY_CURRENT_USER`。
pub const HKEY_CURRENT_USER: usize = 0x8000_0001;
/// 未指定窗口 / 父级。
pub const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;

/// 指针类型：触摸。
pub const PT_TOUCH: u32 = 0x0000_0002;
/// 指针类型：笔。
pub const PT_PEN: u32 = 0x0000_0003;
/// 指针类型：鼠标。
pub const PT_MOUSE: u32 = 0x0000_0004;
/// 输入法组词串。
pub const GCS_COMPSTR: u32 = 0x0008;
/// 输入法上屏串。
pub const GCS_RESULTSTR: u32 = 0x0800;
/// 输入法组词光标位置（按字符计，不需要缓冲）。
pub const GCS_CURSORPOS: u32 = 0x0100;
/// 候选窗钉在点上。
pub const CFS_CANDIDATEPOS: u32 = 0x0040;
/// 组词窗钉在点上。
pub const CFS_POINT: u32 = 0x0002;
/// 虚拟键：Shift。
pub const VK_SHIFT: i32 = 0x10;
/// 虚拟键：Control。
pub const VK_CONTROL: i32 = 0x11;
/// 虚拟键：Alt。
pub const VK_MENU: i32 = 0x12;
/// 虚拟键：左 Win。
pub const VK_LWIN: i32 = 0x5B;
/// 虚拟键：Caps Lock。
pub const VK_CAPITAL: i32 = 0x14;

/// 位图信息头（`BITMAPINFOHEADER`，40 字节；32bpp `BI_RGB` 不需要调色板）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BITMAPINFOHEADER {
    /// 结构大小，必须等于 `size_of::<BITMAPINFOHEADER>()`。
    pub size: u32,
    /// 宽（像素）。
    pub width: i32,
    /// 高（像素）；负数表示自上而下的 DIB。
    pub height: i32,
    /// 平面数，恒为 1。
    pub planes: u16,
    /// 每像素位数。
    pub bit_count: u16,
    /// 压缩方式（`BI_RGB` = 0）。
    pub compression: u32,
    /// 图像字节数（`BI_RGB` 可填 0）。
    pub size_image: u32,
    /// 水平分辨率（像素 / 米）。
    pub x_pels_per_meter: i32,
    /// 垂直分辨率（像素 / 米）。
    pub y_pels_per_meter: i32,
    /// 调色板颜色数。
    pub clr_used: u32,
    /// 重要颜色数。
    pub clr_important: u32,
}

/// 绘制结构（`PAINTSTRUCT`）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PAINTSTRUCT {
    /// 用于绘制的设备上下文。
    pub hdc: HDC,
    /// 是否擦过背景。
    pub erase: i32,
    /// 无效区域（客户区像素）。
    pub paint: RECT,
    /// 是否恢复界面状态。
    pub restore: i32,
    /// 是否更新。
    pub inc_update: i32,
    /// 系统保留。
    pub reserved: [u8; 32],
}

/// `BITMAPINFOHEADER` 的压缩方式：无压缩。
pub const BI_RGB: u32 = 0;
/// `StretchDIBits` / `CreateDIBSection` 的颜色表类型：RGB。
pub const DIB_RGB_COLORS: u32 = 0;
/// 光栅操作码：源拷贝。
pub const SRCCOPY: u32 = 0x00CC_0020;
/// `SetStretchBltMode`：最近邻（颜色位图按像素拷贝，不做布尔与/或混合）。
pub const COLORONCOLOR: i32 = 3;

/// `BITMAPINFO`：位图信息头后随颜色表；32bpp `BI_RGB` 无颜色表，保留一个槽位满足 C 布局。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BITMAPINFO {
    /// 位图信息头。
    pub header: BITMAPINFOHEADER,
    /// 颜色表（32bpp 无调色板，仅占一个 `DWORD` 的 C 数组首元素）。
    pub colors: [u32; 1],
}

/// 从 `WM_POINTER*` 的 `w_param` 取指针 id。
pub const fn pointer_id(w_param: WPARAM) -> u32 {
    (w_param & 0xFFFF) as u32
}

/// 从 `WM_SIZE` / `WM_DPICHANGED` 的 `l_param` / `w_param` 取低 16 位。
pub const fn low_word(value: isize) -> u32 {
    (value as usize & 0xFFFF) as u32
}

/// 从 32 位值取高 16 位。
pub const fn high_word(value: usize) -> u32 {
    ((value >> 16) & 0xFFFF) as u32
}

/// `SetWindowPos` 的常用标志。
pub mod swp {
    /// 不改 Z 序。
    pub const NOZORDER: u32 = 0x0004;
    /// 不激活窗口。
    pub const NOACTIVATE: u32 = 0x0010;
}

/// 窗口消息号。
pub mod wm {
    /// 创建前（`l_param` 是 `CREATESTRUCTW`）。
    pub const NCCREATE: u32 = 0x0081;
    /// 销毁。
    pub const DESTROY: u32 = 0x0002;
    /// 尺寸变化。
    pub const SIZE: u32 = 0x0005;
    /// 重绘请求。
    pub const PAINT: u32 = 0x000F;
    /// 擦背景。
    pub const ERASEBKGND: u32 = 0x0014;
    /// 关闭请求。
    pub const CLOSE: u32 = 0x0010;
    /// 退出。
    pub const QUIT: u32 = 0x0012;
    /// 系统设置变化（主题、颜色）。
    pub const SETTINGCHANGE: u32 = 0x001A;
    /// 重设光标。
    pub const SETCURSOR: u32 = 0x0020;
    /// 显示器分辨率 / 拓扑变化。
    pub const DISPLAYCHANGE: u32 = 0x007E;
    /// 按键按下。
    pub const KEYDOWN: u32 = 0x0100;
    /// 按键抬起。
    pub const KEYUP: u32 = 0x0101;
    /// 系统键按下。
    pub const SYSKEYDOWN: u32 = 0x0104;
    /// 系统键抬起。
    pub const SYSKEYUP: u32 = 0x0105;
    /// 输入法开始组词。
    pub const IME_STARTCOMPOSITION: u32 = 0x010D;
    /// 输入法结束组词。
    pub const IME_ENDCOMPOSITION: u32 = 0x010E;
    /// 输入法组词 / 上屏内容。
    pub const IME_COMPOSITION: u32 = 0x010F;
    /// DPI 变化。
    pub const DPICHANGED: u32 = 0x02E0;
    /// 指针更新。
    pub const POINTERUPDATE: u32 = 0x0245;
    /// 指针按下。
    pub const POINTERDOWN: u32 = 0x0246;
    /// 指针抬起。
    pub const POINTERUP: u32 = 0x0247;
    /// 指针进入。
    pub const POINTERENTER: u32 = 0x0249;
    /// 指针离开。
    pub const POINTERLEAVE: u32 = 0x024A;
    /// 指针被系统接管后释放。
    pub const POINTERCAPTURECHANGED: u32 = 0x024C;
    /// 指针滚轮。
    pub const POINTERWHEEL: u32 = 0x024E;
}

#[link(name = "user32")]
extern "system" {
    /// 注册窗口类。
    pub fn RegisterClassExW(class: *const WNDCLASSEXW) -> u16;
    /// 创建窗口。
    pub fn CreateWindowExW(
        ex_style: u32,
        class_name: LPCWSTR,
        window_name: LPCWSTR,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    /// 默认窗口过程。
    pub fn DefWindowProcW(hwnd: HWND, message: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    /// 销毁窗口。
    pub fn DestroyWindow(hwnd: HWND) -> i32;
    /// 显示窗口。
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    /// 立即处理重绘。
    pub fn UpdateWindow(hwnd: HWND) -> i32;
    /// 阻塞取消息。
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    /// 非阻塞取消息。
    pub fn PeekMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32, remove: u32) -> i32;
    /// 翻译消息（输入法、快捷键）。
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    /// 派发消息。
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    /// 投递退出。
    pub fn PostQuitMessage(code: i32);
    /// 投递消息。
    pub fn PostMessageW(hwnd: HWND, message: u32, w_param: WPARAM, l_param: LPARAM) -> i32;
    /// 写窗口自定义槽（64 位）。
    pub fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    /// 读窗口自定义槽（64 位）。
    pub fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    /// 客户区矩形。
    pub fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
    /// 整窗矩形。
    pub fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
    /// 由客户区尺寸反推整窗矩形。
    pub fn AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: i32, ex_style: u32) -> i32;
    /// 载入光标。
    pub fn LoadCursorW(instance: HINSTANCE, name: LPCWSTR) -> HCURSOR;
    /// 载入图标。
    pub fn LoadIconW(instance: HINSTANCE, name: LPCWSTR) -> HICON;
    /// 窗口 DPI。
    pub fn GetDpiForWindow(hwnd: HWND) -> u32;
    /// 系统 DPI（建窗前换算逻辑尺寸用）。
    pub fn GetDpiForSystem() -> u32;
    /// 声明 DPI 感知。
    pub fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    /// 最近显示器。
    pub fn MonitorFromWindow(hwnd: HWND, flags: u32) -> HMONITOR;
    /// 显示器信息。
    pub fn GetMonitorInfoW(monitor: HMONITOR, info: *mut MONITORINFOEXW) -> i32;
    /// 枚举显示器。
    pub fn EnumDisplayMonitors(
        dc: HDC,
        clip: *const RECT,
        callback: MONITORENUMPROC,
        param: LPARAM,
    ) -> i32;
    /// 按键状态。
    pub fn GetKeyState(key: i32) -> i16;
    /// 捕获指针。
    pub fn SetCapture(hwnd: HWND) -> HWND;
    /// 释放捕获。
    pub fn ReleaseCapture() -> i32;
    /// 设置光标。
    pub fn SetCursor(cursor: HCURSOR) -> HCURSOR;
    /// 指针信息。
    pub fn GetPointerInfo(id: u32, info: *mut POINTER_INFO) -> i32;
    /// 笔指针信息。
    pub fn GetPointerPenInfo(id: u32, info: *mut POINTER_PEN_INFO) -> i32;
    /// 指针类型。
    pub fn GetPointerType(id: u32, pointer_type: *mut u32) -> i32;
    /// 让鼠标也走 `WM_POINTER`（Win8+）。
    pub fn EnableMouseInPointer(enable: i32) -> i32;
    /// 设置标题。
    pub fn SetWindowTextW(hwnd: HWND, text: LPCWSTR) -> i32;
    /// 屏幕坐标转客户区。
    pub fn SetWindowPos(
        hwnd: HWND,
        insert_after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    pub fn ScreenToClient(hwnd: HWND, point: *mut POINT) -> i32;
    /// 取窗口设备上下文。
    pub fn GetDC(hwnd: HWND) -> HDC;
    /// 归还 `GetDC` 取到的设备上下文。
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    /// 开始绘制（应答 `WM_PAINT`）。
    pub fn BeginPaint(hwnd: HWND, paint: *mut PAINTSTRUCT) -> HDC;
    /// 结束绘制（应答 `WM_PAINT`）。
    pub fn EndPaint(hwnd: HWND, paint: *const PAINTSTRUCT) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    /// 把 DIB 像素拷贝（必要时缩放）到设备上下文；`bitmap` 指向一个 `BITMAPINFOHEADER`
    /// （32bpp `BI_RGB` 无调色板，单头即可）。
    #[allow(clippy::too_many_arguments)]
    pub fn StretchDIBits(
        hdc: HDC,
        x_dest: i32,
        y_dest: i32,
        w_dest: i32,
        h_dest: i32,
        x_src: i32,
        y_src: i32,
        w_src: i32,
        h_src: i32,
        bits: *const c_void,
        bitmap: *const BITMAPINFOHEADER,
        usage: u32,
        rop: u32,
    ) -> i32;
    /// 创建一块由应用直接写入像素内存的 DIB 位图（`ppv_bits` 拿到位指针）。
    pub fn CreateDIBSection(
        hdc: HDC,
        bitmap: *const BITMAPINFO,
        usage: u32,
        bits: *mut *mut c_void,
        section: HANDLE,
        offset: u32,
    ) -> HBITMAP;
    /// 创建与给定 DC 兼容的内存 DC（DIB 选入后可 `BitBlt`）。
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    /// 删除内存 DC。
    pub fn DeleteDC(hdc: HDC) -> i32;
    /// 删除 GDI 对象（位图 / 画刷等）。
    pub fn DeleteObject(obj: HGDIOBJ) -> i32;
    /// 把 GDI 对象选入 DC，返回被替换的旧对象。
    pub fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    /// 1:1 位块传送（源与目标同尺寸时的最快路径）。
    pub fn BitBlt(
        hdc_dest: HDC,
        x_dest: i32,
        y_dest: i32,
        width: i32,
        height: i32,
        hdc_src: HDC,
        x_src: i32,
        y_src: i32,
        rop: u32,
    ) -> i32;
    /// 带缩放的位块传送（帧尺寸与客户区不一致时使用）。
    #[allow(clippy::too_many_arguments)]
    pub fn StretchBlt(
        hdc_dest: HDC,
        x_dest: i32,
        y_dest: i32,
        w_dest: i32,
        h_dest: i32,
        hdc_src: HDC,
        x_src: i32,
        y_src: i32,
        w_src: i32,
        h_src: i32,
        rop: u32,
    ) -> i32;
    /// 设置 DC 的缩放模式（`COLORONCOLOR` = 最近邻）。
    pub fn SetStretchBltMode(hdc: HDC, mode: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    /// 模块句柄。
    pub fn GetModuleHandleW(name: LPCWSTR) -> HINSTANCE;
    /// 高精度计数器。
    pub fn QueryPerformanceCounter(counter: *mut i64) -> i32;
    /// 高精度计数器频率。
    pub fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
    /// 最近错误码。
    pub fn GetLastError() -> u32;
    /// 当前进程伪句柄（恒为 -1，不需要关闭）。
    pub fn GetCurrentProcess() -> HANDLE;
    /// 进程时间：创建 / 退出 / 内核 / 用户（FILETIME 100ns 片）。
    pub fn GetProcessTimes(
        process: HANDLE,
        creation: *mut FILETIME,
        exit: *mut FILETIME,
        kernel: *mut FILETIME,
        user: *mut FILETIME,
    ) -> i32;
}

/// `FILETIME`：两个 32 位字段拼成 64 位 100ns 计数。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FILETIME {
    /// 低位。
    pub low: u32,
    /// 高位。
    pub high: u32,
}

impl FILETIME {
    /// 100ns 计数 → 纳秒（×100）。
    pub fn to_ns(self) -> u64 {
        (((self.high as u64) << 32) | self.low as u64).saturating_mul(100)
    }
}

/// `PROCESS_MEMORY_COUNTERS`（`psapi.h`，64 位布局：首两个 `DWORD` 后全是 `SIZE_T`）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PROCESS_MEMORY_COUNTERS {
    /// 结构字节数（调用前填）。
    pub cb: u32,
    /// 缺页次数。
    pub page_fault_count: u32,
    /// 峰值工作集（字节）。
    pub peak_working_set_size: usize,
    /// 工作集（字节，即常驻内存 RSS）。
    pub working_set_size: usize,
    /// 分页池峰值。
    pub quota_peak_paged_pool_usage: usize,
    /// 分页池当前。
    pub quota_paged_pool_usage: usize,
    /// 非分页池峰值。
    pub quota_peak_non_paged_pool_usage: usize,
    /// 非分页池当前。
    pub quota_non_paged_pool_usage: usize,
    /// 页面文件用量。
    pub pagefile_usage: usize,
    /// 页面文件峰值。
    pub peak_pagefile_usage: usize,
}

#[link(name = "psapi")]
extern "system" {
    /// 进程内存计数（工作集取 `working_set_size`）。
    pub fn GetProcessMemoryInfo(
        process: HANDLE,
        counters: *mut PROCESS_MEMORY_COUNTERS,
        cb: u32,
    ) -> i32;
}

/// 本进程累计 CPU 时间（user + kernel，纳秒）；取不到返回 `None`。
pub fn process_cpu_time_ns() -> Option<u64> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: 句柄是当前进程伪句柄；四个出参都在栈上且可写；调用无副作用。
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    Some(kernel.to_ns().saturating_add(user.to_ns()))
}

/// 本进程常驻内存（工作集，字节）；取不到返回 `None`。
pub fn process_resident_bytes() -> Option<u64> {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: core::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: 句柄是当前进程伪句柄；结构在栈上且 `cb` 已填；调用无副作用。
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok == 0 {
        return None;
    }
    Some(counters.working_set_size as u64)
}

#[link(name = "advapi32")]
extern "system" {
    /// 读注册表值。
    pub fn RegGetValueW(
        key: HANDLE,
        sub_key: LPCWSTR,
        value: LPCWSTR,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    /// 阻塞到下一帧合成。
    pub fn DwmFlush() -> i32;
    /// 设置窗口属性（暗色标题栏等）。
    pub fn DwmSetWindowAttribute(
        hwnd: HWND,
        attribute: u32,
        value: *const c_void,
        size: u32,
    ) -> i32;
}

#[link(name = "imm32")]
extern "system" {
    /// 取输入法上下文。
    pub fn ImmGetContext(hwnd: HWND) -> HIMC;
    /// 释放输入法上下文。
    pub fn ImmReleaseContext(hwnd: HWND, imc: HIMC) -> i32;
    /// 设置候选窗位置。
    pub fn ImmSetCandidateWindow(imc: HIMC, form: *const CANDIDATEFORM) -> i32;
    /// 设置组词窗位置。
    pub fn ImmSetCompositionWindow(imc: HIMC, form: *const COMPOSITIONFORM) -> i32;
    /// 读组词 / 上屏串，返回字节数。
    pub fn ImmGetCompositionStringW(imc: HIMC, index: u32, buffer: *mut c_void, bytes: u32) -> i32;
}

#[link(name = "shcore")]
extern "system" {
    /// 显示器 DPI。
    pub fn GetDpiForMonitor(monitor: HMONITOR, kind: i32, dpi_x: *mut u32, dpi_y: *mut u32) -> i32;
}

/// 当前进程把字符串写成 NUL 结尾的 `Vec<u16>`。
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(core::iter::once(0)).collect()
}

/// UTF-16 缓冲转 `String`，坏字用替换符。
pub fn from_wide(buffer: &[u16]) -> String {
    String::from_utf16_lossy(buffer)
}

/// 高精度时间（秒，进程内单调）。频率只查一次。
pub fn qpc_seconds() -> f64 {
    use std::sync::OnceLock;
    static FREQ: OnceLock<i64> = OnceLock::new();
    let frequency = *FREQ.get_or_init(|| {
        let mut freq = 0i64;
        // SAFETY: 只写本地变量；失败时退回 1，避免后面除零。
        unsafe {
            if QueryPerformanceFrequency(&mut freq) == 0 || freq <= 0 {
                1
            } else {
                freq
            }
        }
    });
    let mut counter = 0i64;
    // SAFETY: 只写本地变量。
    unsafe {
        QueryPerformanceCounter(&mut counter);
    }
    counter as f64 / frequency as f64
}
