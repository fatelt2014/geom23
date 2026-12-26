//! 形态学：膨胀 / 腐蚀（`图像.md` §4 `style` 的投影、描边、发光都要用）。
//!
//! 只处理「灰度板」（蒙版 / alpha 板），方形结构元，分成横向、纵向两趟做，
//! 复杂度 `O(宽 × 高 × 半径)`（不是 `O(宽 × 高 × 半径²)`）。
//!
//! # 口径
//!
//! - 半径取整（`ceil`），`0` 或负值原样返回；
//! - **板外取中性值**：膨胀时板外算 0（不会把边缘凭空撑出去），腐蚀时板外算 1
//!   （不会把边缘啃掉）；与 PS「蒙版外是空的、但边缘不被腐蚀吃边」一致；
//! - 输入必须是单通道 `Gray`（多通道请先 [`crate::alpha::extract_alpha`]）。

use geom23_contracts::base::Extent2D;

use crate::buffer::{ImageBuffer, ImageDesc};
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::BitDepth;

/// 膨胀：窗口内取最大值（蒙版变胖）。
pub fn dilate(mask: &ImageBuffer, radius: f32) -> Result<ImageBuffer> {
    morph(mask, radius, true)
}

/// 腐蚀：窗口内取最小值（蒙版变瘦）。
pub fn erode(mask: &ImageBuffer, radius: f32) -> Result<ImageBuffer> {
    morph(mask, radius, false)
}

fn morph(mask: &ImageBuffer, radius: f32, maximum: bool) -> Result<ImageBuffer> {
    if mask.desc().layout != ChannelLayout::Gray {
        return Err(ImageError::Unsupported(
            "形态学只吃单通道 Gray 板；先 alpha::extract_alpha 或 channel 拆分",
        ));
    }
    let r = radius.max(0.0).ceil() as i64;
    let width = mask.width() as usize;
    let height = mask.height() as usize;
    let mut out = ImageBuffer::new(ImageDesc::new(
        Extent2D {
            width: width as u32,
            height: height as u32,
        },
        ChannelLayout::Gray,
        BitDepth::F32,
    ));
    if r == 0 || width == 0 || height == 0 {
        out.data_mut().copy_from_slice(mask.data());
        return Ok(out);
    }

    let pick = |a: f32, b: f32| if maximum { a.max(b) } else { a.min(b) };
    let outside = if maximum { 0.0 } else { 1.0 };
    let start = if maximum { 0.0_f32 } else { 1.0_f32 };

    // 横向一趟。
    let mut horizontal = vec![0.0_f32; width * height];
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let mut value = start;
            for offset in -r..=r {
                let sx = x as i64 + offset;
                let sample = if sx < 0 || sx >= width as i64 {
                    outside
                } else {
                    mask.data()[row + sx as usize]
                };
                value = pick(value, sample);
            }
            horizontal[row + x] = value;
        }
    }
    // 纵向一趟。
    for y in 0..height {
        for x in 0..width {
            let mut value = start;
            for offset in -r..=r {
                let sy = y as i64 + offset;
                let sample = if sy < 0 || sy >= height as i64 {
                    outside
                } else {
                    horizontal[sy as usize * width + x]
                };
                value = pick(value, sample);
            }
            out.data_mut()[y * width + x] = value;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 5×5 中心一个点亮的板。
    fn dot() -> ImageBuffer {
        let mut mask = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 5,
                height: 5,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        ));
        mask.data_mut()[12] = 1.0;
        mask
    }

    #[test]
    fn dilate_grows_a_square() {
        let out = dilate(&dot(), 1.0).expect("膨胀");
        // 3×3 方块全 1。
        for y in 1..=3 {
            for x in 1..=3 {
                assert_eq!(out.pixel(x, y).expect("inside")[0], 1.0, "({x},{y})");
            }
        }
        assert_eq!(out.pixel(0, 0).expect("inside")[0], 0.0, "半径外仍是 0");
    }

    #[test]
    fn erode_shrinks_and_kills_isolated_pixels() {
        let out = erode(&dilate(&dot(), 1.0).expect("膨胀"), 1.0).expect("腐蚀");
        // 腐蚀掉 1px 后只剩中心。
        assert_eq!(out.pixel(1, 1).expect("inside")[0], 0.0);
        assert_eq!(out.pixel(2, 2).expect("inside")[0], 1.0);
    }

    #[test]
    fn zero_radius_is_identity_and_layout_is_checked() {
        let mask = dot();
        let out = dilate(&mask, 0.0).expect("零半径");
        assert_eq!(out, mask);

        let rgba = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        assert!(matches!(
            dilate(&rgba, 1.0),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn border_pixels_are_not_pulled_out_of_the_board() {
        // 全 1 的板腐蚀后仍是全 1（板外不能算作 0，否则边缘会被啃掉）。
        let mask = ImageBuffer::filled(
            ImageDesc::new(
                Extent2D {
                    width: 3,
                    height: 3,
                },
                ChannelLayout::Gray,
                BitDepth::F32,
            ),
            1.0,
        );
        let out = erode(&mask, 1.0).expect("腐蚀");
        assert!(out.data().iter().all(|v| (*v - 1.0).abs() < 1e-6));
    }
}
