//! 图像比对契约（Provisional）。
//!
//! 架构原则「CPU 基线可测试、三端一致靠快照」的交换点：`soft` 出确定性基准，
//! Vulkan / Metal / GLES 出同帧结果，比对只认这里的摘要与容差，测试代码不各写一套。
//!
//! 口径：比较在线性空间做（§2.3），alpha 非预乘；摘要算法由实现方定，
//! 但一族后端必须用同一实现，否则摘要不可比。

use crate::pixel::PixelBufferHandle;

/// 图像摘要：同一帧、同一摘要实现下的稳定指纹。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageDigest(pub u64);

/// 比对容差。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffTolerance {
    /// 单通道最大绝对误差，0..=1。
    pub max_channel_error: f32,
    /// 允许超差的像素占比，0..=1；GPU 与 CPU 基线常用 0.001。
    pub allowed_fraction: f32,
}

impl Default for DiffTolerance {
    fn default() -> Self {
        Self {
            max_channel_error: 1.0 / 255.0,
            allowed_fraction: 0.0,
        }
    }
}

/// 比对结果。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffReport {
    /// 是否在容差内。
    pub passed: bool,
    /// 超差像素数。
    pub differing_pixels: u64,
    /// 参与比较的像素数。
    pub total_pixels: u64,
    /// 最大单通道误差。
    pub max_error: f32,
    /// 超差像素的包围盒 `(min_x, min_y, max_x, max_y)`，便于定位；无超差为 `None`。
    pub bounds: Option<(u32, u32, u32, u32)>,
}

/// 图像摘要与比对。
pub trait ImageDiffer {
    /// 对一张像素缓冲求摘要。
    fn digest(&self, image: PixelBufferHandle) -> ImageDigest;

    /// 逐像素比对两张图；尺寸不同直接 `false` 并在报告中给出全量像素。
    fn diff(
        &self,
        reference: PixelBufferHandle,
        candidate: PixelBufferHandle,
        tolerance: &DiffTolerance,
    ) -> DiffReport;
}
