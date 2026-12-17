// USD 符合性待核：未过契约 §21 三闸
//! 是什么：f16 半浮点与 f32 的互转，位运算实现，不引第三方 crate。
//! 参数和返回：f32_to_f16_bits(f32) -> u16；f16_bits_to_f32(u16) -> f32；F16 值类型。
//! 一般用法：HDR 目标、压缩纹理数据、GPU 顶点属性里的半浮点字段。
//! 用在案例：暂无
//! 公式：f16 = (−1)^s·2^(e−15)·(1 + m/1024)（规格化）；f32 = (−1)^s·2^(e−127)·(1 + m/8388608)
//! 符号：s 符号位；e 指数位（f16 5 位、f32 8 位）；m 尾数（f16 10 位、f32 23 位）；偏置 f16 为 15、f32 为 127
//! 核心思想：按位搬移指数与尾数，分上溢（→Inf）、下溢（→0 或非规格化）、规格化三支；舍入用就近取偶，避免反复转换产生抖动

/// 半精度浮点值的位表示（避免用 `f32` 冒充 `f16` 造成精度误用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct F16(u16);

impl F16 {
    pub const ZERO: Self = Self(0x0000);
    pub const ONE: Self = Self(0x3C00);
    pub const MAX: Self = Self(0x7BFF);
    pub const MIN_POSITIVE_SUBNORMAL: Self = Self(0x0001);
    pub const INFINITY: Self = Self(0x7C00);
    pub const NAN: Self = Self(0x7E00);

    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    pub const fn to_bits(self) -> u16 {
        self.0
    }

    pub fn from_f32(v: f32) -> Self {
        Self(f32_to_f16_bits(v))
    }

    pub fn to_f32(self) -> f32 {
        f16_bits_to_f32(self.0)
    }

    pub fn is_finite(self) -> bool {
        (self.0 & 0x7C00) != 0x7C00
    }

    pub fn is_nan(self) -> bool {
        (self.0 & 0x7C00) == 0x7C00 && (self.0 & 0x03FF) != 0
    }

    /// 量化成 `f32` 后再回到 `f16`，用于验证往返误差。
    pub fn round_trip_error(self) -> f32 {
        (self.to_f32() - f16_bits_to_f32(f32_to_f16_bits(self.to_f32()))).abs()
    }
}

impl From<f32> for F16 {
    fn from(v: f32) -> Self {
        Self(f32_to_f16_bits(v))
    }
}

impl From<F16> for f32 {
    fn from(v: F16) -> Self {
        v.to_f32()
    }
}

/// `f32` → `f16` 位模式（RNE 舍入，溢出为 `±inf`，NaN 规范化为 `0x7E00`）。
pub fn f32_to_f16_bits(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mantissa = bits & 0x007F_FFFF;

    // 处理 NaN / Inf。
    if exp == 0xFF {
        return if mantissa != 0 { 0x7E00 } else { sign | 0x7C00 };
    }

    // 无偏指数。
    let unbiased = exp - 127;

    // 超过 half 能表示的最大指数：溢出到 inf。
    if unbiased > 15 {
        return sign | 0x7C00;
    }

    if unbiased >= -14 {
        // 正规数：10 位尾数，丢掉低 13 位，按 RNE 舍入。
        let half_exp = (unbiased + 15) as u32;
        let mut half_mant = mantissa >> 13;
        let round_bits = mantissa & 0x1FFF;
        let halfway = 0x1000;

        if round_bits > halfway || (round_bits == halfway && (half_mant & 1) == 1) {
            half_mant += 1;
            // 尾数进位可能把指数顶高一位（例如 65520 → inf）。
            if half_mant == 0x400 {
                let bumped = half_exp + 1;
                return if bumped >= 31 {
                    sign | 0x7C00
                } else {
                    sign | ((bumped as u16) << 10)
                };
            }
        }

        return sign | ((half_exp as u16) << 10) | (half_mant as u16);
    }

    if unbiased < -25 {
        // 小于 half 最小次正规数的一半：舍入到 0。
        return sign;
    }

    // 次正规数：把有效位移到「隐含 1」位置后右移，按 RNE 舍入。
    let shift = (-unbiased - 14) as u32; // 1..=11
    let full_mant = mantissa | 0x0080_0000; // 补上隐含位
    let total_shift = shift + 13;
    let mut half_mant = full_mant >> total_shift;
    let round_bits = full_mant & ((1u32 << total_shift) - 1);
    let halfway = 1u32 << (total_shift - 1);

    if round_bits > halfway || (round_bits == halfway && (half_mant & 1) == 1) {
        half_mant += 1;
    }

    // 舍入后进位成最小正规数（0x0400）也是正确的位模式，无需特判。
    sign | half_mant as u16
}

/// `f16` 位模式 → `f32`。
pub fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = (bits >> 10) & 0x1F;
    let mantissa = (bits & 0x03FF) as u32;

    if exp == 0 {
        if mantissa == 0 {
            return f32::from_bits(sign);
        }
        // 次正规数：值 = mantissa * 2^-24，左移到隐含位后再转 f32 正规数。
        let mut m = mantissa;
        let mut shifted = 0u32;
        while m & 0x0400 == 0 {
            m <<= 1;
            shifted += 1;
        }
        let frac = m & 0x03FF;
        // 1.f * 2^(-14 - shifted)，f32 指数域 = 127 + (-14 - shifted)。
        let f32_exp = (113 - shifted) << 23;
        return f32::from_bits(sign | f32_exp | (frac << 13));
    }

    if exp == 0x1F {
        return if mantissa != 0 {
            f32::from_bits(0x7FC0_0000)
        } else {
            f32::from_bits(sign | 0x7F80_0000)
        };
    }

    let f32_exp = (exp as u32 + (127 - 15)) << 23;
    f32::from_bits(sign | f32_exp | (mantissa << 13))
}

/// 便捷包装：`f32` → [`F16`]。
pub fn f32_to_f16(v: f32) -> F16 {
    F16(f32_to_f16_bits(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_bit_patterns() {
        assert_eq!(f32_to_f16_bits(0.0), 0x0000);
        assert_eq!(f32_to_f16_bits(1.0), 0x3C00);
        assert_eq!(f32_to_f16_bits(-2.0), 0xC000);
        assert_eq!(f32_to_f16_bits(0.5), 0x3800);
        assert_eq!(f32_to_f16_bits(65504.0), 0x7BFF);
        assert_eq!(f32_to_f16_bits(f32::INFINITY), 0x7C00);
        assert_eq!(f32_to_f16_bits(f32::NEG_INFINITY), 0xFC00);
    }

    #[test]
    fn overflow_goes_to_infinity() {
        // 65520 正好在 65504 与 65536 中间：RNE 进位到 inf。
        assert_eq!(f32_to_f16_bits(65520.0), 0x7C00);
        // 1e5 远超范围。
        assert_eq!(f32_to_f16_bits(1.0e5), 0x7C00);
        assert_eq!(f32_to_f16_bits(-1.0e5), 0xFC00);
        assert!(f32_to_f16(-70000.0).to_f32().is_infinite());
    }

    #[test]
    fn underflow_goes_to_zero() {
        assert_eq!(f32_to_f16_bits(1.0e-8), 0x0000);
        assert_eq!(f32_to_f16_bits(-1.0e-8), 0x8000);
    }

    #[test]
    fn subnormals_round_trip() {
        let smallest = f16_bits_to_f32(0x0001);
        assert!(smallest > 0.0 && smallest < 6.0e-5);
        assert_eq!(f32_to_f16_bits(smallest), 0x0001);

        // 次正规数区间内的几个值都要能原样往返。
        for bits in [0x0001u16, 0x0003, 0x0100, 0x03FF, 0x0400] {
            let v = f16_bits_to_f32(bits);
            assert_eq!(f32_to_f16_bits(v), bits, "bits {bits:#06x} via {v}");
        }
    }

    #[test]
    fn nan_is_canonical() {
        assert_eq!(f32_to_f16_bits(f32::NAN), 0x7E00);
        assert!(F16::from_bits(0x7E00).is_nan());
        assert!(!F16::from_bits(0x7C00).is_nan());
        assert!(!F16::from_bits(0x7C00).is_finite());
    }

    #[test]
    fn round_trip_is_exact_for_representable_values() {
        let values = [
            0.0, 1.0, -1.0, 0.1, 2.5, -3.75, 1024.0, 0.000_1, 65504.0,
        ];
        for v in values {
            let bits = f32_to_f16_bits(v);
            let back = f16_bits_to_f32(bits);
            let again = f32_to_f16_bits(back);
            assert_eq!(bits, again, "value {v}");
        }
    }

    #[test]
    fn rounding_is_nearest_even() {
        // 1.0 的下一个 half 是 1.0009765625，步长 0.0009765625。
        let step = 0.000_976_562_5_f32;
        let mid = 1.0 + step * 0.5;
        // 正好在中点：偶数尾数（1.0 尾数为 0）胜出。
        assert_eq!(f32_to_f16_bits(mid), f32_to_f16_bits(1.0));
        // 略高于中点：进位。
        assert_eq!(f32_to_f16_bits(mid + step * 0.1), f32_to_f16_bits(1.0 + step));

        // 3.0 的下一个值是 3.001953125，中点应舍到 3.0（偶数）。
        let step3 = 0.001_953_125_f32;
        assert_eq!(f32_to_f16_bits(3.0 + step3 * 0.5), f32_to_f16_bits(3.0));
    }

    #[test]
    fn max_and_min_constants() {
        assert_eq!(F16::MAX.to_f32(), 65504.0);
        assert_eq!(F16::ONE.to_f32(), 1.0);
        assert_eq!(F16::ZERO.to_f32(), 0.0);
        assert!(F16::MIN_POSITIVE_SUBNORMAL.to_f32() > 0.0);
        assert!(F16::INFINITY.to_f32().is_infinite());
    }

    #[test]
    fn negative_zero_is_preserved() {
        assert_eq!(f32_to_f16_bits(-0.0), 0x8000);
        assert!(f16_bits_to_f32(0x8000).is_sign_negative());
        assert_eq!(f16_bits_to_f32(0x8000), 0.0);
    }
}