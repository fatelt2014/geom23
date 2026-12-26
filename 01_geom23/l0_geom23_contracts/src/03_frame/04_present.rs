//! 上屏契约（Stable）。
//!
//! `StageKind::Present` 的唯一承载方：把合成好的像素交给 Surface，并按 §2.3
//! 在这里做**唯一一次**显示编码（linear → sRGB）。
//!
//! 规则：提交前校验代次，不一致返回 [`crate::error::ContractError::StaleGeneration`]；
//! `Suboptimal` 表示交换链尺寸/格式已不匹配，调用方下一帧必须 `reconfigure`。

use crate::base::Extent2D;
use crate::error::Result;
use crate::pixel::PixelBufferHandle;
use crate::surface::{SurfaceCaps, SurfaceLease};

/// 呈现模式，语义对齐 Vulkan `VkPresentModeKHR` 的通用三档。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresentMode {
    /// 垂直同步，队满即阻塞（默认）。
    #[default]
    Fifo,
    /// 垂直同步但允许丢旧帧，输入延迟最低的「不撕裂」档。
    Mailbox,
    /// 不等待垂直同步，可能撕裂。
    Immediate,
}

/// 一次上屏的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentOutcome {
    /// 已上屏。
    Presented,
    /// 上屏了但交换链已次优，必须重建。
    Suboptimal,
    /// 未上屏（Surface 失效或不可见），不算错误。
    Skipped,
}

/// 上屏器。
pub trait Presenter {
    /// 把 `image` 呈现到租约对应的 Surface。
    ///
    /// `lease.generation` 必须等于当前代次，否则 `StaleGeneration`。
    fn present(&mut self, lease: &SurfaceLease, image: PixelBufferHandle)
        -> Result<PresentOutcome>;

    /// 重建交换链（尺寸、能力、呈现模式变化时调用）。
    fn reconfigure(
        &mut self,
        caps: &SurfaceCaps,
        extent: Extent2D,
        mode: PresentMode,
    ) -> Result<()>;

    /// 当前呈现模式。
    fn mode(&self) -> PresentMode;

    /// 当前交换链里的图像数，供 kernel 决定最多能连发几帧。
    fn images_in_flight(&self) -> u32;
}
