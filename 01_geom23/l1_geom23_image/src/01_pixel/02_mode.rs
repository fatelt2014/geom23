//! 文档模式与位深（`图像.md` §5.2）。
//!
//! 模式对齐 Photoshop 的「图像 → 模式」；位深是**量化网格**而不是存储宽度，
//! 存储恒为 `f32`（`BitDepth::F32` 只是不量化）。

use crate::layout::ChannelLayout;

/// 文档颜色模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorMode {
    /// 一位黑白（按 `Grayscale` 布局存，值只会是 0 或 1）。
    Bitmap,
    /// 灰度。
    Grayscale,
    /// RGB。
    Rgb,
    /// CMYK（Adobe 印刷口径）。
    Cmyk,
    /// CIELab，D50。
    Lab,
}

impl ColorMode {
    /// 该模式配 `alpha` 时使用的通道布局。
    pub const fn layout(self, alpha: bool) -> ChannelLayout {
        match (self, alpha) {
            (Self::Bitmap | Self::Grayscale, false) => ChannelLayout::Gray,
            (Self::Bitmap | Self::Grayscale, true) => ChannelLayout::GrayAlpha,
            (Self::Rgb, false) => ChannelLayout::Rgb,
            (Self::Rgb, true) => ChannelLayout::Rgba,
            (Self::Cmyk, false) => ChannelLayout::Cmyk,
            (Self::Cmyk, true) => ChannelLayout::Cmyka,
            (Self::Lab, false) => ChannelLayout::Lab,
            (Self::Lab, true) => ChannelLayout::LabAlpha,
        }
    }

    /// 颜色通道数（不含 alpha）。
    pub const fn color_channels(self) -> u8 {
        match self {
            Self::Bitmap | Self::Grayscale => 1,
            Self::Rgb | Self::Lab => 3,
            Self::Cmyk => 4,
        }
    }

    /// 本期是否已接通像素运算。五种模式（含 `Lab`，走 [`crate::lab`] 的 D50 互换）都已接通，
    /// 保留这个谓词是给调用方「按模式分流」用的稳定入口。
    pub const fn is_wired(self) -> bool {
        true
    }
}

/// 每个颜色通道的量化位深。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BitDepth {
    /// 8 位整数网格（255）。
    U8,
    /// 16 位整数网格（65535）。
    U16,
    /// 32 位浮点，不量化、允许越界。
    F32,
}

impl BitDepth {
    /// 每通道字节数。
    pub const fn bytes(self) -> u8 {
        match self {
            Self::U8 => 1,
            Self::U16 => 2,
            Self::F32 => 4,
        }
    }

    /// 是否浮点（不量化）。
    pub const fn is_float(self) -> bool {
        matches!(self, Self::F32)
    }

    /// 量化上限：`U8` → 255、`U16` → 65535、`F32` → 1.0。
    pub const fn quant_max(self) -> f32 {
        match self {
            Self::U8 => 255.0,
            Self::U16 => 65_535.0,
            Self::F32 => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_follows_alpha() {
        assert_eq!(ColorMode::Rgb.layout(false), ChannelLayout::Rgb);
        assert_eq!(ColorMode::Rgb.layout(true), ChannelLayout::Rgba);
        assert_eq!(ColorMode::Bitmap.layout(false), ChannelLayout::Gray);
        assert_eq!(ColorMode::Lab.layout(true), ChannelLayout::LabAlpha);
    }

    #[test]
    fn depth_bytes_and_quant_max() {
        assert_eq!(BitDepth::U8.bytes(), 1);
        assert_eq!(BitDepth::U16.bytes(), 2);
        assert_eq!(BitDepth::F32.bytes(), 4);
        assert_eq!(BitDepth::U8.quant_max(), 255.0);
        assert_eq!(BitDepth::U16.quant_max(), 65_535.0);
        assert!(BitDepth::F32.is_float());
    }
}
