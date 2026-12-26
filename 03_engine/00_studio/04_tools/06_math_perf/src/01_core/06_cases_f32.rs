// 代码风格鸿蒙化
// USD 未涉及：f32 渲染热路径性能用例（契约存储与交换仍为 f64）
//! f32 渲染热路径性能用例（`geom23_math::render_f32`，对应 5000 万面模型顶点负载）。
//!
//! 8 条用例与 f64 套件一一对应，流量按 f32 口径（每元素 4 B；三维点 12 B）计算：
//! 1. 顶点变换 `transform_points_into`；2. `(N,4)×(4,4)` `matmul4_into`；
//! 3. 逐元素加法 `add_into`；4. 逐元素裁剪 `clip_into`；5. 逐行 4 元素点积 `dot4_rows_into`；
//! 6. 逐行归一化 `normalize_points_into`；7. 批量平方根 `sqrt_into`；8. 批量倒数平方根 `rsqrt_into`。
//!
//! 误差口径：f32 相对误差 `max(|Δ| / max(1, |期望值|))`（f32 坐标 ~100 时 1 ULP 就有 7.6e-6，
//! 绝对误差会随量级放大；相对误差对照 1e-5 优秀线更合理）。

use std::hint::black_box;

use geom23_math::render_f32;

use crate::alloc::{self, AllocSnapshot};
use crate::cases::{CaseReport, ParallelReport, Workload, CLIP_HIGH, CLIP_LOW};
use crate::harness::{self, Timing};

fn bump(max_err: &mut f64, diff: f64) {
    if !diff.is_finite() {
        *max_err = f64::INFINITY;
    } else if diff > *max_err {
        *max_err = diff;
    }
}

fn bump_rel(max_err: &mut f64, expect: f64, actual: f64) {
    let scale = expect.abs().max(1.0);
    bump(max_err, (expect - actual).abs() / scale);
}

fn points_f32(points: &[geom23_math::base::Point3D]) -> Vec<[f32; 3]> {
    points
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect()
}

fn vals_f32(vals: &[f64]) -> Vec<f32> {
    vals.iter().map(|&v| v as f32).collect()
}

fn matrix_f32(m: &geom23_math::mat::Mat4) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] = m.rows[r][c] as f32;
        }
    }
    out
}

fn ref_point_transform_f32(points: &[[f32; 3]], m: &[[f32; 4]; 4], got: &[[f32; 3]]) -> f64 {
    let mut max_err = 0.0f64;
    for (p, g) in points.iter().zip(got.iter()) {
        let v = [p[0] as f64, p[1] as f64, p[2] as f64, 1.0];
        let mut r = [0.0f64; 4];
        for (c, slot) in r.iter_mut().enumerate() {
            let mut acc = 0.0;
            for (k, vk) in v.iter().enumerate() {
                acc += vk * m[k][c] as f64;
            }
            *slot = acc;
        }
        let w = if r[3] == 0.0 { 1.0 } else { r[3] };
        let expect = [r[0] / w, r[1] / w, r[2] / w];
        for k in 0..3 {
            bump_rel(&mut max_err, expect[k], g[k] as f64);
        }
    }
    max_err
}

fn ref_row_matmul_f32(rows: &[f32], m: &[[f32; 4]; 4], got: &[f32]) -> f64 {
    let mut max_err = 0.0f64;
    for (i, lrow) in rows.chunks_exact(4).enumerate() {
        for c in 0..4 {
            let mut acc = 0.0f64;
            for k in 0..4 {
                acc += lrow[k] as f64 * m[k][c] as f64;
            }
            bump_rel(&mut max_err, acc, got[i * 4 + c] as f64);
        }
    }
    max_err
}

fn ref_add_f32(lhs: &[f32], rhs: &[f32], got: &[f32]) -> f64 {
    let mut max_err = 0.0f64;
    for ((a, b), g) in lhs.iter().zip(rhs.iter()).zip(got.iter()) {
        bump_rel(&mut max_err, *a as f64 + *b as f64, *g as f64);
    }
    max_err
}

fn ref_clip_f32(src: &[f32], low: f32, high: f32, got: &[f32]) -> f64 {
    let mut max_err = 0.0f64;
    for (v, g) in src.iter().zip(got.iter()) {
        let expect = if *v < low {
            low
        } else if *v > high {
            high
        } else {
            *v
        };
        bump_rel(&mut max_err, expect as f64, *g as f64);
    }
    max_err
}

fn ref_dot4_f32(rows: &[f32], axis: [f32; 4], got: &[f32]) -> f64 {
    let mut max_err = 0.0f64;
    for (i, row) in rows.chunks_exact(4).enumerate() {
        let mut acc = 0.0f64;
        for k in 0..4 {
            acc += row[k] as f64 * axis[k] as f64;
        }
        bump_rel(&mut max_err, acc, got[i] as f64);
    }
    max_err
}

fn ref_normalize_f32(points: &[[f32; 3]], got: &[[f32; 3]]) -> f64 {
    let mut max_err = 0.0f64;
    for (p, g) in points.iter().zip(got.iter()) {
        let (x, y, z) = (p[0] as f64, p[1] as f64, p[2] as f64);
        let len = (x * x + y * y + z * z).sqrt();
        let inv = if len < render_f32::SINGULAR_EPS_F32 as f64 {
            1.0
        } else {
            1.0 / len
        };
        let expect = [x * inv, y * inv, z * inv];
        for k in 0..3 {
            bump_rel(&mut max_err, expect[k], g[k] as f64);
        }
    }
    max_err
}

fn ref_sqrt_f32(src: &[f32], got: &[f32]) -> f64 {
    let mut max_err = 0.0f64;
    for (v, g) in src.iter().zip(got.iter()) {
        bump_rel(&mut max_err, (*v as f64).sqrt(), *g as f64);
    }
    max_err
}

fn ref_rsqrt_f32(src: &[f32], got: &[f32]) -> f64 {
    let mut max_err = 0.0f64;
    for (v, g) in src.iter().zip(got.iter()) {
        bump_rel(&mut max_err, 1.0 / (*v as f64).sqrt(), *g as f64);
    }
    max_err
}

#[allow(clippy::too_many_arguments)]
fn make_report(
    title: &'static str,
    n: usize,
    bytes_per_vertex: u64,
    timing: Timing,
    snapshot: AllocSnapshot,
    max_err: f64,
    time_gated: bool,
) -> CaseReport {
    CaseReport {
        title,
        ms: timing.median_ms,
        bytes: bytes_per_vertex * n as u64,
        allocs: snapshot.allocs,
        alloc_bytes: snapshot.bytes,
        max_err,
        time_gated,
        alloc_gated: true,
    }
}

/// 跑完 f32 渲染热路径的 8 条用例。
pub fn run_all_f32(wl: &Workload, rounds: usize, warmup: usize) -> Result<Vec<CaseReport>, String> {
    let n = wl.n;
    let m32 = matrix_f32(&wl.matrix);
    let mut out: Vec<CaseReport> = Vec::with_capacity(8);

    // 1. 顶点变换（12 B 读 + 12 B 写 = 24 B / 顶点）
    let pts = points_f32(&wl.points);
    let mut transformed = vec![[0.0f32; 3]; n];
    render_f32::transform_points_into(&pts, &m32, &mut transformed)
        .map_err(|e| format!("render_f32::transform_points_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        render_f32::transform_points_into(&pts, &m32, &mut transformed)
            .expect("transform_points_into 长度已校验");
        black_box(&transformed);
    });
    alloc::reset();
    render_f32::transform_points_into(&pts, &m32, &mut transformed)
        .map_err(|e| format!("render_f32::transform_points_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_point_transform_f32(&pts, &m32, &transformed);
    out.push(make_report(
        "顶点变换 render_f32::transform_points_into",
        n,
        24,
        timing,
        snap,
        max_err,
        true,
    ));
    drop(pts);
    drop(transformed);

    // 2. (N,4)×(4,4)（16 B 读 + 16 B 写 = 32 B / 顶点）
    let rows4 = vals_f32(wl.rows.data());
    let mut multiplied = vec![0.0f32; n * 4];
    render_f32::matmul4_into(&rows4, &m32, &mut multiplied)
        .map_err(|e| format!("render_f32::matmul4_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        render_f32::matmul4_into(&rows4, &m32, &mut multiplied).expect("matmul4_into 长度已校验");
        black_box(&multiplied);
    });
    alloc::reset();
    render_f32::matmul4_into(&rows4, &m32, &mut multiplied)
        .map_err(|e| format!("render_f32::matmul4_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_row_matmul_f32(&rows4, &m32, &multiplied);
    out.push(make_report(
        "顶点变换 (N,4)×(4,4) render_f32::matmul4_into",
        n,
        32,
        timing,
        snap,
        max_err,
        true,
    ));
    drop(rows4);
    drop(multiplied);

    // 3. 逐元素加法（两读一写 = 48 B / 顶点）
    let lhs = vals_f32(wl.rows.data());
    let rhs = vals_f32(wl.rhs.data());
    let mut sum = vec![0.0f32; n * 4];
    render_f32::add_into(&lhs, &rhs, &mut sum)
        .map_err(|e| format!("render_f32::add_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        render_f32::add_into(&lhs, &rhs, &mut sum).expect("add_into 长度已校验");
        black_box(&sum);
    });
    alloc::reset();
    render_f32::add_into(&lhs, &rhs, &mut sum)
        .map_err(|e| format!("render_f32::add_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_add_f32(&lhs, &rhs, &sum);
    out.push(make_report(
        "逐元素加法 render_f32::add_into",
        n,
        48,
        timing,
        snap,
        max_err,
        false,
    ));
    drop(lhs);
    drop(rhs);
    drop(sum);

    // 4. 逐元素裁剪（读 16 B + 写 16 B = 32 B / 顶点）
    let clip_src = vals_f32(wl.rows.data());
    let mut clipped = vec![0.0f32; n * 4];
    let (lo, hi) = (CLIP_LOW as f32, CLIP_HIGH as f32);
    render_f32::clip_into(&clip_src, lo, hi, &mut clipped)
        .map_err(|e| format!("render_f32::clip_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        render_f32::clip_into(&clip_src, lo, hi, &mut clipped).expect("clip_into 长度已校验");
        black_box(&clipped);
    });
    alloc::reset();
    render_f32::clip_into(&clip_src, lo, hi, &mut clipped)
        .map_err(|e| format!("render_f32::clip_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_clip_f32(&clip_src, lo, hi, &clipped);
    out.push(make_report(
        "逐元素裁剪 render_f32::clip_into",
        n,
        32,
        timing,
        snap,
        max_err,
        false,
    ));
    drop(clip_src);
    drop(clipped);

    // 5. 逐行 4 元素点积（每行读 16 B + 写 4 B = 20 B / 顶点）
    let dot_rows = vals_f32(wl.rows.data());
    let axis = [
        wl.axis[0] as f32,
        wl.axis[1] as f32,
        wl.axis[2] as f32,
        wl.axis[3] as f32,
    ];
    let mut dots = vec![0.0f32; n];
    render_f32::dot4_rows_into(&dot_rows, axis, &mut dots)
        .map_err(|e| format!("render_f32::dot4_rows_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        render_f32::dot4_rows_into(&dot_rows, axis, &mut dots).expect("dot4_rows_into 长度已校验");
        black_box(&dots);
    });
    alloc::reset();
    render_f32::dot4_rows_into(&dot_rows, axis, &mut dots)
        .map_err(|e| format!("render_f32::dot4_rows_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_dot4_f32(&dot_rows, axis, &dots);
    out.push(make_report(
        "逐行点积 render_f32::dot4_rows_into",
        n,
        20,
        timing,
        snap,
        max_err,
        false,
    ));
    drop(dot_rows);
    drop(dots);

    // 6. 逐行归一化（12 B 读 + 12 B 写 = 24 B / 顶点）
    let norm_src = points_f32(&wl.points);
    let mut normalized = vec![[0.0f32; 3]; n];
    render_f32::normalize_points_into(&norm_src, &mut normalized)
        .map_err(|e| format!("render_f32::normalize_points_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        render_f32::normalize_points_into(&norm_src, &mut normalized)
            .expect("normalize_points_into 长度已校验");
        black_box(&normalized);
    });
    alloc::reset();
    render_f32::normalize_points_into(&norm_src, &mut normalized)
        .map_err(|e| format!("render_f32::normalize_points_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_normalize_f32(&norm_src, &normalized);
    out.push(make_report(
        "逐行归一化 render_f32::normalize_points_into",
        n,
        24,
        timing,
        snap,
        max_err,
        false,
    ));
    drop(norm_src);
    drop(normalized);

    // 7. 批量平方根（读 16 B + 写 16 B = 32 B / 顶点）
    let sqrt_src = vals_f32(wl.rhs.data());
    let mut roots = vec![0.0f32; n * 4];
    render_f32::sqrt_into(&sqrt_src, &mut roots)
        .map_err(|e| format!("render_f32::sqrt_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        render_f32::sqrt_into(&sqrt_src, &mut roots).expect("sqrt_into 长度已校验");
        black_box(&roots);
    });
    alloc::reset();
    render_f32::sqrt_into(&sqrt_src, &mut roots)
        .map_err(|e| format!("render_f32::sqrt_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_sqrt_f32(&sqrt_src, &roots);
    out.push(make_report(
        "批量平方根 render_f32::sqrt_into",
        n,
        32,
        timing,
        snap,
        max_err,
        false,
    ));
    drop(sqrt_src);
    drop(roots);

    // 8. 批量倒数平方根（读 16 B + 写 16 B = 32 B / 顶点）
    let rsqrt_src = vals_f32(wl.rhs.data());
    let mut inv_roots = vec![0.0f32; n * 4];
    render_f32::rsqrt_into(&rsqrt_src, &mut inv_roots)
        .map_err(|e| format!("render_f32::rsqrt_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        render_f32::rsqrt_into(&rsqrt_src, &mut inv_roots).expect("rsqrt_into 长度已校验");
        black_box(&inv_roots);
    });
    alloc::reset();
    render_f32::rsqrt_into(&rsqrt_src, &mut inv_roots)
        .map_err(|e| format!("render_f32::rsqrt_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_rsqrt_f32(&rsqrt_src, &inv_roots);
    out.push(make_report(
        "批量倒数平方根 render_f32::rsqrt_into",
        n,
        32,
        timing,
        snap,
        max_err,
        false,
    ));
    drop(rsqrt_src);
    drop(inv_roots);

    Ok(out)
}

/// f32 顶点变换的多核加速比：`std::thread::scope` 按块切分后各线程调用 `transform_points_into`。
pub fn run_parallel_f32(
    wl: &Workload,
    threads: usize,
    rounds: usize,
    warmup: usize,
) -> Result<ParallelReport, String> {
    let n = wl.n.max(1);
    let want = threads.max(1).min(n);
    let chunk = n.div_ceil(want).max(1);
    let pts = points_f32(&wl.points);
    let m32 = matrix_f32(&wl.matrix);
    let mut out = vec![[0.0f32; 3]; n];
    let timing = harness::measure(rounds, warmup, || {
        let inp = pts.as_slice();
        let out_slice = out.as_mut_slice();
        std::thread::scope(|scope| {
            for (chunk_in, chunk_out) in inp.chunks(chunk).zip(out_slice.chunks_mut(chunk)) {
                scope.spawn(move || {
                    render_f32::transform_points_into(chunk_in, &m32, chunk_out)
                        .expect("分块长度一致");
                });
            }
        });
        black_box(&out_slice);
    });
    let spawned = n.div_ceil(chunk).max(1);
    Ok(ParallelReport {
        threads: spawned,
        ms: timing.median_ms,
        single_ms: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::build_workload;

    #[test]
    fn f32_suite_runs_with_small_error() {
        let wl = build_workload(128);
        let cases = run_all_f32(&wl, 3, 1).expect("f32 用例应跑通");
        assert_eq!(cases.len(), 8);
        for c in &cases {
            assert!(c.ms.is_finite() && c.ms > 0.0, "{}", c.title);
            assert!(c.gbps() > 0.0, "{}", c.title);
            assert!(c.max_err <= 1e-4, "{} 误差 {}", c.title, c.max_err);
        }
        let p = run_parallel_f32(&wl, 4, 3, 1).expect("f32 并行应成功");
        assert!(p.threads >= 1 && p.threads <= 4 && p.ms > 0.0);
    }
}
