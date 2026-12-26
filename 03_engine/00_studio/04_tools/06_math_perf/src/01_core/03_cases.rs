// 代码风格鸿蒙化
// USD 未涉及：只按百万顶点负载量数学库的耗时、带宽、分配与误差
//! 基准用例：对应《数学库优化方案（百万面渲染负载）》的目标负载。
//!
//! 被测全是 `geom23_math` 的公开 API（不碰内部实现）：
//! 1. 顶点变换 `Mat4::mul_point`（逐点，预分配输出缓冲复用）；
//! 2. 顶点变换 `(N,4)×(4,4)`（`mat::matmul_into`，预分配输出复用）；
//! 3. 逐元素加法 `arith::add_into`；
//! 4. 逐元素裁剪比较 `elemwise::clip_into`；
//! 5. 逐行点积 `mat::dot_slice`（4 元素）；
//! 6. 逐行归一化 `mat::normalize`；
//! 7. 批量平方根 `explog::sqrt_into`；
//! 8. 批量平方根倒数 `explog::rsqrt_into`。
//!
//! 每个用例记录：中位耗时、理论最小流量（字节/帧）、单次执行期间的分配次数与字节数、
//! 与工具内参考实现的最大绝对误差（`max|Δ|`）。
//! 另外给两类对照：f32 标量参照内核（工具内循环，非库 API，看硬件量级）与多核加速比用例。
//!
//! 口径：`geom23_math` 数组当前是 f64 存储，所以库用例的理论流量按 8 B/元素算
//! （f32 目标形态只需一半字节，f32 参照内核按 4 B/元素算）。

use std::hint::black_box;

use geom23_math::array::Array;
use geom23_math::base::{Point3D, Vector3};
use geom23_math::mat::{self, Mat4};
use geom23_math::{arith, elemwise, explog};

use crate::alloc::{self, AllocSnapshot};
use crate::harness::{self, Timing};

/// 裁剪用例的区间（对应渲染里常见的 [low, high] 夹取）。
pub const CLIP_LOW: f64 = -25.0;
/// 裁剪用例的区间上界。
pub const CLIP_HIGH: f64 = 25.0;

/// 一次基准的固定输入（N 个顶点 / N×4 数组）。
pub struct Workload {
    /// 顶点数。
    pub n: usize,
    /// N 个三维点（x/y/z 为 f64，点环 / 顶点变换用）。
    pub points: Vec<Point3D>,
    /// (N, 4) 行主序数组（x, y, z, 1）。
    pub rows: Array,
    /// (N, 4) 第二个操作数（正数，加法与开方用）。
    pub rhs: Array,
    /// 4×4 变换矩阵。
    pub matrix: Mat4,
    /// 同一个矩阵的 (4, 4) 数组形态（`matmul` 用）。
    pub matrix_arr: Array,
    /// 逐行点积的第二操作数（4 元素）。
    pub axis: [f64; 4],
}

/// 一个用例的读数。
#[derive(Clone, Debug)]
pub struct CaseReport {
    /// 中文显示名。
    pub title: &'static str,
    /// 中位耗时（ms）。
    pub ms: f64,
    /// 理论最小流量（字节/帧）。
    pub bytes: u64,
    /// 单次执行期间的分配次数。
    pub allocs: u64,
    /// 单次执行期间的累计分配字节数。
    pub alloc_bytes: u64,
    /// 与参考实现的最大绝对误差。
    pub max_err: f64,
    /// 是否按「单核耗时」门槛判定（只有两个顶点变换用例）。
    pub time_gated: bool,
    /// 是否按「每帧分配 = 0」门槛判定（只有单线程用例；并行用例不计）。
    pub alloc_gated: bool,
}

impl CaseReport {
    /// 有效带宽（GB/s）= 理论最小流量 ÷ 中位耗时。
    pub fn gbps(&self) -> f64 {
        harness::gbps(self.bytes, self.ms)
    }
}

/// f32 标量参照内核的读数（工具内循环，不是库 API）。
#[derive(Clone, Copy, Debug)]
pub struct Ref32Report {
    /// (N,4)×(4,4) 行×矩阵中位耗时（ms）。
    pub transform_ms: f64,
    /// 同一行的理论流量（字节/帧，f32 口径）。
    pub transform_bytes: u64,
    /// 同一行的有效带宽（GB/s）。
    pub transform_gbps: f64,
    /// 1/√x 中位耗时（ms）。
    pub rsqrt_ms: f64,
    /// 1/√x 吞吐（百万元素/秒）。
    pub rsqrt_melems: f64,
    /// 1/√x 有效带宽（GB/s）。
    pub rsqrt_gbps: f64,
    /// 1/√x 的元素个数（N×4）。
    pub rsqrt_count: usize,
}

/// 多核加速比用例的读数。
#[derive(Clone, Copy, Debug)]
pub struct ParallelReport {
    /// 实际参与分块的线程数（`≤ 请求线程数`，也 `≤ N`）。
    pub threads: usize,
    /// 并行中位耗时（ms，含线程创建 / 汇合开销）。
    pub ms: f64,
    /// 单核基线（ms，取 `Mat4::mul_point` 用例的中位数）。
    pub single_ms: f64,
}

impl ParallelReport {
    /// 多核加速比 = 单核中位耗时 ÷ 并行中位耗时。
    pub fn speedup(&self) -> f64 {
        if self.ms > 0.0 {
            self.single_ms / self.ms
        } else {
            0.0
        }
    }
}

/// 造一份确定性的负载（同一 N 每次跑出的数据一致）。
pub fn build_workload(n: usize) -> Workload {
    let mut points = Vec::with_capacity(n);
    let mut row_data = Vec::with_capacity(n * 4);
    let mut rhs_data = Vec::with_capacity(n * 4);
    for i in 0..n {
        let f = i as f64;
        let mut x = ((f * 0.618_033_988_75).fract() - 0.5) * 200.0;
        let y = (((f + 17.0) * 0.381_966_011_25).fract() - 0.5) * 200.0;
        let z = (((f + 41.0) * 0.754_877_666_25).fract() - 0.5) * 200.0;
        // 归一化用例不接受近零向量（库会走 None 分支），这里把极少数近原点样本推开。
        if x * x + y * y + z * z < 1.0 {
            x += 1.0;
        }
        points.push(Point3D { x, y, z });
        row_data.extend_from_slice(&[x, y, z, 1.0]);
        let g = (f + 3.0) * 0.414_213_562_37;
        rhs_data.extend_from_slice(&[
            0.5 + g.fract() * 2.5,
            0.5 + (g * 1.7).fract() * 2.5,
            0.5 + (g * 2.3).fract() * 2.5,
            0.5 + (g * 3.1).fract() * 2.5,
        ]);
    }
    let matrix = Mat4::from_rows([
        [0.92, 0.10, -0.05, 0.000_10],
        [-0.08, 0.85, 0.22, -0.000_05],
        [0.04, -0.15, 0.78, 0.000_025],
        [12.0, -7.0, 3.5, 1.0],
    ]);
    let matrix_flat: Vec<f64> = matrix.rows.iter().flatten().copied().collect();
    let rows = Array::from_vec(vec![n, 4], row_data).expect("N×4 数据长度与形状一致");
    let rhs = Array::from_vec(vec![n, 4], rhs_data).expect("N×4 数据长度与形状一致");
    let matrix_arr = Array::from_vec(vec![4, 4], matrix_flat).expect("4×4 数据长度与形状一致");
    Workload {
        n,
        points,
        rows,
        rhs,
        matrix,
        matrix_arr,
        axis: [0.3, -0.7, 0.5, 0.2],
    }
}

fn bump(max_err: &mut f64, diff: f64) {
    if !diff.is_finite() {
        *max_err = f64::INFINITY;
    } else if diff > *max_err {
        *max_err = diff;
    }
}

/// 参考实现：逐点 `p' = p·M`（含 w 透视除法），口径与 `Mat4::mul_point` 一致。
pub fn ref_point_transform(points: &[Point3D], m: &Mat4, got: &[Point3D]) -> f64 {
    let mut max_err = 0.0f64;
    let rows = &m.rows;
    for (p, g) in points.iter().zip(got.iter()) {
        let v = [p.x, p.y, p.z, 1.0];
        let mut r = [0.0f64; 4];
        for (c, slot) in r.iter_mut().enumerate() {
            let mut acc = 0.0;
            for (k, vk) in v.iter().enumerate() {
                acc += vk * rows[k][c];
            }
            *slot = acc;
        }
        let w = if r[3] == 0.0 { 1.0 } else { r[3] };
        let expect = [r[0] / w, r[1] / w, r[2] / w];
        let actual = [g.x, g.y, g.z];
        for k in 0..3 {
            bump(&mut max_err, (expect[k] - actual[k]).abs());
        }
    }
    max_err
}

/// 参考实现：`(N,4)×(4,4)` 行向量乘矩阵（不含透视除法，口径与 `mat::matmul` 一致）。
pub fn ref_row_matmul(rows: &Array, matrix: &Array, got: &Array) -> f64 {
    let n = rows.shape()[0];
    let r = rows.data();
    let m = matrix.data();
    let g = got.data();
    let mut max_err = 0.0f64;
    for i in 0..n {
        let row = &r[i * 4..i * 4 + 4];
        for c in 0..4 {
            let mut acc = 0.0;
            for k in 0..4 {
                acc += row[k] * m[k * 4 + c];
            }
            bump(&mut max_err, (acc - g[i * 4 + c]).abs());
        }
    }
    max_err
}

/// 参考实现：逐元素加法。
pub fn ref_add(lhs: &Array, rhs: &Array, got: &Array) -> f64 {
    let mut max_err = 0.0f64;
    for ((a, b), g) in lhs
        .data()
        .iter()
        .zip(rhs.data().iter())
        .zip(got.data().iter())
    {
        bump(&mut max_err, ((a + b) - g).abs());
    }
    max_err
}

/// 参考实现：逐元素裁剪到 `[low, high]`。
pub fn ref_clip(array: &Array, low: f64, high: f64, got: &Array) -> f64 {
    let mut max_err = 0.0f64;
    for (v, g) in array.data().iter().zip(got.data().iter()) {
        let expect = if *v < low {
            low
        } else if *v > high {
            high
        } else {
            *v
        };
        bump(&mut max_err, (expect - g).abs());
    }
    max_err
}

/// 参考实现：逐行 4 元素点积。
pub fn ref_dot(rows: &Array, axis: &[f64; 4], got: &[f64]) -> f64 {
    let mut max_err = 0.0f64;
    for (i, row) in rows.data().chunks_exact(4).enumerate() {
        let mut acc = 0.0;
        for k in 0..4 {
            acc += row[k] * axis[k];
        }
        bump(&mut max_err, (acc - got[i]).abs());
    }
    max_err
}

/// 参考实现：逐行归一化（零向量这里不做用例；与库口径一致按 x/len）。
pub fn ref_normalize(points: &[Point3D], got: &[Vector3]) -> f64 {
    let mut max_err = 0.0f64;
    for (p, g) in points.iter().zip(got.iter()) {
        let len = (p.x * p.x + p.y * p.y + p.z * p.z).sqrt();
        let expect = [p.x / len, p.y / len, p.z / len];
        let actual = [g.x, g.y, g.z];
        for k in 0..3 {
            bump(&mut max_err, (expect[k] - actual[k]).abs());
        }
    }
    max_err
}

/// 参考实现：逐元素平方根。
pub fn ref_sqrt(array: &Array, got: &Array) -> f64 {
    let mut max_err = 0.0f64;
    for (v, g) in array.data().iter().zip(got.data().iter()) {
        bump(&mut max_err, (v.sqrt() - g).abs());
    }
    max_err
}

/// 参考实现：逐元素平方根倒数 `1 / √x`。
pub fn ref_rsqrt(array: &Array, got: &Array) -> f64 {
    let mut max_err = 0.0f64;
    for (v, g) in array.data().iter().zip(got.data().iter()) {
        bump(&mut max_err, (1.0 / v.sqrt() - g).abs());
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
    alloc_gated: bool,
) -> CaseReport {
    CaseReport {
        title,
        ms: timing.median_ms,
        bytes: bytes_per_vertex * n as u64,
        allocs: snapshot.allocs,
        alloc_bytes: snapshot.bytes,
        max_err,
        time_gated,
        alloc_gated,
    }
}

/// 跑完 f64 Array 套件的 8 条用例。
pub fn run_all_f64(wl: &Workload, rounds: usize, warmup: usize) -> Result<Vec<CaseReport>, String> {
    let n = wl.n;
    let mut out: Vec<CaseReport> = Vec::with_capacity(8);

    // 1. 顶点变换 Mat4::mul_point（输出缓冲复用，测库调用本身）
    let mut points_out = vec![Point3D::default(); n];
    let timing = harness::measure(rounds, warmup, || {
        for (slot, p) in points_out.iter_mut().zip(wl.points.iter()) {
            *slot = wl.matrix.mul_point(*p);
        }
        black_box(&points_out);
    });
    alloc::reset();
    for (slot, p) in points_out.iter_mut().zip(wl.points.iter()) {
        *slot = wl.matrix.mul_point(*p);
    }
    let snap = alloc::snapshot();
    let max_err = ref_point_transform(&wl.points, &wl.matrix, &points_out);
    out.push(make_report(
        "顶点变换 Mat4::mul_point",
        n,
        48, // 读 24N + 写 24N（f64 点）
        timing,
        snap,
        max_err,
        true,
        true,
    ));
    drop(points_out);

    // 2. 顶点变换 (N,4)×(4,4) 数组 matmul_into（预分配输出缓冲复用，零分配）
    let mut matmul_out = Array::zeros(&[n, 4]);
    mat::matmul_into(&wl.rows, &wl.matrix_arr, &mut matmul_out)
        .map_err(|e| format!("mat::matmul_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        mat::matmul_into(&wl.rows, &wl.matrix_arr, &mut matmul_out)
            .expect("matmul_into 输出形状已校验");
        black_box(&matmul_out);
    });
    alloc::reset();
    mat::matmul_into(&wl.rows, &wl.matrix_arr, &mut matmul_out)
        .map_err(|e| format!("mat::matmul_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_row_matmul(&wl.rows, &wl.matrix_arr, &matmul_out);
    out.push(make_report(
        "顶点变换 (N,4)×(4,4) matmul_into",
        n,
        64, // 读 32N + 写 32N（f64 的 (N,4)）
        timing,
        snap,
        max_err,
        true,
        true,
    ));
    drop(matmul_out);

    // 3. 逐元素加法 arith::add_into（预分配输出缓冲复用，零分配）
    let mut add_out = Array::zeros(&[n, 4]);
    arith::add_into(&wl.rows, &wl.rhs, &mut add_out)
        .map_err(|e| format!("arith::add_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        arith::add_into(&wl.rows, &wl.rhs, &mut add_out).expect("add_into 形状已校验");
        black_box(&add_out);
    });
    alloc::reset();
    arith::add_into(&wl.rows, &wl.rhs, &mut add_out)
        .map_err(|e| format!("arith::add_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_add(&wl.rows, &wl.rhs, &add_out);
    out.push(make_report(
        "逐元素加法 arith::add_into",
        n,
        96, // 读 2×32N + 写 32N
        timing,
        snap,
        max_err,
        false,
        true,
    ));
    drop(add_out);

    // 4. 逐元素裁剪比较 elemwise::clip_into（预分配输出缓冲复用，零分配）
    let mut clip_out = Array::zeros(&[n, 4]);
    elemwise::clip_into(&wl.rows, CLIP_LOW, CLIP_HIGH, &mut clip_out)
        .map_err(|e| format!("elemwise::clip_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        elemwise::clip_into(&wl.rows, CLIP_LOW, CLIP_HIGH, &mut clip_out)
            .expect("clip_into 形状已校验");
        black_box(&clip_out);
    });
    alloc::reset();
    elemwise::clip_into(&wl.rows, CLIP_LOW, CLIP_HIGH, &mut clip_out)
        .map_err(|e| format!("elemwise::clip_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_clip(&wl.rows, CLIP_LOW, CLIP_HIGH, &clip_out);
    out.push(make_report(
        "逐元素裁剪 elemwise::clip_into",
        n,
        64, // 读 32N + 写 32N
        timing,
        snap,
        max_err,
        false,
        true,
    ));
    drop(clip_out);

    // 5. 逐行点积 mat::dot_slice（每行 4 个 f64）
    let mut dots = vec![0.0f64; n];
    let timing = harness::measure(rounds, warmup, || {
        for (i, row) in wl.rows.data().chunks_exact(4).enumerate() {
            dots[i] = mat::dot_slice(row, &wl.axis).unwrap_or(f64::NAN);
        }
        black_box(&dots);
    });
    alloc::reset();
    for (i, row) in wl.rows.data().chunks_exact(4).enumerate() {
        dots[i] = mat::dot_slice(row, &wl.axis).unwrap_or(f64::NAN);
    }
    let snap = alloc::snapshot();
    let max_err = ref_dot(&wl.rows, &wl.axis, &dots);
    out.push(make_report(
        "逐行点积 mat::dot_slice",
        n,
        40, // 每行读 4×8 B + 写 8 B
        timing,
        snap,
        max_err,
        false,
        true,
    ));
    drop(dots);

    // 6. 逐行归一化 mat::normalize
    let mut norm_out = vec![Vector3::default(); n];
    let timing = harness::measure(rounds, warmup, || {
        for (slot, p) in norm_out.iter_mut().zip(wl.points.iter()) {
            let v = Vector3 {
                x: p.x,
                y: p.y,
                z: p.z,
            };
            *slot = mat::normalize(v).unwrap_or(v);
        }
        black_box(&norm_out);
    });
    alloc::reset();
    for (slot, p) in norm_out.iter_mut().zip(wl.points.iter()) {
        let v = Vector3 {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        *slot = mat::normalize(v).unwrap_or(v);
    }
    let snap = alloc::snapshot();
    let max_err = ref_normalize(&wl.points, &norm_out);
    out.push(make_report(
        "逐行归一化 mat::normalize",
        n,
        48, // 读 24N + 写 24N
        timing,
        snap,
        max_err,
        false,
        true,
    ));
    drop(norm_out);

    // 7. 批量平方根 explog::sqrt_into（预分配输出缓冲复用，零分配）
    let mut sqrt_out = Array::zeros(&[n, 4]);
    explog::sqrt_into(&wl.rhs, &mut sqrt_out)
        .map_err(|e| format!("explog::sqrt_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        explog::sqrt_into(&wl.rhs, &mut sqrt_out).expect("sqrt_into 形状已校验");
        black_box(&sqrt_out);
    });
    alloc::reset();
    explog::sqrt_into(&wl.rhs, &mut sqrt_out)
        .map_err(|e| format!("explog::sqrt_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_sqrt(&wl.rhs, &sqrt_out);
    out.push(make_report(
        "批量平方根 explog::sqrt_into",
        n,
        64, // 读 32N + 写 32N
        timing,
        snap,
        max_err,
        false,
        true,
    ));
    drop(sqrt_out);

    // 8. 批量平方根倒数 explog::rsqrt_into（预分配输出缓冲复用，零分配）
    let mut rsqrt_out = Array::zeros(&[n, 4]);
    explog::rsqrt_into(&wl.rhs, &mut rsqrt_out)
        .map_err(|e| format!("explog::rsqrt_into 失败：{e}"))?;
    let timing = harness::measure(rounds, warmup, || {
        explog::rsqrt_into(&wl.rhs, &mut rsqrt_out).expect("rsqrt_into 形状已校验");
        black_box(&rsqrt_out);
    });
    alloc::reset();
    explog::rsqrt_into(&wl.rhs, &mut rsqrt_out)
        .map_err(|e| format!("explog::rsqrt_into 失败：{e}"))?;
    let snap = alloc::snapshot();
    let max_err = ref_rsqrt(&wl.rhs, &rsqrt_out);
    out.push(make_report(
        "批量倒数平方根 explog::rsqrt_into",
        n,
        64, // 读 32N + 写 32N
        timing,
        snap,
        max_err,
        false,
        true,
    ));
    drop(rsqrt_out);

    Ok(out)
}

/// f32 标量参照内核：`(N,4)×(4,4)` 与 `1/√x`（对应方案里的 f32 目标形态与 P3 的 rsqrt 前置基线）。
pub fn run_f32_refs(wl: &Workload, rounds: usize, warmup: usize) -> Ref32Report {
    let n = wl.n;
    // (N,4)×(4,4) f32 行×矩阵（标量写法）
    let mut fin = Vec::with_capacity(n * 4);
    for p in &wl.points {
        fin.extend_from_slice(&[p.x as f32, p.y as f32, p.z as f32, 1.0f32]);
    }
    let mut fout = vec![0.0f32; n * 4];
    let mut m = [0.0f32; 16];
    for (r, row) in wl.matrix.rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            m[r * 4 + c] = *v as f32;
        }
    }
    let t_timing = harness::measure(rounds, warmup, || {
        for (row, out_row) in fin.chunks_exact(4).zip(fout.chunks_exact_mut(4)) {
            let (x, y, z, w) = (row[0], row[1], row[2], row[3]);
            out_row[0] = x * m[0] + y * m[4] + z * m[8] + w * m[12];
            out_row[1] = x * m[1] + y * m[5] + z * m[9] + w * m[13];
            out_row[2] = x * m[2] + y * m[6] + z * m[10] + w * m[14];
            out_row[3] = x * m[3] + y * m[7] + z * m[11] + w * m[15];
        }
        black_box(&fout);
    });
    let f_bytes = n as u64 * 32; // 读 16N + 写 16N（f32 四元组）

    // 1/√x（f32 标量），P3 的 rsqrt 要比它快 ≥3×
    let count = n * 4;
    let mut src = Vec::with_capacity(count);
    for i in 0..count {
        src.push(0.25f32 + (i % 1024) as f32 * 0.001_953_125);
    }
    let mut dst = vec![0.0f32; count];
    let r_timing = harness::measure(rounds, warmup, || {
        for (d, s) in dst.iter_mut().zip(src.iter()) {
            *d = 1.0 / s.sqrt();
        }
        black_box(&dst);
    });
    let rsqrt_melems = if r_timing.median_ms > 0.0 {
        count as f64 / (r_timing.median_ms / 1000.0) / 1e6
    } else {
        0.0
    };
    Ref32Report {
        transform_ms: t_timing.median_ms,
        transform_bytes: f_bytes,
        transform_gbps: harness::gbps(f_bytes, t_timing.median_ms),
        rsqrt_ms: r_timing.median_ms,
        rsqrt_melems,
        rsqrt_gbps: harness::gbps(count as u64 * 8, r_timing.median_ms),
        rsqrt_count: count,
    }
}

/// 多核加速比：用 `std::thread::scope` 把 `Mat4::mul_point` 按块切给 `threads` 个线程。
///
/// 库当前没有并行 API，这一步量的是「同一份单核内核按块并行能拿到多少加速」；
/// 线程创建 / 汇合开销计入耗时，输出缓冲预分配复用。返回的 `single_ms` 由调用方填。
pub fn run_parallel(
    wl: &Workload,
    threads: usize,
    rounds: usize,
    warmup: usize,
) -> Result<ParallelReport, String> {
    let n = wl.n.max(1);
    let want = threads.max(1).min(n);
    let chunk = n.div_ceil(want).max(1);
    let mut out = vec![Point3D::default(); n];
    let timing = harness::measure(rounds, warmup, || {
        let points = wl.points.as_slice();
        let matrix = wl.matrix;
        let out_slice = out.as_mut_slice();
        std::thread::scope(|scope| {
            for (inp, outp) in points.chunks(chunk).zip(out_slice.chunks_mut(chunk)) {
                scope.spawn(move || {
                    for (slot, p) in outp.iter_mut().zip(inp.iter()) {
                        *slot = matrix.mul_point(*p);
                    }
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

    #[test]
    fn workload_is_well_formed() {
        let wl = build_workload(64);
        assert_eq!(wl.points.len(), 64);
        assert_eq!(wl.rows.shape(), &[64, 4]);
        assert_eq!(wl.rhs.shape(), &[64, 4]);
        assert_eq!(wl.matrix_arr.shape(), &[4, 4]);
        for p in &wl.points {
            assert!(
                p.x * p.x + p.y * p.y + p.z * p.z > 0.5,
                "归一化样本不能近零"
            );
        }
        for v in wl.rhs.data() {
            assert!(*v > 0.0, "开方样本必须为正");
        }
    }

    #[test]
    fn all_cases_run_with_small_error() {
        let wl = build_workload(128);
        let cases = run_all_f64(&wl, 3, 1).expect("用例应跑通");
        assert_eq!(cases.len(), 8);
        for c in &cases {
            assert!(
                c.ms.is_finite() && c.ms > 0.0,
                "{} 耗时 {:?}",
                c.title,
                c.ms
            );
            assert!(c.gbps() > 0.0, "{} 带宽 {:?}", c.title, c.gbps());
            assert!(c.max_err <= 1e-4, "{} 误差 {}", c.title, c.max_err);
        }
    }

    #[test]
    fn parallel_and_f32_reference_are_sane() {
        let wl = build_workload(512);
        let p = run_parallel(&wl, 4, 3, 1).expect("并行应成功");
        assert!(p.threads >= 1 && p.threads <= 4);
        assert!(p.ms > 0.0);
        let r = run_f32_refs(&wl, 3, 1);
        assert!(r.transform_ms > 0.0 && r.rsqrt_ms > 0.0);
        assert!(r.rsqrt_melems > 0.0 && r.rsqrt_count == 512 * 4);
        assert_eq!(r.transform_bytes, 512 * 32);
    }
}
