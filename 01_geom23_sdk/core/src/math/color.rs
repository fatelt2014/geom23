// USD 符合性待核：未过契约 §21 三闸
//! 是什么：颜色类型与线性/sRGB 转换，含 8 位与半浮点表示。
//! 参数和返回：Rgba8 的 from_srgb_u8/to_linear/to_srgb；Rgba16F 为半浮点存储。
//! 一般用法：界面与工程文件存 sRGB，渲染前转线性，输出时再转回。
//! 用在案例：暂无
//! 公式：sRGB→线性 c_lin = c ≤ 0.04045 ? c/12.92 : ((c+0.055)/1.055)^2.4；线性→sRGB 取其反函数；预乘 c_pm = a·c
//! 符号：c 归一化通道值 [0,1]；a alpha；0.04045、12.92、1.055、2.4 为 sRGB 标准分段常数
//! 核心思想：颜色按 sRGB 存储、按线性计算（乘加与混合必须在线性空间才物理正确）；量化到 8 bit 用四舍五入加饱和钳制，防止 256 回绕成 0

/// 8 bit sRGB 颜色。
///
/// 注意：这是**显示用**的颜色（sRGB 编码），不是线性空间颜色。
/// 渲染层做混合与光照时必须先转线性；M1 的 CPU 画布直接把它交给系统，所以不做转换。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const RED: Self = Self::rgb(255, 0, 0);
    pub const GREEN: Self = Self::rgb(0, 255, 0);
    pub const BLUE: Self = Self::rgb(0, 0, 255);
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);

    /// 不透明颜色。
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// 带 alpha 的颜色。
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// 从 `0xRRGGBB` 构造，写设计稿上的色值最省事。
    pub const fn from_hex(rgb: u32) -> Self {
        Self::rgb(
            ((rgb >> 16) & 0xFF) as u8,
            ((rgb >> 8) & 0xFF) as u8,
            (rgb & 0xFF) as u8,
        )
    }

    /// 只改 alpha，保持 RGB 不变。
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// 按 `t`（0..=255）在两色之间线性插值，用于做简单渐变。
    pub const fn lerp(self, other: Self, t: u8) -> Self {
        let t = t as u32;
        let inv = 255 - t;
        Self {
            r: ((self.r as u32 * inv + other.r as u32 * t) / 255) as u8,
            g: ((self.g as u32 * inv + other.g as u32 * t) / 255) as u8,
            b: ((self.b as u32 * inv + other.b as u32 * t) / 255) as u8,
            a: ((self.a as u32 * inv + other.a as u32 * t) / 255) as u8,
        }
    }
}

// ---------------------------------------------------------------------------
// 线性空间颜色与 sRGB 转换
// ---------------------------------------------------------------------------

/// 线性空间颜色，`[0, 1]`；HDR 时分量允许 `> 1`。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0, 1.0);
    pub const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub const RED: Self = Self::new(1.0, 0.0, 0.0, 1.0);
    pub const GREEN: Self = Self::new(0.0, 1.0, 0.0, 1.0);
    pub const BLUE: Self = Self::new(0.0, 0.0, 1.0, 1.0);

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// 不透明。
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self::new(r, g, b, 1.0)
    }

    /// 8 bit sRGB → 线性。
    pub fn from_srgb8(c: Color) -> Self {
        Self {
            r: srgb_to_linear(c.r as f32 / 255.0),
            g: srgb_to_linear(c.g as f32 / 255.0),
            b: srgb_to_linear(c.b as f32 / 255.0),
            a: c.a as f32 / 255.0,
        }
    }

    /// 线性 → 8 bit sRGB（带饱和与四舍五入）。
    ///
    /// alpha 走**线性**量化（sRGB 的传递函数只作用于颜色通道，alpha 不编码）。
    pub fn to_srgb8(self) -> Color {
        Color {
            r: quantize8(linear_to_srgb(self.r)),
            g: quantize8(linear_to_srgb(self.g)),
            b: quantize8(linear_to_srgb(self.b)),
            a: quantize8(self.a),
        }
    }

    /// 预乘 alpha：`rgb *= a`。混合状态用 `ONE / ONE_MINUS_SRC_ALPHA` 时必须先做。
    pub fn premultiply(self) -> Self {
        Self {
            r: self.r * self.a,
            g: self.g * self.a,
            b: self.b * self.a,
            a: self.a,
        }
    }

    /// 反预乘：`rgb /= a`。`a == 0` 时 RGB 置 0（无意义的颜色，不产生 NaN）。
    pub fn unpremultiply(self) -> Self {
        if self.a <= 0.0 {
            return Self::new(0.0, 0.0, 0.0, 0.0);
        }
        Self {
            r: self.r / self.a,
            g: self.g / self.a,
            b: self.b / self.a,
            a: self.a,
        }
    }

    /// 逐通道夹到 `[0, 1]`。
    pub fn saturate(self) -> Self {
        Self::new(
            self.r.clamp(0.0, 1.0),
            self.g.clamp(0.0, 1.0),
            self.b.clamp(0.0, 1.0),
            self.a.clamp(0.0, 1.0),
        )
    }

    pub fn is_finite(self) -> bool {
        self.r.is_finite() && self.g.is_finite() && self.b.is_finite() && self.a.is_finite()
    }
}

impl From<Color> for Rgba {
    fn from(c: Color) -> Self {
        Self::from_srgb8(c)
    }
}

impl From<Rgba> for Color {
    fn from(c: Rgba) -> Self {
        c.to_srgb8()
    }
}

/// 8 bit sRGB 编码的颜色（纹理 / UI 用）。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct Rgba8(pub [u8; 4]);

impl Rgba8 {
    pub const TRANSPARENT: Self = Self([0, 0, 0, 0]);
    pub const BLACK: Self = Self([0, 0, 0, 255]);
    pub const WHITE: Self = Self([255, 255, 255, 255]);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }

    /// sRGB 解码到线性空间。
    pub fn to_linear(self) -> Rgba {
        Rgba::from_srgb8(Color::rgba(self.0[0], self.0[1], self.0[2], self.0[3]))
    }

    /// 线性颜色编码成 sRGB 8 bit。
    pub fn from_linear(c: Rgba) -> Self {
        let c = c.to_srgb8();
        Self([c.r, c.g, c.b, c.a])
    }

    pub const fn to_color(self) -> Color {
        Color::rgba(self.0[0], self.0[1], self.0[2], self.0[3])
    }
}

impl From<Color> for Rgba8 {
    fn from(c: Color) -> Self {
        Self([c.r, c.g, c.b, c.a])
    }
}

impl From<Rgba8> for Color {
    fn from(c: Rgba8) -> Self {
        c.to_color()
    }
}

/// 半精度浮点颜色（HDR 附件 / 环境贴图）。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgba16F(pub [u16; 4]);

impl Rgba16F {
    pub const fn new(bits: [u16; 4]) -> Self {
        Self(bits)
    }

    /// 线性 `f32` → half。分量超出 half 范围会变成 `±inf`（不静默饱和）。
    pub fn from_rgba(c: Rgba) -> Self {
        Self([
            super::half::f32_to_f16_bits(c.r),
            super::half::f32_to_f16_bits(c.g),
            super::half::f32_to_f16_bits(c.b),
            super::half::f32_to_f16_bits(c.a),
        ])
    }

    pub fn to_rgba(self) -> Rgba {
        Rgba::new(
            super::half::f16_bits_to_f32(self.0[0]),
            super::half::f16_bits_to_f32(self.0[1]),
            super::half::f16_bits_to_f32(self.0[2]),
            super::half::f16_bits_to_f32(self.0[3]),
        )
    }

    /// 每通道 8 字节 → 8 bit。
    pub const fn size_bytes() -> usize {
        8
    }
}

/// 色相 / 饱和度 / 亮度 / alpha。`h` 单位为度（`0..360`），其余为 `[0, 1]`。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsla {
    pub h: f32,
    pub s: f32,
    pub l: f32,
    pub a: f32,
}

impl Hsla {
    pub const fn new(h: f32, s: f32, l: f32, a: f32) -> Self {
        Self { h, s, l, a }
    }

    /// HSL → 线性 RGB。
    ///
    /// 注意 HSL 的定义本来就是「在 sRGB 的亮度意义上」的，所以这里先算 sRGB 值再解码，
    /// 而不是直接对线性空间做 HSL——后者会让中间调明显偏暗。
    pub fn to_rgba(self) -> Rgba {
        let h = self.h.rem_euclid(360.0) / 360.0;
        let s = self.s.clamp(0.0, 1.0);
        let l = self.l.clamp(0.0, 1.0);

        if s <= 0.0 {
            let v = srgb_to_linear(l);
            return Rgba::new(v, v, v, self.a);
        }

        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;

        let r = hue_to_srgb(p, q, h + 1.0 / 3.0);
        let g = hue_to_srgb(p, q, h);
        let b = hue_to_srgb(p, q, h - 1.0 / 3.0);

        // hue_to_srgb 返回的是 sRGB 编码值，解码成线性。
        Rgba::new(
            srgb_to_linear(r),
            srgb_to_linear(g),
            srgb_to_linear(b),
            self.a.clamp(0.0, 1.0),
        )
    }

    /// 线性 RGB → HSL。灰阶（饱和度为 0）时色相返回 0，不是 NaN。
    pub fn from_rgba(c: Rgba) -> Self {
        // 先把线性值编码回 sRGB，再做 HSL：HSL 的亮度定义在 sRGB 编码空间上。
        let r = linear_to_srgb(c.r);
        let g = linear_to_srgb(c.g);
        let b = linear_to_srgb(c.b);

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;

        if d <= 1.0e-6 {
            return Self::new(0.0, 0.0, l, c.a);
        }

        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };

        let h = if max == r {
            ((g - b) / d) % 6.0
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };

        Self::new((h * 60.0).rem_euclid(360.0), s, l, c.a)
    }
}

/// sRGB 编码值 → 线性（IEC 61966-2-1 分段函数）。
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// 线性 → sRGB 编码值（不做饱和，HDR 值会得到 `> 1` 的结果）。
pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// 线性 → sRGB 8 位的**查表**版（4096 项）。
///
/// 为什么要有它：光追出图每帧要编码几十万像素 × 3 个通道 = 上百万次颜色转换。
/// 每次转换一次 `powf`（`linear_to_srgb`），在 1920×1080 上就是 **660 万次 powf**——
/// 实测在 CPU 档吃掉 **120 ms/帧**、GPU 档同样吃掉一百多毫秒（编码在读回之后做，
/// 两档都躲不掉）。查表把每次转换换成一次数组访问，整幅图降到 1~2 ms。
///
/// 精度（`00_doc/知识库/渲染基本公式.md` 第 2 条）：索引按 4096 级量化，**线性输入侧**误差 ≤ 1/8190（半格），
/// 折到 sRGB 后 ≤ 1/630——8 位下 ≤ 0.4 个色阶，所以量化后**绝大多数像素逐位相同**（只有正好落在量化边界的那一档可能差 1）。
/// 要严格逐位一致的地方仍用 [`linear_to_srgb`]。
pub fn linear_to_srgb8(c: f32) -> u8 {
    /// 查表项数：4096（12 位）——误差远小于 8 位量化的一档，且表只有 4 KB。
    const N: usize = 4096;
    static LUT: std::sync::OnceLock<[u8; N]> = std::sync::OnceLock::new();
    let lut = LUT.get_or_init(|| {
        let mut t = [0u8; N];
        for (i, v) in t.iter_mut().enumerate() {
            *v = quantize8(linear_to_srgb(i as f32 / (N - 1) as f32));
        }
        t
    });
    let c = if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
    let idx = (c * (N - 1) as f32 + 0.5) as usize;
    lut[idx.min(N - 1)]
}

fn hue_to_srgb(p: f32, q: f32, t: f32) -> f32 {
    let t = t.rem_euclid(1.0);
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 0.5 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

/// `[0, 1]` → `0..=255`，四舍五入且饱和。NaN 视为 0。
fn quantize8(v: f32) -> u8 {
    if v.is_nan() {
        return 0;
    }
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::scalar::approx_eq_abs;

    #[test]
    fn srgb_transfer_is_piecewise_correct() {
        assert!(approx_eq_abs(srgb_to_linear(0.0), 0.0));
        assert!(approx_eq_abs(srgb_to_linear(1.0), 1.0));
        // 线性段端点连续。
        let a = srgb_to_linear(0.040_45);
        let b = srgb_to_linear(0.040_451);
        assert!((a - b).abs() < 1.0e-4, "{a} vs {b}");

        // 常用参考值：sRGB 0.5 ≈ 线性 0.2140。
        assert!(
            approx_eq_abs(srgb_to_linear(0.5), 0.214_041),
            "got {}",
            srgb_to_linear(0.5)
        );
        // 0.5 灰在线性空间里明显更暗，这正是「不要在 sRGB 空间做混合」的原因。
        assert!(srgb_to_linear(0.5) < 0.25);
    }

    #[test]
    fn srgb_round_trip() {
        for i in 0..=255u32 {
            let c = Color::rgba(i as u8, (255 - i) as u8, (i / 2) as u8, 255);
            let back = Rgba::from_srgb8(c).to_srgb8();
            assert_eq!(back, c, "i = {i}");
        }
    }

    #[test]
    fn quantize_saturates_and_rounds() {
        assert_eq!(quantize8(-1.0), 0);
        assert_eq!(quantize8(2.0), 255);
        assert_eq!(quantize8(0.5), 128);
        assert_eq!(quantize8(f32::NAN), 0);
        // HDR 值被夹到 1.0，色调映射不在这里做。
        assert_eq!(Rgba::new(4.0, 0.0, 0.0, 1.0).to_srgb8().r, 255);
    }

    #[test]
    fn premultiply_round_trip() {
        let c = Rgba::new(0.8, 0.4, 0.2, 0.5);
        let p = c.premultiply();
        assert!(approx_eq_abs(p.r, 0.4));
        let back = p.unpremultiply();
        assert!(approx_eq_abs(back.r, 0.8) && approx_eq_abs(back.b, 0.2));

        // 全透明不能产生 NaN。
        let z = Rgba::new(0.3, 0.3, 0.3, 0.0).unpremultiply();
        assert_eq!(z.r, 0.0);
    }

    #[test]
    fn hsl_round_trip() {
        let cases = [
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            Rgba::new(0.0, 0.5, 0.0, 1.0),
            Rgba::new(0.2, 0.2, 0.8, 0.7),
            Rgba::new(0.5, 0.5, 0.5, 1.0),
        ];
        for c in cases {
            let hsl = Hsla::from_rgba(c);
            let back = hsl.to_rgba();
            assert!(
                approx_eq_abs(back.r, c.r)
                    && approx_eq_abs(back.g, c.g)
                    && approx_eq_abs(back.b, c.b)
                    && approx_eq_abs(back.a, c.a),
                "{c:?} -> {hsl:?} -> {back:?}"
            );
        }

        // 灰阶色相为 0，不能是 NaN。
        let gray = Hsla::from_rgba(Rgba::new(0.5, 0.5, 0.5, 1.0));
        assert_eq!(gray.h, 0.0);
        assert!(gray.s.abs() < 1.0e-6);
    }

    #[test]
    fn half_float_color_round_trip() {
        let c = Rgba::new(0.25, 0.5, 1.0, 1.0);
        let h = Rgba16F::from_rgba(c);
        assert_eq!(Rgba16F::size_bytes(), 8);
        let back = h.to_rgba();
        assert!(approx_eq_abs(back.r, 0.25) && approx_eq_abs(back.b, 1.0));
    }

    #[test]
    fn legacy_color_still_works() {
        assert_eq!(Color::from_hex(0x00FF00), Color::GREEN);
        assert_eq!(Color::BLACK.with_alpha(128).a, 128);
        assert_eq!(Color::BLACK.lerp(Color::WHITE, 255), Color::WHITE);
        assert_eq!(Rgba8::WHITE.to_color(), Color::WHITE);
    }
}