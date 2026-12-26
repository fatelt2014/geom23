//! 仿射变换重采样（`图像.md` §7 `warp`）。
//!
//! 2D 仿射遵循 §2.6：Y 向下、行向量左乘 `p' = p · M`。`M` 描述的是**正向**映射
//! （源坐标 → 目标坐标），本函数在内部求逆做反向采样，缺少逆矩阵时直接报错
//!（`预留` 的透视变换要齐次除法，待三期）。

use geom23_contracts::base::Extent2D;
use geom23_contracts::space::AffineTransform;

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::kernel::ResampleMethod;
use crate::resample::sample_into;

/// 按仿射矩阵重采样，输出尺寸与源一致（变换后超出画布的部分留透明）。
pub fn warp(src: &ImageBuffer, m: &AffineTransform, method: ResampleMethod) -> Result<ImageBuffer> {
    let inverse = m
        .inverse()
        .map(|inv| inv.rows())
        .ok_or(ImageError::Unsupported(
            "仿射矩阵不可逆（行列式为 0），无法做反向采样",
        ))?;

    let width = src.width();
    let height = src.height();
    let channels = src.channels() as usize;
    let desc = *src.desc();
    let mut data = vec![0.0_f32; desc.samples()];

    for y in 0..height {
        for x in 0..width {
            // 目标像素中心 → 源坐标（2D 画布像素中心在 +0.5）。
            let dx = x as f64 + 0.5;
            let dy = y as f64 + 0.5;
            let sx = dx * inverse[0][0] + dy * inverse[1][0] + inverse[3][0];
            let sy = dx * inverse[0][1] + dy * inverse[1][1] + inverse[3][1];

            let at = (y as usize * width as usize + x as usize) * channels;
            if sx < 0.0 || sy < 0.0 || sx >= f64::from(width) || sy >= f64::from(height) {
                // 画布外：透明黑（有 alpha 时 alpha = 0，其余通道 0）。
                continue;
            }
            let fx = sx as f32 - 0.5;
            let fy = sy as f32 - 0.5;
            // 仿射没有缩放比概念，按 1.0 传（不展宽核）。
            sample_into(src, fx, fy, method, 1.0, 1.0, &mut data[at..at + channels]);
        }
    }

    let mut out_desc = desc;
    out_desc.size = Extent2D { width, height };
    ImageBuffer::from_pixels(out_desc, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;

    fn gray_row() -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D {
                width: 4,
                height: 1,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::new(desc);
        buf.data_mut().copy_from_slice(&[0.1, 0.2, 0.3, 0.4]);
        buf
    }

    #[test]
    fn identity_keeps_image() {
        let src = gray_row();
        let out = warp(
            &src,
            &AffineTransform::IDENTITY,
            ResampleMethod::NearestNeighbor,
        )
        .expect("identity is invertible");
        for (a, b) in out.data().iter().zip(src.data().iter()) {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
    }

    #[test]
    fn translate_right_shifts_pixels() {
        let src = gray_row();
        let m = AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0, 1.0],
        ]);
        let out = warp(&src, &m, ResampleMethod::NearestNeighbor).expect("translate");
        assert!((out.data()[1] - 0.1).abs() < 1e-6, "{:?}", out.data());
        assert!((out.data()[2] - 0.2).abs() < 1e-6);
        assert_eq!(out.data()[0], 0.0, "左侧移入透明黑");
    }

    #[test]
    fn singular_matrix_is_rejected() {
        let src = gray_row();
        let m = AffineTransform::from_rows([
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        assert!(m.inverse().is_none(), "奇异矩阵的求逆真值归契约：返 None");
        assert!(matches!(
            warp(&src, &m, ResampleMethod::Bilinear),
            Err(ImageError::Unsupported(_))
        ));
    }
}
