//! 数据类型与标量转换（大模块 1「数据类型」，对齐 NumPy 的 dtype 概念）。
//!
//! 存储与交换一律 f64（§2.2），其它宽度只在喂 GPU 缓冲、写文件这类边界出现，
//! 所以这里的转换函数都是"一次性扫描、产出紧凑 `Vec`"，不做视图。

use crate::error::{MathError, MathResult};

/// 标量类型标签。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DType {
    /// 64 位浮点（家族默认）。
    F64,
    /// 32 位浮点（GPU 上传用）。
    F32,
    /// 64 位有符号整数。
    I64,
    /// 32 位有符号整数。
    I32,
    /// 32 位无符号整数。
    U32,
    /// 8 位无符号整数（像素通道）。
    U8,
    /// 布尔，按 1 字节存。
    Bool,
}

impl DType {
    /// 全部类型，按"宽度 + 有符号性"排列。
    pub const ALL: [Self; 7] = [
        Self::F64,
        Self::F32,
        Self::I64,
        Self::I32,
        Self::U32,
        Self::U8,
        Self::Bool,
    ];

    /// 单元素字节数。
    pub const fn size_of(self) -> usize {
        match self {
            Self::F64 | Self::I64 => 8,
            Self::F32 | Self::I32 | Self::U32 => 4,
            Self::U8 | Self::Bool => 1,
        }
    }

    /// 推荐对齐字节数（SIMD 后端按它切块）。
    pub const fn alignment(self) -> usize {
        self.size_of()
    }

    /// 是否浮点。
    pub const fn is_float(self) -> bool {
        matches!(self, Self::F64 | Self::F32)
    }

    /// 是否整数（含无符号）。
    pub const fn is_integer(self) -> bool {
        matches!(self, Self::I64 | Self::I32 | Self::U32 | Self::U8)
    }

    /// 是否布尔。
    pub const fn is_bool(self) -> bool {
        matches!(self, Self::Bool)
    }

    /// 小写名字，与 NumPy 的 `dtype.name` 对齐。
    pub const fn name(self) -> &'static str {
        match self {
            Self::F64 => "float64",
            Self::F32 => "float32",
            Self::I64 => "int64",
            Self::I32 => "int32",
            Self::U32 => "uint32",
            Self::U8 => "uint8",
            Self::Bool => "bool",
        }
    }
}

/// 混合运算的结果类型，口径对齐 NumPy `promote_types`（在 7 种 dtype 的子集上逐格钉死）。
///
/// - 布尔是单位元：`Bool + X = X`；
/// - 浮点恒胜过整数；`F32` 只有配 `Bool / U8` 时仍是 `F32`——`I32 / U32 / I64`
///   都超出 f32 的 24 位尾数可精确表示范围，按 NumPy 提升到 `F64`；
/// - 整数同号取宽者，混号取能同时容纳两者的有符号宽度：`U32 + I32 → I64`（不是 `I32`）。
pub fn promote(lhs: DType, rhs: DType) -> DType {
    use DType::{Bool, F32, F64, I32, I64, U32, U8};
    if lhs == rhs {
        return lhs;
    }
    if lhs == F64 || rhs == F64 {
        return F64;
    }
    if lhs == F32 || rhs == F32 {
        let other = if lhs == F32 { rhs } else { lhs };
        return if matches!(other, Bool | U8) { F32 } else { F64 };
    }
    match (lhs, rhs) {
        (Bool, other) | (other, Bool) => other,
        (U32, I32) | (I32, U32) => I64,
        (I64, _) | (_, I64) => I64,
        (I32, _) | (_, I32) => I32,
        (U32, _) | (_, U32) => U32,
        _ => U8,
    }
}

/// f64 → f32。
pub fn to_f32(values: &[f64]) -> Vec<f32> {
    values.iter().map(|&v| v as f32).collect()
}

/// f32 → f64。
pub fn to_f64(values: &[f32]) -> Vec<f64> {
    values.iter().map(|&v| f64::from(v)).collect()
}

/// f64 → i64（四舍五入到最近整数）；NaN / 无穷返回 [`MathError::NotFinite`]。
pub fn to_i64(values: &[f64]) -> MathResult<Vec<i64>> {
    let mut out = Vec::with_capacity(values.len());
    for &v in values {
        if !v.is_finite() {
            return Err(MathError::NotFinite);
        }
        out.push(v.round() as i64);
    }
    Ok(out)
}

/// f64 → u8（夹取 0..=255）。
pub fn to_u8_clamped(values: &[f64]) -> Vec<u8> {
    values
        .iter()
        .map(|&v| v.clamp(0.0, 255.0).round() as u8)
        .collect()
}

/// f64 → bool（非零为真，NaN 为真）。
pub fn to_bool(values: &[f64]) -> Vec<bool> {
    values.iter().map(|&v| v != 0.0).collect()
}

/// bool → f64（0.0 / 1.0），`ufunc` 与掩码运算的统一表示。
pub fn from_bool(values: &[bool]) -> Vec<f64> {
    values.iter().map(|&b| if b { 1.0 } else { 0.0 }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promote_matches_numpy_lattice() {
        use DType::{Bool, F32, F64, I32, I64, U32, U8};
        // 交换律与幂等。
        for a in DType::ALL {
            assert_eq!(promote(a, a), a);
            for b in DType::ALL {
                assert_eq!(promote(a, b), promote(b, a), "{a:?} vs {b:?}");
            }
        }
        assert_eq!(promote(U8, Bool), U8);
        assert_eq!(promote(U8, U32), U32);
        assert_eq!(promote(U8, I32), I32);
        assert_eq!(promote(U8, I64), I64);
        assert_eq!(promote(U32, I32), I64);
        assert_eq!(promote(U32, I64), I64);
        assert_eq!(promote(I32, I64), I64);
        assert_eq!(promote(F32, F64), F64);
        assert_eq!(promote(U8, F32), F32);
        assert_eq!(promote(I32, F32), F64);
        assert_eq!(promote(U32, F32), F64);
        assert_eq!(promote(I64, F32), F64);
        assert_eq!(promote(I64, F64), F64);
    }

    #[test]
    fn to_i64_rejects_non_finite() {
        assert!(to_i64(&[1.4, 2.6]).is_ok());
        assert_eq!(to_i64(&[f64::NAN]), Err(MathError::NotFinite));
    }
}
