//! Surface 租约状态机（公共层，`平台适配.md` §7）。
//!
//! 后端只上报 `Created / Changed / Destroyed / Lost` 四种原始事件；
//! **代次递增、租约撤销、`StaleGeneration` 判定全部在这里**，四平台共用一套行为。
//!
//! ```text
//! Created   → 发租约 gen=N
//! Changed   → 撤销旧租约 → gen+=1 → 发新租约（extent / dpi 更新）
//! Destroyed → 撤销租约 → acquire 返回空指针租约，等待重建
//! Lost      → 设备丢失，按 Changed 处理
//! ```

use core::ffi::c_void;
use core::num::NonZeroU64;

use geom23_contracts::base::Extent2D;
use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::surface::{
    Generation, NativeSurface, SurfaceCaps, SurfaceLease, SurfaceProvider,
};

use crate::backend::SurfaceEvent;

/// 状态机的阶段视图，给诊断与调试用。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfacePhase {
    /// 尚未拿到原生 Surface。
    #[default]
    Vacant,
    /// 有租约，可以提交。
    Leased,
    /// 已销毁或丢失，等待重建；`acquire` 期间返回空指针租约。
    Suspended,
}

/// 公共层唯一的 Surface 状态机，四平台共用。
#[derive(Clone, Copy, Debug)]
pub struct SurfaceCore {
    /// 当前阶段。
    pub phase: SurfacePhase,
    /// 当前代次；提交前必须与租约里的代次比对。
    pub generation: Generation,
    /// 当前绘制区尺寸（像素）。
    pub extent: Extent2D,
    /// 当前像素密度。
    pub dpi: f32,
    /// 能力缓存，`Created` 时由后端写入。
    pub caps: SurfaceCaps,
    /// 原生 Surface；`Vacant` / `Suspended` 时为空指针。
    pub native: NativeSurface,
}

impl Default for SurfaceCore {
    fn default() -> Self {
        Self::new()
    }
}

impl SurfaceCore {
    /// 新建：`Vacant`、代次为 [`Generation::FIRST`]、零尺寸。
    pub fn new() -> Self {
        Self {
            phase: SurfacePhase::Vacant,
            generation: Generation::FIRST,
            extent: Extent2D::default(),
            dpi: 1.0,
            caps: SurfaceCaps::default(),
            native: NativeSurface::from_ptr(core::ptr::null_mut::<c_void>()),
        }
    }

    /// 吃进一条后端原始事件，推进状态机。
    pub fn on_event(&mut self, event: SurfaceEvent) {
        match event {
            SurfaceEvent::Created {
                native,
                extent,
                dpi,
            } => {
                self.native = native;
                self.extent = extent;
                self.dpi = dpi;
                self.phase = SurfacePhase::Leased;
                self.bump();
            }
            SurfaceEvent::Changed { extent, dpi } => {
                self.extent = extent;
                self.dpi = dpi;
                self.bump();
            }
            SurfaceEvent::Destroyed => {
                self.native = NativeSurface::from_ptr(core::ptr::null_mut::<c_void>());
                self.phase = SurfacePhase::Suspended;
                self.bump();
            }
            SurfaceEvent::Lost => {
                // 设备丢失：句柄失效但尺寸仍有意义，按 Changed 处理（§7）。
                self.bump();
                if self.phase == SurfacePhase::Leased {
                    self.native = NativeSurface::from_ptr(core::ptr::null_mut::<c_void>());
                    self.phase = SurfacePhase::Suspended;
                }
            }
        }
    }

    /// 代次自增；`NonZeroU64` 不会溢出到 0。
    fn bump(&mut self) {
        let next = self.generation.get().get().saturating_add(1);
        self.generation = Generation::new(NonZeroU64::new(next).unwrap_or(NonZeroU64::MIN));
    }

    /// 撤销租约：渲染侧提交前失败路径用。
    pub fn revoke(&mut self) {
        self.native = NativeSurface::from_ptr(core::ptr::null_mut::<c_void>());
        self.phase = SurfacePhase::Suspended;
        self.bump();
    }

    /// 提交前校验代次：不一致一律 [`ContractError::StaleGeneration`]。
    pub fn verify(&self, generation: Generation) -> Result<()> {
        if self.phase == SurfacePhase::Leased && generation == self.generation {
            Ok(())
        } else {
            Err(ContractError::StaleGeneration)
        }
    }

    /// 是否可提交（有租约且句柄非空）。
    pub fn is_ready(&self) -> bool {
        self.phase == SurfacePhase::Leased && !self.native.is_null()
    }
}

impl SurfaceProvider for SurfaceCore {
    /// 失效期间返回空指针租约，不阻塞（§5 `surface` 契约）。
    fn acquire(&self) -> SurfaceLease {
        SurfaceLease {
            generation: self.generation,
            native: self.native,
            caps: self.caps,
            extent: self.extent,
            dpi: self.dpi,
        }
    }

    fn current_generation(&self) -> Generation {
        self.generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn created() -> SurfaceEvent {
        // 测试只需要一个非空句柄，不真的解引用。
        let handle = core::ptr::NonNull::<c_void>::dangling().as_ptr();
        SurfaceEvent::Created {
            native: NativeSurface::from_ptr(handle),
            extent: Extent2D {
                width: 800,
                height: 600,
            },
            dpi: 2.0,
        }
    }

    #[test]
    fn created_issues_lease() {
        let mut core = SurfaceCore::new();
        let first = core.current_generation();
        core.on_event(created());
        assert!(core.is_ready());
        assert!(core.current_generation() > first);
        assert_eq!(core.acquire().extent.width, 800);
    }

    #[test]
    fn changed_bumps_generation_and_rejects_old_lease() {
        let mut core = SurfaceCore::new();
        core.on_event(created());
        let old = core.acquire();
        core.on_event(SurfaceEvent::Changed {
            extent: Extent2D {
                width: 1024,
                height: 768,
            },
            dpi: 1.0,
        });
        assert!(matches!(
            core.verify(old.generation),
            Err(ContractError::StaleGeneration)
        ));
        assert!(core.verify(core.current_generation()).is_ok());
    }

    #[test]
    fn destroyed_suspends_without_blocking() {
        let mut core = SurfaceCore::new();
        core.on_event(created());
        core.on_event(SurfaceEvent::Destroyed);
        assert_eq!(core.phase, SurfacePhase::Suspended);
        assert!(core.acquire().native.is_null());
        assert!(core.verify(core.current_generation()).is_err());
    }
}
