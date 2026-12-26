//! 鸿蒙 Surface 后端：XComponent + NativeWindow 的 Vulkan WSI 通路。
//!
//! Surface 变化来源（`平台适配.md` §6）：`onSurfaceCreated` / `onSurfaceChanged` /
//! `onSurfaceDestroyed` 三个 XComponent 回调。本文件只上报四种原始事件
//! （[`SurfaceEvent`](crate::backend::SurfaceEvent)），代次与 `StaleGeneration` 判定在
//! [`surface_core`](crate::surface_core)。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Extent2D;
use geom23_contracts::surface::SurfaceCaps;

use crate::backend::{RawSurface, SurfaceBackend, SurfaceEvent};

use super::ndk::{self, OHNativeWindow, OH_NativeXComponent};
use super::{lock, OhosState};

/// 鸿蒙 Surface 后端句柄：与宿主共享同一份状态。
#[derive(Clone)]
pub struct OhosSurface {
    /// 与宿主共享的状态。
    pub(crate) state: Arc<Mutex<OhosState>>,
    /// 能力快照，见 [`probe_caps`]。
    pub(crate) caps: SurfaceCaps,
}

impl SurfaceBackend for OhosSurface {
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

/// 能力探测：真 `dlopen` 加载系统图形库并查入口符号。
///
/// - `vulkan_ohos`：`libvulkan.so` 里有 `vkCreateInstance`；
/// - `gles_version`：优先 `libGLESv3.so`（30），退到 `libGLESv2.so`（20）。
///
/// `max_texture_dim` 与 `raytrace_compute` 属设备级探测，由 `geom23_render` 拿到
/// `OHNativeWindow` 建好 device 后回填（`00_doc/00_契约.md` §2：谁探测谁填）。
pub fn probe_caps() -> SurfaceCaps {
    let vulkan_ohos = ndk::library_has_symbol("libvulkan.so", "vkCreateInstance");
    let gles_version = if ndk::library_has_symbol("libGLESv3.so", "glDrawArrays") {
        30
    } else if ndk::library_has_symbol("libGLESv2.so", "glDrawArrays") {
        20
    } else {
        0
    };
    SurfaceCaps {
        vulkan_ohos,
        gles_version,
        metal: false,
        max_texture_dim: 0,
        raytrace_compute: false,
    }
}

/// 取 XComponent 当前客户区尺寸（像素）；失败给零尺寸。
pub(crate) fn component_extent(
    component: *mut OH_NativeXComponent,
    window: *const core::ffi::c_void,
) -> Extent2D {
    let mut width = 0u64;
    let mut height = 0u64;
    // SAFETY: component / window 都是系统回调交下来的有效句柄，出参是本地变量。
    let status = unsafe {
        ndk::OH_NativeXComponent_GetXComponentSize(component, window, &mut width, &mut height)
    };
    if status != 0 {
        return Extent2D::default();
    }
    Extent2D {
        width: width as u32,
        height: height as u32,
    }
}

/// `onSurfaceCreated`：句柄就绪，先把 WSI 缓冲几何设成客户区尺寸，再上报 `Created`。
pub(crate) fn on_created(
    state: &Mutex<OhosState>,
    component: *mut OH_NativeXComponent,
    window: *mut core::ffi::c_void,
) {
    let extent = component_extent(component, window);
    // SAFETY: window 是刚交下来的有效 `OHNativeWindow *`。
    unsafe {
        ndk::set_buffer_geometry(window as *mut OHNativeWindow, extent.width, extent.height);
    }
    let mut guard = lock(state);
    guard.window_raw = window as usize;
    guard.extent = extent;
    let density = guard.density();
    guard
        .surface_events
        .push_back(RawSurface::created(window as usize, extent, density));
    let snapshot = guard.snapshot();
    guard.pending_state = Some(snapshot);
}

/// `onSurfaceChanged`：尺寸 / 旋转变化；缓冲几何与租约一起更新。
pub(crate) fn on_changed(
    state: &Mutex<OhosState>,
    component: *mut OH_NativeXComponent,
    window: *mut core::ffi::c_void,
) {
    let extent = component_extent(component, window);
    // SAFETY: 同上，window 此刻有效。
    unsafe {
        ndk::set_buffer_geometry(window as *mut OHNativeWindow, extent.width, extent.height);
    }
    let mut guard = lock(state);
    guard.window_raw = window as usize;
    guard.extent = extent;
    let density = guard.density();
    guard
        .surface_events
        .push_back(RawSurface::changed(extent, density));
    let snapshot = guard.snapshot();
    guard.pending_state = Some(snapshot);
}

/// `onSurfaceDestroyed`：撤销租约，等下一次 `Created`。
///
/// **不是退出**：鸿蒙切后台、折叠屏切换都会销毁 Surface，帧循环应当挂起而不是结束，
/// 所以这里不置 `quit`；真要退出由胶水调
/// [`OhosHost::request_quit`](super::OhosHost::request_quit)。
pub(crate) fn on_destroyed(state: &Mutex<OhosState>) {
    let mut guard = lock(state);
    guard.window_raw = 0;
    guard.surface_events.push_back(RawSurface::destroyed());
}
