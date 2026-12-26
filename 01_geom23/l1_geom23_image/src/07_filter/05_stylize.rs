//! 风格化类滤镜（`图像.md` §4 `filter`）。
//!
//! 三个都接通，公共件是「先模糊再取邻域差分」：
//!
//! - [`Emboss`]：沿 `angle_deg` 的中心差分求梯度当作高度场，结果中性灰 ± 差值；
//! - [`FindEdges`]：Sobel 梯度幅值，按「白底黑边」反相输出（与 PS 观感一致）；
//! - [`OilPaint`]：邻域内按亮度分桶，取最满那一桶的均值当作笔触颜色，再按 `shine`
//!   叠一层沿 `angle_deg` 的高光。
//!
//! 通道口径：三色都按**亮度**做统计，再按「原色 × 新亮度 / 原亮度」等比搬回通道，
//! 这样彩色图的色相不会被灰化；alpha 一律不动。

use crate::blur::GaussianBlur;
use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;

/// 浮雕效果。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emboss {
    /// 角度，度。
    pub angle_deg: f32,
    /// 高度，像素。
    pub height: f32,
    /// 数量 0..=1。
    pub amount: f32,
}

impl Emboss {
    /// 应用：`0.5 + amount · (沿光线方向的灰度差分)`，逐通道等比保留色相。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let amount = self.amount.clamp(0.0, 1.0);
        if amount == 0.0 {
            return Ok(());
        }
        let luma = luma_plane(buf);
        let (dx, dy) = light_vector(self.angle_deg);
        let radius = self.height.max(1.0).round() as i64;
        let (width, height) = (buf.width() as i64, buf.height() as i64);
        let relief = map_plane(buf, |x, y| {
            let (x, y) = (x as f32, y as f32);
            let ahead = sample_luma(
                &luma,
                width,
                height,
                x + dx * radius as f32,
                y + dy * radius as f32,
            );
            let behind = sample_luma(
                &luma,
                width,
                height,
                x - dx * radius as f32,
                y - dy * radius as f32,
            );
            let relief = 0.5 + (ahead - behind) * amount;
            relief.clamp(0.0, 1.0)
        });
        blend_luma_into(buf, &relief);
        Ok(())
    }
}

/// 查找边缘。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FindEdges {
    /// 强度 0..=1。
    pub amount: f32,
}

impl FindEdges {
    /// 应用：`1 - amount · |∇luma|`（Sobel 幅值，白底黑边）。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let amount = self.amount.clamp(0.0, 1.0);
        if amount == 0.0 {
            return Ok(());
        }
        let luma = luma_plane(buf);
        let (width, height) = (buf.width() as i64, buf.height() as i64);
        let edges = map_plane(buf, |x, y| {
            let sample = |ox: i64, oy: i64| {
                sample_luma(&luma, width, height, (x + ox) as f32, (y + oy) as f32)
            };
            let gx = (sample(1, -1) + 2.0 * sample(1, 0) + sample(1, 1))
                - (sample(-1, -1) + 2.0 * sample(-1, 0) + sample(-1, 1));
            let gy = (sample(-1, 1) + 2.0 * sample(0, 1) + sample(1, 1))
                - (sample(-1, -1) + 2.0 * sample(0, -1) + sample(1, -1));
            // Sobel 幅值上限约 4（核和为 4），归一到 0..=1。
            let magnitude = ((gx * gx + gy * gy).sqrt() / 4.0).clamp(0.0, 1.0);
            (1.0 - amount * magnitude).clamp(0.0, 1.0)
        });
        blend_luma_into(buf, &edges);
        Ok(())
    }
}

/// 油画。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OilPaint {
    /// 笔刷尺寸，像素。
    pub brush_size: f32,
    /// 光照方向角，度。
    pub angle_deg: f32,
    /// 光泽 0..=1。
    pub shine: f32,
}

/// 亮度分桶数（PS 油画内部也是固定档数，8 档足够区分笔触）。
const OIL_BINS: usize = 8;

impl OilPaint {
    /// 应用：邻域亮度分桶取最满桶的均值 + 沿光向的高光。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let radius = self.brush_size.max(0.0).round() as i64;
        if radius <= 0 {
            return Ok(());
        }
        let channels = buf.channels() as usize;
        let (width, height) = (buf.width() as i64, buf.height() as i64);
        if width == 0 || height == 0 {
            return Err(ImageError::Unsupported("油画要求非空图像"));
        }
        let source = buf.data().to_vec();
        let luma = luma_plane(buf);
        let (dx, dy) = light_vector(self.angle_deg);
        let shine = self.shine.clamp(0.0, 1.0);

        for y in 0..height {
            for x in 0..width {
                // 桶：计数 + 三色累加 + 亮度累加。
                let mut counts = [0_u32; OIL_BINS];
                let mut sums = [[0.0_f32; 4]; OIL_BINS];
                for oy in -radius..=radius {
                    let sy = (y + oy).clamp(0, height - 1);
                    for ox in -radius..=radius {
                        let sx = (x + ox).clamp(0, width - 1);
                        let pixel = (sy * width + sx) as usize;
                        let luminance = luma[pixel].clamp(0.0, 1.0);
                        let bin = ((luminance * OIL_BINS as f32) as usize).min(OIL_BINS - 1);
                        counts[bin] += 1;
                        let base = pixel * channels;
                        for channel in 0..channels.min(3) {
                            sums[bin][channel] += source[base + channel];
                        }
                    }
                }
                let best = counts
                    .iter()
                    .enumerate()
                    .max_by_key(|(index, count)| (**count, OIL_BINS - *index))
                    .map(|(index, _)| index)
                    .unwrap_or(0);
                let count = counts[best].max(1) as f32;
                let mut color = [0.0_f32; 3];
                for (channel, slot) in color.iter_mut().enumerate() {
                    *slot = sums[best][channel] / count;
                }
                // 高光：沿光向的亮度差，正差分处提亮。
                let ahead = sample_luma(
                    &luma,
                    width,
                    height,
                    (x + radius) as f32,
                    (y + radius) as f32,
                );
                let behind = sample_luma(
                    &luma,
                    width,
                    height,
                    (x - radius) as f32,
                    (y - radius) as f32,
                );
                let highlight = ((ahead - behind) * dx.abs().max(dy.abs())) * shine * 2.0;
                let base = (y * width + x) as usize * channels;
                let dst = buf.data_mut();
                for channel in 0..channels.min(3) {
                    let value = color[channel] + highlight;
                    dst[base + channel] = value.clamp(0.0, 1.0);
                }
            }
        }
        Ok(())
    }
}

/// 亮度平面（`0.2126 R + 0.7152 G + 0.0722 B`；灰度板直接取值，CMYK 用 `1 - K` 的近似）。
fn luma_plane(buf: &ImageBuffer) -> Vec<f32> {
    let channels = buf.channels() as usize;
    let color_channels = buf.desc().layout.color_channels() as usize;
    let data = buf.data();
    let mut out = Vec::with_capacity(data.len() / channels.max(1));
    for pixel in data.chunks_exact(channels) {
        let value = match (buf.desc().layout, color_channels) {
            (ChannelLayout::Gray, _) | (ChannelLayout::GrayAlpha, _) => pixel[0],
            (ChannelLayout::Cmyk, _) | (ChannelLayout::Cmyka, _) => 1.0 - pixel[3],
            (ChannelLayout::Lab, _) | (ChannelLayout::LabAlpha, _) => pixel[0],
            _ => crate::convert::luma([pixel[0], pixel[1], pixel[2]]),
        };
        out.push(value);
    }
    out
}

/// 按亮度平面逐点求值，得到新的亮度平面。
fn map_plane(buf: &ImageBuffer, mut f: impl FnMut(i64, i64) -> f32) -> Vec<f32> {
    let (width, height) = (buf.width() as i64, buf.height() as i64);
    let mut out = Vec::with_capacity((width * height).max(0) as usize);
    for y in 0..height {
        for x in 0..width {
            out.push(f(x, y));
        }
    }
    out
}

/// 双线性取亮度平面（越界 clamp）。
fn sample_luma(luma: &[f32], width: i64, height: i64, x: f32, y: f32) -> f32 {
    if width <= 0 || height <= 0 {
        return 0.0;
    }
    let cx = x.clamp(0.0, (width - 1) as f32);
    let cy = y.clamp(0.0, (height - 1) as f32);
    let x0 = cx.floor() as i64;
    let y0 = cy.floor() as i64;
    let fx = cx - x0 as f32;
    let fy = cy - y0 as f32;
    let at = |px: i64, py: i64| {
        luma[(py.clamp(0, height - 1) * width + px.clamp(0, width - 1)) as usize]
    };
    let top = at(x0, y0) * (1.0 - fx) + at(x0 + 1, y0) * fx;
    let bottom = at(x0, y0 + 1) * (1.0 - fx) + at(x0 + 1, y0 + 1) * fx;
    top * (1.0 - fy) + bottom * fy
}

/// 把新亮度按等比搬回各颜色通道（原亮度为 0 时直接铺新亮度）。
fn blend_luma_into(buf: &mut ImageBuffer, plane: &[f32]) {
    let channels = buf.channels() as usize;
    let layout = buf.desc().layout;
    let alpha_pos = layout.alpha_index();
    let before = buf.data().to_vec();
    let data = buf.data_mut();
    for (index, pixel) in data.chunks_exact_mut(channels).enumerate() {
        let old = plane_luma(
            &before[index * channels..index * channels + channels],
            layout,
        );
        let new = plane[index];
        match layout {
            ChannelLayout::Gray | ChannelLayout::GrayAlpha => pixel[0] = new,
            ChannelLayout::Cmyk | ChannelLayout::Cmyka => pixel[3] = (1.0 - new).clamp(0.0, 1.0),
            ChannelLayout::Lab | ChannelLayout::LabAlpha => pixel[0] = new,
            _ => {
                let scale = if old > 1e-4 { new / old } else { 0.0 };
                for (channel, slot) in pixel.iter_mut().enumerate().take(channels.min(3)) {
                    if Some(channel) == alpha_pos {
                        continue;
                    }
                    let value = if old > 1e-4 { *slot * scale } else { new };
                    *slot = value.clamp(0.0, 1.0);
                }
            }
        }
    }
}

/// 单个像素的亮度（与 [`luma_plane`] 同口径）。
fn plane_luma(pixel: &[f32], layout: ChannelLayout) -> f32 {
    match layout {
        ChannelLayout::Gray | ChannelLayout::GrayAlpha => pixel[0],
        ChannelLayout::Cmyk | ChannelLayout::Cmyka => 1.0 - pixel[3],
        ChannelLayout::Lab | ChannelLayout::LabAlpha => pixel[0],
        _ => crate::convert::luma([pixel[0], pixel[1], pixel[2]]),
    }
}

/// 光线方向（Y 向下，`angle` 逆时针为正）；与图层样式同一口径。
fn light_vector(angle_deg: f32) -> (f32, f32) {
    let radians = angle_deg.to_radians();
    (-radians.cos(), radians.sin())
}

/// 预留：重滤镜前置降噪（PS 的「浮雕」在高强度下会先轻微模糊）。
///
/// 现在三个滤镜都直接吃原图（保持可预测），这个入口给后续「高 radius 先模糊」用。
pub fn pre_blur(buf: &mut ImageBuffer, radius: f32) -> Result<()> {
    if radius <= 0.0 {
        return Ok(());
    }
    GaussianBlur::new(radius).apply(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::ImageDesc;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn desc(size: u32) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: size,
                height: size,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        )
    }

    /// 左黑右白的竖直分界图。
    fn halves(size: u32) -> ImageBuffer {
        let mut buf = ImageBuffer::new(desc(size));
        let half = size / 2;
        for y in 0..size {
            for x in 0..size {
                let index = (y * size + x) as usize;
                buf.data_mut()[index] = if x >= half { 1.0 } else { 0.0 };
            }
        }
        buf
    }

    #[test]
    fn emboss_flattens_flat_areas_to_mid_gray() {
        let mut flat = ImageBuffer::filled(desc(5), 0.5);
        Emboss {
            angle_deg: 135.0,
            height: 2.0,
            amount: 1.0,
        }
        .apply(&mut flat)
        .expect("浮雕");
        for value in flat.data() {
            assert!((value - 0.5).abs() < 1e-4, "平坦区应回到中性灰：{value}");
        }
    }

    #[test]
    fn emboss_marks_the_edge() {
        let mut buf = halves(7);
        Emboss {
            angle_deg: 0.0,
            height: 2.0,
            amount: 1.0,
        }
        .apply(&mut buf)
        .expect("浮雕");
        let boundary = 3 * 7 + 3;
        assert!((buf.data()[boundary] - 0.5).abs() > 0.1, "边界出现亮/暗线");
    }

    #[test]
    fn find_edges_is_white_on_flat_and_dark_on_edges() {
        let mut buf = halves(7);
        FindEdges { amount: 1.0 }.apply(&mut buf).expect("查找边缘");
        assert!(buf.data()[0] > 0.9, "平坦区接近白：{}", buf.data()[0]);
        let boundary = 3 * 7 + 3;
        assert!(
            buf.data()[boundary] < 0.6,
            "边界变暗：{}",
            buf.data()[boundary]
        );
    }

    #[test]
    fn oil_paint_keeps_colors_and_smooths_detail() {
        let mut buf = ImageBuffer::new(desc(9));
        for y in 0..9 {
            for x in 0..9 {
                let index = (y * 9 + x) as usize;
                buf.data_mut()[index] = if (x + y) % 2 == 0 { 0.2 } else { 0.8 };
            }
        }
        OilPaint {
            brush_size: 3.0,
            angle_deg: 0.0,
            shine: 0.0,
        }
        .apply(&mut buf)
        .expect("油画");
        // 笔刷取最满桶均值，棋盘会被抹平成一档。
        assert!((buf.data()[40] - 0.2).abs() < 1e-3 || (buf.data()[40] - 0.8).abs() < 1e-3);
    }

    #[test]
    fn oil_paint_requires_a_brush() {
        let mut buf = halves(5);
        let before = buf.clone();
        OilPaint {
            brush_size: 0.0,
            angle_deg: 0.0,
            shine: 0.5,
        }
        .apply(&mut buf)
        .expect("零笔刷");
        assert_eq!(buf, before);
    }

    #[test]
    fn rgb_keeps_hue_when_only_luma_changes() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 3,
                height: 3,
            },
            ChannelLayout::Rgb,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::filled(desc, 0.0);
        for pixel in buf.data_mut().chunks_exact_mut(3) {
            pixel.copy_from_slice(&[0.4, 0.2, 0.1]);
        }
        FindEdges { amount: 0.5 }.apply(&mut buf).expect("查找边缘");
        for pixel in buf.data().chunks_exact(3) {
            assert!(
                pixel[0] > pixel[1] && pixel[1] > pixel[2],
                "色序保持：{pixel:?}"
            );
        }
    }
}
