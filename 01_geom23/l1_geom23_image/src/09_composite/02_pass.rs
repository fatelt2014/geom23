//! 图层组合流程（`图像.md` §4 `composite`）。
//!
//! 组合 = 「按顺序把每一层混到同一块板上」。真正的图层树、顺序、组与剪贴关系归
//! `geom23_layers`，本模块只做**一块板内的顺序合成**，所以输入是切片而不是树
//!（`图像.md` §9 明确图层树不归本 crate）。

use crate::blend::{blend, over_pixel};
use crate::blend_context::BlendContext;
use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};

/// 一层待合成的图层：像素 + 混合参数。
#[derive(Clone, Copy, Debug)]
pub struct CompositeLayer<'a> {
    /// 该层的像素（与底板同尺寸、同布局、线性空间）。
    pub image: &'a ImageBuffer,
    /// 不透明度 / 模式 / 范围。
    pub context: BlendContext,
}

impl<'a> CompositeLayer<'a> {
    /// 新建一层。
    pub fn new(image: &'a ImageBuffer, context: BlendContext) -> Self {
        Self { image, context }
    }
}

/// 从下往上依次合成到 `dst`（`PassThrough` 的组由调用方先展平）。
pub fn composite(dst: &mut ImageBuffer, layers: &[CompositeLayer<'_>]) -> Result<()> {
    for layer in layers {
        blend(dst, layer.image, &layer.context)?;
    }
    Ok(())
}

/// 把 `src`（与 `dst` 同布局、线性非预乘 RGBA）按「源压目标」叠到 `dst` 的 `(at_x, at_y)`（可越界裁剪）。
///
/// 与 [`composite`] 的区别：不要求两侧同尺寸，`src` 左上角对齐目标像素 `(at_x, at_y)`（可为负）；
/// 只做 Normal、非预乘的 `over`，逐像素走 [`over_pixel`]，用于把局部小图（面板底板 / 字形位图）贴进最终帧。
pub fn composite_over_at(
    dst: &mut ImageBuffer,
    src: &ImageBuffer,
    at_x: i32,
    at_y: i32,
) -> Result<()> {
    if dst.desc().layout != src.desc().layout {
        return Err(ImageError::Unsupported(
            "合成要求两侧通道布局一致，先经 convert_mode 统一",
        ));
    }
    if dst.channels() != 4 || src.channels() != 4 {
        return Err(ImageError::Unsupported(
            "源压目标合成只支持 4 通道 RGBA 缓冲",
        ));
    }
    let dst_w = dst.width() as i32;
    let dst_h = dst.height() as i32;
    for sy in 0..src.height() as i32 {
        let dy = at_y + sy;
        if dy < 0 || dy >= dst_h {
            continue;
        }
        for sx in 0..src.width() as i32 {
            let dx = at_x + sx;
            if dx < 0 || dx >= dst_w {
                continue;
            }
            let Some(pixel) = src.pixel(sx as u32, sy as u32) else {
                continue;
            };
            let alpha = pixel[3];
            if alpha <= 0.0 {
                continue;
            }
            let _ = over_pixel(dst, dx as u32, dy as u32, [pixel[0], pixel[1], pixel[2]], alpha);
        }
    }
    Ok(())
}

/// 剪贴蒙版：`layers` 只出现在 `base` 的不透明区域内。
///
/// 口径照 PS：基底先按自己的混合参数画到底板上（它本来就是底板的下一层，调用方通常已经画过，
/// 这里**不重复画**），随后的每个剪贴层按「基底 alpha」裁一遍再混合。
/// 基底的 alpha 与图层的 alpha 相乘，所以半透明基底会让剪贴层一起变淡。
pub fn composite_clipped(
    dst: &mut ImageBuffer,
    base: &ImageBuffer,
    layers: &[CompositeLayer<'_>],
) -> Result<()> {
    if dst.size() != base.size() {
        return Err(ImageError::ShapeMismatch {
            context: "剪贴基底的尺寸",
            expected: dst.desc().samples(),
            got: base.desc().samples(),
        });
    }
    let Some(base_alpha) = base.desc().layout.alpha_index() else {
        return Err(ImageError::Unsupported(
            "剪贴基底没有 alpha 通道，裁不出形状；先 convert_mode 到带 alpha 的布局",
        ));
    };
    let base_channels = base.channels() as usize;
    let alpha_board: Vec<f32> = base
        .data()
        .chunks_exact(base_channels)
        .map(|pixel| pixel[base_alpha].clamp(0.0, 1.0))
        .collect();

    for layer in layers {
        if layer.image.size() != dst.size() {
            return Err(ImageError::ShapeMismatch {
                context: "剪贴层尺寸",
                expected: dst.desc().samples(),
                got: layer.image.desc().samples(),
            });
        }
        let Some(alpha_pos) = layer.image.desc().layout.alpha_index() else {
            return Err(ImageError::Unsupported(
                "剪贴层没有 alpha 通道，裁不出来；先 convert_mode 到带 alpha 的布局",
            ));
        };
        let mut clipped = layer.image.clone();
        let channels = clipped.channels() as usize;
        for (pixel, coverage) in clipped
            .data_mut()
            .chunks_exact_mut(channels)
            .zip(alpha_board.iter())
        {
            pixel[alpha_pos] *= *coverage;
        }
        blend(dst, &clipped, &layer.context)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::layout::ChannelLayout;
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

    fn solid(px: [f32; 4]) -> ImageBuffer {
        let mut buf = ImageBuffer::new(rgba());
        buf.data_mut().copy_from_slice(&px);
        buf
    }

    #[test]
    fn composite_blends_in_order() {
        let mut dst = solid([0.0, 0.0, 0.0, 1.0]);
        let mid = solid([0.5, 0.5, 0.5, 1.0]);
        let top = solid([0.5, 0.5, 0.5, 1.0]);
        let layers = [
            CompositeLayer::new(&mid, BlendContext::normal()),
            CompositeLayer::new(&top, BlendContext::normal()),
        ];
        composite(&mut dst, &layers).expect("normal layers");
        // 正常模式两层 0.5 叠在黑底上仍然是 0.5（不是相加）。
        assert!((dst.pixel(0, 0).expect("inside")[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn clipped_composite_limits_layers_to_the_base_alpha() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 2,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        let mut dst = ImageBuffer::filled(desc, 0.0);
        // 基底：只有左边一个像素不透明。
        let mut base = ImageBuffer::filled(desc, 1.0);
        base.data_mut()[7] = 0.0;

        let mut layer = ImageBuffer::filled(desc, 1.0);
        layer
            .data_mut()
            .copy_from_slice(&[1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0]);

        composite_clipped(
            &mut dst,
            &base,
            &[CompositeLayer::new(&layer, BlendContext::normal())],
        )
        .expect("剪贴");

        assert!(
            (dst.pixel(0, 0).expect("inside")[0] - 1.0).abs() < 1e-6,
            "基底内保留"
        );
        assert_eq!(dst.pixel(1, 0).expect("inside")[3], 0.0, "基底外裁掉");
    }
}
