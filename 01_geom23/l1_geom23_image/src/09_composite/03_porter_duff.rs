//! Porter-Duff 合成算子（`图像.md` §4 `composite`；SVG `feComposite` / PDF 的同一套）。
//!
//! 与 [`crate::composite`] 的区别：那里是「图层按顺序混到底板」（PS 的图层语义，
//! 模式来自 `blend_mode`），这里是**两个输入的有界合成**（`over` / `in` / `out` /
//! `atop` / `xor`），语义照抄 W3C Filter Effects 1 §9 与 Porter-Duff 1984 原文。
//!
//! 计算口径：内部转到**预乘**再做（公式在预乘下才是一句乘法），最后解除预乘还原
//! 非预乘线性，与 `00_doc/00_契约.md` §2.3 的「文档 alpha 非预乘」一致。
//! 两边都必须有 alpha 通道：没有 alpha 就没有覆盖率，`in` / `out` / `atop` / `xor`
//! 全都无从谈起，故显式报 `Unsupported`（提示先 `convert_mode` 到带 alpha 的布局）。

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};

/// Porter-Duff 合成算子（名字与 SVG `feComposite operator` 一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PorterDuff {
    /// 源盖在底上：`co = cs + cb·(1 - as)`。
    Over,
    /// 源只出现在底的不透明处：`co = cs·ab`。
    In,
    /// 源只出现在底的透明处：`co = cs·(1 - ab)`。
    Out,
    /// 源只出现在底的不透明处，底保留其余：`co = cs·ab + cb·(1 - as)`。
    Atop,
    /// 两者互斥：`co = cs·(1 - ab) + cb·(1 - as)`。
    Xor,
}

impl PorterDuff {
    /// 稳定名字（SVG / PDF 的算子名）。
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Over => "over",
            Self::In => "in",
            Self::Out => "out",
            Self::Atop => "atop",
            Self::Xor => "xor",
        }
    }

    /// 从名字还原（SVG `feComposite` 的 `operator` 取 `over` / `in` / `out` / `atop` / `xor`）。
    ///
    /// `arithmetic` 不在本枚举里：它要额外的 `k1..k4`，由调用方按 §9 的公式自己合成，
    /// 本层不提供（返回 `None`，避免把 `arithmetic` 当成 `over` 静默降级）。
    pub fn from_tag(tag: &str) -> Option<Self> {
        [Self::Over, Self::In, Self::Out, Self::Atop, Self::Xor]
            .into_iter()
            .find(|op| op.tag() == tag)
    }

    /// 按预乘后的 `(cs, cb, as, ab)` 算源色（预乘）。
    fn source_term(self, cs: f32, cb: f32, as_: f32, ab: f32) -> f32 {
        match self {
            Self::Over => cs + cb * (1.0 - as_),
            Self::In => cs * ab,
            Self::Out => cs * (1.0 - ab),
            Self::Atop => cs * ab + cb * (1.0 - as_),
            Self::Xor => cs * (1.0 - ab) + cb * (1.0 - as_),
        }
    }

    /// 合成后的 alpha。
    fn result_alpha(self, as_: f32, ab: f32) -> f32 {
        match self {
            Self::Over => as_ + ab * (1.0 - as_),
            Self::In => as_ * ab,
            Self::Out => as_ * (1.0 - ab),
            Self::Atop => ab,
            Self::Xor => as_ * (1.0 - ab) + ab * (1.0 - as_),
        }
    }
}

/// 把 `source` 按 `op` 合成到一块新板上（`backdrop` 在底，`source` 在上）。
///
/// 要求同尺寸、同布局、都有 alpha 通道；返回非预乘线性像素。
pub fn composite_porter_duff(
    backdrop: &ImageBuffer,
    source: &ImageBuffer,
    op: PorterDuff,
) -> Result<ImageBuffer> {
    if backdrop.size() != source.size() {
        return Err(ImageError::ShapeMismatch {
            context: "Porter-Duff 合成的两路尺寸",
            expected: backdrop.desc().samples(),
            got: source.desc().samples(),
        });
    }
    if backdrop.desc().layout != source.desc().layout {
        return Err(ImageError::Unsupported(
            "Porter-Duff 合成要求两路同通道布局；先 convert_mode 对齐",
        ));
    }
    if backdrop.desc().layout.alpha_index().is_none() {
        return Err(ImageError::Unsupported(
            "Porter-Duff 合成要求 alpha 通道；先 convert_mode 到带 alpha 的布局",
        ));
    }
    // `alpha_index` 上面已确认存在；`expect` 不会触发，但避免再解一次 `Option` 的噪音。
    let alpha = backdrop
        .desc()
        .layout
        .alpha_index()
        .expect("上面已确认 alpha 通道存在");
    let channels = backdrop.channels() as usize;
    let mut out = backdrop.clone();
    let source_pixels = source.data();
    let backdrop_pixels = backdrop.data();
    let out_pixels = out.data_mut();

    for ((dst_px, src_px), back_px) in out_pixels
        .chunks_exact_mut(channels)
        .zip(source_pixels.chunks_exact(channels))
        .zip(backdrop_pixels.chunks_exact(channels))
    {
        let as_ = src_px[alpha].clamp(0.0, 1.0);
        let ab = back_px[alpha].clamp(0.0, 1.0);
        let out_alpha = op.result_alpha(as_, ab).clamp(0.0, 1.0);
        for channel in 0..channels {
            if channel == alpha {
                dst_px[channel] = out_alpha;
                continue;
            }
            let cs = src_px[channel] * as_;
            let cb = back_px[channel] * ab;
            let premultiplied = op.source_term(cs, cb, as_, ab);
            dst_px[channel] = if out_alpha > 1e-6 {
                (premultiplied / out_alpha).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::ImageDesc;
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn rgba(pixels: &[[f32; 4]]) -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D {
                width: pixels.len() as u32,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        ImageBuffer::from_pixels(desc, pixels.iter().flatten().copied().collect()).expect("rgba")
    }

    fn pixel(buffer: &ImageBuffer, index: usize) -> [f32; 4] {
        let px = &buffer.data()[index * 4..index * 4 + 4];
        [px[0], px[1], px[2], px[3]]
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn over_puts_source_on_top() {
        let back = rgba(&[[1.0, 0.0, 0.0, 1.0]]);
        let src = rgba(&[[0.0, 1.0, 0.0, 1.0]]);
        let out = composite_porter_duff(&back, &src, PorterDuff::Over).expect("over");
        assert!(close(pixel(&out, 0), [0.0, 1.0, 0.0, 1.0]));
        // 半透明源：绿 0.5 盖红 → 各半
        let half = rgba(&[[0.0, 1.0, 0.0, 0.5]]);
        let out = composite_porter_duff(&back, &half, PorterDuff::Over).expect("over half");
        assert!(close(pixel(&out, 0), [0.5, 0.5, 0.0, 1.0]));
    }

    #[test]
    fn in_and_out_are_complementary() {
        let back = rgba(&[[0.0, 0.0, 1.0, 0.6]]);
        let src = rgba(&[[1.0, 0.0, 0.0, 1.0]]);
        let inside = composite_porter_duff(&back, &src, PorterDuff::In).expect("in");
        assert!(close(pixel(&inside, 0), [1.0, 0.0, 0.0, 0.6]));
        let outside = composite_porter_duff(&back, &src, PorterDuff::Out).expect("out");
        assert!(close(pixel(&outside, 0), [1.0, 0.0, 0.0, 0.4]));
    }

    #[test]
    fn atop_keeps_the_backdrop_alpha() {
        let back = rgba(&[[0.0, 0.0, 1.0, 0.5]]);
        let src = rgba(&[[1.0, 0.0, 0.0, 1.0]]);
        let out = composite_porter_duff(&back, &src, PorterDuff::Atop).expect("atop");
        let px = pixel(&out, 0);
        assert!((px[3] - 0.5).abs() < 1e-5, "{px:?}");
        assert!((px[0] - 1.0).abs() < 1e-5, "{px:?}");
    }

    #[test]
    fn xor_removes_the_overlap() {
        let back = rgba(&[[0.0, 0.0, 1.0, 0.5]]);
        let src = rgba(&[[1.0, 0.0, 0.0, 0.5]]);
        let out = composite_porter_duff(&back, &src, PorterDuff::Xor).expect("xor");
        let px = pixel(&out, 0);
        // as + ab - 2·as·ab = 1 - 0.5 = 0.5
        assert!((px[3] - 0.5).abs() < 1e-5, "{px:?}");
        // 红与蓝各占一半（(0.5·0.5) / 0.5 = 0.5）
        assert!((px[0] - 0.5).abs() < 1e-5, "{px:?}");
        assert!((px[2] - 0.5).abs() < 1e-5, "{px:?}");
    }

    #[test]
    fn missing_alpha_and_mismatched_sizes_are_rejected() {
        let rgb = {
            let desc = ImageDesc::new(
                Extent2D {
                    width: 1,
                    height: 1,
                },
                ChannelLayout::Rgb,
                BitDepth::F32,
            );
            ImageBuffer::filled(desc, 0.5)
        };
        let rgba_one = rgba(&[[0.0, 0.0, 0.0, 1.0]]);
        assert!(matches!(
            composite_porter_duff(&rgb, &rgba_one, PorterDuff::Over),
            Err(ImageError::Unsupported(_))
        ));
        let wide = rgba(&[[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]]);
        assert!(matches!(
            composite_porter_duff(&wide, &rgba_one, PorterDuff::Over),
            Err(ImageError::ShapeMismatch { .. })
        ));
    }

    #[test]
    fn tags_round_trip_and_arithmetic_is_not_silently_over() {
        for op in [
            PorterDuff::Over,
            PorterDuff::In,
            PorterDuff::Out,
            PorterDuff::Atop,
            PorterDuff::Xor,
        ] {
            assert_eq!(PorterDuff::from_tag(op.tag()), Some(op));
        }
        assert_eq!(PorterDuff::from_tag("arithmetic"), None);
    }
}
