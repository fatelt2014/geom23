//! Windows Surface 后端：HWND 就是原生 Surface，DXGI swapchain 由 render 侧拿到 HWND 后创建。
//!
//! Surface 变化来源：`WM_SIZE` / `WM_DPICHANGED` / `WM_DESTROY`（§6）。本文件只上报四种原始事件，
//! 代次与 `StaleGeneration` 判定在公共层 [`surface_core`](crate::surface_core)。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Extent2D;
use geom23_contracts::surface::SurfaceCaps;

use crate::backend::{SurfaceBackend, SurfaceEvent};

use super::win32::{
    DwmSetWindowAttribute, GetClientRect, GetDpiForWindow, DWMWA_USE_IMMERSIVE_DARK_MODE, HWND,
    RECT,
};
use super::{lock, RawSurface, WinState};

/// Windows Surface 后端句柄：与宿主共享同一份窗口状态。
#[derive(Clone)]
pub struct WindowsSurface {
    /// 与宿主共享的窗口状态。
    pub(crate) state: Arc<Mutex<WinState>>,
    /// 能力快照，见 [`probe_caps`]。
    pub(crate) caps: SurfaceCaps,
}

impl SurfaceBackend for WindowsSurface {
    fn poll_event(&mut self) -> Option<SurfaceEvent> {
        lock(&self.state)
            .surface_events
            .pop_front()
            .map(RawSurface::into_event)
    }

    fn caps(&self) -> SurfaceCaps {
        self.caps
    }
}

/// 平台层能确定的能力快照。
///
/// GPU 侧（Vulkan / DXGI 的 `max_texture_dim`、compute 光追）属于 `geom23_render`：它拿到 HWND 后
/// 自己探测并回填，平台层不越界猜（`00_doc/00_契约.md` §2：`SurfaceCaps` 只是快照，谁探测谁填）。
pub fn probe_caps() -> SurfaceCaps {
    SurfaceCaps {
        vulkan_ohos: false,
        gles_version: 0,
        metal: false,
        max_texture_dim: 0,
        raytrace_compute: false,
    }
}

/// 客户区物理像素尺寸（进程按每屏 DPI v2，客户区即物理像素）。
pub(crate) fn client_extent(hwnd: HWND) -> Extent2D {
    let mut rect = RECT::default();
    // SAFETY: hwnd 由本后端创建并保证存活到窗口销毁；rect 是本地可写结构。
    let ok = unsafe { GetClientRect(hwnd, &mut rect) };
    if ok == 0 {
        return Extent2D::default();
    }
    Extent2D {
        width: rect.width() as u32,
        height: rect.height() as u32,
    }
}

/// 窗口 DPI（96 为 100%）。
pub(crate) fn window_dpi(hwnd: HWND) -> u32 {
    // SAFETY: 同上，hwnd 有效。
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        96
    } else {
        dpi
    }
}

/// 缩放因子（逻辑单位 → 物理像素）。
pub(crate) fn window_scale(hwnd: HWND) -> f32 {
    window_dpi(hwnd) as f32 / 96.0
}

/// 逻辑单位 → 客户区物理像素。
pub(crate) fn vp_to_px(hwnd: HWND, vp: f64) -> i32 {
    (vp * f64::from(window_scale(hwnd))).round() as i32
}

/// 让标题栏跟随系统暗色模式（Win10 1809+；旧系统忽略返回值即可）。
pub(crate) fn apply_dark_titlebar(hwnd: HWND, dark: bool) {
    let value: i32 = i32::from(dark);
    // SAFETY: 属性号与长度都按官方常量给出；失败只返回错误码，不写坏内存。
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&value as *const i32).cast(),
            size_of::<i32>() as u32,
        );
    }
}
