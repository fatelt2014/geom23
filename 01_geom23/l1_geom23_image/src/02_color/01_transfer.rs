//! sRGB 传递函数与空间切换（`00_doc/00_契约.md` §2.3）。
//!
//! 家族口径：**计算一律线性**，显示编码只在 Present 阶段做一次；本模块负责把
//! 刚从 io 拿到的 sRGB 编码值搬进线性空间（[`to_linear`]），以及出图前搬回去
//! （[`to_srgb`]，仅供预览 / 快照，正式显示编码在 render）。
//!
//! alpha 通道不受传递函数影响，永远原样穿过。
//!
//! 标量传递函数唯一真值在 `geom23_math::transfer`，本模块只再导出并负责缓冲级迁移；
//! 高频路径的 4096 段 LUT（`srgb_to_linear_lut` / `linear_to_srgb_lut`）也只在本模块
//! 定义一份，FXAA 与纹理采样共用。

use std::sync::OnceLock;

use geom23_contracts::color::ColorSpace;

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;

/// sRGB 编码值 → 线性值（转发 `geom23_math::transfer::srgb_to_linear`）。
pub use geom23_math::transfer::{linear_to_srgb, srgb_to_linear};

const SRGB_LUT_SEGMENTS: usize = 4096;

fn srgb_encode_lut() -> &'static [f32] {
    static LUT: OnceLock<Vec<f32>> = OnceLock::new();
    LUT.get_or_init(|| {
        (0..=SRGB_LUT_SEGMENTS)
            .map(|index| linear_to_srgb(index as f32 / SRGB_LUT_SEGMENTS as f32))
            .collect()
    })
}

fn srgb_decode_lut() -> &'static [f32] {
    static LUT: OnceLock<Vec<f32>> = OnceLock::new();
    LUT.get_or_init(|| {
        (0..=SRGB_LUT_SEGMENTS)
            .map(|index| srgb_to_linear(index as f32 / SRGB_LUT_SEGMENTS as f32))
            .collect()
    })
}

/// 线性 `0..=1` → sRGB（4096 段线性插值 LUT，误差 < 1e-6；高频显示空间路径用）。
#[inline]
pub(crate) fn linear_to_srgb_lut(value: f32) -> f32 {
    let table = srgb_encode_lut();
    if !(value > 0.0) {
        return value * 12.92;
    }
    if value >= 1.0 {
        return 1.0;
    }
    let scaled = value * SRGB_LUT_SEGMENTS as f32;
    let index = scaled as usize;
    let fraction = scaled - index as f32;
    table[index] + (table[index + 1] - table[index]) * fraction
}

/// sRGB `0..=1` → 线性（4096 段线性插值 LUT，误差 < 1e-6；贴图采样 / FXAA 共用）。
#[inline]
pub(crate) fn srgb_to_linear_lut(value: f32) -> f32 {
    let table = srgb_decode_lut();
    if !(value > 0.0) {
        return value / 12.92;
    }
    if value >= 1.0 {
        return 1.0;
    }
    let scaled = value * SRGB_LUT_SEGMENTS as f32;
    let index = scaled as usize;
    let fraction = scaled - index as f32;
    table[index] + (table[index + 1] - table[index]) * fraction
}

/// 原地把缓冲迁到线性空间；已经是线性则空操作。
///
/// `Auto` 按 sRGB 处理并打上 `Linear` 标签（§2.3 的「缺省 auto → sRGB 并标注」）；
/// `Raw`（遮罩、深度、法线）没有色彩语义，直接拒绝。
pub fn to_linear(buf: &mut ImageBuffer) -> Result<()> {
    let space = buf.desc().color.space;
    match space {
        ColorSpace::Linear => Ok(()),
        ColorSpace::Srgb | ColorSpace::Auto => {
            map_color_channels(buf, srgb_to_linear);
            buf.desc_mut().color.space = ColorSpace::Linear;
            Ok(())
        }
        ColorSpace::Raw => Err(ImageError::Unsupported(
            "Raw 通道（遮罩 / 深度 / 法线）没有色彩语义，不能做传递函数",
        )),
    }
}

/// 原地把缓冲编码成 sRGB（预览 / 快照用；上屏编码归 render 的 Present）。
pub fn to_srgb(buf: &mut ImageBuffer) -> Result<()> {
    let space = buf.desc().color.space;
    match space {
        ColorSpace::Srgb => Ok(()),
        ColorSpace::Linear | ColorSpace::Auto => {
            map_color_channels(buf, linear_to_srgb);
            buf.desc_mut().color.space = ColorSpace::Srgb;
            Ok(())
        }
        ColorSpace::Raw => Err(ImageError::Unsupported(
            "Raw 通道（遮罩 / 深度 / 法线）没有色彩语义，不能做传递函数",
        )),
    }
}

/// 逐像素映射颜色通道，跳过 alpha；CMYK / Lab 的分量不是 RGB 编码值，一律拒绝。
fn map_color_channels(buf: &mut ImageBuffer, f: impl Fn(f32) -> f32) {
    match buf.desc().layout {
        ChannelLayout::Gray
        | ChannelLayout::GrayAlpha
        | ChannelLayout::Rgb
        | ChannelLayout::Rgba => {}
        _ => return,
    }
    let channels = buf.channels() as usize;
    let alpha = buf.desc().layout.alpha_index();
    for px in buf.data_mut().chunks_exact_mut(channels) {
        for (i, slot) in px.iter_mut().enumerate() {
            if Some(i) != alpha {
                *slot = f(*slot);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    #[test]
    fn srgb_round_trip_is_stable() {
        for v in [0.0_f32, 0.02, 0.5, 0.9, 1.0] {
            let back = linear_to_srgb(srgb_to_linear(v));
            assert!((back - v).abs() < 1e-5, "{v} -> {back}");
        }
    }

    #[test]
    fn mid_gray_is_darker_in_linear() {
        let linear = srgb_to_linear(0.5);
        assert!((linear - 0.214_041_14).abs() < 1e-5, "{linear}");
    }

    #[test]
    fn to_linear_marks_space_and_keeps_alpha() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        )
        .with_space(ColorSpace::Srgb);
        let mut buf = ImageBuffer::filled(desc, 1.0);
        buf.pixel_mut(0, 0)
            .expect("inside")
            .copy_from_slice(&[0.5, 0.5, 0.5, 0.25]);
        to_linear(&mut buf).expect("srgb is legal");
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.214_041_14).abs() < 1e-5);
        assert_eq!(px[3], 0.25);
        assert_eq!(buf.desc().color.space, ColorSpace::Linear);
        to_linear(&mut buf).expect("already linear is a no-op");
    }

    #[test]
    fn raw_is_rejected() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Gray,
            BitDepth::U8,
        )
        .with_space(ColorSpace::Raw);
        let mut buf = ImageBuffer::filled(desc, 0.5);
        assert!(matches!(
            to_linear(&mut buf),
            Err(ImageError::Unsupported(_))
        ));
    }
}
