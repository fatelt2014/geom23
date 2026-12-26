//! sRGB 传递函数（`00_doc/00_契约.md` §2.3「计算一律线性」的曲线部分）。
//!
//! 这条曲线原先在 `geom23_image`、`geom23_svg`、`geom23_render` 各写一份（三处 TODO 提醒都
//! 在等 `geom23_math` 提供）；按 `01_设计方案.md`「颜色归 `l1_geom23_math`」的口径统一收在这里，
//! 上层只调用、不再自留。
//!
//! 口径（IEC 61966-2-1）：
//! - 编码值 → 线性：`v <= 0.04045` 走 `v / 12.92`，否则 `((v + 0.055) / 1.055)^2.4`；
//! - 线性 → 编码值：`v <= 0.0031308` 走 `v * 12.92`，否则 `1.055 * v^(1/2.4) - 0.055`。
//!
//! 输入输出都是 `f32`（契约 `base::Color4` 的通道口径）；alpha 是线性不透明度，不参与传递函数。

use crate::array::Array;
use crate::ufunc::map_unary;

/// sRGB 编码值 → 线性值（IEC 61966-2-1 分段函数）；负值按线性段原样穿过。
pub fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// 线性值 → sRGB 编码值（IEC 61966-2-1 分段函数）。
///
/// 与 `render::present` 的口径一致：**不夹取**，`0..=1` 之外由调用方决定是夹取还是保留 HDR
/// （上屏编码那边自己做 `clamp(0, 1)`，这里保持纯曲线语义）。
pub fn linear_to_srgb(value: f32) -> f32 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// `f64` 版 sRGB 编码值 → 线性值（颜色算子内部与高精度计算用）。
pub fn srgb_to_linear_f64(value: f64) -> f64 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// `f64` 版线性值 → sRGB 编码值。
pub fn linear_to_srgb_f64(value: f64) -> f64 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// 逐元素把 sRGB 编码值数组搬到线性（`Array` 版，`f64`）。
pub fn srgb_to_linear_array(array: &Array) -> Array {
    map_unary(array, srgb_to_linear_f64)
}

/// 逐元素把线性值数组编码成 sRGB（`Array` 版，`f64`）。
pub fn linear_to_srgb_array(array: &Array) -> Array {
    map_unary(array, linear_to_srgb_f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mid_gray_is_darker_in_linear() {
        let linear = srgb_to_linear(0.5);
        assert!((linear - 0.214_041_14).abs() < 1e-6, "{linear}");
    }

    #[test]
    fn round_trip_is_stable_in_both_precisions() {
        for value in [0.0_f32, 0.02, 0.0404, 0.5, 0.9, 1.0] {
            let back = linear_to_srgb(srgb_to_linear(value));
            assert!((back - value).abs() < 1e-5, "{value} -> {back}");
        }
        for value in [0.0_f64, 0.02, 0.5, 1.0] {
            let back = linear_to_srgb_f64(srgb_to_linear_f64(value));
            assert!((back - value).abs() < 1e-12, "{value} -> {back}");
        }
    }

    #[test]
    fn piecewise_segments_join_at_the_threshold() {
        let low = srgb_to_linear(0.040_45);
        let high = ((0.040_45_f32 + 0.055) / 1.055).powf(2.4);
        assert!((low - high).abs() < 1e-7);
        assert!((linear_to_srgb(0.0) - 0.0).abs() < 1e-9);
        assert!((linear_to_srgb(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn array_versions_match_scalar_ones() {
        let source = Array::vector(vec![0.0, 0.25, 0.75, 1.0]);
        let linear = srgb_to_linear_array(&source);
        for (slot, value) in linear.data().iter().enumerate() {
            let expected = srgb_to_linear_f64(source.data()[slot]);
            assert!((value - expected).abs() < 1e-15);
        }
        let back = linear_to_srgb_array(&linear);
        for (got, want) in back.data().iter().zip(source.data().iter()) {
            assert!((got - want).abs() < 1e-12);
        }
    }
}
