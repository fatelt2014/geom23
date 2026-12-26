//! 位运算（大模块 8 的第二块）。
//!
//! 家族里位运算只出现在三类场景：颜色打包、哈希、GPU 缓冲里做整型 flag，
//! 因此这里的接口直接吃 `&[u64]`，不与 f64 数组混。

/// 逐元素按位与。
pub fn bit_and(lhs: &[u64], rhs: &[u64]) -> Vec<u64> {
    zip(lhs, rhs, |a, b| a & b)
}

/// 逐元素按位或。
pub fn bit_or(lhs: &[u64], rhs: &[u64]) -> Vec<u64> {
    zip(lhs, rhs, |a, b| a | b)
}

/// 逐元素按位异或。
pub fn bit_xor(lhs: &[u64], rhs: &[u64]) -> Vec<u64> {
    zip(lhs, rhs, |a, b| a ^ b)
}

/// 逐元素按位取反。
pub fn bit_not(values: &[u64]) -> Vec<u64> {
    values.iter().map(|&v| !v).collect()
}

/// 左移（`shift >= 64` 结果为 0，避免 UB 语义差异）。
pub fn shift_left(values: &[u64], shift: u32) -> Vec<u64> {
    values
        .iter()
        .map(|&v| if shift >= 64 { 0 } else { v << shift })
        .collect()
}

/// 逻辑右移（`shift >= 64` 结果为 0）。
pub fn shift_right(values: &[u64], shift: u32) -> Vec<u64> {
    values
        .iter()
        .map(|&v| if shift >= 64 { 0 } else { v >> shift })
        .collect()
}

/// 逐元素取第 `bit` 位。
pub fn test_bit(values: &[u64], bit: u32) -> Vec<bool> {
    values
        .iter()
        .map(|&v| bit < 64 && (v >> bit) & 1 == 1)
        .collect()
}

/// 置位，返回新向量。
pub fn set_bit(values: &[u64], bit: u32) -> Vec<u64> {
    values
        .iter()
        .map(|&v| if bit < 64 { v | (1u64 << bit) } else { v })
        .collect()
}

/// 清位，返回新向量。
pub fn clear_bit(values: &[u64], bit: u32) -> Vec<u64> {
    values
        .iter()
        .map(|&v| if bit < 64 { v & !(1u64 << bit) } else { v })
        .collect()
}

/// 逐元素 popcount。
pub fn popcount(values: &[u64]) -> Vec<u32> {
    values.iter().map(|v| v.count_ones()).collect()
}

/// 逐元素前导零个数。
pub fn leading_zeros(values: &[u64]) -> Vec<u32> {
    values.iter().map(|v| v.leading_zeros()).collect()
}

fn zip<F>(lhs: &[u64], rhs: &[u64], mut op: F) -> Vec<u64>
where
    F: FnMut(u64, u64) -> u64,
{
    lhs.iter()
        .zip(rhs.iter())
        .map(|(&a, &b)| op(a, b))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_ops_basic() {
        assert_eq!(bit_and(&[0b1100], &[0b1010]), vec![0b1000]);
        assert_eq!(bit_or(&[0b1100], &[0b1010]), vec![0b1110]);
        assert_eq!(bit_xor(&[0b1100], &[0b1010]), vec![0b0110]);
        assert_eq!(bit_not(&[0]), vec![u64::MAX]);
    }

    #[test]
    fn shifts_are_guarded() {
        assert_eq!(shift_left(&[1], 3), vec![8]);
        assert_eq!(shift_left(&[1], 64), vec![0]);
        assert_eq!(shift_right(&[8], 3), vec![1]);
        assert_eq!(popcount(&[0b1011]), vec![3]);
        assert_eq!(test_bit(&[0b100], 2), vec![true]);
    }
}
