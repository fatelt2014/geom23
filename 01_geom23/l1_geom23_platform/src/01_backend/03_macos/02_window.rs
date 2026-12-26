//! macOS 窗口后端：窗口状态、显示器枚举（`NSScreen`）、安全区（刘海 / 底部栏）。
//!
//! 暗色模式读 `NSUserDefaults` 的 `AppleInterfaceStyle`（`Dark` 即暗色）；缩放取窗口
//! `backingScaleFactor`；显示器物理像素走 CoreGraphics；安全区在 macOS 12+ 用
//! `safeAreaInsets`，旧系统给全零。

use std::sync::{Arc, Mutex};

use geom23_contracts::window::{DisplayId, DisplayInfo, FoldState, Insets, WindowState};

use crate::backend::WindowBackend;

use super::objc::{
    class, selector, send_bool, send_bool_sel, send_edge_insets, send_i64, send_id, send_id_id,
    send_id_u64, send_rect, send_u64, NSEdgeInsets, ObjcId,
};
use super::{lock, MacosState};

/// macOS 窗口后端句柄。
#[derive(Clone)]
pub struct MacosWindow {
    /// 与宿主共享的状态。
    pub(crate) state: Arc<Mutex<MacosState>>,
}

impl WindowBackend for MacosWindow {
    fn poll_state(&mut self) -> Option<WindowState> {
        lock(&self.state).pending_state.take()
    }

    fn poll_displays(&mut self) -> Option<Vec<DisplayInfo>> {
        lock(&self.state).pending_displays.take()
    }

    /// 安全区来自当前窗口所在屏的 `safeAreaInsets`（刘海、底部栏）；无窗口时全零。
    fn safe_area(&self) -> Insets {
        lock(&self.state).safe_area
    }
}

/// 枚举当前所有显示器：`NSScreen` 给逻辑尺寸与缩放，CoreGraphics 给物理像素。
///
/// `DisplayId` 用 `CGDirectDisplayID`（跨枚举稳定，插拔不漂移）。
pub fn enumerate_displays() -> Vec<DisplayInfo> {
    // SAFETY: 全部是标准 AppKit / CoreGraphics 查询；对象都是自动释放的。
    unsafe {
        let screens = send_id(class(c"NSScreen"), selector(c"screens"));
        if screens.is_null() {
            return Vec::new();
        }
        let count = send_u64(screens, selector(c"count"));
        let mut out = Vec::with_capacity(count as usize);
        for index in 0..count {
            let screen = send_id_u64(screens, selector(c"objectAtIndex:"), index);
            if screen.is_null() {
                continue;
            }
            let scale = super::objc::send_f64(screen, selector(c"backingScaleFactor"));
            let display = screen_display_id(screen);
            let (width, height) = super::objc::display_pixels(display);
            out.push(DisplayInfo {
                id: DisplayId(display),
                scale_factor: if scale > 0.0 { scale as f32 } else { 1.0 },
                size_px: geom23_contracts::base::Extent2D { width, height },
                // HDR 需要 `NSScreen.maximumPotentialExtendedDynamicRangeColorComponentValue`，
                // 属显示链能力，交给 render 探测后回填。
                hdr: false,
            });
        }
        out
    }
}

/// 屏 → `CGDirectDisplayID`；取不到给 0。
fn screen_display_id(screen: ObjcId) -> u32 {
    // SAFETY: screen 活着；`deviceDescription` 是不含 `NSScreenNumber` 也可能成立的字典。
    unsafe {
        let description = send_id(screen, selector(c"deviceDescription"));
        if description.is_null() {
            return 0;
        }
        let key = super::objc::nsstring("NSScreenNumber");
        let number = send_id_id(description, selector(c"objectForKey:"), key);
        if number.is_null() {
            0
        } else {
            send_u64(number, selector(c"unsignedIntValue")) as u32
        }
    }
}

/// 系统当前是否暗色模式。
pub fn dark_mode() -> bool {
    // SAFETY: 标准 NSUserDefaults 查询；`stringForKey:` 未设置时返回空指针。
    unsafe {
        let defaults = send_id(class(c"NSUserDefaults"), selector(c"standardUserDefaults"));
        if defaults.is_null() {
            return false;
        }
        let key = super::objc::nsstring("AppleInterfaceStyle");
        !send_id_id(defaults, selector(c"stringForKey:"), key).is_null()
    }
}

/// 窗口是否全屏（`NSWindowStyleMaskFullScreen`）。
pub(crate) fn is_fullscreen(window: ObjcId) -> bool {
    if window.is_null() {
        return false;
    }
    /// `NSWindowStyleMaskFullScreen`。
    const FULL_SCREEN: u64 = 1 << 14;
    // SAFETY: window 活着；`styleMask` 返回 NSUInteger。
    let style = unsafe { send_u64(window, selector(c"styleMask")) };
    style & FULL_SCREEN != 0
}

/// 窗口所在屏的安全区，逻辑单位；旧系统或取不到时全零。
pub(crate) fn safe_area_of(window: ObjcId) -> Insets {
    if window.is_null() {
        return Insets::ZERO;
    }
    // SAFETY: window 活着；`safeAreaInsets` 只在 macOS 12+ 存在，先问 `respondsToSelector:`。
    unsafe {
        let screen = send_id(window, selector(c"screen"));
        if screen.is_null() {
            return Insets::ZERO;
        }
        let probe = selector(c"safeAreaInsets");
        if send_bool_sel(screen, selector(c"respondsToSelector:"), probe) == 0 {
            return Insets::ZERO;
        }
        let NSEdgeInsets {
            top,
            left,
            bottom,
            right,
        } = send_edge_insets(screen, probe);
        Insets {
            left: left as f32,
            top: top as f32,
            right: right as f32,
            bottom: bottom as f32,
        }
    }
}

/// 把当前窗口整理成契约 `WindowState`。
pub(crate) fn window_state(window: ObjcId, view: ObjcId, dark: bool) -> WindowState {
    let density = super::surface::view_density(view);
    WindowState {
        scale_factor: density,
        dark_mode: dark,
        fullscreen: is_fullscreen(window),
        // 桌面无折叠形态。
        fold: FoldState::Unknown,
        safe_area: safe_area_of(window),
        density,
    }
}

/// 窗口层级（`[window level]`，诊断面板显示用）。
pub(crate) fn window_level(window: ObjcId) -> i64 {
    if window.is_null() {
        return 0;
    }
    // SAFETY: window 活着。
    unsafe { send_i64(window, selector(c"level")) }
}

/// 视图是否处于活跃窗口（`[view.window isKeyWindow]`）。
pub(crate) fn is_key_window(window: ObjcId) -> bool {
    if window.is_null() {
        return false;
    }
    // SAFETY: window 活着；`isKeyWindow` 返回 BOOL。
    unsafe { send_bool(window, selector(c"isKeyWindow")) != 0 }
}

/// 当前窗口的标题（诊断面板显示用）。
pub(crate) fn window_title(window: ObjcId) -> String {
    if window.is_null() {
        return String::new();
    }
    // SAFETY: window 活着；`title` 返回自动释放的 NSString。
    unsafe { super::objc::nsstring_to_rust(send_id(window, selector(c"title"))) }
}

/// 屏幕逻辑矩形（诊断面板显示用）。
pub(crate) fn screen_frame(window: ObjcId) -> super::objc::NSRect {
    if window.is_null() {
        return super::objc::NSRect::default();
    }
    // SAFETY: window 活着；`screen` 可能为空，`frame` 在空对象上不调用。
    unsafe {
        let screen = send_id(window, selector(c"screen"));
        if screen.is_null() {
            super::objc::NSRect::default()
        } else {
            send_rect(screen, selector(c"frame"))
        }
    }
}
