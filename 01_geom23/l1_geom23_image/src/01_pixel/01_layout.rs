//! 通道布局（`图像.md` §5.1）。
//!
//! 组件顺序就是内存顺序，不做「按通道平面存」的变体：一块缓冲永远交错存放。

use crate::mode::ColorMode;

/// 一块像素的通道排布。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelLayout {
    /// 单通道灰度。
    Gray,
    /// 灰度 + alpha。
    GrayAlpha,
    /// `R G B`。
    Rgb,
    /// `R G B A`。
    Rgba,
    /// `C M Y K`。
    Cmyk,
    /// `C M Y K A`。
    Cmyka,
    /// `L a b`（D50，ICC PCS 口径）。
    Lab,
    /// `L a b A`。
    LabAlpha,
}

impl ChannelLayout {
    /// 通道总数（含 alpha）。
    pub const fn channels(self) -> u8 {
        match self {
            Self::Gray => 1,
            Self::GrayAlpha => 2,
            Self::Lab => 3,
            Self::Rgb => 3,
            Self::Rgba | Self::Cmyk | Self::LabAlpha => 4,
            Self::Cmyka => 5,
        }
    }

    /// 颜色通道数（不含 alpha）。
    pub const fn color_channels(self) -> u8 {
        match self {
            Self::Gray | Self::GrayAlpha => 1,
            Self::Rgb | Self::Rgba => 3,
            Self::Cmyk | Self::Cmyka => 4,
            Self::Lab | Self::LabAlpha => 3,
        }
    }

    /// alpha 所在下标；无 alpha 返回 `None`。
    pub const fn alpha_index(self) -> Option<usize> {
        match self {
            Self::GrayAlpha => Some(1),
            Self::Rgba | Self::Cmyka | Self::LabAlpha => Some(3),
            Self::Gray | Self::Rgb | Self::Cmyk | Self::Lab => None,
        }
    }

    /// 是否带 alpha 通道。
    pub const fn has_alpha(self) -> bool {
        self.alpha_index().is_some()
    }

    /// 对应文档模式；`Bitmap` 按灰度存，所以 `Gray` 归到 `Grayscale`。
    pub const fn mode(self) -> ColorMode {
        match self {
            Self::Gray | Self::GrayAlpha => ColorMode::Grayscale,
            Self::Rgb | Self::Rgba => ColorMode::Rgb,
            Self::Cmyk | Self::Cmyka => ColorMode::Cmyk,
            Self::Lab | Self::LabAlpha => ColorMode::Lab,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_counts_match_layout() {
        assert_eq!(ChannelLayout::Gray.channels(), 1);
        assert_eq!(ChannelLayout::Rgba.channels(), 4);
        assert_eq!(ChannelLayout::Cmyka.channels(), 5);
        assert_eq!(ChannelLayout::Rgba.alpha_index(), Some(3));
        assert_eq!(ChannelLayout::Cmyk.alpha_index(), None);
        assert!(ChannelLayout::LabAlpha.has_alpha());
        assert!(!ChannelLayout::Lab.has_alpha());
    }

    /// `Lab` 是三颜色通道 + 可选 alpha，`channels()` 不能算成 3。
    #[test]
    fn lab_has_three_color_channels() {
        assert_eq!(ChannelLayout::Lab.channels(), 3);
        assert_eq!(ChannelLayout::Lab.color_channels(), 3);
        assert_eq!(ChannelLayout::LabAlpha.channels(), 4);
        assert_eq!(ChannelLayout::Cmyk.channels(), 4);
        assert_eq!(ChannelLayout::Rgba.color_channels(), 3);
    }

    /// 带 alpha 的布局，alpha 下标必须落在 `channels()` 之内（`LabAlpha` 曾是 4，越界）。
    #[test]
    fn alpha_index_is_within_channels() {
        for layout in [
            ChannelLayout::Gray,
            ChannelLayout::GrayAlpha,
            ChannelLayout::Rgb,
            ChannelLayout::Rgba,
            ChannelLayout::Cmyk,
            ChannelLayout::Cmyka,
            ChannelLayout::Lab,
            ChannelLayout::LabAlpha,
        ] {
            if let Some(index) = layout.alpha_index() {
                assert!(
                    index < layout.channels() as usize,
                    "{layout:?} 的 alpha 下标 {index} 越界"
                );
            }
        }
    }
}
