// 代码风格鸿蒙化
// USD 未涉及：f32 是渲染内部热路径口径，契约存储与交换仍为 f64（00_doc/00_契约.md §2.2）
//! 渲染热路径 f32 批量数学（不改变 `Array` / 契约的 f64 存储与交换口径）。
//!
//! 提供 8 个零分配批量内核，对应 5000 万面模型顶点负载的 8 个热点：
//! 顶点变换、`(N,4)×(4,4)`、逐元素加法、逐元素裁剪、逐行 4 元素点积、
//! 逐行归一化、批量平方根、批量倒数平方根。
//!
//! 全部函数只读写调用方传入的切片，不分配内存；长度不符返回
//! [`crate::error::MathError::ShapeMismatch`]。浮点语义遵循 IEEE 754（`sqrt` 负数得 NaN，
//! `rsqrt` 0 得 +inf、负数得 NaN，裁剪的 NaN 原样保留）。
//!
//! P5-B 运行时分发（`multiversion`，不改 crate 的 `#![forbid(unsafe_code)]`）：
//! 计算密集型内核 `transform_points_into` / `matmul4_into` / `dot4_rows_into` /
//! `normalize_points_into` / `rsqrt_into` / `sqrt_into` 生成 `avx512f` + `avx2` 版本，
//! 运行时按 CPU 指令集选择，缺省回退基线 SSE2；`clip_into` 仅生成 AVX2 版本（8 路，
//! 不启用 AVX-512：20M 交错微基准 AVX2 28.35 GB/s、AVX-512 24.16 GB/s），`add_into` 保持基线 SSE2。

use crate::error::{MathError, MathResult};
use multiversion::multiversion;

/// f32 归一化判定零向量的阈值（长度小于它视为零向量，原样写回）。
pub const SINGULAR_EPS_F32: f32 = 1e-6;

fn same_len(lhs: usize, rhs: usize) -> MathResult<()> {
    if lhs != rhs {
        return Err(MathError::ShapeMismatch {
            lhs: vec![lhs],
            rhs: vec![rhs],
        });
    }
    Ok(())
}

/// 变换单个 f32 点（齐次 w = 1，含透视除法；w = 0 时按 w = 1 处理）。
#[inline]
pub fn transform_point(point: [f32; 3], matrix: &[[f32; 4]; 4]) -> [f32; 3] {
    let [r0, r1, r2, r3] = *matrix;
    let (x, y, z) = (point[0], point[1], point[2]);
    let ox = x * r0[0] + y * r1[0] + z * r2[0] + r3[0];
    let oy = x * r0[1] + y * r1[1] + z * r2[1] + r3[1];
    let oz = x * r0[2] + y * r1[2] + z * r2[2] + r3[2];
    let ow = x * r0[3] + y * r1[3] + z * r2[3] + r3[3];
    let safe_w = if ow == 0.0 { 1.0 } else { ow };
    let inv_w = 1.0 / safe_w;
    [ox * inv_w, oy * inv_w, oz * inv_w]
}

/// 批量变换 f32 点并写入 `out`（长度必须一致，零分配）。
#[multiversion(targets("x86_64+avx512f", "x86_64+avx2"))]
pub fn transform_points_into(
    points: &[[f32; 3]],
    matrix: &[[f32; 4]; 4],
    out: &mut [[f32; 3]],
) -> MathResult<()> {
    same_len(points.len(), out.len())?;
    let [r0, r1, r2, r3] = *matrix;
    for (p, slot) in points.iter().zip(out.iter_mut()) {
        let (x, y, z) = (p[0], p[1], p[2]);
        let ox = x * r0[0] + y * r1[0] + z * r2[0] + r3[0];
        let oy = x * r0[1] + y * r1[1] + z * r2[1] + r3[1];
        let oz = x * r0[2] + y * r1[2] + z * r2[2] + r3[2];
        let ow = x * r0[3] + y * r1[3] + z * r2[3] + r3[3];
        let safe_w = if ow == 0.0 { 1.0 } else { ow };
        let inv_w = 1.0 / safe_w;
        *slot = [ox * inv_w, oy * inv_w, oz * inv_w];
    }
    Ok(())
}

/// 批量 `(N,4) × (4,4)` 行向量乘矩阵（不含透视除法），写入 `out`（零分配）。
///
/// `rows` 与 `out` 长度必须相等且是 4 的倍数（行主序连续存放）。
#[multiversion(targets("x86_64+avx512f", "x86_64+avx2"))]
pub fn matmul4_into(rows: &[f32], matrix: &[[f32; 4]; 4], out: &mut [f32]) -> MathResult<()> {
    same_len(rows.len(), out.len())?;
    if rows.len() % 4 != 0 {
        return Err(MathError::ShapeMismatch {
            lhs: vec![rows.len() / 4, rows.len() % 4],
            rhs: vec![4, 4],
        });
    }
    let [m0, m1, m2, m3] = *matrix;
    for (lrow, orow) in rows.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        let (x0, x1, x2, x3) = (lrow[0], lrow[1], lrow[2], lrow[3]);
        orow[0] = x0 * m0[0] + x1 * m1[0] + x2 * m2[0] + x3 * m3[0];
        orow[1] = x0 * m0[1] + x1 * m1[1] + x2 * m2[1] + x3 * m3[1];
        orow[2] = x0 * m0[2] + x1 * m1[2] + x2 * m2[2] + x3 * m3[2];
        orow[3] = x0 * m0[3] + x1 * m1[3] + x2 * m2[3] + x3 * m3[3];
    }
    Ok(())
}

/// 逐元素 f32 加法并写入 `out`（三者长度一致，零分配）。
pub fn add_into(lhs: &[f32], rhs: &[f32], out: &mut [f32]) -> MathResult<()> {
    same_len(lhs.len(), rhs.len())?;
    same_len(lhs.len(), out.len())?;
    for ((a, b), slot) in lhs.iter().zip(rhs.iter()).zip(out.iter_mut()) {
        *slot = a + b;
    }
    Ok(())
}

/// 逐元素 f32 裁剪到 `[low, high]` 并写入 `out`（零分配；NaN 输入原样保留）。
#[multiversion(targets("x86_64+avx2"))]
pub fn clip_into(src: &[f32], low: f32, high: f32, out: &mut [f32]) -> MathResult<()> {
    same_len(src.len(), out.len())?;
    let (lo, hi) = if low <= high {
        (low, high)
    } else {
        (high, low)
    };
    for (v, slot) in src.iter().zip(out.iter_mut()) {
        *slot = if *v < lo {
            lo
        } else if *v > hi {
            hi
        } else {
            *v
        };
    }
    Ok(())
}

/// 批量逐行 4 元素点积：`rows` 为 `(N,4)` 行主序，`out` 为 `N` 个结果（零分配）。
#[multiversion(targets("x86_64+avx512f", "x86_64+avx2"))]
pub fn dot4_rows_into(rows: &[f32], axis: [f32; 4], out: &mut [f32]) -> MathResult<()> {
    if out.len().checked_mul(4) != Some(rows.len()) {
        return Err(MathError::ShapeMismatch {
            lhs: vec![rows.len()],
            rhs: vec![out.len() * 4],
        });
    }
    let (a0, a1, a2, a3) = (axis[0], axis[1], axis[2], axis[3]);
    for (row, slot) in rows.chunks_exact(4).zip(out.iter_mut()) {
        *slot = row[0] * a0 + row[1] * a1 + row[2] * a2 + row[3] * a3;
    }
    Ok(())
}

/// 一维点积（长度一致，零分配）：8 路独立累加打破串行依赖，最后树形归约。
pub fn dot_f32_slice(lhs: &[f32], rhs: &[f32]) -> MathResult<f32> {
    same_len(lhs.len(), rhs.len())?;
    let mut acc = [0.0f32; 8];
    let l_chunks = lhs.chunks_exact(8);
    let r_chunks = rhs.chunks_exact(8);
    let tail_l = l_chunks.remainder();
    let tail_r = r_chunks.remainder();
    let mut tail = 0.0f32;
    for (lc, rc) in l_chunks.zip(r_chunks) {
        for k in 0..8 {
            acc[k] += lc[k] * rc[k];
        }
    }
    for (a, b) in tail_l.iter().zip(tail_r.iter()) {
        tail += a * b;
    }
    Ok(((acc[0] + acc[4]) + (acc[1] + acc[5])) + ((acc[2] + acc[6]) + (acc[3] + acc[7])) + tail)
}

/// 归一化单个 f32 三维向量；长度小于 [`SINGULAR_EPS_F32`] 返回 `None`。
///
/// 先按最大分量缩放再求模，避免 `x²+y²+z²` 在 1e20 量级溢出成 inf。
#[inline]
pub fn normalize_vector(v: [f32; 3]) -> Option<[f32; 3]> {
    let (x, y, z) = (v[0], v[1], v[2]);
    let max = x.abs().max(y.abs()).max(z.abs());
    if max == 0.0 || !max.is_finite() {
        return None;
    }
    let (sx, sy, sz) = (x / max, y / max, z / max);
    let scaled_len = (sx * sx + sy * sy + sz * sz).sqrt();
    if !scaled_len.is_finite() || max * scaled_len < SINGULAR_EPS_F32 {
        return None;
    }
    let inv = 1.0 / scaled_len;
    Some([sx * inv, sy * inv, sz * inv])
}

/// 批量归一化 f32 点并写入 `out`（长度必须一致；零向量原样写回，零分配）。
#[multiversion(targets("x86_64+avx512f", "x86_64+avx2"))]
pub fn normalize_points_into(points: &[[f32; 3]], out: &mut [[f32; 3]]) -> MathResult<()> {
    same_len(points.len(), out.len())?;
    for (p, slot) in points.iter().zip(out.iter_mut()) {
        let (x, y, z) = (p[0], p[1], p[2]);
        let len = (x * x + y * y + z * z).sqrt();
        let inv = if len < SINGULAR_EPS_F32 {
            1.0
        } else {
            1.0 / len
        };
        *slot = [x * inv, y * inv, z * inv];
    }
    Ok(())
}

/// 逐元素 f32 平方根并写入 `out`（长度一致，零分配；负数得 NaN）。
#[multiversion(targets("x86_64+avx512f", "x86_64+avx2"))]
pub fn sqrt_into(src: &[f32], out: &mut [f32]) -> MathResult<()> {
    same_len(src.len(), out.len())?;
    for (v, slot) in src.iter().zip(out.iter_mut()) {
        *slot = v.sqrt();
    }
    Ok(())
}

/// 逐元素 f32 平方根倒数 `1 / √x` 并写入 `out`（长度一致，零分配）。
///
/// 无分支写法（`1.0 / v.sqrt()`），保持 IEEE 语义（0 → +inf，负数 → NaN），
/// 便于编译器自动向量化为 `vsqrtps` + `vdivps`。
#[multiversion(targets("x86_64+avx512f", "x86_64+avx2"))]
pub fn rsqrt_into(src: &[f32], out: &mut [f32]) -> MathResult<()> {
    same_len(src.len(), out.len())?;
    for (v, slot) in src.iter().zip(out.iter_mut()) {
        *slot = 1.0 / v.sqrt();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix() -> [[f32; 4]; 4] {
        [
            [0.92, 0.10, -0.05, 0.0001],
            [-0.08, 0.85, 0.22, -0.00005],
            [0.04, -0.15, 0.78, 0.000025],
            [12.0, -7.0, 3.5, 1.0],
        ]
    }

    #[test]
    fn transform_and_matmul4_match_reference() {
        let pts = [[1.0f32, 2.0, 3.0], [-4.0, 0.5, 2.5], [0.0, 0.0, 0.0]];
        let m = matrix();
        let mut out = [[0.0f32; 3]; 3];
        transform_points_into(&pts, &m, &mut out).unwrap();
        for (p, got) in pts.iter().zip(out.iter()) {
            let expect = transform_point(*p, &m);
            for k in 0..3 {
                assert!((expect[k] - got[k]).abs() < 1e-5);
            }
        }
        // w = 0 时按 w = 1 处理。
        let mut zero_w = m;
        zero_w[0][3] = 0.0;
        zero_w[1][3] = 0.0;
        zero_w[2][3] = 0.0;
        zero_w[3][3] = 0.0;
        let got = transform_point([1.0, 1.0, 1.0], &zero_w);
        assert!(got.iter().all(|v| v.is_finite()));

        let rows: Vec<f32> = vec![1.0, 2.0, 3.0, 1.0, -2.0, 0.5, 1.5, 1.0];
        let mut out4 = vec![0.0f32; 8];
        matmul4_into(&rows, &m, &mut out4).unwrap();
        for r in 0..2 {
            for c in 0..4 {
                let mut acc = 0.0f64;
                for k in 0..4 {
                    acc += rows[r * 4 + k] as f64 * m[k][c] as f64;
                }
                assert!((acc - out4[r * 4 + c] as f64).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn elementwise_and_clip_and_errors() {
        let a = [1.0f32, 2.0, 3.0, 4.0];
        let b = [10.0f32, 20.0, 30.0, 40.0];
        let mut out = [0.0f32; 4];
        add_into(&a, &b, &mut out).unwrap();
        assert_eq!(out, [11.0, 22.0, 33.0, 44.0]);

        let src = [-2.0f32, 0.0, 4.0, f32::NAN];
        clip_into(&src, 0.0, 3.0, &mut out).unwrap();
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], 0.0);
        assert_eq!(out[2], 3.0);
        assert!(out[3].is_nan());

        assert!(add_into(&a, &b[..3], &mut out).is_err());
        assert!(clip_into(&src[..3], 0.0, 1.0, &mut out).is_err());
        assert!(matmul4_into(&a, &matrix(), &mut [0.0; 5]).is_err());
        assert!(matmul4_into(&[1.0f32; 5], &matrix(), &mut [0.0; 5]).is_err());
    }

    #[test]
    fn dot_normalize_and_sqrt_family() {
        let rows = [1.0f32, 2.0, 3.0, 4.0, 2.0, -1.0, 0.5, 3.0];
        let axis = [0.3f32, -0.7, 0.5, 0.2];
        let mut dots = [0.0f32; 2];
        dot4_rows_into(&rows, axis, &mut dots).unwrap();
        assert!((dots[0] - (0.3 + 2.0 * -0.7 + 3.0 * 0.5 + 4.0 * 0.2)).abs() < 1e-6);
        assert!((dots[1] - (2.0 * 0.3 - 1.0 * -0.7 + 0.5 * 0.5 + 3.0 * 0.2)).abs() < 1e-6);
        assert!(dot4_rows_into(&rows, axis, &mut [0.0f32; 1]).is_err());

        let lhs: Vec<f32> = (0..20).map(|i| i as f32 * 0.25).collect();
        let rhs: Vec<f32> = (0..20).map(|i| 1.0 + i as f32 * 0.1).collect();
        let expect: f32 = lhs.iter().zip(rhs.iter()).map(|(a, b)| a * b).sum();
        let got = dot_f32_slice(&lhs, &rhs).unwrap();
        assert!((got - expect).abs() < 1e-3);

        let pts = [[3.0f32, 4.0, 0.0], [0.0, 0.0, 0.0]];
        let mut norms = [[0.0f32; 3]; 2];
        normalize_points_into(&pts, &mut norms).unwrap();
        assert!((norms[0][0] - 0.6).abs() < 1e-6 && (norms[0][1] - 0.8).abs() < 1e-6);
        assert_eq!(norms[1], [0.0, 0.0, 0.0]);
        assert!(normalize_vector([0.0, 0.0, 0.0]).is_none());

        let positive = [2.0f32, 4.0, 9.0];
        let mut roots = [0.0f32; 3];
        sqrt_into(&positive, &mut roots).unwrap();
        assert!((roots[0] - 2.0f32.sqrt()).abs() < 1e-7);
        assert!((roots[2] - 3.0).abs() < 1e-7);
        rsqrt_into(&positive, &mut roots).unwrap();
        assert!((roots[0] - 1.0 / 2.0f32.sqrt()).abs() < 1e-7);
        assert!((roots[1] - 0.5).abs() < 1e-7);
        assert!((roots[2] - 1.0 / 3.0).abs() < 1e-7);

        let edges = [0.0f32, -4.0, f32::INFINITY];
        rsqrt_into(&edges, &mut roots).unwrap();
        assert!(roots[0].is_infinite() && roots[0] > 0.0);
        assert!(roots[1].is_nan());
        assert_eq!(roots[2], 0.0);
        sqrt_into(&edges, &mut roots).unwrap();
        assert_eq!(roots[0], 0.0);
        assert!(roots[1].is_nan());
        assert!(roots[2].is_infinite() && roots[2] > 0.0);
        assert!(sqrt_into(&edges[..2], &mut roots).is_err());
    }
}
