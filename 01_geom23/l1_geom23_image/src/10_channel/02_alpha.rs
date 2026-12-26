//! alpha 处理（`图像.md` §4 `channel`「Alpha 处理」）。
//!
//! 文档 alpha 非预乘（§2.3），所以「取 alpha 板」「按 alpha 板裁剪」「按 alpha 与背景压平」
//! 都在这里，预乘/反预乘仍归 [`crate::premultiply`]，不重复。

use geom23_contracts::base::Color4;

use crate::buffer::{ImageBuffer, ImageDesc};
use crate::convert::{luma, read_rgb};
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;

/// 取 alpha 板；没有 alpha 的布局返回全 1 的灰板（等价于「完全保留」）。
pub fn extract_alpha(buf: &ImageBuffer) -> Result<ImageBuffer> {
    match buf.desc().layout {
        ChannelLayout::Gray
        | ChannelLayout::GrayAlpha
        | ChannelLayout::Rgb
        | ChannelLayout::Rgba => {}
        _ => {
            return Err(ImageError::Unsupported(
                "alpha 处理只接通 Gray / RGB 系，CMYK 与 Lab 待三期",
            ))
        }
    }

    let mut desc = ImageDesc::new(buf.size(), ChannelLayout::Gray, buf.desc().depth);
    desc.color = buf.desc().color;
    let mut out = ImageBuffer::new(desc);

    let channels = buf.channels() as usize;
    let alpha_pos = buf.desc().layout.alpha_index();
    for (dst_px, src_px) in out
        .data_mut()
        .chunks_exact_mut(1)
        .zip(buf.data().chunks_exact(channels))
    {
        dst_px[0] = alpha_pos.map(|i| src_px[i]).unwrap_or(1.0);
    }
    Ok(out)
}

/// 用一张灰度板替换/写入 alpha；目标必须自带 alpha 通道。
pub fn apply_alpha(buf: &mut ImageBuffer, alpha: &ImageBuffer) -> Result<()> {
    if buf.size() != alpha.size() {
        return Err(ImageError::ShapeMismatch {
            context: "alpha 板尺寸",
            expected: buf.width() as usize * buf.height() as usize,
            got: alpha.width() as usize * alpha.height() as usize,
        });
    }
    if !matches!(
        alpha.desc().layout,
        ChannelLayout::Gray | ChannelLayout::GrayAlpha
    ) {
        return Err(ImageError::Unsupported("alpha 板必须是 Gray 单通道"));
    }
    let Some(alpha_pos) = buf.desc().layout.alpha_index() else {
        return Err(ImageError::Unsupported(
            "目标缓冲没有 alpha 通道，先 convert_mode 到带 alpha 的布局",
        ));
    };

    let channels = buf.channels() as usize;
    let alpha_channels = alpha.channels() as usize;
    for (dst_px, alpha_px) in buf
        .data_mut()
        .chunks_exact_mut(channels)
        .zip(alpha.data().chunks_exact(alpha_channels))
    {
        dst_px[alpha_pos] = alpha_px[0].clamp(0.0, 1.0);
    }
    Ok(())
}

/// alpha 增益：`A = A^gain`，`gain > 1` 收边、`gain < 1` 扩边。
pub fn alpha_gain(buf: &mut ImageBuffer, gain: f32) -> Result<()> {
    let Some(alpha_pos) = buf.desc().layout.alpha_index() else {
        return Err(ImageError::Unsupported(
            "目标缓冲没有 alpha 通道，alpha_gain 无事可做",
        ));
    };
    if gain <= 0.0 || !gain.is_finite() {
        return Err(ImageError::Unsupported("alpha 增益必须是有限正数"));
    }
    let channels = buf.channels() as usize;
    for dst_px in buf.data_mut().chunks_exact_mut(channels) {
        dst_px[alpha_pos] = dst_px[alpha_pos].clamp(0.0, 1.0).powf(gain);
    }
    Ok(())
}

/// 与背景压平成不带 alpha 的缓冲（导出 / 打样前用）。
pub fn flatten(src: &ImageBuffer, background: Color4) -> Result<ImageBuffer> {
    match src.desc().layout {
        ChannelLayout::Gray
        | ChannelLayout::GrayAlpha
        | ChannelLayout::Rgb
        | ChannelLayout::Rgba => {}
        _ => {
            return Err(ImageError::Unsupported(
                "压平只接通 Gray / RGB 系，CMYK 与 Lab 待三期",
            ))
        }
    }

    let layout = match src.desc().layout {
        ChannelLayout::Gray | ChannelLayout::GrayAlpha => ChannelLayout::Gray,
        _ => ChannelLayout::Rgb,
    };
    let mut desc = ImageDesc::new(src.size(), layout, src.desc().depth);
    desc.color = src.desc().color;
    let mut out = ImageBuffer::new(desc);

    let src_channels = src.channels() as usize;
    let alpha_pos = src.desc().layout.alpha_index();
    let bg = [background.r, background.g, background.b];

    for (dst_px, src_px) in out
        .data_mut()
        .chunks_exact_mut(layout.channels() as usize)
        .zip(src.data().chunks_exact(src_channels))
    {
        let color = read_rgb(src_px, src.desc().layout);
        let alpha = alpha_pos.map(|i| src_px[i]).unwrap_or(1.0).clamp(0.0, 1.0);
        let mixed = [
            color[0] * alpha + bg[0] * (1.0 - alpha),
            color[1] * alpha + bg[1] * (1.0 - alpha),
            color[2] * alpha + bg[2] * (1.0 - alpha),
        ];
        match layout {
            ChannelLayout::Gray => {
                dst_px[0] = luma(mixed);
            }
            _ => dst_px[..3].copy_from_slice(&mixed),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn extract_alpha_of_plain_rgb_is_one() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgb,
            BitDepth::F32,
        );
        let buf = ImageBuffer::filled(desc, 0.5);
        let alpha = extract_alpha(&buf).expect("rgb has implicit alpha");
        assert_eq!(alpha.data(), &[1.0]);
    }

    #[test]
    fn apply_alpha_replaces_channel() {
        let mut buf = ImageBuffer::filled(rgba(), 1.0);
        let alpha_desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        );
        let mut alpha = ImageBuffer::new(alpha_desc);
        alpha.data_mut()[0] = 0.25;
        apply_alpha(&mut buf, &alpha).expect("rgba");
        assert_eq!(buf.pixel(0, 0).expect("inside")[3], 0.25);
    }

    #[test]
    fn flatten_composites_over_background() {
        let mut buf = ImageBuffer::new(rgba());
        buf.data_mut().copy_from_slice(&[1.0, 0.0, 0.0, 0.5]);
        let out = flatten(
            &buf,
            Color4 {
                r: 0.0,
                g: 0.0,
                b: 1.0,
                a: 1.0,
            },
        )
        .expect("rgba");
        assert_eq!(out.desc().layout, ChannelLayout::Rgb);
        assert!((out.data()[0] - 0.5).abs() < 1e-6);
        assert!((out.data()[2] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn alpha_gain_requires_channel() {
        let mut rgb = ImageBuffer::filled(
            ImageDesc::new(
                Extent2D {
                    width: 1,
                    height: 1,
                },
                ChannelLayout::Rgb,
                BitDepth::F32,
            ),
            1.0,
        );
        assert!(matches!(
            alpha_gain(&mut rgb, 2.0),
            Err(ImageError::Unsupported(_))
        ));
    }
}
