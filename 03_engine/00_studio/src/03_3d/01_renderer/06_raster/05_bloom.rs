// 代码风格鸿蒙化
// USD 未涉及：光晕后处理只读线性颜色目标与 SDK `EmissiveMask`（自发光种子 + 覆盖标记），不读写 USD。
//! 光栅 CPU 06：自发光光晕（迁自 V2 `03_product/renderer/raster/render/cpu/08_bloom.rs`）。
//!
//! 算法（半分辨率 2×2 下采样 → 4 趟 box blur → 双线性叠回非自发光覆盖像素）已下沉
//! SDK [`geom23_soft::bloom::over`]；引擎侧只保留 V2 口径的默认半径 / 强度参数并转发。

use geom23_soft::bloom::{over_buffered, BloomBuffers};
use geom23_soft::color::ColorTarget;
use geom23_soft::shaded::pixel_shaded::EmissiveMask;

/// 光晕半径（主画幅像素；与 V2 一致）。
pub const BLOOM_RADIUS: usize = 16;
/// 光晕叠加强度（与 V2 一致）。
pub const BLOOM_STRENGTH: f32 = 0.85;

/// 把自发光光晕加性叠回 `color`；`mask.cover() != 0` 的像素不叠（V2 `cover` 同口径）。
pub fn bloom_over(color: &mut ColorTarget, mask: &EmissiveMask, strength: f32) {
    let mut buffers = BloomBuffers::new();
    bloom_over_buffered(color, mask, strength, &mut buffers);
}

/// 同 [`bloom_over`]，但复用引擎跨帧持有的 Bloom 半幅与模糊临时缓冲。
pub fn bloom_over_buffered(
    color: &mut ColorTarget,
    mask: &EmissiveMask,
    strength: f32,
    buffers: &mut BloomBuffers,
) {
    over_buffered(color, mask, BLOOM_RADIUS, strength, buffers);
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::{Color4, Extent2D};

    fn target(extent: Extent2D) -> ColorTarget {
        let mut color = ColorTarget::from_extent(extent).unwrap();
        color.clear(Color4 {
            r: 0.2,
            g: 0.2,
            b: 0.2,
            a: 1.0,
        });
        color
    }

    #[test]
    fn emissive_mask_seeds_bloom_and_cover_blocks_add_on_emissive_pixels() {
        let extent = Extent2D {
            width: 24,
            height: 24,
        };
        let mut color = target(extent);
        let mut mask = EmissiveMask::new(extent);
        // 6×6 自发光块（半分辨率 3×3 个种子，光晕在半径 8/4 的模糊后仍有可测溢出）。
        for y in 10..16 {
            for x in 10..16 {
                mask.record(x, y, [1.0, 0.5, 0.25]);
            }
        }
        bloom_over(&mut color, &mask, BLOOM_STRENGTH);
        let at = |x: u32, y: u32| color.pixel(x, y).unwrap();
        let center = at(12, 12);
        let neighbor = at(17, 12);
        assert!(
            (center.r - 0.2).abs() < 1.0e-5,
            "自发光覆盖像素不再叠光晕：{center:?}"
        );
        assert!(
            neighbor.r > 0.2 + 1.0e-4 && neighbor.r > neighbor.g && neighbor.g > neighbor.b,
            "光晕溢出自发光掩码外：{neighbor:?}"
        );
    }

    #[test]
    fn bright_pixels_without_emissive_mask_produce_no_bloom() {
        let extent = Extent2D {
            width: 24,
            height: 24,
        };
        let mut color = ColorTarget::from_extent(extent).unwrap();
        color.clear(Color4 {
            r: 0.95,
            g: 0.95,
            b: 0.95,
            a: 1.0,
        });
        let before = color.clone();
        let mask = EmissiveMask::new(extent);
        bloom_over(&mut color, &mask, BLOOM_STRENGTH);
        assert_eq!(color, before, "无自发光掩码的普通高光不应发光");
    }
}
