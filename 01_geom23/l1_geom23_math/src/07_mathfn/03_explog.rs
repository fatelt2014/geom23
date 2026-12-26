//! 指数与对数（大模块 7 的第三块）。

use multiversion::multiversion;

use crate::array::Array;
use crate::ufunc::{map_binary_direct, map_unary_direct};

/// 校验 `sqrt_into` / `rsqrt_into` 的输入输出同形（与二元原地算子的形状校验同口径）。
fn same_shape(lhs: &Array, rhs: &Array) -> crate::error::MathResult<()> {
    if lhs.shape() != rhs.shape() {
        return Err(crate::error::MathError::ShapeMismatch {
            lhs: lhs.shape().to_vec(),
            rhs: rhs.shape().to_vec(),
        });
    }
    Ok(())
}

/// e 为底的指数。
pub fn exp(array: &Array) -> Array {
    map_unary_direct(array, f64::exp)
}

/// 2 为底的指数。
pub fn exp2(array: &Array) -> Array {
    map_unary_direct(array, f64::exp2)
}

/// `exp(x) - 1`，小 x 时保精度。
pub fn expm1(array: &Array) -> Array {
    map_unary_direct(array, f64::exp_m1)
}

/// 自然对数（负数得 NaN，0 得 -inf）。
pub fn log(array: &Array) -> Array {
    map_unary_direct(array, f64::ln)
}

/// 2 为底的对数。
pub fn log2(array: &Array) -> Array {
    map_unary_direct(array, f64::log2)
}

/// 10 为底的对数。
pub fn log10(array: &Array) -> Array {
    map_unary_direct(array, f64::log10)
}

/// `ln(1 + x)`，小 x 时保精度。
pub fn log1p(array: &Array) -> Array {
    map_unary_direct(array, f64::ln_1p)
}

/// 平方根。
pub fn sqrt(array: &Array) -> Array {
    map_unary_direct(array, f64::sqrt)
}

/// 平方根并写入预分配输出（零分配热路径）；形状必须一致。
///
/// 运行时分发 AVX-512 / AVX2：`sqrtpd` 一次算 8 / 4 个 f64，摆脱标量 `sqrtsd` 的吞吐瓶颈
/// （`06_math_perf --suite f64` 里带宽从 17 GB/s 提到内存带宽档）。
#[multiversion(targets("x86_64+avx512f", "x86_64+avx2"))]
pub fn sqrt_into(array: &Array, out: &mut Array) -> crate::error::MathResult<()> {
    same_shape(array, out)?;
    for (v, slot) in array.data().iter().zip(out.data_mut().iter_mut()) {
        *slot = v.sqrt();
    }
    Ok(())
}

/// 平方根倒数 `1 / √x`（批量，逐元素）。
///
/// 无分支 `1.0 / v.sqrt()`：保持 IEEE 语义（0 → +inf，负数 → NaN，inf → 0，NaN → NaN），
/// 且便于编译器自动向量化为 `vsqrtpd` + `vdivpd`。
pub fn rsqrt(array: &Array) -> Array {
    map_unary_direct(array, |v| 1.0 / v.sqrt())
}

/// 平方根倒数并写入预分配输出（零分配热路径）；形状必须一致。
///
/// 与分配版同为 `1.0 / v.sqrt()`（逐位一致），运行时分发 AVX-512 / AVX2 向量化。
#[multiversion(targets("x86_64+avx512f", "x86_64+avx2"))]
pub fn rsqrt_into(array: &Array, out: &mut Array) -> crate::error::MathResult<()> {
    same_shape(array, out)?;
    for (v, slot) in array.data().iter().zip(out.data_mut().iter_mut()) {
        *slot = 1.0 / v.sqrt();
    }
    Ok(())
}

/// 立方根（负输入返回负根，与 NumPy `cbrt` 一致）。
pub fn cbrt(array: &Array) -> Array {
    map_unary_direct(array, f64::cbrt)
}

/// 直角三角形斜边 `sqrt(x² + y²)`，内部避免溢出。
pub fn hypot(lhs: &Array, rhs: &Array) -> crate::error::MathResult<Array> {
    map_binary_direct(lhs, rhs, f64::hypot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_log_round_trip() {
        let a = Array::vector(vec![1.0, 2.0, 4.0]);
        let logged = log2(&a);
        assert_eq!(logged.data(), &[0.0, 1.0, 2.0]);
        let back = exp2(&logged);
        assert_eq!(back.data(), &[1.0, 2.0, 4.0]);
        assert!(crate::error::approx_eq(
            cbrt(&Array::vector(vec![-8.0])).data()[0],
            -2.0
        ));
    }

    #[test]
    fn hypot_is_stable() {
        let a = Array::vector(vec![3.0, 1e200]);
        let b = Array::vector(vec![4.0, 1e200]);
        let h = hypot(&a, &b).unwrap();
        assert!(crate::error::approx_eq(h.data()[0], 5.0));
        assert!(h.data()[1].is_finite());
    }

    #[test]
    fn rsqrt_matches_exact_inverse_sqrt() {
        let mut values = Vec::new();
        for exp in -300..=300 {
            values.push(10f64.powi(exp));
            values.push(3.7 * 10f64.powi(exp));
        }
        let input = Array::vector(values);
        let got = rsqrt(&input);
        let mut max_rel = 0.0f64;
        for (v, g) in input.data().iter().zip(got.data().iter()) {
            let expect = 1.0 / v.sqrt();
            let rel = ((g - expect) / expect).abs();
            if !rel.is_finite() || rel > max_rel {
                max_rel = rel;
            }
        }
        assert!(max_rel <= 1e-5, "rsqrt 最大相对误差 {max_rel:e} 超过 1e-5");

        // 边界：0 → +inf，负数 → NaN，inf → 0，NaN → NaN（与 1/sqrt 语义一致）。
        let edges = Array::vector(vec![0.0, -4.0, f64::INFINITY, f64::NAN]);
        let out = rsqrt(&edges);
        assert!(out.data()[0].is_infinite() && out.data()[0] > 0.0);
        assert!(out.data()[1].is_nan());
        assert_eq!(out.data()[2], 0.0);
        assert!(out.data()[3].is_nan());

        // 零分配版：写入预分配输出，与分配版逐位一致；形状不符报错。
        let finite = Array::vector(vec![0.5, 2.0, 9.0]);
        let mut out_buf = Array::zeros(&[3]);
        sqrt_into(&finite, &mut out_buf).unwrap();
        assert_eq!(out_buf.data(), sqrt(&finite).data());
        rsqrt_into(&finite, &mut out_buf).unwrap();
        assert_eq!(out_buf.data(), rsqrt(&finite).data());
        assert!(sqrt_into(&edges, &mut Array::zeros(&[2, 2])).is_err());
        assert!(rsqrt_into(&edges, &mut Array::zeros(&[1])).is_err());
    }
}
