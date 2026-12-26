// 代码风格鸿蒙化
// USD 未涉及：SSAA 只作用于软光栅颜色 / 深度目标，不读写 USD。
//! 全画幅超采样抗锯齿（SSAA）：按倍率 `factor` 放大画幅渲染，再降采样回目标尺寸。
//!
//! 2× 用盒式（box）平均；3× / 4× 用 tent 加权（中心 4、边 2、角 1）；深度取中心子样本。
//! 默认上限 [`MAX_SCALE`] 与引擎策略表 `MAX_SSAA_SCALE` 同口径。

use geom23_contracts::base::Extent2D;
use geom23_contracts::material::TextureSampler;

use crate::color::ColorTarget;
use crate::depth::DepthTarget;
use crate::error::SoftResult;
use crate::path::{PinholeCamera, TraceScene};
use crate::shaded::pixel_shaded::{self, EmissiveMask, ShadedOptions};
use crate::shaded::vertex_shaded::{self, RasterOutcome};

/// 软光栅当前支持的最大 SSAA 倍率。
pub const MAX_SCALE: u32 = 4;

/// 按 SSAA 倍率走**逐顶点着色**链渲染 3D 场景并降采样写回 `color` / `depth`。
pub fn render_vertex_shaded(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    factor: u32,
    apply: bool,
) -> SoftResult<RasterOutcome> {
    let k = if apply { factor.clamp(1, MAX_SCALE) } else { 1 };
    if k <= 1 {
        return vertex_shaded::draw(scene, camera, extent, color, depth);
    }
    let big_extent = Extent2D {
        width: extent.width.saturating_mul(k),
        height: extent.height.saturating_mul(k),
    };
    let (mut big_color, mut big_depth) = vertex_shaded::clear(scene, big_extent)?;
    let outcome = vertex_shaded::draw(scene, camera, big_extent, &mut big_color, &mut big_depth)?;
    downsample(&big_color, &big_depth, big_extent, color, depth, k);
    Ok(outcome)
}

/// 同 [`render_vertex_shaded`]，但走**逐像素着色**链 [`pixel_shaded::draw`]（贴图 + 阴影 +
/// 遮挡剔除），每像素材质与阴影都在降采样前完成，避免顶点色插值丢失贴图细节。
#[allow(clippy::too_many_arguments)]
pub fn render_pixel_shaded(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    factor: u32,
    apply: bool,
    sampler: &dyn TextureSampler,
    mask: Option<&mut EmissiveMask>,
) -> SoftResult<RasterOutcome> {
    let k = if apply { factor.clamp(1, MAX_SCALE) } else { 1 };
    if k <= 1 {
        return match mask {
            Some(existing) => pixel_shaded::draw_with_mask(
                scene,
                camera,
                extent,
                color,
                depth,
                Some(sampler),
                ShadedOptions::default(),
                existing,
            ),
            None => pixel_shaded::draw(
                scene,
                camera,
                extent,
                color,
                depth,
                Some(sampler),
                ShadedOptions::default(),
            ),
        };
    }
    let big_extent = Extent2D {
        width: extent.width.saturating_mul(k),
        height: extent.height.saturating_mul(k),
    };
    let (mut big_color, mut big_depth) = vertex_shaded::clear(scene, big_extent)?;
    let mut big_mask = mask.as_ref().map(|_| EmissiveMask::new(big_extent));
    let outcome = match big_mask.as_mut() {
        Some(existing) => pixel_shaded::draw_with_mask(
            scene,
            camera,
            big_extent,
            &mut big_color,
            &mut big_depth,
            Some(sampler),
            ShadedOptions::default(),
            existing,
        )?,
        None => pixel_shaded::draw(
            scene,
            camera,
            big_extent,
            &mut big_color,
            &mut big_depth,
            Some(sampler),
            ShadedOptions::default(),
        )?,
    };
    downsample(&big_color, &big_depth, big_extent, color, depth, k);
    if let (Some(dst), Some(src)) = (mask, big_mask.as_ref()) {
        *dst = src.downsampled(k);
    }
    Ok(outcome)
}

/// 超采样大图 → 目标画幅：2× box，3×/4× tent 核；深度取中心子样本。
fn downsample(
    big_color: &ColorTarget,
    big_depth: &DepthTarget,
    big_extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    k: u32,
) {
    let width = color.width() as usize;
    let height = color.height() as usize;
    let big_w = big_extent.width as usize;
    let big_h = big_extent.height as usize;
    let src = big_color.texels();
    let dst = color.texels_mut();
    for y in 0..height {
        for x in 0..width {
            let mut acc = [0.0_f32; 4];
            let mut weight_sum = 0.0_f32;
            if k == 2 {
                for oy in 0..2 {
                    for ox in 0..2 {
                        let sx = x * 2 + ox;
                        let sy = y * 2 + oy;
                        let offset = (sy * big_w + sx) * 4;
                        for c in 0..4 {
                            acc[c] += src[offset + c];
                        }
                        weight_sum += 1.0;
                    }
                }
            } else {
                // tent 核：以目标像素中心对应的大图坐标为基准，取 3×3 邻域（中心 4 / 边 2 / 角 1）。
                let center_x = (x as isize) * k as isize + (k as isize - 1) / 2;
                let center_y = (y as isize) * k as isize + (k as isize - 1) / 2;
                for oy in -1_isize..=1 {
                    for ox in -1_isize..=1 {
                        let wx = 2 - ox.abs();
                        let wy = 2 - oy.abs();
                        let weight = (wx * wy) as f32;
                        let sx = (center_x + ox).clamp(0, big_w as isize - 1) as usize;
                        let sy = (center_y + oy).clamp(0, big_h as isize - 1) as usize;
                        let offset = (sy * big_w + sx) * 4;
                        for c in 0..4 {
                            acc[c] += src[offset + c] * weight;
                        }
                        weight_sum += weight;
                    }
                }
            }
            let offset = (y * width + x) * 4;
            for c in 0..4 {
                dst[offset + c] = acc[c] / weight_sum;
            }
            // 深度取中心子样本，供后续分层 / 调试使用。
            let center_sx = x * k as usize + (k as usize - 1) / 2;
            let center_sy = y * k as usize + (k as usize - 1) / 2;
            let center_depth = big_depth.values()
                [center_sy.min(big_h - 1) * big_w + center_sx.min(big_w - 1)];
            if let Some(dst_depth) = depth.values_mut().get_mut(y * width + x) {
                *dst_depth = center_depth;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Color4;

    #[test]
    fn downsample_2x_boxes_uniform_color_and_center_depth() {
        let extent = Extent2D {
            width: 2,
            height: 2,
        };
        let big_extent = Extent2D {
            width: 4,
            height: 4,
        };
        let mut big_color = ColorTarget::from_extent(big_extent).expect("大颜色目标");
        big_color.clear(Color4 {
            r: 0.25,
            g: 0.5,
            b: 0.75,
            a: 1.0,
        });
        let mut big_depth = DepthTarget::new(4, 4).expect("大深度目标");
        big_depth.clear(1.0);
        // k=2 的中心子样本按 `(k-1)/2` 取块内 (0, 0)。
        *big_depth.values_mut().get_mut(0).expect("中心深度") = 0.25;
        let mut color = ColorTarget::from_extent(extent).expect("颜色目标");
        let mut depth = DepthTarget::new(2, 2).expect("深度目标");
        downsample(&big_color, &big_depth, big_extent, &mut color, &mut depth, 2);
        let pixel = color.pixel(0, 0).expect("像素");
        assert!((pixel.r - 0.25).abs() < 1e-6);
        assert!((pixel.g - 0.5).abs() < 1e-6);
        assert!((pixel.b - 0.75).abs() < 1e-6);
        assert!((depth.values()[0] - 0.25).abs() < 1e-9);
    }
}