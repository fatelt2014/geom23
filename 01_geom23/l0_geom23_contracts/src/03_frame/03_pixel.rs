//! 像素缓冲契约（Stable）。
//!
//! 只有描述与句柄：真正的内存在 image / render 侧，契约层不碰裸指针。

use crate::base::Extent2D;
use crate::color::PixelColor;

/// 像素缓冲描述。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelBufferDesc {
    /// 尺寸，像素。
    pub size: Extent2D,
    /// 通道数。
    pub channels: u8,
    /// 每通道位数。
    pub bit_depth: u8,
    /// 色彩描述。
    pub color: PixelColor,
    /// 行跨度，字节；0 表示紧排。
    pub stride: u32,
}

/// 像素缓冲句柄，由实现方分配，跨 crate 只传递与比较。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PixelBufferHandle(pub u64);
