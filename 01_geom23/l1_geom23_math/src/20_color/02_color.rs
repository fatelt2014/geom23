//! 颜色算子（`01_设计方案.md`：颜色归 `l1_geom23_math`）：亮度、对比度与 HSV / HSL 互转。
//!
//! 通道顺序统一 `[r, g, b]`、取值 `0..=1`；色相 `h` 用**角度制**（`0..360`），与家族
//! §2.1「角度制」一致。亮度类函数以**线性 RGB** 为输入口径（§2.3「计算一律线性」），
//! sRGB 编码值的线性化走 [`crate::transfer::srgb_to_linear_f64`]，不在本模块再写一条曲线。

use geom23_contracts::base::Color4;

use crate::transfer::srgb_to_linear_f64;

/// 渐变的一个色标（归一化位置 + 线性非预乘颜色）：全仓唯一真值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    /// 位置（`0..=1`，构造时夹住）。
    pub offset: f64,
    /// 颜色（线性、非预乘）。
    pub color: Color4,
}

impl GradientStop {
    /// 新色标：非有限位置按 `0` 处理，其余夹到 `0..=1`。
    #[must_use]
    pub fn new(offset: f64, color: Color4) -> Self {
        Self {
            offset: if offset.is_finite() {
                offset.clamp(0.0, 1.0)
            } else {
                0.0
            },
            color,
        }
    }
}

/// 在色标序列（按 `offset` 升序；调用方给有序输入）上求位置 `t` 的颜色：
/// `t` 夹到 `0..=1`，空序列返回透明黑，单色标返回该色，落在档间按 [`Color4::mix`] 线性混色。
#[must_use]
pub fn sample_gradient(stops: &[GradientStop], t: f64) -> Color4 {
    let transparent = Color4 {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    let Some(first) = stops.first() else {
        return transparent;
    };
    if stops.len() == 1 {
        return first.color;
    }
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let last = *stops.last().unwrap_or(first);
    if t <= first.offset {
        return first.color;
    }
    if t >= last.offset {
        return last.color;
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if t >= a.offset && t <= b.offset {
            let span = b.offset - a.offset;
            let k = if span <= 0.0 {
                0.0
            } else {
                (t - a.offset) / span
            };
            return a.color.mix(b.color, k as f32);
        }
    }
    last.color
}

/// Rec.709 线性亮度系数（`0.2126 R + 0.7152 G + 0.0722 B`）。
const REC709: [f64; 3] = [0.2126, 0.7152, 0.0722];

/// 线性 RGB 的相对亮度（Rec.709）。
pub fn linear_luminance(rgb: [f64; 3]) -> f64 {
    rgb[0] * REC709[0] + rgb[1] * REC709[1] + rgb[2] * REC709[2]
}

/// sRGB 编码值 RGB 的相对亮度（WCAG 2.x 口径：先线性化再加权）。
pub fn relative_luminance(srgb: [f64; 3]) -> f64 {
    linear_luminance([
        srgb_to_linear_f64(srgb[0]),
        srgb_to_linear_f64(srgb[1]),
        srgb_to_linear_f64(srgb[2]),
    ])
}

/// sRGB 十六进制色（`0xRRGGBB`）→ 线性、不透明 `Color4`；三通道经 `transfer::srgb_to_linear`。
pub fn srgb_hex(hex: u32) -> Color4 {
    let channel =
        |shift: u32| crate::transfer::srgb_to_linear(((hex >> shift) & 0xFF) as f32 / 255.0);
    Color4 {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

/// WCAG 对比度 `(L亮 + 0.05) / (L暗 + 0.05)`；输入为 sRGB 编码值，返回值 ∈ `[1, 21]`。
pub fn contrast_ratio(lhs: [f64; 3], rhs: [f64; 3]) -> f64 {
    let a = relative_luminance(lhs);
    let b = relative_luminance(rhs);
    let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };
    (lighter + 0.05) / (darker + 0.05)
}

/// RGB（sRGB 编码值）→ HSV：`[h(度 0..360), s, v]`；灰色 `s = 0`、`h = 0`。
pub fn rgb_to_hsv(rgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = rgb;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let h = if delta <= 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let s = if max <= 0.0 { 0.0 } else { delta / max };
    [h.rem_euclid(360.0), s, max]
}

/// 色相 + 彩度 + 偏移 → RGB（HSV 与 HSL 共用的扇区求值）。
fn hue_to_rgb(h: f64, chroma: f64, m: f64) -> [f64; 3] {
    let hue = h.rem_euclid(360.0) / 60.0;
    let x = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
    let sector = hue.floor() as u32 % 6;
    let (r, g, b) = match sector {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    [r + m, g + m, b + m]
}

/// HSV → RGB（sRGB 编码值）。
pub fn hsv_to_rgb(hsv: [f64; 3]) -> [f64; 3] {
    let [h, s, v] = hsv;
    let chroma = v * s;
    hue_to_rgb(h, chroma, v - chroma)
}

/// RGB（sRGB 编码值）→ HSL：`[h(度 0..360), s, l]`。
pub fn rgb_to_hsl(rgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = rgb;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let l = 0.5 * (max + min);

    let h = if delta <= 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let denom = 1.0 - (2.0 * l - 1.0).abs();
    let s = if delta <= 0.0 || denom <= 0.0 {
        0.0
    } else {
        delta / denom
    };
    [h.rem_euclid(360.0), s, l]
}

/// HSL → RGB（sRGB 编码值）。
pub fn hsl_to_rgb(hsl: [f64; 3]) -> [f64; 3] {
    let [h, s, l] = hsl;
    let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
    hue_to_rgb(h, chroma, l - 0.5 * chroma)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::approx_eq;

    fn close(lhs: [f64; 3], rhs: [f64; 3]) -> bool {
        (0..3).all(|i| approx_eq(lhs[i], rhs[i]))
    }

    #[test]
    fn primaries_and_gray_in_hsv_hsl() {
        assert!(close(rgb_to_hsv([1.0, 0.0, 0.0]), [0.0, 1.0, 1.0]));
        assert!(close(rgb_to_hsv([0.0, 1.0, 0.0]), [120.0, 1.0, 1.0]));
        assert!(close(rgb_to_hsv([0.0, 0.0, 1.0]), [240.0, 1.0, 1.0]));
        assert!(close(rgb_to_hsv([0.5, 0.5, 0.5]), [0.0, 0.0, 0.5]));
        assert!(close(rgb_to_hsl([1.0, 0.0, 0.0]), [0.0, 1.0, 0.5]));
        assert!(close(rgb_to_hsl([0.5, 0.5, 0.5]), [0.0, 0.0, 0.5]));
    }

    #[test]
    fn hsv_hsl_round_trip() {
        for rgb in [
            [0.2, 0.4, 0.8],
            [0.9, 0.1, 0.3],
            [0.1, 0.8, 0.2],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.33, 0.33, 0.34],
        ] {
            let back_hsv = hsv_to_rgb(rgb_to_hsv(rgb));
            let back_hsl = hsl_to_rgb(rgb_to_hsl(rgb));
            assert!(close(back_hsv, rgb), "hsv {rgb:?} -> {back_hsv:?}");
            assert!(close(back_hsl, rgb), "hsl {rgb:?} -> {back_hsl:?}");
        }
    }

    #[test]
    fn luminance_and_contrast_follow_wcag() {
        assert!(approx_eq(linear_luminance([1.0, 1.0, 1.0]), 1.0));
        assert!((relative_luminance([0.5, 0.5, 0.5]) - 0.214_041_14).abs() < 1e-6);
        assert!((contrast_ratio([1.0, 1.0, 1.0], [0.0, 0.0, 0.0]) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio([0.5, 0.5, 0.5], [0.5, 0.5, 0.5]) - 1.0).abs() < 1e-12);
    }
}
