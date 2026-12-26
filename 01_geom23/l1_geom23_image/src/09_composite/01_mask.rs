//! 图层蒙版（`图像.md` §4 `composite`「含蒙版、剪贴」）。
//!
//! 只认「灰度板 = 覆盖度」这一件事：蒙版 1 表示完全保留，0 表示完全透明。
//!
//! # 羽化
//!
//! `feather > 0` 时先在**覆盖度板**上做高斯模糊（σ = 半径 / 3，同 PS 经验值），
//! 再乘 alpha——顺序不能反：先把密度 / 反相算进覆盖度再模糊，边界才是「半个像素到 0」的
//! 平滑过渡；反过来（先模糊再反相）会在边缘产生反相的亮边。

use crate::blur::GaussianBlur;
use crate::buffer::{ImageBuffer, ImageDesc};
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::BitDepth;

/// 一块图层蒙版 + 密度 / 羽化 / 反相。
#[derive(Clone, Debug, PartialEq)]
pub struct LayerMask {
    /// 蒙版像素，必须是 `Gray` 或 `GrayAlpha`，尺寸与目标一致。
    pub buffer: ImageBuffer,
    /// 密度 0..=1，乘在蒙版值上。
    pub density: f32,
    /// 羽化半径，像素（`0` 为不羽化）。
    pub feather: f32,
    /// 是否反相。
    pub invert: bool,
}

impl LayerMask {
    /// 用一块灰度板构造（密度 1、不羽化、不反相）。
    pub fn new(buffer: ImageBuffer) -> Self {
        Self {
            buffer,
            density: 1.0,
            feather: 0.0,
            invert: false,
        }
    }

    /// 改羽化半径。
    pub fn with_feather(mut self, feather: f32) -> Self {
        self.feather = feather.max(0.0);
        self
    }

    /// 改密度。
    pub fn with_density(mut self, density: f32) -> Self {
        self.density = density.clamp(0.0, 1.0);
        self
    }

    /// 反相。
    pub fn inverted(mut self) -> Self {
        self.invert = !self.invert;
        self
    }

    /// 把蒙版乘到目标缓冲的 alpha 上。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        apply_mask(buf, self)
    }

    /// 算出逐像素覆盖度（灰度板，尺寸与蒙版一致）：密度 → 反相 → 羽化。
    ///
    /// 剪贴（[`crate::composite::composite_clipped`]）也用它把基底 alpha 变成蒙版。
    pub fn coverage(&self) -> Result<ImageBuffer> {
        if !matches!(
            self.buffer.desc().layout,
            ChannelLayout::Gray | ChannelLayout::GrayAlpha
        ) {
            return Err(ImageError::Unsupported(
                "蒙版必须是 Gray / GrayAlpha 单通道板",
            ));
        }
        let size = self.buffer.size();
        let mask_channels = self.buffer.channels() as usize;
        let density = self.density.clamp(0.0, 1.0);
        let mut board = ImageBuffer::new(ImageDesc::new(size, ChannelLayout::Gray, BitDepth::F32));
        for (out, source) in board
            .data_mut()
            .iter_mut()
            .zip(self.buffer.data().chunks_exact(mask_channels))
        {
            // GrayAlpha 的 alpha 也要算进来：蒙版自己的透明处不该有覆盖度。
            let alpha = if mask_channels >= 2 {
                source[1].clamp(0.0, 1.0)
            } else {
                1.0
            };
            let mut coverage = (source[0] * alpha * density).clamp(0.0, 1.0);
            if self.invert {
                coverage = 1.0 - coverage;
            }
            *out = coverage;
        }
        if self.feather > 0.0 {
            GaussianBlur::new(self.feather).apply(&mut board)?;
        }
        Ok(board)
    }
}

/// 把蒙版乘到目标缓冲的 alpha 上（目标必须自带 alpha 通道）。
pub fn apply_mask(buf: &mut ImageBuffer, mask: &LayerMask) -> Result<()> {
    if buf.size() != mask.buffer.size() {
        return Err(ImageError::ShapeMismatch {
            context: "蒙版尺寸",
            expected: buf.desc().samples(),
            got: mask.buffer.desc().samples(),
        });
    }
    let coverage = mask.coverage()?;

    let Some(alpha_pos) = buf.desc().layout.alpha_index() else {
        return Err(ImageError::Unsupported(
            "目标缓冲没有 alpha 通道，蒙版无处可乘；先 convert_mode 到带 alpha 的布局",
        ));
    };

    let channels = buf.channels() as usize;
    for (dst_px, value) in buf
        .data_mut()
        .chunks_exact_mut(channels)
        .zip(coverage.data())
    {
        dst_px[alpha_pos] *= *value;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;

    fn desc(layout: ChannelLayout, w: u32) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: w,
                height: 1,
            },
            layout,
            BitDepth::F32,
        )
    }

    #[test]
    fn mask_scales_alpha_by_coverage() {
        let mut buf = ImageBuffer::filled(desc(ChannelLayout::Rgba, 2), 1.0);
        let mut mask_buf = ImageBuffer::new(desc(ChannelLayout::Gray, 2));
        mask_buf.data_mut().copy_from_slice(&[1.0, 0.25]);
        let mask = LayerMask::new(mask_buf);
        apply_mask(&mut buf, &mask).expect("rgba + gray mask");
        assert_eq!(buf.pixel(0, 0).expect("inside")[3], 1.0);
        assert!((buf.pixel(1, 0).expect("inside")[3] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn invert_and_density_compose() {
        let mut buf = ImageBuffer::filled(desc(ChannelLayout::Rgba, 1), 1.0);
        let mut mask_buf = ImageBuffer::new(desc(ChannelLayout::Gray, 1));
        mask_buf.data_mut()[0] = 1.0;
        let mask = LayerMask {
            buffer: mask_buf,
            density: 0.5,
            feather: 0.0,
            invert: true,
        };
        apply_mask(&mut buf, &mask).expect("valid mask");
        assert!((buf.pixel(0, 0).expect("inside")[3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn mask_requires_alpha() {
        let mut rgb = ImageBuffer::filled(desc(ChannelLayout::Rgb, 1), 1.0);
        let mask_buf = ImageBuffer::filled(desc(ChannelLayout::Gray, 1), 1.0);
        assert!(matches!(
            apply_mask(&mut rgb, &LayerMask::new(mask_buf.clone())),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn feather_softens_the_edge_and_keeps_the_far_side() {
        // 1×9 的蒙版：左半 1、右半 0；羽化 2 后中点被摊成中间值，两端不变。
        let mask_desc = ImageDesc::new(
            Extent2D {
                width: 9,
                height: 1,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        );
        let mut mask_buf = ImageBuffer::new(mask_desc);
        for x in 0..9 {
            mask_buf.data_mut()[x] = if x < 4 { 1.0 } else { 0.0 };
        }
        let mut buf = ImageBuffer::filled(
            ImageDesc::new(
                Extent2D {
                    width: 9,
                    height: 1,
                },
                ChannelLayout::Rgba,
                BitDepth::F32,
            ),
            1.0,
        );
        let mask = LayerMask::new(mask_buf).with_feather(2.0);
        apply_mask(&mut buf, &mask).expect("羽化");
        let alpha = |x: u32| buf.pixel(x, 0).expect("inside")[3];
        assert!((alpha(1) - 1.0).abs() < 0.05, "远端仍实心：{}", alpha(1));
        assert!(alpha(8) < 0.05, "另一侧仍空：{}", alpha(8));
        let edge = alpha(4);
        assert!(edge > 0.05 && edge < 0.95, "边界应是过渡值：{edge}");
        // 过渡单调下降。
        assert!(alpha(4) > alpha(5) || (alpha(4) - alpha(5)).abs() < 1e-3);
    }

    #[test]
    fn feather_near_zero_is_still_exact() {
        let mut buf = ImageBuffer::filled(desc(ChannelLayout::Rgba, 3), 1.0);
        let mut mask_buf = ImageBuffer::new(desc(ChannelLayout::Gray, 3));
        mask_buf.data_mut().copy_from_slice(&[0.0, 1.0, 0.0]);
        apply_mask(&mut buf, &LayerMask::new(mask_buf).with_feather(0.4)).expect("几乎不羽化");
        assert!(buf.pixel(1, 0).expect("inside")[3] > 0.9);
    }
}
