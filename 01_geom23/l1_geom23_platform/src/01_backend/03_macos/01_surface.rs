//! macOS Surface 后端：`NSView` 就是原生 Surface，`CAMetalLayer` 交给 render 建 swapchain。
//!
//! Surface 变化来源（§6）：`viewDidChangeBackingProperties`（缩放 / 换屏）、窗口尺寸变化、
//! `windowWillClose`。本文件只上报四种原始事件，代次与 `StaleGeneration` 判定在
//! [`surface_core`](crate::surface_core)。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Extent2D;
use geom23_contracts::surface::SurfaceCaps;

use crate::backend::{RawSurface, SurfaceBackend, SurfaceEvent};

use super::objc::{
    self, class, selector, send_id, send_id_id, send_rect, send_rect_rect, send_unit_bool,
    send_unit_f64, send_unit_size, NSSize, ObjcId,
};
use super::{lock, MacosState};

/// macOS Surface 后端句柄：与宿主共享同一份状态。
#[derive(Clone)]
pub struct MacosSurface {
    /// 与宿主共享的状态。
    pub(crate) state: Arc<Mutex<MacosState>>,
    /// 能力快照，见 [`probe_caps`]。
    pub(crate) caps: SurfaceCaps,
}

impl SurfaceBackend for MacosSurface {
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

/// 能力探测：Metal 真查设备（`MTLCreateSystemDefaultDevice`）；Vulkan 由 MoltenVK 提供，
/// 用 `dlopen` 看动态库在不在。
///
/// `max_texture_dim` 与 compute 光追属设备级探测，由 `geom23_render` 建好 device 后回填
/// （`00_doc/00_契约.md` §2：谁探测谁填）。
pub fn probe_caps() -> SurfaceCaps {
    let metal = metal_available();
    SurfaceCaps {
        vulkan_ohos: metal && moltenvk_present(),
        gles_version: 0,
        metal,
        max_texture_dim: 0,
        raytrace_compute: false,
    }
}

/// 系统是否有 Metal 设备。
fn metal_available() -> bool {
    #[link(name = "Metal", kind = "framework")]
    unsafe extern "C" {
        fn MTLCreateSystemDefaultDevice() -> ObjcId;
    }
    // SAFETY: 无参数查询；返回空指针表示没有可用设备。
    unsafe { !MTLCreateSystemDefaultDevice().is_null() }
}

/// MoltenVK 是否在默认搜索路径里（契约里只有 `vulkan_ohos` 这一个 Vulkan 位）。
fn moltenvk_present() -> bool {
    let probe = |name: &core::ffi::CStr| {
        // SAFETY: name 是静态 C 字符串；句柄立刻关闭。
        unsafe {
            let handle = libc::dlopen(name.as_ptr(), libc::RTLD_LAZY);
            if handle.is_null() {
                false
            } else {
                libc::dlclose(handle);
                true
            }
        }
    };
    probe(c"libvulkan.1.dylib") || probe(c"libvulkan.dylib") || probe(c"libMoltenVK.dylib")
}

/// 最小 libc 绑定（只要 `dlopen` 系列）。
mod libc {
    use core::ffi::{c_char, c_int, c_void};

    /// 惰性解析符号。
    pub const RTLD_LAZY: c_int = 0x1;

    unsafe extern "C" {
        /// 打开动态库。
        pub fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        /// 关闭动态库。
        pub fn dlclose(handle: *mut c_void) -> c_int;
    }
}

/// 客户区物理像素尺寸（`bounds` 是逻辑单位，backing 换算后为像素）。
pub(crate) fn client_extent(view: ObjcId) -> Extent2D {
    if view.is_null() {
        return Extent2D::default();
    }
    // SAFETY: view 是活着的 NSView，两个选择器都返回 NSRect。
    unsafe {
        let bounds = send_rect(view, selector(c"bounds"));
        let backing = send_rect_rect(view, selector(c"convertRectToBacking:"), bounds);
        Extent2D {
            width: backing.size.width.round().max(0.0) as u32,
            height: backing.size.height.round().max(0.0) as u32,
        }
    }
}

/// 像素密度（`backingScaleFactor`；没有窗口时按 1.0）。
pub(crate) fn view_density(view: ObjcId) -> f32 {
    if view.is_null() {
        return 1.0;
    }
    // SAFETY: view 活着；`window` 可能为空。
    unsafe {
        let window = send_id(view, selector(c"window"));
        if window.is_null() {
            1.0
        } else {
            let scale = objc::send_f64(window, selector(c"backingScaleFactor"));
            if scale > 0.0 {
                scale as f32
            } else {
                1.0
            }
        }
    }
}

/// 给视图挂上 `CAMetalLayer` 并同步缩放，返回层对象。
///
/// render 拿到这个层就够建 swapchain：`nextDrawable` / `drawableSize` 都在层上。
pub(crate) fn attach_metal_layer(view: ObjcId, density: f32) -> ObjcId {
    if view.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: 全部是标准 AppKit / QuartzCore 调用；`+[CAMetalLayer layer]` 返回自动释放对象，
    // 视图的 `layer` 属性会持有它。
    unsafe {
        let layer = objc::send_id(class(c"CAMetalLayer"), selector(c"layer"));
        send_unit_bool(view, selector(c"setWantsLayer:"), 1);
        send_id_id(view, selector(c"setLayer:"), layer);
        send_unit_f64(layer, selector(c"setContentsScale:"), f64::from(density));
        layer
    }
}

/// 尺寸 / 缩放变化后同步层的缩放与绘制区大小，返回新的尺寸与密度。
pub(crate) fn sync_layer(view: ObjcId) -> (Extent2D, f32) {
    let extent = client_extent(view);
    let density = view_density(view);
    if view.is_null() {
        return (extent, density);
    }
    // SAFETY: view 活着；层可能为空（还没挂上），此时跳过。
    unsafe {
        let layer = send_id(view, selector(c"layer"));
        if !layer.is_null() {
            send_unit_f64(layer, selector(c"setContentsScale:"), f64::from(density));
            send_unit_size(
                layer,
                selector(c"setDrawableSize:"),
                NSSize {
                    width: f64::from(extent.width),
                    height: f64::from(extent.height),
                },
            );
        }
    }
    (extent, density)
}
