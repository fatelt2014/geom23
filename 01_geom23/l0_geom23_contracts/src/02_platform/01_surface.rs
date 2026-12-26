//! Surface 契约（Stable）：为鸿蒙 Surface 失效重建而生。
//!
//! 规则（§5）：租约带代次，**提交前必须校验代次**；代次不一致返回
//! [`crate::error::ContractError::StaleGeneration`]，不得把旧代次提交到新 Surface。

use core::ffi::c_void;
use core::num::NonZeroU64;

use crate::base::Extent2D;

/// Surface 代次，非零且单调递增。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Generation(NonZeroU64);

impl Generation {
    /// 首个代次。
    pub const FIRST: Self = Self(NonZeroU64::MIN);

    /// 由非零值构造。
    pub const fn new(value: NonZeroU64) -> Self {
        Self(value)
    }

    /// 取出数值。
    pub const fn get(self) -> NonZeroU64 {
        self.0
    }
}

/// 平台原生 Surface 指针的不透明包装。
///
/// 只在渲染提交这一层出现；契约层不解释其内容，也不做任何类型转换。
/// 该类型不是 `Send`/`Sync`，跨线程只允许传代次与尺寸。
#[derive(Clone, Copy, Debug)]
pub struct NativeSurface(*mut c_void);

impl NativeSurface {
    /// 由平台侧指针构造（空指针表示尚未就绪）。
    pub const fn from_ptr(ptr: *mut c_void) -> Self {
        Self(ptr)
    }

    /// 取回平台指针。
    pub const fn as_ptr(self) -> *mut c_void {
        self.0
    }

    /// 是否为空。
    pub const fn is_null(self) -> bool {
        self.0.is_null()
    }
}

/// 后端能力快照。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceCaps {
    /// 是否有鸿蒙 Vulkan 通路。
    pub vulkan_ohos: bool,
    /// GLES 版本编码：主版本 × 10 + 次版本，0 表示不可用。
    pub gles_version: u16,
    /// 是否有 Metal 通路。
    pub metal: bool,
    /// 单边最大纹理尺寸。
    pub max_texture_dim: u32,
    /// compute 光追是否可用。
    pub raytrace_compute: bool,
}

/// 一次 Surface 租约。
#[derive(Clone, Copy, Debug)]
pub struct SurfaceLease {
    /// 代次，提交前必须与 [`SurfaceProvider::current_generation`] 比对。
    pub generation: Generation,
    /// 平台原生 Surface。
    pub native: NativeSurface,
    /// 能力快照。
    pub caps: SurfaceCaps,
    /// 当前绘制区尺寸（像素）。
    pub extent: Extent2D,
    /// 像素密度。
    pub dpi: f32,
}

impl SurfaceLease {
    /// 逻辑画幅：客户区物理像素 ÷ 像素密度（四舍五入，至少 1×1）。
    ///
    /// 画面按逻辑画幅合成、上屏时拉伸到物理客户区；高分屏（DPR=2）像素数省 4 倍。
    #[must_use]
    pub fn logical_extent(&self) -> Extent2D {
        let density = f64::from(self.dpi).max(1e-3);
        let width = ((f64::from(self.extent.width.max(1)) / density).round() as u32).max(1);
        let height = ((f64::from(self.extent.height.max(1)) / density).round() as u32).max(1);
        Extent2D { width, height }
    }
}

/// Surface 提供方。
pub trait SurfaceProvider {
    /// 取当前租约；失效期间返回空指针租约，不阻塞。
    fn acquire(&self) -> SurfaceLease;

    /// 当前代次，用于提交前校验。
    fn current_generation(&self) -> Generation;
}

/// 可跨线程传的租约快照：只有代次与尺寸，不含原生指针。
///
/// 用途：要投池的工作体拿它比对「我算的这帧是不是还投得出去」——代次变了或尺寸变了
/// 就作废，不必碰 [`NativeSurface`]（它留在渲染线程、不是 `Send`）。
///
/// 与 `02 安全性保障` 的第「平台原生句柄只允许 `NativeSurface` 这一个不透明包装」一致：
/// 本类型不持任何句柄，`Send + Sync` 是安全的。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceTicket {
    /// 代次。
    pub generation: Generation,
    /// 绘制区尺寸（像素）。
    pub extent: Extent2D,
}

impl SurfaceTicket {
    /// 由租约取快照（丢弃指针，只留代次与尺寸）。
    pub const fn of(lease: &SurfaceLease) -> Self {
        Self {
            generation: lease.generation,
            extent: lease.extent,
        }
    }

    /// 与另一份快照是否同一代且同尺寸。
    ///
    /// 提交前用它校验：任何一项不同都视为过期，不得投出。
    pub const fn matches(&self, other: &Self) -> bool {
        self.generation.get().get() == other.generation.get().get()
            && self.extent.width == other.extent.width
            && self.extent.height == other.extent.height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::num::NonZeroU64;

    fn lease(gen: u64, width: u32, height: u32) -> SurfaceLease {
        SurfaceLease {
            generation: Generation::new(NonZeroU64::new(gen).unwrap()),
            native: NativeSurface::from_ptr(core::ptr::null_mut()),
            caps: SurfaceCaps::default(),
            extent: Extent2D { width, height },
            dpi: 1.0,
        }
    }

    #[test]
    fn ticket_drops_the_pointer_and_keeps_generation_and_extent() {
        let ticket = SurfaceTicket::of(&lease(7, 1280, 720));
        assert_eq!(ticket.generation.get().get(), 7);
        assert_eq!(ticket.extent.width, 1280);
        assert_eq!(ticket.extent.height, 720);
        // 结构体里没有指针字段，故本类型可 Send + Sync。
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SurfaceTicket>();
    }

    #[test]
    fn stale_generation_or_resized_extent_do_not_match() {
        let base = SurfaceTicket::of(&lease(3, 800, 600));
        assert!(base.matches(&SurfaceTicket::of(&lease(3, 800, 600))));
        assert!(!base.matches(&SurfaceTicket::of(&lease(4, 800, 600))));
        assert!(!base.matches(&SurfaceTicket::of(&lease(3, 801, 600))));
        assert!(!base.matches(&SurfaceTicket::of(&lease(3, 800, 601))));
    }
}
