//! 调整图层里的「颜色」类：色相饱和度、阈值、色彩平衡、黑白、渐变映射
//! （`图像.md` §4 `adjust`）。
//!
//! 色相饱和度在 HSL 空间做（与 Photoshop 的可感知行为一致），阈值按 Rec.709 线性亮度。
//! 色彩平衡按「阴影 / 中间调 / 高光」三段权重分通道偏移；黑白按六个色轴把像素映射到灰度；
//! 渐变映射按亮度在色标上取色，色标求值与图层样式共用 [`crate::effect::gradient_at`]。

use geom23_math::color::{hsl_to_rgb as math_hsl_to_rgb, rgb_to_hsl as math_rgb_to_hsl};

use crate::buffer::ImageBuffer;
use crate::convert::luma;
use crate::effect::GradientStop;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::tone::map_color_channels;

/// 色相 / 饱和度 / 明度。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HslAdjust {
    /// 色相偏移，度（`-180..=180`）。
    pub hue_deg: f32,
    /// 饱和度系数偏移，`-1..=1`（`0` 不变，`1` 翻倍）。
    pub saturation: f32,
    /// 明度偏移，`-1..=1`（`0` 不变）。
    pub lightness: f32,
}

impl HslAdjust {
    /// 恒等。
    pub const fn new() -> Self {
        Self {
            hue_deg: 0.0,
            saturation: 0.0,
            lightness: 0.0,
        }
    }

    /// 应用整块缓冲（逐像素转 HSL → 调整 → 回 RGB）。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let sat_factor = 1.0 + self.saturation;
        let hue = self.hue_deg;
        let light = self.lightness;
        apply_rgb(buf, move |rgb| {
            let mut hsl = math_rgb_to_hsl([
                f64::from(rgb[0]),
                f64::from(rgb[1]),
                f64::from(rgb[2]),
            ]);
            hsl[0] = (hsl[0] + f64::from(hue)).rem_euclid(360.0);
            hsl[1] = (hsl[1] * f64::from(sat_factor)).clamp(0.0, 1.0);
            hsl[2] = (hsl[2] + f64::from(light)).clamp(0.0, 1.0);
            let [r, g, b] = math_hsl_to_rgb(hsl);
            [r as f32, g as f32, b as f32]
        })
    }
}

impl Default for HslAdjust {
    fn default() -> Self {
        Self::new()
    }
}

/// 阈值：亮度达到 `level` 的像素变白，否则变黑。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threshold {
    /// 阈值 0..=1。
    pub level: f32,
}

impl Threshold {
    /// Photoshop 缺省 0.5。
    pub const fn new() -> Self {
        Self { level: 0.5 }
    }

    /// 应用整块缓冲；alpha 不动。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let level = self.level;
        apply_rgb(buf, move |rgb| {
            let v = if luma(rgb) >= level { 1.0 } else { 0.0 };
            [v, v, v]
        })
    }
}

impl Default for Threshold {
    fn default() -> Self {
        Self::new()
    }
}

/// 色彩平衡（阴影 / 中间调 / 高光三段，每段 RGB 三轴偏移 `-1..=1`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorBalance {
    /// 阴影段偏移。
    pub shadows: [f32; 3],
    /// 中间调偏移。
    pub midtones: [f32; 3],
    /// 高光段偏移。
    pub highlights: [f32; 3],
    /// 是否保持明度。
    pub preserve_luminosity: bool,
}

impl ColorBalance {
    /// 恒等。
    pub const fn new() -> Self {
        Self {
            shadows: [0.0; 3],
            midtones: [0.0; 3],
            highlights: [0.0; 3],
            preserve_luminosity: true,
        }
    }

    /// 应用整块缓冲。
    ///
    /// 三段权重（`l` 为 Rec.709 线性亮度）：阴影 `(1-l)²`、中间调 `1-|2l-1|`（三角峰在 0.5）、
    /// 高光 `l²`；每段的三轴偏移按 `±0.5` 的幅度加到通道上（滑杆满格相当于半档通道偏移，
    /// 与 PS 的手感一致）。`preserve_luminosity` 为真时，调整后按原亮度等比回调。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let shadows = self.shadows;
        let midtones = self.midtones;
        let highlights = self.highlights;
        let preserve = self.preserve_luminosity;
        apply_rgb(buf, move |rgb| {
            let l = luma(rgb);
            let w_shadow = (1.0 - l) * (1.0 - l);
            let w_mid = (1.0 - (2.0 * l - 1.0).abs()).max(0.0);
            let w_high = l * l;
            let mut out = [0.0_f32; 3];
            for i in 0..3 {
                let shift =
                    (shadows[i] * w_shadow + midtones[i] * w_mid + highlights[i] * w_high) * 0.5;
                out[i] = (rgb[i] + shift).clamp(0.0, 1.0);
            }
            if preserve {
                let before = luma(rgb);
                let after = luma(out);
                if after > 1e-4 {
                    for value in out.iter_mut() {
                        *value = (*value * before / after).clamp(0.0, 1.0);
                    }
                }
            }
            out
        })
    }
}

impl Default for ColorBalance {
    fn default() -> Self {
        Self::new()
    }
}

/// 黑白（六个通道的混合权重）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlackWhite {
    /// 红权重。
    pub red: f32,
    /// 黄权重。
    pub yellow: f32,
    /// 绿权重。
    pub green: f32,
    /// 青权重。
    pub cyan: f32,
    /// 蓝权重。
    pub blue: f32,
    /// 洋红权重。
    pub magenta: f32,
}

impl BlackWhite {
    /// Photoshop 缺省权重。
    pub const fn new() -> Self {
        Self {
            red: 0.4,
            yellow: 0.6,
            green: 0.4,
            cyan: 0.6,
            blue: 0.2,
            magenta: 0.8,
        }
    }

    /// 应用整块缓冲。
    ///
    /// 六轴按「像素色在色环上的位置」加权，映射到灰度（PS 的六个滑杆语义）：
    /// 把 RGB 拆成 `min·(1,1,1) + (mid−min)·(次级色) + (max−mid)·(主色)`，
    /// 灰度只取各段的权重——纯红用「红」滑杆、纯黄用「黄」滑杆、中性灰恒等于自身值。
    /// 缺省权重（40/60/40/60/20/80）下：纯红 → 0.4、纯黄 → 0.6、50% 灰 → 50%。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let weights = *self;
        apply_rgb(buf, move |rgb| {
            let v = weights.gray_of(rgb);
            [v, v, v]
        })
    }

    /// 一个 RGB 像素按六轴权重得到的灰度。
    pub fn gray_of(&self, rgb: [f32; 3]) -> f32 {
        let max = rgb[0].max(rgb[1]).max(rgb[2]);
        let min = rgb[0].min(rgb[1]).min(rgb[2]);
        let mid = rgb[0] + rgb[1] + rgb[2] - max - min;
        // 中性部分不参与权重：灰就是灰。
        let mut gray = min;
        let near = |a: f32, b: f32| (a - b).abs() <= 1e-6;

        // 两个通道并列最大（纯黄 / 纯青 / 纯洋红）：整段色差都算次级色的权重。
        let highs: Vec<usize> = (0..3).filter(|i| near(rgb[*i], max)).collect();
        if highs.len() >= 2 {
            let secondary = self.secondary_slider(highs[0], highs[1]);
            gray += (max - min) * secondary;
            return gray.clamp(0.0, 1.0);
        }

        // 单通道最大：主色用该通道的滑杆，次级色用「最大与中间那一档」的滑杆。
        let lead = highs.first().copied().unwrap_or(0);
        let second = (0..3)
            .find(|i| *i != lead && near(rgb[*i], mid))
            .unwrap_or(lead);
        let primary = match lead {
            0 => self.red,
            1 => self.green,
            _ => self.blue,
        };
        let secondary = if second == lead {
            primary
        } else {
            self.secondary_slider(lead, second)
        };
        gray += (mid - min) * secondary + (max - mid) * primary;
        gray.clamp(0.0, 1.0)
    }

    /// 两个通道混合出来的次级色滑杆。
    fn secondary_slider(&self, a: usize, b: usize) -> f32 {
        match (a.min(b), a.max(b)) {
            (0, 1) => self.yellow,
            (0, 2) => self.magenta,
            (1, 2) => self.cyan,
            _ => (self.red + self.green + self.blue) / 3.0,
        }
    }
}

impl Default for BlackWhite {
    fn default() -> Self {
        Self::new()
    }
}

/// 渐变映射。
#[derive(Clone, Debug, PartialEq)]
pub struct GradientMap {
    /// 色标，至少两项，按 `position` 升序。
    pub stops: Vec<GradientStop>,
}

impl GradientMap {
    /// 黑白映射。
    pub fn new() -> Self {
        Self {
            stops: vec![
                GradientStop::new(
                    0.0,
                    geom23_contracts::base::Color4 {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    },
                ),
                GradientStop::new(
                    1.0,
                    geom23_contracts::base::Color4 {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                ),
            ],
        }
    }

    /// 应用整块缓冲：按 Rec.709 线性亮度在色标上取色。
    ///
    /// 色标求值与图层样式的渐变叠加共用 [`crate::effect::gradient_at`]（`图像.md` §10-12），
    /// alpha 通道不动。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        if self.stops.len() < 2 {
            return Err(ImageError::Unsupported("渐变映射至少要两个色标"));
        }
        let stops = self.stops.clone();
        apply_rgb(buf, move |rgb| {
            let color = crate::effect::gradient_at(&stops, luma(rgb));
            [color.r, color.g, color.b]
        })
    }
}

impl Default for GradientMap {
    fn default() -> Self {
        Self::new()
    }
}

/// 颜色矩阵（SVG `feColorMatrix` 的同一套：4 行 × 5 列，行主序，第 5 列是偏移）。
///
/// 与 [`HslAdjust`] 的分工：色相饱和度按可感知的 HSL 走（PS 行为），颜色矩阵按
/// **线性 RGB 上的仿射变换**走（W3C Filter Effects 1 §10.10 的定义），两者不互相替代。
/// 矩阵作用在**非预乘**通道上，`A'` 由第四行给出（可以「亮度转 alpha」）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorMatrix {
    /// 4×5 行主序矩阵，`[r0..r4, g0..g4, b0..b4, a0..a4]`。
    pub values: [f32; 20],
}

impl ColorMatrix {
    /// 直接给 20 个数（行主序）。非有限数会被拒绝。
    pub fn new(values: [f32; 20]) -> Result<Self> {
        if values.iter().any(|value| !value.is_finite()) {
            return Err(ImageError::Unsupported("颜色矩阵里不能有非有限数"));
        }
        Ok(Self { values })
    }

    /// 恒等。
    pub const fn identity() -> Self {
        Self {
            values: [
                1.0, 0.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 0.0, 1.0, 0.0,
            ],
        }
    }

    /// 饱和度（W3C `type="saturate"` 的公式，`s = 0` 变灰、`s = 1` 不变）。
    pub fn saturate(s: f32) -> Self {
        Self {
            values: [
                0.213 + 0.787 * s,
                0.715 - 0.715 * s,
                0.072 - 0.072 * s,
                0.0,
                0.0,
                0.213 - 0.213 * s,
                0.715 + 0.285 * s,
                0.072 - 0.072 * s,
                0.0,
                0.0,
                0.213 - 0.213 * s,
                0.715 - 0.715 * s,
                0.072 + 0.928 * s,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
            ],
        }
    }

    /// 色相旋转（W3C `type="hueRotate"` 的公式，角度制）。
    pub fn hue_rotate(degrees: f32) -> Self {
        let radians = degrees.to_radians();
        let (sin, cos) = radians.sin_cos();
        Self {
            values: [
                0.213 + cos * 0.787 - sin * 0.213,
                0.715 - cos * 0.715 - sin * 0.715,
                0.072 - cos * 0.072 + sin * 0.928,
                0.0,
                0.0,
                0.213 - cos * 0.213 + sin * 0.143,
                0.715 + cos * 0.285 + sin * 0.140,
                0.072 - cos * 0.072 - sin * 0.283,
                0.0,
                0.0,
                0.213 - cos * 0.213 - sin * 0.787,
                0.715 - cos * 0.715 + sin * 0.715,
                0.072 + cos * 0.928 + sin * 0.072,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
            ],
        }
    }

    /// 亮度转 alpha（W3C `type="luminanceToAlpha"`：RGB 全 0，A = 亮度）。
    pub fn luminance_to_alpha() -> Self {
        Self {
            values: [
                0.0, 0.0, 0.0, 0.0, 0.0, //
                0.0, 0.0, 0.0, 0.0, 0.0, //
                0.0, 0.0, 0.0, 0.0, 0.0, //
                0.2125, 0.7154, 0.0721, 0.0, 0.0,
            ],
        }
    }

    /// 应用整块缓冲：逐像素 `M · (r, g, b, a, 1)`，结果不夹（`BitDepth::F32` 允许越界）。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        apply_color_matrix(buf, &self.values)
    }
}

/// 直接按 20 元矩阵作用（[`ColorMatrix::apply`] 的底层；`graph` 的滤镜图共用这一份）。
pub fn apply_color_matrix(buf: &mut ImageBuffer, matrix: &[f32; 20]) -> Result<()> {
    let layout = buf.desc().layout;
    match layout {
        ChannelLayout::Gray
        | ChannelLayout::GrayAlpha
        | ChannelLayout::Rgb
        | ChannelLayout::Rgba => {}
        _ => {
            return Err(ImageError::Unsupported(
                "颜色矩阵只接通 RGBA / 灰度；CMYK 与 Lab 先 convert_mode 到 RGB",
            ))
        }
    }
    let channels = layout.channels() as usize;
    let alpha = layout.alpha_index();
    let gray = matches!(layout, ChannelLayout::Gray | ChannelLayout::GrayAlpha);
    for px in buf.data_mut().chunks_exact_mut(channels) {
        let r = px[0];
        let g = if gray { px[0] } else { px[1] };
        let b = if gray { px[0] } else { px[2] };
        let a = alpha.map(|index| px[index]).unwrap_or(1.0);
        let out = [
            matrix[0] * r + matrix[1] * g + matrix[2] * b + matrix[3] * a + matrix[4],
            matrix[5] * r + matrix[6] * g + matrix[7] * b + matrix[8] * a + matrix[9],
            matrix[10] * r + matrix[11] * g + matrix[12] * b + matrix[13] * a + matrix[14],
            matrix[15] * r + matrix[16] * g + matrix[17] * b + matrix[18] * a + matrix[19],
        ];
        if gray {
            px[0] = out[0];
        } else {
            px[0] = out[0];
            px[1] = out[1];
            px[2] = out[2];
        }
        if let Some(index) = alpha {
            px[index] = out[3];
        }
    }
    Ok(())
}

/// 对每个像素的线性 RGB 做一次整色变换（布局守卫复用 [`map_color_channels`]）。
fn apply_rgb(buf: &mut ImageBuffer, f: impl Fn([f32; 3]) -> [f32; 3]) -> Result<()> {
    let layout = buf.desc().layout;
    // 先走一遍守卫：CMYK / Lab 会在这里被拒，不会进下面的循环。
    map_color_channels(buf, |v| v)?;
    let channels = layout.channels() as usize;
    let single_channel = layout.color_channels() == 1;
    for px in buf.data_mut().chunks_exact_mut(channels) {
        let rgb = if single_channel {
            [px[0], px[0], px[0]]
        } else {
            [px[0], px[1], px[2]]
        };
        let out = f(rgb);
        if single_channel {
            px[0] = luma(out);
        } else {
            px[..3].copy_from_slice(&out);
        }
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

    fn desc(layout: ChannelLayout) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            layout,
            BitDepth::F32,
        )
    }

    #[test]
    fn hsl_round_trip_is_stable() {
        for rgb in [[0.2_f64, 0.4, 0.8], [1.0, 0.0, 0.0], [0.5, 0.5, 0.5]] {
            let back = math_hsl_to_rgb(math_rgb_to_hsl(rgb));
            for i in 0..3 {
                assert!((back[i] - rgb[i]).abs() < 1e-5, "{rgb:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn identity_hsl_adjust_keeps_pixels() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgba));
        buf.data_mut().copy_from_slice(&[0.2, 0.4, 0.8, 0.3]);
        HslAdjust::new().apply(&mut buf).expect("rgba");
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.2).abs() < 1e-5);
        assert!((px[2] - 0.8).abs() < 1e-5);
        assert_eq!(px[3], 0.3);
    }

    #[test]
    fn saturation_zero_flattens_color() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgb));
        buf.data_mut().copy_from_slice(&[1.0, 0.0, 0.0]);
        let adjust = HslAdjust {
            saturation: -1.0,
            ..HslAdjust::new()
        };
        adjust.apply(&mut buf).expect("rgb");
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - px[1]).abs() < 1e-5);
        assert!((px[1] - px[2]).abs() < 1e-5);
    }

    #[test]
    fn threshold_binarizes_on_luma() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Gray));
        buf.data_mut().copy_from_slice(&[0.7]);
        Threshold::new().apply(&mut buf).expect("gray");
        assert_eq!(buf.data()[0], 1.0);
    }

    #[test]
    fn color_balance_shifts_shadows_toward_the_slider_direction() {
        let mut dark = ImageBuffer::new(desc(ChannelLayout::Rgba));
        dark.data_mut().copy_from_slice(&[0.1, 0.1, 0.1, 1.0]);
        let balance = ColorBalance {
            shadows: [1.0, -1.0, 0.0],
            preserve_luminosity: false,
            ..ColorBalance::new()
        };
        balance.apply(&mut dark).expect("色彩平衡");
        let px = dark.pixel(0, 0).expect("inside");
        assert!(px[0] > 0.1, "阴影加红：{px:?}");
        assert!(px[1] < 0.1, "阴影减绿：{px:?}");
        assert_eq!(px[3], 1.0, "alpha 不动");
    }

    #[test]
    fn color_balance_preserve_luminosity_keeps_brightness() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgb));
        buf.data_mut().copy_from_slice(&[0.4, 0.4, 0.4]);
        let before = luma([0.4, 0.4, 0.4]);
        let balance = ColorBalance {
            midtones: [0.8, 0.0, 0.0],
            preserve_luminosity: true,
            ..ColorBalance::new()
        };
        balance.apply(&mut buf).expect("色彩平衡");
        let px = buf.pixel(0, 0).expect("inside");
        assert!(
            (luma([px[0], px[1], px[2]]) - before).abs() < 1e-3,
            "亮度保持"
        );
        assert!(px[0] > px[1], "仍偏红：{px:?}");
    }

    #[test]
    fn black_white_defaults_match_photoshop_landmarks() {
        let weights = BlackWhite::new();
        assert!(
            (weights.gray_of([1.0, 0.0, 0.0]) - 0.4).abs() < 1e-5,
            "纯红"
        );
        assert!(
            (weights.gray_of([1.0, 1.0, 0.0]) - 0.6).abs() < 1e-5,
            "纯黄"
        );
        assert!(
            (weights.gray_of([0.0, 1.0, 0.0]) - 0.4).abs() < 1e-5,
            "纯绿"
        );
        assert!(
            (weights.gray_of([0.0, 1.0, 1.0]) - 0.6).abs() < 1e-5,
            "纯青"
        );
        assert!(
            (weights.gray_of([0.0, 0.0, 1.0]) - 0.2).abs() < 1e-5,
            "纯蓝"
        );
        assert!(
            (weights.gray_of([1.0, 0.0, 1.0]) - 0.8).abs() < 1e-5,
            "纯洋红"
        );
        assert!(
            (weights.gray_of([0.5, 0.5, 0.5]) - 0.5).abs() < 1e-5,
            "中性灰不变"
        );
    }

    #[test]
    fn black_white_applies_to_pixels_and_keeps_alpha() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgba));
        buf.data_mut().copy_from_slice(&[1.0, 0.0, 0.0, 0.5]);
        BlackWhite::new().apply(&mut buf).expect("黑白");
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.4).abs() < 1e-5 && (px[0] - px[1]).abs() < 1e-5);
        assert_eq!(px[3], 0.5);
    }

    #[test]
    fn gradient_map_uses_luma_and_shared_stops() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgb));
        buf.data_mut().copy_from_slice(&[0.0, 0.0, 0.0]);
        GradientMap::new().apply(&mut buf).expect("黑白映射");
        assert_eq!(buf.pixel(0, 0).expect("inside")[0], 0.0, "黑仍黑");

        let mut color = GradientMap::new();
        color.stops = vec![
            GradientStop::new(
                0.0,
                geom23_contracts::base::Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 1.0,
                    a: 1.0,
                },
            ),
            GradientStop::new(
                1.0,
                geom23_contracts::base::Color4 {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            ),
        ];
        let mut white = ImageBuffer::new(desc(ChannelLayout::Rgb));
        white.data_mut().copy_from_slice(&[1.0, 1.0, 1.0]);
        color.apply(&mut white).expect("彩映射");
        let px = white.pixel(0, 0).expect("inside");
        assert!(
            (px[0] - 1.0).abs() < 1e-5 && px[2] < 1e-5,
            "白取末端色：{px:?}"
        );

        let mut empty = GradientMap { stops: Vec::new() };
        empty.stops.clear();
        assert!(matches!(
            empty.apply(&mut white),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn every_adjustment_is_wired() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgb));
        buf.data_mut().copy_from_slice(&[0.3, 0.5, 0.7]);
        ColorBalance::new().apply(&mut buf).expect("色彩平衡");
        BlackWhite::new().apply(&mut buf).expect("黑白");
        GradientMap::new().apply(&mut buf).expect("渐变映射");
    }
}
