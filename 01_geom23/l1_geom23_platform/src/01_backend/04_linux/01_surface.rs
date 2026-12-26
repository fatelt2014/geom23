//! Linux Surface 后端：X11 窗口（`Window`）就是原生 Surface，`VkSurfaceKHR` 由 render 侧用
//! `(Display*, Window)` 创建。
//!
//! Surface 变化来源：`ConfigureNotify`（文档 §6 写作 `configure` 事件）、`DestroyNotify`（§6）。
//! 本文件只上报四种原始事件，代次与 `StaleGeneration` 判定在公共层 [`surface_core`](crate::surface_core)。
//!
//! X11 没有设备丢失的概念（`Lost` 留给驱动重置类事件），这里只会产 `Created` / `Changed` / `Destroyed`。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Extent2D;
use geom23_contracts::surface::SurfaceCaps;

use crate::backend::{SurfaceBackend, SurfaceEvent};

use super::x11::{Display, Window};
use super::{lock, LinuxState, RawSurface};

/// Linux Surface 后端句柄：与宿主共享同一份窗口状态。
#[derive(Clone)]
pub struct LinuxSurface {
    /// 与宿主共享的窗口状态。
    pub(crate) state: Arc<Mutex<LinuxState>>,
    /// 能力快照，见 [`probe_caps`]。
    pub(crate) caps: SurfaceCaps,
}

impl SurfaceBackend for LinuxSurface {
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
/// GPU 侧（Vulkan / GLES 的 `max_texture_dim`、compute 光追）属于 `geom23_render`：它拿到
/// `(Display*, Window)` 后自己探测并回填，平台层不越界猜（契约 §2：`SurfaceCaps` 只是快照，
/// 谁探测谁填）。X11 本身不携带任何 GPU 事实，所以这里全零，与 Windows 同口径。
pub fn probe_caps() -> SurfaceCaps {
    SurfaceCaps {
        vulkan_ohos: false,
        gles_version: 0,
        metal: false,
        max_texture_dim: 0,
        raytrace_compute: false,
    }
}

/// 窗口客户区像素尺寸（X11 的窗口自身就是客户区）。
pub(crate) fn client_extent(display: *mut Display, window: Window) -> Extent2D {
    if display.is_null() || window == 0 {
        return Extent2D::default();
    }
    let mut root: Window = 0;
    let (mut x, mut y) = (0, 0);
    let (mut width, mut height) = (0, 0);
    let mut border = 0;
    let mut depth = 0;
    // SAFETY: display / window 有效；出参都是本地可写变量。
    let ok = unsafe {
        super::x11::XGetGeometry(
            display,
            window,
            &mut root,
            &mut x,
            &mut y,
            &mut width,
            &mut height,
            &mut border,
            &mut depth,
        )
    };
    if ok == 0 {
        return Extent2D::default();
    }
    Extent2D { width, height }
}
