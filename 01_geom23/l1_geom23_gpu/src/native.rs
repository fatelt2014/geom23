// 代码风格鸿蒙化
// USD 未涉及：GPU 后端与 v3 平台层 `SurfaceLease.native` 的原生句柄桥接。
//! 是什么：把契约 `surface::SurfaceLease.native`（不透明原生指针）翻译成 GPU 内核能用的
//! 窗口句柄，并提供离屏 Vulkan 交换链所需的隐藏宿主窗口。
//! 口径：v3 平台层刻意不把 HWND / NSView / OHNativeWindow 类型漏出 crate 边界（§10），
//! 因此这里只经 `NativeSurface::as_ptr()` 接收不透明指针，不依赖平台内部结构。

use std::ffi::c_void;

use geom23_contracts::surface::SurfaceLease;

#[cfg(target_os = "windows")]
pub use crate::native_hidden::HiddenWindow;

#[cfg(not(target_os = "windows"))]
pub struct HiddenWindow;

#[cfg(not(target_os = "windows"))]
impl HiddenWindow {
    pub fn new(_w: u32, _h: u32) -> Option<Self> {
        None
    }
    pub fn handle(&self) -> isize {
        0
    }
    pub fn setSize(&self, _w: u32, _h: u32) {}
}

/// 原生窗口句柄（迁自 V2 `crate::native::NativeHandle`，入口改为 V3 `SurfaceLease`）。
#[derive(Clone, Copy, Debug)]
pub enum NativeHandle {
    /// Win32：`hwnd` 为客户区窗口句柄，`hinstance` 为进程模块句柄（可空）。
    Win32 {
        hwnd: *mut c_void,
        hinstance: *mut c_void,
    },
    /// macOS：`NSView` 指针。
    Cocoa { nsView: *mut c_void },
    /// OpenHarmony：`OHNativeWindow` 指针。
    Ohos { native_window: *mut c_void },
    /// X11：`Window` 句柄。
    X11 { window: *mut c_void },
    /// 没有可交出去的系统窗口。
    None,
}

impl NativeHandle {
    /// 从 v3 平台租约取原生句柄；空指针即 `None`。
    #[must_use]
    pub fn from_lease(lease: &SurfaceLease) -> Self {
        let ptr = lease.native.as_ptr();
        if ptr.is_null() {
            return Self::None;
        }
        #[cfg(target_os = "windows")]
        {
            Self::Win32 {
                hwnd: ptr,
                hinstance: std::ptr::null_mut(),
            }
        }
        #[cfg(target_os = "macos")]
        {
            Self::Cocoa { nsView: ptr }
        }
        #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
        {
            Self::X11 { window: ptr }
        }
        #[cfg(target_env = "ohos")]
        {
            Self::Ohos {
                native_window: ptr,
            }
        }
        #[cfg(not(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "linux"
        )))]
        {
            let _ = ptr;
            Self::None
        }
    }

    #[must_use]
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    #[must_use]
    pub const fn win32(&self) -> Option<(*mut c_void, *mut c_void)> {
        match *self {
            Self::Win32 { hwnd, hinstance } => Some((hwnd, hinstance)),
            _ => None,
        }
    }
}
