#![allow(clippy::needless_range_loop)] // 消元/分解按下标展开，与公式逐行对应

//! 矩阵分解与求解（大模块 10 的第二块）：LU / Cholesky / QR / 对称特征分解 / SVD /
//! 伪逆 / 最小二乘 / 线性方程组。
//!
//! 只做"图形与几何真的会用"的那一档：变换矩阵求逆、最小二乘拟合、协方差主轴、秩亏求解。
//! SVD 用**单边 Jacobi**（对 A 的列做正交旋转、同步累积 V，不显式形成 `AᵀA`），
//! 小奇异值保持相对精度，伪逆 / 最小二乘随之稳定；稀疏求解不在本库范围（`数学库.md` 未列稀疏项）。

use crate::array::Array;
use crate::error::{MathError, MathResult};

/// 判定零主元的阈值（相对 `max|A|`：整体缩放不改变可解性判断）。
const SINGULAR_EPS: f64 = 1e-12;

fn square_dims(matrix: &Array) -> MathResult<usize> {
    if matrix.ndim() != 2 {
        return Err(MathError::Unsupported("需要二维矩阵"));
    }
    let (rows, cols) = (matrix.shape()[0], matrix.shape()[1]);
    if rows != cols {
        return Err(MathError::ShapeMismatch {
            lhs: matrix.shape().to_vec(),
            rhs: vec![rows, rows],
        });
    }
    Ok(rows)
}

/// 供 `mat` 复用的方阵检查。
pub(crate) fn require_square(matrix: &Array) -> MathResult<usize> {
    square_dims(matrix)
}

/// LU 分解（Doolittle，部分主元）：`P·A = L·U`，`L` 单位下三角。
///
/// 奇异判定阈值是相对 `max|A|` 的 `1e-12`：整体缩放的良态矩阵不会因为绝对量级小被误判奇异。
pub fn lu(matrix: &Array) -> MathResult<(Array, Array, Vec<usize>)> {
    let n = square_dims(matrix)?;
    let mut u = matrix.data().to_vec();
    let mut l = vec![0.0f64; n * n];
    let mut perm: Vec<usize> = (0..n).collect();
    // 显式逐项检查：`f64::max` 会忽略 NaN，会让含 NaN 的矩阵绕过 NotFinite 防护。
    let mut scale = 0.0f64;
    for &value in &u {
        if !value.is_finite() {
            return Err(MathError::NotFinite);
        }
        scale = scale.max(value.abs());
    }
    let pivot_tolerance = SINGULAR_EPS * scale;

    for col in 0..n {
        let mut pivot = col;
        for row in (col + 1)..n {
            if u[row * n + col].abs() > u[pivot * n + col].abs() {
                pivot = row;
            }
        }
        if scale == 0.0 || u[pivot * n + col].abs() <= pivot_tolerance {
            return Err(MathError::Singular);
        }
        if pivot != col {
            for c in 0..n {
                u.swap(pivot * n + c, col * n + c);
            }
            for c in 0..col {
                l.swap(pivot * n + c, col * n + c);
            }
            perm.swap(pivot, col);
        }
        let pivot_value = u[col * n + col];
        l[col * n + col] = 1.0;
        for row in (col + 1)..n {
            let factor = u[row * n + col] / pivot_value;
            l[row * n + col] = factor;
            for c in col..n {
                u[row * n + c] -= factor * u[col * n + c];
            }
        }
    }
    Ok((
        Array::from_vec(vec![n, n], l)?,
        Array::from_vec(vec![n, n], u)?,
        perm,
    ))
}

/// 解 `A·x = b`（唯一解）；`A` 奇异返回 [`MathError::Singular`]。
///
/// 注意：家族是行向量口径 `p' = p*M`，而线性方程组天然写成列向量形式，
/// 这里按"数学上的 `A·x = b`"实现，与 `Mat4::inverse` 的几何语义互不影响。
pub fn solve(matrix: &Array, rhs: &[f64]) -> MathResult<Vec<f64>> {
    let n = square_dims(matrix)?;
    if rhs.len() != n {
        return Err(MathError::ShapeMismatch {
            lhs: vec![n],
            rhs: vec![rhs.len()],
        });
    }
    let (l, u, perm) = lu(matrix)?;
    let at = |m: &Array, r: usize, c: usize| m.data()[r * n + c];

    let mut y = vec![0.0f64; n];
    for row in 0..n {
        let mut acc = rhs[perm[row]];
        for c in 0..row {
            acc -= at(&l, row, c) * y[c];
        }
        y[row] = acc;
    }
    let mut x = vec![0.0f64; n];
    for row in (0..n).rev() {
        let mut acc = y[row];
        for c in (row + 1)..n {
            acc -= at(&u, row, c) * x[c];
        }
        x[row] = acc / at(&u, row, row);
    }
    Ok(x)
}

/// 矩阵求逆（逐步解 `A·x = e_i`）。
pub fn inverse(matrix: &Array) -> MathResult<Array> {
    let n = square_dims(matrix)?;
    let mut out = vec![0.0f64; n * n];
    for col in 0..n {
        let mut unit = vec![0.0f64; n];
        unit[col] = 1.0;
        let column = solve(matrix, &unit)?;
        for row in 0..n {
            out[row * n + col] = column[row];
        }
    }
    Array::from_vec(vec![n, n], out)
}

/// Cholesky 分解 `A = L·Lᵀ`（`L` 下三角，对角为正）；非正定返回
/// [`MathError::NotPositiveDefinite`]。
pub fn cholesky(matrix: &Array) -> MathResult<Array> {
    let n = square_dims(matrix)?;
    if matrix.data().iter().any(|value| !value.is_finite()) {
        return Err(MathError::NotFinite);
    }
    let at = |r: usize, c: usize| matrix.data()[r * n + c];
    let mut l = vec![0.0f64; n * n];
    for row in 0..n {
        for col in 0..=row {
            let mut acc = at(row, col);
            for k in 0..col {
                acc -= l[row * n + k] * l[col * n + k];
            }
            if row == col {
                if acc <= 0.0 {
                    return Err(MathError::NotPositiveDefinite);
                }
                l[row * n + col] = acc.sqrt();
            } else {
                l[row * n + col] = acc / l[col * n + col];
            }
        }
    }
    Array::from_vec(vec![n, n], l)
}

/// 简化 QR 分解（Householder）：`A = Q·R`，`Q` 为 `m×k`、`R` 为 `k×k`。
///
/// 用 Householder 反射累积正交列而不是 Gram-Schmidt：对 Hilbert / 近似共线矩阵也能保持
/// `QᵀQ ≈ I` 到机器精度，且列范数判零按 `max|A|` 相对缩放（均匀缩小不误判奇异）。
pub fn qr(matrix: &Array) -> MathResult<(Array, Array)> {
    if matrix.ndim() != 2 {
        return Err(MathError::Unsupported("需要二维矩阵"));
    }
    let (rows, cols) = (matrix.shape()[0], matrix.shape()[1]);
    if rows < cols {
        return Err(MathError::Unsupported("简化 QR 要求行数 ≥ 列数"));
    }
    let mut scale = 0.0f64;
    for &value in matrix.data() {
        if !value.is_finite() {
            return Err(MathError::NotFinite);
        }
        scale = scale.max(value.abs());
    }
    if cols == 0 {
        return Ok((
            Array::from_vec(vec![rows, 0], Vec::new())?,
            Array::from_vec(vec![0, 0], Vec::new())?,
        ));
    }
    if scale == 0.0 {
        return Err(MathError::Singular);
    }
    let tolerance = SINGULAR_EPS * scale;

    // `r_work` 保存待消元的 m×n 矩阵（消元后上三角部分即 R）；`q` 为 m×k 正交列。
    let mut r_work = matrix.data().to_vec();
    // 依次消元，并把每个反射的 (v, beta) 记下来；Q 的累积要按反射的逆序左乘：
    // A = H0·H1·…·H_{k-1}·R（不是 H_{k-1}·…·H0）。
    let mut reflectors: Vec<(Vec<f64>, f64)> = Vec::with_capacity(cols);
    for col in 0..cols {
        let mut x_norm_sq = 0.0;
        for row in col..rows {
            let value = r_work[row * cols + col];
            x_norm_sq += value * value;
        }
        let norm = x_norm_sq.sqrt();
        if !norm.is_finite() || norm <= tolerance {
            return Err(MathError::Singular);
        }
        let x0 = r_work[col * cols + col];
        // 取与 x0 异号的 alpha，避免 v = x - alpha·e1 相减丢精度。
        let alpha = if x0 >= 0.0 { -norm } else { norm };
        let mut v = vec![0.0f64; rows];
        for row in col..rows {
            v[row] = r_work[row * cols + col];
        }
        v[col] -= alpha;
        let v_norm_sq: f64 = v[col..rows].iter().map(|value| value * value).sum();
        if v_norm_sq == 0.0 {
            r_work[col * cols + col] = alpha;
            reflectors.push((v, 0.0));
            continue;
        }
        let beta = 2.0 / v_norm_sq;
        // 左乘 H = I - beta·v·vᵀ 到剩余列。
        for target in col..cols {
            let mut dot = 0.0;
            for row in col..rows {
                dot += v[row] * r_work[row * cols + target];
            }
            let factor = beta * dot;
            for row in col..rows {
                r_work[row * cols + target] -= factor * v[row];
            }
        }
        reflectors.push((v, beta));
    }

    // Q = H0·H1·…·H_{k-1} · I：逆序左乘，Q 的 m×k 列足以表达（左乘只混行不混列）。
    let mut q = vec![0.0f64; rows * cols];
    for i in 0..cols {
        q[i * cols + i] = 1.0;
    }
    for col in (0..cols).rev() {
        let (v, beta) = &reflectors[col];
        if *beta == 0.0 {
            continue;
        }
        for target in 0..cols {
            let mut dot = 0.0;
            for row in col..rows {
                dot += v[row] * q[row * cols + target];
            }
            let factor = beta * dot;
            for row in col..rows {
                q[row * cols + target] -= factor * v[row];
            }
        }
    }

    let mut r = vec![0.0f64; cols * cols];
    for row in 0..cols {
        for col in row..cols {
            r[row * cols + col] = r_work[row * cols + col];
        }
    }
    Ok((
        Array::from_vec(vec![rows, cols], q)?,
        Array::from_vec(vec![cols, cols], r)?,
    ))
}

/// 对称矩阵特征分解（Jacobi 旋转）：返回 `(特征值, 特征向量矩阵)`，
/// 第 `i` 列特征向量对应第 `i` 个特征值（升序遍历）。
pub fn eigen_symmetric(matrix: &Array) -> MathResult<(Vec<f64>, Array)> {
    let n = square_dims(matrix)?;
    let mut a = matrix.data().to_vec();
    // 对称化，避免调用方传进来带微小不对称时结果不稳。
    for r in 0..n {
        for c in (r + 1)..n {
            let avg = 0.5 * (a[r * n + c] + a[c * n + r]);
            a[r * n + c] = avg;
            a[c * n + r] = avg;
        }
    }
    let mut v = vec![0.0f64; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }
    // 收敛与跳过阈值都按矩阵自身量级取（整体放大的对称阵不会因绝对阈值而白扫或漏转）。
    let mut scale = 0.0f64;
    for &value in &a {
        if !value.is_finite() {
            return Err(MathError::NotFinite);
        }
        scale = scale.max(value.abs());
    }

    for _sweep in 0..64 {
        let mut off = 0.0;
        for r in 0..n {
            for c in (r + 1)..n {
                off += a[r * n + c] * a[r * n + c];
            }
        }
        if off.sqrt() <= 1e-14 * scale {
            break;
        }
        for p in 0..n {
            for q in (p + 1)..n {
                let apq = a[p * n + q];
                if apq.abs() <= 1e-18 * scale {
                    continue;
                }
                let theta = (a[q * n + q] - a[p * n + p]) / (2.0 * apq);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..n {
                    let akp = a[k * n + p];
                    let akq = a[k * n + q];
                    a[k * n + p] = c * akp - s * akq;
                    a[k * n + q] = s * akp + c * akq;
                }
                for k in 0..n {
                    let apk = a[p * n + k];
                    let aqk = a[q * n + k];
                    a[p * n + k] = c * apk - s * aqk;
                    a[q * n + k] = s * apk + c * aqk;
                }
                for k in 0..n {
                    let vkp = v[k * n + p];
                    let vkq = v[k * n + q];
                    v[k * n + p] = c * vkp - s * vkq;
                    v[k * n + q] = s * vkp + c * vkq;
                }
            }
        }
    }

    let mut pairs: Vec<(f64, usize)> = (0..n).map(|i| (a[i * n + i], i)).collect();
    pairs.sort_by(|lhs, rhs| lhs.0.total_cmp(&rhs.0));
    let values: Vec<f64> = pairs.iter().map(|(value, _)| *value).collect();
    let mut sorted_v = vec![0.0f64; n * n];
    for (target, (_, source)) in pairs.iter().enumerate() {
        for row in 0..n {
            sorted_v[row * n + target] = v[row * n + source];
        }
    }
    Ok((values, Array::from_vec(vec![n, n], sorted_v)?))
}

/// 迹。
pub fn trace(matrix: &Array) -> MathResult<f64> {
    let n = square_dims(matrix)?;
    Ok((0..n).map(|i| matrix.data()[i * n + i]).sum())
}

/// 矩阵秩（方形或矩形，`0×0` 与全零阵为 0）。
///
/// 判零口径对齐 `numpy.linalg.matrix_rank`：`tol = max(m, n) · eps · max|A|`，大于 `tol`
/// 的主元才计数。实现用**列主元高斯消元**直接作用在原矩阵上（不由 SVD 数奇异值）：
/// 消元不含 SVD 迭代的收敛误差，秩判断只看消元主元是否超过相对容差，口径与 NumPy 一致。
pub fn rank(matrix: &Array) -> MathResult<usize> {
    if matrix.ndim() != 2 {
        return Err(MathError::Unsupported("rank 需要二维矩阵"));
    }
    let (rows, cols) = (matrix.shape()[0], matrix.shape()[1]);
    let mut a = matrix.data().to_vec();
    let mut max_abs = 0.0f64;
    for &value in &a {
        if !value.is_finite() {
            return Err(MathError::NotFinite);
        }
        max_abs = max_abs.max(value.abs());
    }
    if max_abs == 0.0 {
        return Ok(0);
    }
    let tol = max_abs * rows.max(cols) as f64 * f64::EPSILON;

    let mut rank = 0usize;
    let mut row = 0usize;
    for col in 0..cols {
        if row >= rows {
            break;
        }
        // 列主元：当前行以下找绝对值最大的元素。
        let mut pivot = row;
        for r in (row + 1)..rows {
            if a[r * cols + col].abs() > a[pivot * cols + col].abs() {
                pivot = r;
            }
        }
        if a[pivot * cols + col].abs() <= tol {
            continue;
        }
        if pivot != row {
            for c in 0..cols {
                a.swap(pivot * cols + c, row * cols + c);
            }
        }
        let pivot_value = a[row * cols + col];
        for r in (row + 1)..rows {
            let factor = a[r * cols + col] / pivot_value;
            if factor != 0.0 {
                for c in col..cols {
                    a[r * cols + c] -= factor * a[row * cols + c];
                }
            }
        }
        row += 1;
        rank += 1;
    }
    Ok(rank)
}

/// 多右端线性方程组 `A·X = B`（`B` 为 `n×k`）。
pub fn solve_matrix(matrix: &Array, rhs: &Array) -> MathResult<Array> {
    let n = square_dims(matrix)?;
    if rhs.ndim() != 2 || rhs.shape()[0] != n {
        return Err(MathError::ShapeMismatch {
            lhs: vec![n, rhs.shape().first().copied().unwrap_or(0)],
            rhs: rhs.shape().to_vec(),
        });
    }
    let k = rhs.shape()[1];
    let mut out = vec![0.0f64; n * k];
    for col in 0..k {
        let unit: Vec<f64> = (0..n).map(|row| rhs.data()[row * k + col]).collect();
        let column = solve(matrix, &unit)?;
        for row in 0..n {
            out[row * k + col] = column[row];
        }
    }
    Array::from_vec(vec![n, k], out)
}

/// 奇异值分解 `A = U·diag(s)·Vᵀ`：`U` 为 `m×k`、`s` 长 `k`（降序）、`Vt` 为 `k×n`，`k = min(m, n)`。
///
/// 实现方式：**单边 Jacobi**——对 `A` 的列两两做正交旋转（`‖A·v_p‖` 与 `‖A·v_q‖` 的
/// 交叉项消到 0），同时把同一旋转累积到 `V`；收敛后列范数就是奇异值、单位化后的列就是 `U`。
/// 不显式形成 `AᵀA`，因此小奇异值不被平方垫高到 `√eps` 量级（相对误差仍在 `eps` 量级）。
/// `m < n` 时对 `Aᵀ` 走同一分解再交换两侧。
pub fn svd(matrix: &Array) -> MathResult<(Array, Vec<f64>, Array)> {
    if matrix.ndim() != 2 {
        return Err(MathError::Unsupported("需要二维矩阵"));
    }
    if matrix.data().iter().any(|value| !value.is_finite()) {
        return Err(MathError::NotFinite);
    }
    let (m, n) = (matrix.shape()[0], matrix.shape()[1]);
    if m >= n {
        svd_tall(matrix, m, n)
    } else {
        // A 为 m×n（矮）：先对 Aᵀ（n×m，高）分解，再交换两侧。
        let transposed = crate::shape::transpose(matrix);
        let (u_high, s, vt_high) = svd_tall(&transposed, n, m)?;
        // Aᵀ = U' S V'ᵀ  ⇒  A = V' S U'ᵀ
        let u = crate::shape::transpose(&vt_high);
        let vt = crate::shape::transpose(&u_high);
        Ok((u, s, vt))
    }
}

fn svd_tall(matrix: &Array, m: usize, n: usize) -> MathResult<(Array, Vec<f64>, Array)> {
    let at = |r: usize, c: usize| matrix.data()[r * n + c];
    // 列主存：`cols[j]` 是 A 的第 j 列（长 m）；`v_cols[j]` 是 V 的第 j 列（长 n，初值单位阵）。
    let mut cols: Vec<Vec<f64>> = (0..n).map(|j| (0..m).map(|r| at(r, j)).collect()).collect();
    let mut v_cols: Vec<Vec<f64>> = (0..n)
        .map(|j| {
            let mut column = vec![0.0f64; n];
            column[j] = 1.0;
            column
        })
        .collect();

    // 循环 Jacobi：按 (p, q) 字典序逐对正交化，一轮不再发生有效旋转即收敛。
    for _sweep in 0..64 {
        let mut rotated = false;
        for p in 0..n {
            for q in (p + 1)..n {
                let alpha: f64 = cols[p].iter().map(|x| x * x).sum();
                let beta: f64 = cols[q].iter().map(|x| x * x).sum();
                let gamma: f64 = cols[p].iter().zip(cols[q].iter()).map(|(a, b)| a * b).sum();
                let threshold = 1e-15 * (alpha * beta).sqrt();
                if gamma == 0.0 || gamma.abs() <= threshold {
                    continue;
                }
                rotated = true;
                // 求旋转角使两列正交：t² + 2ζt − 1 = 0 取小根，数值稳定式 t = sign(ζ)/(|ζ|+√(1+ζ²))。
                let zeta = (beta - alpha) / (2.0 * gamma);
                let t = zeta.signum() / (zeta.abs() + (zeta * zeta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = c * t;
                for r in 0..m {
                    let left = cols[p][r];
                    let right = cols[q][r];
                    cols[p][r] = c * left - s * right;
                    cols[q][r] = s * left + c * right;
                }
                for r in 0..n {
                    let left = v_cols[p][r];
                    let right = v_cols[q][r];
                    v_cols[p][r] = c * left - s * right;
                    v_cols[q][r] = s * left + c * right;
                }
            }
        }
        if !rotated {
            break;
        }
    }

    let singular: Vec<f64> = cols
        .iter()
        .map(|column| column.iter().map(|x| x * x).sum::<f64>().sqrt())
        .collect();
    // 降序；相等时 sort_by 稳定，保持原列序（结果可复现）。
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| singular[b].total_cmp(&singular[a]));
    let largest = order.first().map(|&i| singular[i]).unwrap_or(0.0);
    // 相对该量级的零奇异值列无法稳定单位化；用标准基补正交方向，保证 U 的 k 列完整正交归一。
    let cutoff = 1e-14 * m.max(n) as f64 * largest;

    let mut sorted_singular = Vec::with_capacity(n);
    let mut u_columns: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut vt = vec![0.0f64; n * n];
    for (target, &source) in order.iter().enumerate() {
        let sigma = singular[source];
        sorted_singular.push(sigma);
        let u_col = if sigma > 0.0 && sigma > cutoff {
            cols[source].iter().map(|value| value / sigma).collect()
        } else {
            orthonormal_completion(m, &u_columns)
        };
        u_columns.push(u_col);
        for r in 0..n {
            // V 的第 source 列就是 Vᵀ 的第 target 行。
            vt[target * n + r] = v_cols[source][r];
        }
    }
    let mut u = vec![0.0f64; m * n];
    for (target, column) in u_columns.iter().enumerate() {
        for r in 0..m {
            u[r * n + target] = column[r];
        }
    }
    Ok((
        Array::from_vec(vec![m, n], u)?,
        sorted_singular,
        Array::from_vec(vec![n, n], vt)?,
    ))
}

/// 在 `dim` 维空间里补一个与 `existing` 全部列正交归一的单位向量（零奇异值的 U 列用）。
///
/// 从标准基里挑正交化后残差最大的候选并再正交化一次，避免累计舍入误差；
/// 理论上 `dim >= existing.len() + 1`，补不出来时返回零向量兜底。
fn orthonormal_completion(dim: usize, existing: &[Vec<f64>]) -> Vec<f64> {
    let mut best = vec![0.0f64; dim];
    let mut best_norm = 0.0f64;
    for unit in 0..dim {
        let mut candidate = vec![0.0f64; dim];
        candidate[unit] = 1.0;
        for _pass in 0..2 {
            for prev in existing {
                let dot: f64 = candidate.iter().zip(prev.iter()).map(|(a, b)| a * b).sum();
                for (slot, value) in candidate.iter_mut().zip(prev.iter()) {
                    *slot -= dot * value;
                }
            }
        }
        let norm = candidate
            .iter()
            .map(|value| value * value)
            .sum::<f64>()
            .sqrt();
        if norm > best_norm {
            best_norm = norm;
            best = candidate;
            if norm > 0.7 {
                break;
            }
        }
    }
    if best_norm > 1e-12 {
        for value in &mut best {
            *value /= best_norm;
        }
        best
    } else {
        vec![0.0f64; dim]
    }
}

/// 伪逆（Moore-Penrose），截断阈值 `1e-12 · max(m, n) · σmax`。
pub fn pinv(matrix: &Array) -> MathResult<Array> {
    let (u, s, vt) = svd(matrix)?;
    let (m, k) = (u.shape()[0], s.len());
    let n = vt.shape()[1];
    let cutoff = 1e-12 * (m.max(n) as f64) * s.first().copied().unwrap_or(0.0);
    let mut out = vec![0.0f64; n * m];
    for row in 0..n {
        for col in 0..m {
            let mut acc = 0.0;
            for j in 0..k {
                if s[j] > cutoff {
                    acc += vt.data()[j * n + row] * u.data()[col * k + j] / s[j];
                }
            }
            out[row * m + col] = acc;
        }
    }
    Array::from_vec(vec![n, m], out)
}

/// 最小二乘 `min ‖A·x − b‖`（走伪逆，秩亏也给出最小范数解）。
pub fn lstsq(matrix: &Array, rhs: &[f64]) -> MathResult<Vec<f64>> {
    let inverse = pinv(matrix)?;
    let n = inverse.shape()[0];
    let m = inverse.shape()[1];
    if rhs.len() != m {
        return Err(MathError::ShapeMismatch {
            lhs: vec![m],
            rhs: vec![rhs.len()],
        });
    }
    let mut out = vec![0.0f64; n];
    for row in 0..n {
        let mut acc = 0.0;
        for c in 0..m {
            acc += inverse.data()[row * m + c] * rhs[c];
        }
        out[row] = acc;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::approx_eq;

    fn mat(rows: &[&[f64]]) -> Array {
        let n = rows.len();
        let m = rows[0].len();
        let mut data = Vec::with_capacity(n * m);
        for row in rows {
            data.extend_from_slice(row);
        }
        Array::from_vec(vec![n, m], data).unwrap()
    }

    #[test]
    fn lu_reconstructs_and_solves() {
        let a = mat(&[&[4.0, 3.0], &[6.0, 3.0]]);
        let (l, u, perm) = lu(&a).unwrap();
        // P·A = L·U 校验
        for r in 0..2 {
            for c in 0..2 {
                let mut acc = 0.0;
                for k in 0..2 {
                    acc += l.data()[r * 2 + k] * u.data()[k * 2 + c];
                }
                assert!(approx_eq(acc, a.data()[perm[r] * 2 + c]));
            }
        }
        let x = solve(&a, &[1.0, 0.0]).unwrap();
        let (x0, x1) = (x[0], x[1]);
        assert!(approx_eq(4.0 * x0 + 3.0 * x1, 1.0));
        assert!(approx_eq(6.0 * x0 + 3.0 * x1, 0.0));
    }

    #[test]
    fn inverse_and_cholesky() {
        let a = mat(&[&[4.0, 1.0], &[1.0, 3.0]]);
        let inv = inverse(&a).unwrap();
        let id = crate::mat::matmul(&a, &inv).unwrap();
        assert!(approx_eq(id.data()[0], 1.0));
        assert!(approx_eq(id.data()[1], 0.0));

        let l = cholesky(&a).unwrap();
        assert!(approx_eq(l.data()[0], 2.0));
        assert!(cholesky(&mat(&[&[-1.0, 0.0], &[0.0, -1.0]])).is_err());
    }

    #[test]
    fn qr_and_eigen() {
        let a = mat(&[&[1.0, 0.0], &[0.0, 2.0], &[0.0, 0.0]]);
        let (q, r) = qr(&a).unwrap();
        let rebuilt = crate::mat::matmul(&q, &r).unwrap();
        for (got, want) in rebuilt.data().iter().zip(a.data().iter()) {
            assert!(approx_eq(*got, *want));
        }

        let sym = mat(&[&[2.0, 1.0], &[1.0, 2.0]]);
        let (values, _vectors) = eigen_symmetric(&sym).unwrap();
        assert!(approx_eq(values[0], 1.0));
        assert!(approx_eq(values[1], 3.0));
        assert_eq!(trace(&sym).unwrap(), 4.0);
        assert_eq!(rank(&sym).unwrap(), 2);
    }

    #[test]
    fn rank_counts_real_pivots_on_square_and_rectangular() {
        // 满秩方阵
        assert_eq!(rank(&mat(&[&[2.0, 1.0], &[1.0, 2.0]])).unwrap(), 2);
        // 秩亏方阵：第二行是第一行的倍数
        assert_eq!(rank(&mat(&[&[1.0, 1.0], &[1.0, 1.0]])).unwrap(), 1);
        // 全零阵
        assert_eq!(rank(&mat(&[&[0.0, 0.0], &[0.0, 0.0]])).unwrap(), 0);
        // 矩形：宽 2×3（两行成比例）秩 1；高 3×2 秩 2
        assert_eq!(
            rank(&mat(&[&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]])).unwrap(),
            1
        );
        assert_eq!(
            rank(&mat(&[&[1.0, 0.0], &[0.0, 1.0], &[1.0, 1.0]])).unwrap(),
            2
        );
        // 1×4 与 4×1
        assert_eq!(rank(&mat(&[&[3.0, -1.0, 0.0, 2.0]])).unwrap(), 1);
        // 非二维输入要报错，而不是静默返回 0
        assert!(rank(&Array::vector(vec![1.0, 2.0])).is_err());
        // 近奇异但主元确实大于容差：秩 2（容差是相对 max|A| 的 eps 量级）
        assert_eq!(rank(&mat(&[&[1.0, 1.0], &[1.0, 1.0 + 1e-10]])).unwrap(), 2);
    }

    #[test]
    fn svd_reconstructs_and_orders_singular_values() {
        // 2×3（行 < 列，走转置分支）
        let wide = mat(&[&[1.0, 2.0, 3.0], &[0.0, 1.0, 4.0]]);
        let (u, s, vt) = svd(&wide).unwrap();
        assert_eq!(u.shape(), &[2, 2]);
        assert_eq!(s.len(), 2);
        assert_eq!(vt.shape(), &[2, 3]);
        assert!(s[0] >= s[1]);
        for row in 0..2 {
            for col in 0..3 {
                let mut acc = 0.0;
                for k in 0..2 {
                    acc += u.data()[row * 2 + k] * s[k] * vt.data()[k * 3 + col];
                }
                assert!(approx_eq(acc, wide.data()[row * 3 + col]));
            }
        }

        // 3×2（行 > 列）
        let tall = mat(&[&[1.0, 0.0], &[0.0, 2.0], &[0.0, 0.0]]);
        let (u, s, vt) = svd(&tall).unwrap();
        assert_eq!(u.shape(), &[3, 2]);
        assert_eq!(vt.shape(), &[2, 2]);
        assert!(approx_eq(s[0], 2.0));
        assert!(approx_eq(s[1], 1.0));
    }

    #[test]
    fn pinv_and_least_squares() {
        let diag = mat(&[&[1.0, 0.0], &[0.0, 2.0]]);
        let inverse_like = pinv(&diag).unwrap();
        assert!(approx_eq(inverse_like.data()[0], 1.0));
        assert!(approx_eq(inverse_like.data()[3], 0.5));

        // 过定方程：y = 1 + 2x
        let design = mat(&[&[1.0, 0.0], &[1.0, 1.0], &[1.0, 2.0], &[1.0, 3.0]]);
        let solution = lstsq(&design, &[1.0, 3.0, 5.0, 7.0]).unwrap();
        assert!(approx_eq(solution[0], 1.0));
        assert!(approx_eq(solution[1], 2.0));
        assert!(lstsq(&design, &[1.0, 2.0]).is_err());

        // 多右端：X = A⁻¹·B
        let a = mat(&[&[2.0, 1.0], &[1.0, 3.0]]);
        let b = mat(&[&[3.0, 6.0], &[5.0, 8.0]]);
        let x = solve_matrix(&a, &b).unwrap();
        let expect = [0.8, 2.0, 1.4, 2.0];
        for (got, want) in x.data().iter().zip(expect.iter()) {
            assert!(approx_eq(*got, *want));
        }
        assert!(solve_matrix(&a, &mat(&[&[1.0]])).is_err());
    }

    /// `U·diag(s)·Vᵀ`（`U` 为 `m×k`、`Vt` 为 `k×n`、`k = s.len()`）。
    fn reconstruct(u: &Array, s: &[f64], vt: &Array, m: usize, n: usize) -> Vec<f64> {
        let k = s.len();
        let mut out = vec![0.0f64; m * n];
        for r in 0..m {
            for c in 0..n {
                let mut acc = 0.0;
                for j in 0..k {
                    acc += u.data()[r * k + j] * s[j] * vt.data()[j * n + c];
                }
                out[r * n + c] = acc;
            }
        }
        out
    }

    #[test]
    fn svd_keeps_relative_accuracy_for_tiny_singular_values() {
        // 病态对角阵：σmax = 1、次奇异值 1e-9。若走 AᵀA，1e-9² = 1e-18 会落在 eps 之下被当成 0；
        // 单边 Jacobi 直接作用在列向量上，1e-9 仍可读出且相对误差在 1e-6 内。
        let a = mat(&[&[1.0, 0.0], &[0.0, 1e-9]]);
        let (u, s, vt) = svd(&a).unwrap();
        assert!(approx_eq(s[0], 1.0));
        assert!((s[1] - 1e-9).abs() / 1e-9 < 1e-6, "s = {s:?}");
        for (got, want) in reconstruct(&u, &s, &vt, 2, 2).iter().zip(a.data()) {
            assert!((got - want).abs() < 1e-12);
        }
        // 伪逆不把小奇异值当零截掉（截断阈值 1e-12 · max(m,n) · σmax ≈ 2e-12 ≪ 1e-9）。
        let pinv_a = pinv(&a).unwrap();
        assert!(
            (pinv_a.data()[3] - 1e9).abs() / 1e9 < 1e-6,
            "{:?}",
            pinv_a.data()
        );
    }

    #[test]
    fn svd_is_orthonormal_and_reconstructs_on_rectangular_inputs() {
        let tall = mat(&[&[1.0, 2.0], &[3.0, 4.0], &[5.0, 6.0]]);
        let wide = crate::shape::transpose(&tall);
        for matrix in [tall, wide] {
            let (m, n) = (matrix.shape()[0], matrix.shape()[1]);
            let (u, s, vt) = svd(&matrix).unwrap();
            let k = s.len();
            assert_eq!(k, m.min(n));
            // U 的列正交归一。
            let ut_u = crate::mat::matmul(&crate::shape::transpose(&u), &u).unwrap();
            for r in 0..k {
                for c in 0..k {
                    let want = if r == c { 1.0 } else { 0.0 };
                    assert!(
                        (ut_u.data()[r * k + c] - want).abs() < 1e-12,
                        "U 不正交：{ut_u:?}"
                    );
                }
            }
            // Vᵀ 的行正交归一。
            let v_vt = crate::mat::matmul(&vt, &crate::shape::transpose(&vt)).unwrap();
            for r in 0..k {
                for c in 0..k {
                    let want = if r == c { 1.0 } else { 0.0 };
                    assert!(
                        (v_vt.data()[r * k + c] - want).abs() < 1e-12,
                        "V 不正交：{v_vt:?}"
                    );
                }
            }
            // 重建回原矩阵。
            for (got, want) in reconstruct(&u, &s, &vt, m, n).iter().zip(matrix.data()) {
                assert!((got - want).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn solve_and_lu_are_scale_invariant() {
        // 整体缩到 1e-13 的良态方程仍可解（旧的绝对 1e-12 阈值会误报 Singular）。
        let tiny = mat(&[&[2.0e-13, 1.0e-13], &[1.0e-13, 2.0e-13]]);
        let x = solve(&tiny, &[1.0e-13, 2.0e-13]).unwrap();
        assert!(approx_eq(x[0], 0.0), "{x:?}");
        assert!(approx_eq(x[1], 1.0), "{x:?}");
        let (l, u, _) = lu(&tiny).unwrap();
        assert!(approx_eq(l.data()[0], 1.0) && approx_eq(u.data()[0] * 1e13, 2.0));
        // 零矩阵仍然报奇异，不因相对阈值退化成「可解」。
        assert!(solve(&mat(&[&[0.0, 0.0], &[0.0, 0.0]]), &[1.0, 0.0]).is_err());
    }

    #[test]
    fn qr_householder_stays_orthonormal_on_ill_conditioned_matrices() {
        for n in [4usize, 6, 8] {
            let hilbert: Vec<f64> = (0..n * n)
                .map(|k| 1.0 / ((k / n + k % n + 1) as f64))
                .collect();
            let a = Array::from_vec(vec![n, n], hilbert.clone()).unwrap();
            let (q, r) = qr(&a).unwrap();
            let rebuilt = crate::mat::matmul(&q, &r).unwrap();
            for (got, want) in rebuilt.data().iter().zip(hilbert.iter()) {
                assert!((got - want).abs() < 1e-12, "n={n} 重构误差");
            }
            let qtq = crate::mat::matmul(&crate::shape::transpose(&q), &q).unwrap();
            for i in 0..n {
                for j in 0..n {
                    let want = if i == j { 1.0 } else { 0.0 };
                    assert!(
                        (qtq.data()[i * n + j] - want).abs() < 1e-12,
                        "n={n} QᵀQ 失去正交：{qtq:?}"
                    );
                }
            }
        }
        // 均匀小尺度良态矩阵不再被绝对阈值误判奇异。
        let tiny = mat(&[&[1.0e-13, 0.0], &[0.0, 1.0e-13]]);
        let (q, r) = qr(&tiny).unwrap();
        let rebuilt = crate::mat::matmul(&q, &r).unwrap();
        assert!(approx_eq(rebuilt.data()[0], 1.0e-13));
        assert!(approx_eq(rebuilt.data()[3], 1.0e-13));
        // 秩亏矩阵仍报奇异。
        assert!(qr(&mat(&[&[1.0, 1.0], &[1.0, 1.0]])).is_err());
    }

    #[test]
    fn non_finite_inputs_are_rejected() {
        let nan = mat(&[&[f64::NAN, 0.0], &[0.0, 1.0]]);
        assert!(matches!(lu(&nan), Err(MathError::NotFinite)));
        assert!(matches!(rank(&nan), Err(MathError::NotFinite)));
        assert!(matches!(qr(&nan), Err(MathError::NotFinite)));
        assert!(matches!(cholesky(&nan), Err(MathError::NotFinite)));
        assert!(matches!(eigen_symmetric(&nan), Err(MathError::NotFinite)));
        assert!(matches!(svd(&nan), Err(MathError::NotFinite)));
        let all_nan = mat(&[&[f64::NAN, f64::NAN], &[f64::NAN, f64::NAN]]);
        assert!(matches!(rank(&all_nan), Err(MathError::NotFinite)));
    }

    #[test]
    fn svd_rank_deficient_factors_stay_orthonormal() {
        for matrix in [
            mat(&[&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]]),
            mat(&[&[1.0, 2.0], &[2.0, 4.0], &[3.0, 6.0]]),
        ] {
            let (m, n) = (matrix.shape()[0], matrix.shape()[1]);
            let (u, s, vt) = svd(&matrix).unwrap();
            let k = s.len();
            assert_eq!(k, m.min(n));
            assert!(s[k - 1] <= 1e-12 * s[0].max(1.0));
            let ut_u = crate::mat::matmul(&crate::shape::transpose(&u), &u).unwrap();
            let v_vt = crate::mat::matmul(&vt, &crate::shape::transpose(&vt)).unwrap();
            for i in 0..k {
                for j in 0..k {
                    let want = if i == j { 1.0 } else { 0.0 };
                    assert!(
                        (ut_u.data()[i * k + j] - want).abs() < 1e-12,
                        "U 不正交：{ut_u:?}"
                    );
                    assert!(
                        (v_vt.data()[i * k + j] - want).abs() < 1e-12,
                        "V 不正交：{v_vt:?}"
                    );
                }
            }
            for (got, want) in reconstruct(&u, &s, &vt, m, n).iter().zip(matrix.data()) {
                assert!((got - want).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn eigen_symmetric_converges_at_any_scale() {
        // 1e8 量级的对称阵：特征值落在解析值 1e8 / 3e8 上，特征向量仍正交归一。
        let big = mat(&[&[2.0e8, 1.0e8], &[1.0e8, 2.0e8]]);
        let (values, vectors) = eigen_symmetric(&big).unwrap();
        assert!(approx_eq(values[0], 1.0e8), "{values:?}");
        assert!(approx_eq(values[1], 3.0e8), "{values:?}");
        // 第 i 列是第 i 个特征向量（行主序：data[row*2 + col]）。
        let v0 = [vectors.data()[0], vectors.data()[2]];
        let v1 = [vectors.data()[1], vectors.data()[3]];
        assert!(approx_eq(v0[0] * v0[0] + v0[1] * v0[1], 1.0));
        assert!(approx_eq(v1[0] * v1[0] + v1[1] * v1[1], 1.0));
        assert!(approx_eq(v0[0] * v1[0] + v0[1] * v1[1], 0.0));
    }
}
