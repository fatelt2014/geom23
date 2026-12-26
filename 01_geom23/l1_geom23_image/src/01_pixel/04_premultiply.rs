//! 预乘与反预乘（`图像.md` §5.2：文档 alpha 非预乘，GPU 纹理内部可预乘）。
//!
//! - `Gray / GrayAlpha / Rgb / Rgba`：直接 `C *= A`；
//! - `Lab / LabAlpha`：`L` 不动，只把色度分量朝中性点收缩
//!   （`a' = 0.5 + (a - 0.5) · A`，`b` 同理）。预乘的本意是「alpha = 0 时颜色不带能量」，
//!   而 Lab 的亮度与色度分离，硬乘 `L` 会把黑色图变成 `L = 0` 的「绝对黑」而不是「无颜色」；
//!   这条口径已记进协作看板等 icc 复核；
//! - `Cmyk / Cmyka`：印刷没有统一的 alpha 语义（`0` 是「无墨」而不是「无颜色」），
//!   显式 [`ImageError::Unsupported`]，要预乘请先 `convert_mode` 到 `Rgb`。

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;

/// Lab 色度的中性点（存储口径 `(a + 128) / 255`）。
const LAB_NEUTRAL: f32 = crate::lab::LAB_NEUTRAL;

/// 原地预乘：`C *= A`，alpha 通道不动。
///
/// 无 alpha 的布局是空操作（幂等）；已经预乘过的缓冲重复调用会重复相乘，
/// 所以先看 `desc().color.premultiplied`。
pub fn premultiply(buf: &mut ImageBuffer) -> Result<()> {
    let (layout, channels) = guard(buf.desc().layout)?;
    let alpha_index = layout.alpha_index();
    let mut desc_color = buf.desc().color;
    let lab = matches!(layout, ChannelLayout::Lab | ChannelLayout::LabAlpha);

    if let Some(alpha_index) = alpha_index {
        for px in buf.data_mut().chunks_exact_mut(channels) {
            let a = px[alpha_index];
            for (i, slot) in px.iter_mut().enumerate() {
                if i == alpha_index {
                    continue;
                }
                *slot = if lab && i > 0 {
                    LAB_NEUTRAL + (*slot - LAB_NEUTRAL) * a
                } else if lab {
                    *slot
                } else {
                    *slot * a
                };
            }
        }
    }

    desc_color.premultiplied = true;
    buf.desc_mut().color = desc_color;
    Ok(())
}

/// 原地反预乘：`C /= A`（`A == 0` 时颜色归 0，避免产生 NaN）。
pub fn unpremultiply(buf: &mut ImageBuffer) -> Result<()> {
    let (layout, channels) = guard(buf.desc().layout)?;
    let alpha_index = layout.alpha_index();
    let mut desc_color = buf.desc().color;
    let lab = matches!(layout, ChannelLayout::Lab | ChannelLayout::LabAlpha);

    if let Some(alpha_index) = alpha_index {
        for px in buf.data_mut().chunks_exact_mut(channels) {
            let a = px[alpha_index];
            for (i, slot) in px.iter_mut().enumerate() {
                if i == alpha_index {
                    continue;
                }
                *slot = if lab {
                    if i == 0 {
                        *slot
                    } else if a > 0.0 {
                        LAB_NEUTRAL + (*slot - LAB_NEUTRAL) / a
                    } else {
                        LAB_NEUTRAL
                    }
                } else if a > 0.0 {
                    *slot / a
                } else {
                    0.0
                };
            }
        }
    }

    desc_color.premultiplied = false;
    buf.desc_mut().color = desc_color;
    Ok(())
}

/// 口径守卫：返回（布局，通道数）；CMYK 直接拒绝（印刷没有 alpha 语义）。
fn guard(layout: ChannelLayout) -> Result<(ChannelLayout, usize)> {
    match layout {
        ChannelLayout::Cmyk | ChannelLayout::Cmyka => Err(ImageError::Unsupported(
            "CMYK 没有统一的预乘语义，印刷口径走 icc 变换",
        )),
        other => Ok((other, other.channels() as usize)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageDesc, LINEAR};
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn rgba() -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        )
    }

    #[test]
    fn premultiply_then_unpremultiply_round_trips() {
        let mut buf = ImageBuffer::filled(rgba(), 1.0);
        buf.pixel_mut(0, 0)
            .expect("inside")
            .copy_from_slice(&[0.8, 0.4, 0.2, 0.5]);
        premultiply(&mut buf).expect("rgba is fine");
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.4).abs() < 1e-6);
        assert_eq!(px[3], 0.5);
        assert!(buf.desc().color.premultiplied);

        unpremultiply(&mut buf).expect("rgba is fine");
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.8).abs() < 1e-6);
        assert!(!buf.desc().color.premultiplied);
    }

    #[test]
    fn zero_alpha_unpremultiply_is_zero_not_nan() {
        let mut buf = ImageBuffer::new(rgba());
        buf.pixel_mut(0, 0)
            .expect("inside")
            .copy_from_slice(&[0.3, 0.3, 0.3, 0.0]);
        unpremultiply(&mut buf).expect("rgba is fine");
        let px = buf.pixel(0, 0).expect("inside");
        assert_eq!(&px[..3], &[0.0, 0.0, 0.0]);
        assert!(px[0].is_finite());
    }

    #[test]
    fn cmyk_is_rejected() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Cmyk,
            BitDepth::U8,
        );
        let mut buf = ImageBuffer::new(desc);
        assert!(matches!(
            premultiply(&mut buf),
            Err(ImageError::Unsupported(_))
        ));
        assert_eq!(buf.desc().color, LINEAR);
    }

    #[test]
    fn lab_scales_chroma_around_neutral_and_keeps_lightness() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::LabAlpha,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::new(desc);
        buf.pixel_mut(0, 0)
            .expect("inside")
            .copy_from_slice(&[0.6, 0.8, 0.2, 0.5]);
        premultiply(&mut buf).expect("lab 可预乘");
        let px = buf.pixel(0, 0).expect("inside").to_vec();
        let neutral = crate::lab::LAB_NEUTRAL;
        assert!((px[0] - 0.6).abs() < 1e-6, "L 不动：{px:?}");
        assert!(
            (px[1] - (neutral + (0.8 - neutral) * 0.5)).abs() < 1e-6,
            "a 朝中性点收缩：{px:?}"
        );
        assert!(
            (px[2] - (neutral + (0.2 - neutral) * 0.5)).abs() < 1e-6,
            "b 朝中性点收缩：{px:?}"
        );
        unpremultiply(&mut buf).expect("lab 可反预乘");
        let px = buf.pixel(0, 0).expect("inside").to_vec();
        assert!(
            (px[1] - 0.8).abs() < 1e-5 && (px[2] - 0.2).abs() < 1e-5,
            "可逆：{px:?}"
        );
    }
}
