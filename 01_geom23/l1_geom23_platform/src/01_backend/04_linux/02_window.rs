//! Linux 窗口后端：`XRandR` 枚举显示器、`_NET_WM_STATE` 判全屏、GTK 配置判暗色。
//!
//! 暗色模式按 §6：`GTK_THEME` 环境变量 + GTK 持久配置（`gtk-application-prefer-dark-theme` /
//! 主题名带 `dark`），两条都不成立按亮色处理；不走 DBus / `xdg-desktop-portal`（零三方底线，
//! 不为 portal 引 DBus 连接）。配置读取走唯一文件入口 [`crate::fs::SandboxFs`]（root = `HOME`），
//! 不自行 `std::fs` 直读用户路径（`02_安全性保障.md` 硬约束 2）。
//!
//! 安全区：X11 没有避让区概念，四值全零（§6）。

use geom23_contracts::base::Extent2D;
use geom23_contracts::fs::FileSystem;
use geom23_contracts::window::{DisplayId, DisplayInfo, FoldState, WindowState};

use crate::backend::WindowBackend;
use crate::fs::SandboxFs;
use crate::normalize::Insets;

use super::x11::{self, Atom, Display, Window};
use super::{lock, LinuxState};

/// Linux 窗口后端句柄：与宿主共享同一份窗口状态。
#[derive(Clone)]
pub struct LinuxWindow {
    /// 与宿主共享的窗口状态。
    pub(crate) state: std::sync::Arc<std::sync::Mutex<LinuxState>>,
}

impl WindowBackend for LinuxWindow {
    fn poll_state(&mut self) -> Option<WindowState> {
        lock(&self.state).pending_state.take()
    }

    fn poll_displays(&mut self) -> Option<Vec<DisplayInfo>> {
        lock(&self.state).pending_displays.take()
    }

    fn safe_area(&self) -> Insets {
        Insets::ZERO
    }
}

/// 把一个输出的物理尺寸换成像素密度（`dpi / 96`，夹在 `1.0..=4.0`）。
///
/// `mm` 是显示器自报的物理尺寸，很多虚拟输出给 0，这时退回 `1.0`（不猜倍数）。
pub(crate) fn density_of(mm: u64, px: u32) -> f32 {
    if mm == 0 || px == 0 {
        return 1.0;
    }
    let inches = mm as f64 / 25.4;
    let dpi = f64::from(px) / inches;
    let density = (dpi / 96.0) as f32;
    density.clamp(1.0, 4.0)
}

/// 输出名做 FNV-1a，得到稳定的 `DisplayId`（X11 的 output 是 `u64` 资源号，进程间不稳定）。
fn display_id(name: &str) -> DisplayId {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    DisplayId(hash)
}

/// 读 `XRRModeInfo` 的刷新率（`dotClock / (hTotal * vTotal)`）。
pub(crate) fn refresh_of(mode: &x11::XrrModeInfo) -> f64 {
    let total = u64::from(mode.h_total) * u64::from(mode.v_total);
    if total == 0 {
        return 0.0;
    }
    mode.dot_clock as f64 / total as f64
}

/// XRandR 枚举结果：显示器集合 + 主屏刷新周期（秒）。
pub(crate) struct ScreenSnapshot {
    /// 显示器集合。
    pub displays: Vec<DisplayInfo>,
    /// 主屏刷新周期，秒；`0` 表示读不到。
    pub period: f64,
}

/// 枚举显示器并顺带取主屏刷新周期。
pub(crate) fn screen_snapshot(display: *mut Display, root: Window) -> ScreenSnapshot {
    let mut snapshot = ScreenSnapshot {
        displays: Vec::new(),
        period: 0.0,
    };
    if display.is_null() || root == 0 {
        return snapshot;
    }
    // SAFETY: display / root 有效；资源由 XRandR 分配，下面逐条释放。
    unsafe {
        // 老 X 服务器可能没有 XRandR：没有扩展就退回「读不到显示器」，不猜。
        let mut event_base = 0;
        let mut error_base = 0;
        if x11::XRRQueryExtension(display, &mut event_base, &mut error_base) == 0 {
            return snapshot;
        }
        let resources = x11::XRRGetScreenResourcesCurrent(display, root);
        if resources.is_null() {
            return snapshot;
        }
        let primary = x11::XRRGetOutputPrimary(display, root);
        let primary_id = display_id_of_output(display, resources, primary);
        let outputs = (*resources).outputs;
        let count = (*resources).noutput.max(0) as usize;
        for index in 0..count {
            let output = *outputs.add(index);
            if output == 0 {
                continue;
            }
            let info = x11::XRRGetOutputInfo(display, resources, output);
            if info.is_null() {
                continue;
            }
            // `RR_Connected` = 0；未接的线不报。
            if (*info).connection == 0 && (*info).crtc != 0 {
                let crtc = x11::XRRGetCrtcInfo(display, resources, (*info).crtc);
                if !crtc.is_null() {
                    if (*crtc).mode != 0 && (*crtc).width > 0 && (*crtc).height > 0 {
                        let name = core::ffi::CStr::from_ptr((*info).name)
                            .to_string_lossy()
                            .into_owned();
                        let size_px = Extent2D {
                            width: (*crtc).width,
                            height: (*crtc).height,
                        };
                        let density = density_of((*info).mm_width, size_px.width);
                        snapshot.displays.push(DisplayInfo {
                            id: display_id(&name),
                            scale_factor: density,
                            size_px,
                            hdr: false,
                        });
                        if output == primary && snapshot.period == 0.0 {
                            let modes = (*resources).modes;
                            let mode_count = (*resources).nmode.max(0) as usize;
                            for mode_index in 0..mode_count {
                                let mode = &*modes.add(mode_index);
                                if mode.id == (*crtc).mode {
                                    let refresh = refresh_of(mode);
                                    if refresh > 1.0 {
                                        snapshot.period = 1.0 / refresh;
                                    }
                                    break;
                                }
                            }
                        }
                    }
                    x11::XRRFreeCrtcInfo(crtc);
                }
            }
            x11::XRRFreeOutputInfo(info);
        }
        // 主屏排在前面，调用方取第一个当主屏。
        snapshot.displays.sort_by_key(|info| info.id != primary_id);
        x11::XRRFreeScreenResources(resources);
    }
    snapshot
}

/// 主输出的 `DisplayId`（给排序用）。
///
/// # Safety
///
/// `resources` 必须是 `XRRGetScreenResourcesCurrent` 的返回值，且在调用期间未释放。
unsafe fn display_id_of_output(
    display: *mut Display,
    resources: *mut x11::XrrScreenResources,
    primary: x11::Window,
) -> DisplayId {
    if primary == 0 || resources.is_null() {
        return DisplayId(u32::MAX);
    }
    // SAFETY: 调用方保证 resources 有效。
    unsafe {
        let info = x11::XRRGetOutputInfo(display, resources, primary);
        if info.is_null() {
            return DisplayId(u32::MAX);
        }
        let name = core::ffi::CStr::from_ptr((*info).name)
            .to_string_lossy()
            .into_owned();
        x11::XRRFreeOutputInfo(info);
        display_id(&name)
    }
}

/// 主屏像素密度；读不到退回 `1.0`。
pub(crate) fn primary_density(display: *mut Display, root: Window) -> f32 {
    screen_snapshot(display, root)
        .displays
        .first()
        .map_or(1.0, |info| info.scale_factor)
}

/// 是否暗色：`GTK_THEME` 环境变量 → GTK 配置 → 亮色兜底。
///
/// GTK 配置在 `HOME` 下，读取经 [`SandboxFs`]（root = `HOME`）走唯一文件入口；`HOME` 读不到
/// 或配置缺失都按亮色处理，不猜。
pub(crate) fn dark_mode() -> bool {
    if let Ok(theme) = std::env::var("GTK_THEME") {
        if theme.to_ascii_lowercase().contains("dark") {
            return true;
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    if home.is_empty() {
        return false;
    }
    let Ok(fs) = SandboxFs::new(&home) else {
        return false;
    };
    for relative in [
        ".config/gtk-4.0/settings.ini",
        ".config/gtk-3.0/settings.ini",
        ".gtkrc-2.0",
    ] {
        let Ok(bytes) = fs.read(relative) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let lowered = text.to_ascii_lowercase();
        if lowered.contains("gtk-application-prefer-dark-theme=true")
            || lowered.contains("gtk-application-prefer-dark-theme=1")
        {
            return true;
        }
        for line in lowered.lines() {
            if line.starts_with("gtk-theme-name") && line.contains("dark") {
                return true;
            }
        }
    }
    false
}

/// 是否全屏：`_NET_WM_STATE` 里含 `_NET_WM_STATE_FULLSCREEN`。
pub(crate) fn is_fullscreen(display: *mut Display, window: Window, atoms: &super::Atoms) -> bool {
    if display.is_null() || window == 0 || atoms.net_wm_state == 0 {
        return false;
    }
    let mut actual_type: Atom = 0;
    let mut actual_format = 0;
    let mut count: u64 = 0;
    let mut bytes_after: u64 = 0;
    let mut data: *mut u8 = core::ptr::null_mut();
    // SAFETY: 全部出参是本地变量；返回的 data 由 XFree 释放。
    let status = unsafe {
        x11::XGetWindowProperty(
            display,
            window,
            atoms.net_wm_state,
            0,
            32,
            0,
            0,
            &mut actual_type,
            &mut actual_format,
            &mut count,
            &mut bytes_after,
            &mut data,
        )
    };
    if status != 0 || data.is_null() {
        return false;
    }
    let mut fullscreen = false;
    if actual_format == 32 {
        let values = data as *const Atom;
        for index in 0..count as usize {
            // SAFETY: 32 位格式、count 个元素。
            if unsafe { *values.add(index) } == atoms.net_wm_state_fullscreen {
                fullscreen = true;
                break;
            }
        }
    }
    // SAFETY: data 由 Xlib 分配。
    unsafe {
        x11::XFree(data.cast());
    }
    fullscreen
}

/// 采一次窗口状态。
pub(crate) fn window_state(
    display: *mut Display,
    window: Window,
    atoms: &super::Atoms,
    density: f32,
    dark: bool,
) -> WindowState {
    WindowState {
        scale_factor: density,
        dark_mode: dark,
        fullscreen: is_fullscreen(display, window, atoms),
        fold: FoldState::Unknown,
        safe_area: Insets::ZERO,
        density,
    }
}
