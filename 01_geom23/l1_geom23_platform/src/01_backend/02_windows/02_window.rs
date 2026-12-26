//! Windows 窗口后端：窗口状态、显示器枚举、安全区。
//!
//! 暗色模式读 `HKCU\…\Themes\Personalize\AppsUseLightTheme`，缩放取窗口 DPI，显示器走
//! `EnumDisplayMonitors` + `GetDpiForMonitor`；Windows 没有安全区，四个值恒为 0（§6）。

use std::sync::{Arc, Mutex};

use geom23_contracts::window::{DisplayId, DisplayInfo, WindowState};

use crate::backend::WindowBackend;
use crate::normalize::Insets;

use super::win32::{
    wide, EnumDisplayMonitors, GetDpiForMonitor, GetMonitorInfoW, GetWindowLongPtrW, RegGetValueW,
    GWL_STYLE, HANDLE, HDC, HKEY_CURRENT_USER, HMONITOR, HWND, LPARAM, MDT_EFFECTIVE_DPI,
    MONITORINFOEXW, MONITORINFOF_PRIMARY, MSG, POINT, RECT, RRF_RT_REG_DWORD, WS_OVERLAPPEDWINDOW,
    WS_POPUP,
};
use super::{lock, WinState};

/// Windows 窗口后端句柄。
#[derive(Clone)]
pub struct WindowsWindow {
    /// 与宿主共享的窗口状态。
    pub(crate) state: Arc<Mutex<WinState>>,
}

impl WindowBackend for WindowsWindow {
    fn poll_state(&mut self) -> Option<WindowState> {
        lock(&self.state).pending_state.take()
    }

    fn poll_displays(&mut self) -> Option<Vec<DisplayInfo>> {
        lock(&self.state).pending_displays.take()
    }

    /// Windows 无安全区（§6），恒为零。
    fn safe_area(&self) -> Insets {
        Insets::ZERO
    }
}

/// 枚举当前所有显示器。枚举顺序由系统给定，`DisplayId` 取设备名的稳定哈希而非序号。
pub fn enumerate_displays() -> Vec<DisplayInfo> {
    let mut out: Vec<DisplayInfo> = Vec::new();
    let param: LPARAM = (&mut out as *mut Vec<DisplayInfo>) as LPARAM;
    // SAFETY: 回调在调用期间同步执行，`out` 的生命周期覆盖整次枚举；无显示设备时返回 0，属正常。
    unsafe {
        let dc: HDC = core::ptr::null_mut();
        let clip: *const RECT = core::ptr::null();
        EnumDisplayMonitors(dc, clip, Some(collect_monitor), param);
    }
    out
}

/// `EnumDisplayMonitors` 回调：把一台显示器追加到 `param` 指向的 `Vec`。
///
/// # Safety
///
/// `param` 必须指向一个在枚举期间存活的 `Vec<DisplayInfo>`（见 [`enumerate_displays`]）。
unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _dc: HDC,
    _clip: *mut RECT,
    param: LPARAM,
) -> i32 {
    let out = &mut *(param as *mut Vec<DisplayInfo>);
    let mut info: MONITORINFOEXW = core::mem::zeroed();
    info.cb_size = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: monitor 由系统回调给出，info 已填好 cb_size。
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        return 1;
    }
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    // SAFETY: monitor 有效；dpi 出参是本地变量。失败时保留 96。
    let hr = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
    if hr != 0 {
        dpi_x = 96;
    }
    out.push(DisplayInfo {
        id: display_id(&info.device),
        scale_factor: dpi_x as f32 / 96.0,
        size_px: geom23_contracts::base::Extent2D {
            width: info.monitor.width() as u32,
            height: info.monitor.height() as u32,
        },
        hdr: false,
    });
    1
}

/// 设备名 → 稳定 `DisplayId`（FNV-1a，跨枚举不变；序号会随插拔漂移，故不用）。
pub(crate) fn display_id(device: &[u16; 32]) -> DisplayId {
    let mut hash: u32 = 0x811C_9DC5;
    for unit in device.iter().take_while(|u| **u != 0) {
        hash ^= u32::from(*unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    DisplayId(hash)
}

/// 主显示器标志（诊断面板显示「主屏」用）。
pub fn is_primary(flags: u32) -> bool {
    flags & MONITORINFOF_PRIMARY != 0
}

/// 系统当前是否暗色模式；读不到默认亮色。
pub fn dark_mode() -> bool {
    let sub_key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value_name = wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: 子键 / 值名都是本地 NUL 结尾缓冲；出参指向本地变量，size 已给出容量。
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER as HANDLE,
            sub_key.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_DWORD,
            core::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    status == 0 && data == 0
}

/// 由窗口风格判定是否全屏（无边框且无标题栏）。
pub(crate) fn is_fullscreen(hwnd: HWND) -> bool {
    // SAFETY: hwnd 有效；读风格不改窗口。
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let bordered = style & WS_OVERLAPPEDWINDOW != 0;
    !bordered && style & WS_POPUP != 0
}

/// 把当前状态整理成契约 `WindowState`。
pub(crate) fn window_state(hwnd: HWND, dark: bool) -> WindowState {
    let scale = super::surface::window_scale(hwnd);
    WindowState {
        scale_factor: scale,
        dark_mode: dark,
        fullscreen: is_fullscreen(hwnd),
        // 桌面无折叠形态；安全区全零（§6「Windows 无」）。
        fold: geom23_contracts::window::FoldState::Unknown,
        safe_area: geom23_contracts::window::Insets::ZERO,
        density: scale,
    }
}

/// 光标位置（屏幕像素）转客户区像素，供指针事件归一化前使用。
pub(crate) fn screen_to_client(hwnd: HWND, mut point: POINT) -> POINT {
    // SAFETY: hwnd 有效；point 是本地变量。
    unsafe {
        super::win32::ScreenToClient(hwnd, &mut point);
    }
    point
}

/// 取一条消息但不阻塞；返回 `false` 表示队列空。
pub(crate) fn peek_message(msg: &mut MSG) -> bool {
    // SAFETY: msg 是本地可写结构；PM_REMOVE 见常量。
    unsafe {
        let hwnd: HWND = core::ptr::null_mut();
        super::win32::PeekMessageW(msg, hwnd, 0, 0, super::win32::PM_REMOVE) != 0
    }
}

/// 阻塞取一条消息；`0` 表示收到 `WM_QUIT`，`-1` 表示出错。
pub(crate) fn get_message(msg: &mut MSG) -> i32 {
    // SAFETY: msg 是本地可写结构。
    unsafe {
        let hwnd: HWND = core::ptr::null_mut();
        super::win32::GetMessageW(msg, hwnd, 0, 0)
    }
}
