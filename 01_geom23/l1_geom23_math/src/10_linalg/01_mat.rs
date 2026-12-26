#![allow(clippy::needless_range_loop)] // 矩阵运算按下标显式展开，比迭代器更好对照公式

//! 线性代数（大模块 10 的第一块）：定长矩阵、向量运算、通用矩阵乘。
//!
//! 口径严格照 `00_doc/00_契约.md` §2.2：**行主序、行向量左乘 `p' = p * M`、平移在最后一行**，
//! 于是 `A * B` 表示"先 A 后 B"。GPU 上传时若目标是列主序（GL / Vulkan 的常见默认），
//! 由 `05_geom23_io` 或各渲染后端在上传前转置，这一层不改口径。

use geom23_contracts::base::{Point3D, Vector3};

use crate::error::{MathError, MathResult};

/// 角度 → 弧度（矩阵构造入参统一用角度制，§2.1）。
pub const DEG_TO_RAD: f64 = std::f64::consts::PI / 180.0;

/// 固定尺寸矩阵行列式/主元判零的相对阈值（按矩阵最大元素量级缩放）。
///
/// 用机器精度量级而不是绝对 1e-12：均匀缩小的良态矩阵（如 1e-5·I）不会被误判奇异，
/// 同时仍把数值上已经不可分辨的秩亏矩阵当成 0。
const PIVOT_EPS: f64 = f64::EPSILON * 64.0;

/// 2×2 矩阵，行主序。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat2 {
    /// 按行存放。
    pub rows: [[f64; 2]; 2],
}

impl Mat2 {
    /// 单位阵。
    pub const fn identity() -> Self {
        Self {
            rows: [[1.0, 0.0], [0.0, 1.0]],
        }
    }

    /// 按行构造。
    pub const fn from_rows(rows: [[f64; 2]; 2]) -> Self {
        Self { rows }
    }

    /// 乘法 `self * rhs`。
    pub fn mul(&self, rhs: &Self) -> Self {
        let mut out = [[0.0f64; 2]; 2];
        for r in 0..2 {
            for c in 0..2 {
                let mut acc = 0.0;
                for k in 0..2 {
                    acc += self.rows[r][k] * rhs.rows[k][c];
                }
                out[r][c] = acc;
            }
        }
        Self { rows: out }
    }

    /// 行向量左乘 `v * M`。
    pub fn mul_vec(&self, v: [f64; 2]) -> [f64; 2] {
        let mut out = [0.0f64; 2];
        for c in 0..2 {
            out[c] = v[0] * self.rows[0][c] + v[1] * self.rows[1][c];
        }
        out
    }

    /// 转置。
    pub fn transpose(&self) -> Self {
        Self {
            rows: [
                [self.rows[0][0], self.rows[1][0]],
                [self.rows[0][1], self.rows[1][1]],
            ],
        }
    }

    /// 行列式。
    pub fn determinant(&self) -> f64 {
        self.rows[0][0] * self.rows[1][1] - self.rows[0][1] * self.rows[1][0]
    }

    /// 逆矩阵；奇异返回 `None`。
    pub fn inverse(&self) -> Option<Self> {
        let det = self.determinant();
        let scale = self
            .rows
            .iter()
            .flatten()
            .fold(0.0f64, |acc, &value| acc.max(value.abs()));
        if scale == 0.0 || !det.is_finite() || det.abs() <= PIVOT_EPS * scale * scale {
            return None;
        }
        let inv = 1.0 / det;
        Some(Self {
            rows: [
                [self.rows[1][1] * inv, -self.rows[0][1] * inv],
                [-self.rows[1][0] * inv, self.rows[0][0] * inv],
            ],
        })
    }
}

/// 3×3 矩阵，行主序。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3 {
    /// 按行存放。
    pub rows: [[f64; 3]; 3],
}

impl Mat3 {
    /// 单位阵。
    pub const fn identity() -> Self {
        Self {
            rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    /// 按行构造。
    pub const fn from_rows(rows: [[f64; 3]; 3]) -> Self {
        Self { rows }
    }

    /// 绕任意轴旋转（角度制，右手定则）。
    pub fn from_axis_angle(axis: Vector3, degrees: f64) -> Self {
        let axis = normalize(axis).unwrap_or(Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        });
        let (s, c) = (degrees * DEG_TO_RAD).sin_cos();
        let t = 1.0 - c;
        let (x, y, z) = (axis.x, axis.y, axis.z);
        Self {
            rows: [
                [t * x * x + c, t * x * y + s * z, t * x * z - s * y],
                [t * x * y - s * z, t * y * y + c, t * y * z + s * x],
                [t * x * z + s * y, t * y * z - s * x, t * z * z + c],
            ],
        }
    }

    /// 乘法 `self * rhs`。
    pub fn mul(&self, rhs: &Self) -> Self {
        let mut out = [[0.0f64; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                let mut acc = 0.0;
                for k in 0..3 {
                    acc += self.rows[r][k] * rhs.rows[k][c];
                }
                out[r][c] = acc;
            }
        }
        Self { rows: out }
    }

    /// 行向量左乘 `v * M`。
    pub fn mul_vec(&self, v: Vector3) -> Vector3 {
        let mut out = [0.0f64; 3];
        let data = [v.x, v.y, v.z];
        for c in 0..3 {
            out[c] =
                data[0] * self.rows[0][c] + data[1] * self.rows[1][c] + data[2] * self.rows[2][c];
        }
        Vector3 {
            x: out[0],
            y: out[1],
            z: out[2],
        }
    }

    /// 转置。
    pub fn transpose(&self) -> Self {
        let mut out = [[0.0f64; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                out[r][c] = self.rows[c][r];
            }
        }
        Self { rows: out }
    }

    /// 行列式。
    pub fn determinant(&self) -> f64 {
        let m = &self.rows;
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }

    /// 逆矩阵（伴随矩阵法）；奇异返回 `None`。
    pub fn inverse(&self) -> Option<Self> {
        let det = self.determinant();
        let scale = self
            .rows
            .iter()
            .flatten()
            .fold(0.0f64, |acc, &value| acc.max(value.abs()));
        if scale == 0.0 || !det.is_finite() || det.abs() <= PIVOT_EPS * scale * scale * scale {
            return None;
        }
        let m = &self.rows;
        let inv = 1.0 / det;
        Some(Self {
            rows: [
                [
                    (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv,
                    (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv,
                    (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv,
                ],
                [
                    (m[1][2] * m[2][0] - m[1][0] * m[2][2]) * inv,
                    (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv,
                    (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv,
                ],
                [
                    (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv,
                    (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv,
                    (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv,
                ],
            ],
        })
    }
}

/// 4×4 矩阵，行主序；仿射变换的平移在第 3 行。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    /// 按行存放。
    pub rows: [[f64; 4]; 4],
}

impl Mat4 {
    /// 单位阵。
    pub const fn identity() -> Self {
        Self {
            rows: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// 按行构造。
    pub const fn from_rows(rows: [[f64; 4]; 4]) -> Self {
        Self { rows }
    }

    /// 平移（第 3 行）。
    pub fn translation(offset: Vector3) -> Self {
        let mut out = Self::identity();
        out.rows[3] = [offset.x, offset.y, offset.z, 1.0];
        out
    }

    /// 缩放（对角）。
    pub fn scaling(scale: Vector3) -> Self {
        let mut out = Self::identity();
        out.rows[0][0] = scale.x;
        out.rows[1][1] = scale.y;
        out.rows[2][2] = scale.z;
        out
    }

    /// 绕 X 轴旋转（角度制）。
    pub fn rotation_x(degrees: f64) -> Self {
        let (s, c) = (degrees * DEG_TO_RAD).sin_cos();
        Self::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, c, s, 0.0],
            [0.0, -s, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// 绕 Y 轴旋转（角度制）。
    pub fn rotation_y(degrees: f64) -> Self {
        let (s, c) = (degrees * DEG_TO_RAD).sin_cos();
        Self::from_rows([
            [c, 0.0, -s, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [s, 0.0, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// 绕 Z 轴旋转（角度制）。
    pub fn rotation_z(degrees: f64) -> Self {
        let (s, c) = (degrees * DEG_TO_RAD).sin_cos();
        Self::from_rows([
            [c, s, 0.0, 0.0],
            [-s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// 绕任意轴旋转（角度制，右手定则；轴内部归一化）。
    pub fn from_axis_angle(axis: Vector3, degrees: f64) -> Self {
        let rot = Mat3::from_axis_angle(axis, degrees);
        let mut out = Self::identity();
        for r in 0..3 {
            for c in 0..3 {
                out.rows[r][c] = rot.rows[r][c];
            }
        }
        out
    }

    /// 乘法 `self * rhs`（行向量语义下即"先 self 后 rhs"）。
    pub fn mul(&self, rhs: &Self) -> Self {
        let mut out = [[0.0f64; 4]; 4];
        for r in 0..4 {
            for c in 0..4 {
                let mut acc = 0.0;
                for k in 0..4 {
                    acc += self.rows[r][k] * rhs.rows[k][c];
                }
                out[r][c] = acc;
            }
        }
        Self { rows: out }
    }

    /// 变换点（齐次 w = 1，含透视除法）。
    ///
    /// 热路径：按行显式展开 4 列乘加（不做通用循环与临时数组），透视除法合并为一次倒数乘。
    #[inline]
    pub fn mul_point(&self, point: Point3D) -> Point3D {
        let r = &self.rows;
        let (x, y, z) = (point.x, point.y, point.z);
        let ox = x * r[0][0] + y * r[1][0] + z * r[2][0] + r[3][0];
        let oy = x * r[0][1] + y * r[1][1] + z * r[2][1] + r[3][1];
        let oz = x * r[0][2] + y * r[1][2] + z * r[2][2] + r[3][2];
        let ow = x * r[0][3] + y * r[1][3] + z * r[2][3] + r[3][3];
        let inv_w = if ow == 0.0 { 1.0 } else { 1.0 / ow };
        Point3D {
            x: ox * inv_w,
            y: oy * inv_w,
            z: oz * inv_w,
        }
    }

    /// 变换方向（齐次 w = 0，忽略平移）。
    #[inline]
    pub fn mul_vector(&self, vector: Vector3) -> Vector3 {
        let r = &self.rows;
        let (x, y, z) = (vector.x, vector.y, vector.z);
        Vector3 {
            x: x * r[0][0] + y * r[1][0] + z * r[2][0],
            y: x * r[0][1] + y * r[1][1] + z * r[2][1],
            z: x * r[0][2] + y * r[1][2] + z * r[2][2],
        }
    }

    /// 转置。
    pub fn transpose(&self) -> Self {
        let mut out = [[0.0f64; 4]; 4];
        for r in 0..4 {
            for c in 0..4 {
                out[r][c] = self.rows[c][r];
            }
        }
        Self { rows: out }
    }

    /// 是否仿射（前三行第 4 列为 0，末行第 4 列为 1；平移在末行，不在末列）。
    pub fn is_affine(&self) -> bool {
        let rows = &self.rows;
        rows[0][3] == 0.0 && rows[1][3] == 0.0 && rows[2][3] == 0.0 && rows[3][3] == 1.0
    }

    /// 行列式（高斯消元，带行交换）。
    pub fn determinant(&self) -> f64 {
        let mut a = self.rows;
        let mut scale = 0.0f64;
        for row in &a {
            for &value in row {
                if value.is_finite() {
                    scale = scale.max(value.abs());
                }
            }
        }
        let tolerance = PIVOT_EPS * scale;
        let mut det = 1.0;
        for col in 0..4 {
            let mut pivot = col;
            for r in (col + 1)..4 {
                if a[r][col].abs() > a[pivot][col].abs() {
                    pivot = r;
                }
            }
            let pivot_value = a[pivot][col];
            if !pivot_value.is_finite() {
                return f64::NAN;
            }
            if pivot_value == 0.0 || pivot_value.abs() <= tolerance {
                return 0.0;
            }
            if pivot != col {
                a.swap(pivot, col);
                det = -det;
            }
            det *= a[col][col];
            let pivot_row = a[col];
            for r in (col + 1)..4 {
                let factor = a[r][col] / pivot_row[col];
                for c in col..4 {
                    a[r][c] -= factor * pivot_row[c];
                }
            }
        }
        det
    }

    /// 逆矩阵（Gauss-Jordan，部分主元）；奇异返回 `None`。
    pub fn inverse(&self) -> Option<Self> {
        let mut a = self.rows;
        let mut scale = 0.0f64;
        for row in &a {
            for &value in row {
                if value.is_finite() {
                    scale = scale.max(value.abs());
                }
            }
        }
        let tolerance = PIVOT_EPS * scale;
        let mut inv = Self::identity().rows;
        for col in 0..4 {
            let mut pivot = col;
            for r in (col + 1)..4 {
                if a[r][col].abs() > a[pivot][col].abs() {
                    pivot = r;
                }
            }
            let pivot_value = a[pivot][col];
            if !pivot_value.is_finite() || pivot_value == 0.0 || pivot_value.abs() <= tolerance {
                return None;
            }
            a.swap(pivot, col);
            inv.swap(pivot, col);
            let scale = a[col][col];
            for c in 0..4 {
                a[col][c] /= scale;
                inv[col][c] /= scale;
            }
            for r in 0..4 {
                if r == col {
                    continue;
                }
                let factor = a[r][col];
                if factor == 0.0 {
                    continue;
                }
                for c in 0..4 {
                    a[r][c] -= factor * a[col][c];
                    inv[r][c] -= factor * inv[col][c];
                }
            }
        }
        Some(Self { rows: inv })
    }
}

/// 向量点积。
#[inline]
pub fn dot(lhs: Vector3, rhs: Vector3) -> f64 {
    lhs.x * rhs.x + lhs.y * rhs.y + lhs.z * rhs.z
}

/// 向量叉积（右手：`x × y = z`）。
#[inline]
pub fn cross(lhs: Vector3, rhs: Vector3) -> Vector3 {
    Vector3 {
        x: lhs.y * rhs.z - lhs.z * rhs.y,
        y: lhs.z * rhs.x - lhs.x * rhs.z,
        z: lhs.x * rhs.y - lhs.y * rhs.x,
    }
}

/// 向量加法（逐分量）。
#[inline]
pub fn add(lhs: Vector3, rhs: Vector3) -> Vector3 {
    Vector3 {
        x: lhs.x + rhs.x,
        y: lhs.y + rhs.y,
        z: lhs.z + rhs.z,
    }
}

/// 向量减法（`lhs - rhs`，逐分量）。
#[inline]
pub fn sub(lhs: Vector3, rhs: Vector3) -> Vector3 {
    Vector3 {
        x: lhs.x - rhs.x,
        y: lhs.y - rhs.y,
        z: lhs.z - rhs.z,
    }
}

/// 向量数乘。
#[inline]
pub fn scale(vector: Vector3, factor: f64) -> Vector3 {
    Vector3 {
        x: vector.x * factor,
        y: vector.y * factor,
        z: vector.z * factor,
    }
}

/// 两点之差（`lhs - rhs`）。
#[inline]
pub fn sub_point(lhs: Point3D, rhs: Point3D) -> Vector3 {
    Vector3 {
        x: lhs.x - rhs.x,
        y: lhs.y - rhs.y,
        z: lhs.z - rhs.z,
    }
}

/// 点 + 向量。
#[inline]
pub fn add_point(point: Point3D, vector: Vector3) -> Point3D {
    Point3D {
        x: point.x + vector.x,
        y: point.y + vector.y,
        z: point.z + vector.z,
    }
}

/// 长度平方（避免开方，比较距离时优先用它）。
#[inline]
pub fn length_squared(vector: Vector3) -> f64 {
    dot(vector, vector)
}

/// 长度（hypot 链，避免大/小分量平方时溢出或下溢）。
#[inline]
pub fn length(vector: Vector3) -> f64 {
    vector.x.hypot(vector.y).hypot(vector.z)
}

/// 归一化；零向量或含非有限分量返回 `None`（不静默返回零向量）。
///
/// 先按最大分量缩放再求模，任意量级的有限非零向量都能稳定单位化
/// （不再用绝对阈值 1e-12，也不会因 `x²+y²+z²` 溢出而误判零向量）。
#[inline]
pub fn normalize(vector: Vector3) -> Option<Vector3> {
    let max = vector.x.abs().max(vector.y.abs()).max(vector.z.abs());
    if max == 0.0 || !max.is_finite() {
        return None;
    }
    let (x, y, z) = (vector.x / max, vector.y / max, vector.z / max);
    let len = (x * x + y * y + z * z).sqrt();
    if !len.is_finite() || len == 0.0 {
        return None;
    }
    let inv = 1.0 / len;
    Some(Vector3 {
        x: x * inv,
        y: y * inv,
        z: z * inv,
    })
}

/// 两点距离。
pub fn distance(lhs: Point3D, rhs: Point3D) -> f64 {
    let d = Vector3 {
        x: lhs.x - rhs.x,
        y: lhs.y - rhs.y,
        z: lhs.z - rhs.z,
    };
    length(d)
}

/// 向量线性插值。
pub fn lerp_vector(lhs: Vector3, rhs: Vector3, t: f64) -> Vector3 {
    Vector3 {
        x: lhs.x + t * (rhs.x - lhs.x),
        y: lhs.y + t * (rhs.y - lhs.y),
        z: lhs.z + t * (rhs.z - lhs.z),
    }
}

/// 沿法线反射（法线需已归一）。
pub fn reflect(direction: Vector3, normal: Vector3) -> Vector3 {
    let k = 2.0 * dot(direction, normal);
    Vector3 {
        x: direction.x - k * normal.x,
        y: direction.y - k * normal.y,
        z: direction.z - k * normal.z,
    }
}

/// 向量逐分量近似相等（容差用库默认 [`crate::error::EPS`]）。
pub fn approx_vec(lhs: Vector3, rhs: Vector3) -> bool {
    crate::error::approx_eq(lhs.x, rhs.x)
        && crate::error::approx_eq(lhs.y, rhs.y)
        && crate::error::approx_eq(lhs.z, rhs.z)
}

/// 点逐分量近似相等。
pub fn approx_point(lhs: Point3D, rhs: Point3D) -> bool {
    crate::error::approx_eq(lhs.x, rhs.x)
        && crate::error::approx_eq(lhs.y, rhs.y)
        && crate::error::approx_eq(lhs.z, rhs.z)
}

/// 通用一维点积（`Array` 展平后使用）。
///
/// 4 元素（逐行点积热路径）直接展开；更长切片用 8 路累加打破串行依赖链，
/// 尾部再逐项累加。`#[inline]` 让逐行调用的调用方能把小长度分支内联掉。
#[inline]
pub fn dot_slice(lhs: &[f64], rhs: &[f64]) -> MathResult<f64> {
    if lhs.len() != rhs.len() {
        return Err(MathError::ShapeMismatch {
            lhs: vec![lhs.len()],
            rhs: vec![rhs.len()],
        });
    }
    let n = lhs.len();
    if n == 4 {
        return Ok(lhs[0] * rhs[0] + lhs[1] * rhs[1] + lhs[2] * rhs[2] + lhs[3] * rhs[3]);
    }
    let mut acc = [0.0f64; 8];
    let mut rest_l = lhs;
    let mut rest_r = rhs;
    while rest_l.len() >= 8 {
        for k in 0..8 {
            acc[k] += rest_l[k] * rest_r[k];
        }
        rest_l = &rest_l[8..];
        rest_r = &rest_r[8..];
    }
    let mut tail = 0.0;
    for (a, b) in rest_l.iter().zip(rest_r.iter()) {
        tail += a * b;
    }
    let lo = (acc[0] + acc[4]) + (acc[1] + acc[5]);
    let hi = (acc[2] + acc[6]) + (acc[3] + acc[7]);
    Ok((lo + hi) + tail)
}

/// 通用外积：一维 `m` 与一维 `n` 得 `m×n`，元素为 `lhs[i]·rhs[j]`。
pub fn outer(
    lhs: &crate::array::Array,
    rhs: &crate::array::Array,
) -> MathResult<crate::array::Array> {
    if lhs.ndim() > 1 || rhs.ndim() > 1 {
        return Err(MathError::Unsupported("outer 只接受零维或一维输入"));
    }
    let rows = lhs.len();
    let cols = rhs.len();
    let mut data = Vec::with_capacity(rows * cols);
    for &a in lhs.data() {
        for &b in rhs.data() {
            data.push(a * b);
        }
    }
    crate::array::Array::from_vec(vec![rows, cols], data)
}

/// 通用矩阵乘（对齐 `numpy.matmul`）：行主序，支持 1D / 2D 与 N 维批量广播。
///
/// - 1D·1D → 标量（形状 `[]`，即内积）；
/// - 2D·1D → 1D；1D·2D → 1D；
/// - N 维输入把末尾两维当矩阵、前面的维按广播规则对齐，批量内各自做 (m×k)·(k·n)；
/// - 零维标量不接受（与 NumPy 一致，标量乘法请用 `arith::mul`）。
pub fn matmul(
    lhs: &crate::array::Array,
    rhs: &crate::array::Array,
) -> MathResult<crate::array::Array> {
    use crate::array::Array;
    let plan = plan_matmul(lhs, rhs)?;
    let total = plan.total();
    let out_shape = plan.out_shape();
    let mut data = vec![0.0f64; total];
    fill_matmul(&plan, lhs, rhs, &mut data);
    Array::from_vec(out_shape, data)
}

/// 通用矩阵乘并写入预分配输出（零分配热路径）。
///
/// 语义与 [`matmul`] 完全一致；`out` 的形状必须等于 `matmul` 的结果形状，
/// 否则返回 [`MathError::ShapeMismatch`]（`lhs` 为 `out` 的实际形状）。
pub fn matmul_into(
    lhs: &crate::array::Array,
    rhs: &crate::array::Array,
    out: &mut crate::array::Array,
) -> MathResult<()> {
    let plan = plan_matmul(lhs, rhs)?;
    if !plan.matches_out_shape(out.shape()) {
        return Err(MathError::ShapeMismatch {
            lhs: out.shape().to_vec(),
            rhs: plan.out_shape(),
        });
    }
    fill_matmul(&plan, lhs, rhs, out.data_mut());
    Ok(())
}

/// `matmul` 的形状与批量规划（`matmul` 与 `matmul_into` 共用，保证两者口径一致）。
struct MatmulPlan {
    rows: usize,
    inner: usize,
    cols: usize,
    lhs_batch: Vec<usize>,
    rhs_batch: Vec<usize>,
    batch: Vec<usize>,
    lhs_is_vector: bool,
    rhs_is_vector: bool,
}

impl MatmulPlan {
    fn total(&self) -> usize {
        // 空 batch 的乘积本来就是 1；不能 `.max(1)`，否则含 0 长度 batch 维会被算成非零。
        self.batch.iter().copied().product::<usize>() * self.rows * self.cols
    }

    /// 结果形状（只在分配式 `matmul` 与报错分支才建 `Vec`）。
    fn out_shape(&self) -> Vec<usize> {
        let mut out = self.batch.clone();
        if !(self.lhs_is_vector && self.rhs_is_vector) {
            if !self.lhs_is_vector {
                out.push(self.rows);
            }
            if !self.rhs_is_vector {
                out.push(self.cols);
            }
        }
        out
    }

    /// 零分配核对预分配输出形状是否等于结果形状。
    fn matches_out_shape(&self, shape: &[usize]) -> bool {
        let mut k = 0usize;
        for &d in &self.batch {
            if k >= shape.len() || shape[k] != d {
                return false;
            }
            k += 1;
        }
        if !(self.lhs_is_vector && self.rhs_is_vector) {
            if !self.lhs_is_vector {
                if k >= shape.len() || shape[k] != self.rows {
                    return false;
                }
                k += 1;
            }
            if !self.rhs_is_vector {
                if k >= shape.len() || shape[k] != self.cols {
                    return false;
                }
                k += 1;
            }
        }
        k == shape.len()
    }
}

fn plan_matmul(lhs: &crate::array::Array, rhs: &crate::array::Array) -> MathResult<MatmulPlan> {
    if lhs.ndim() == 0 || rhs.ndim() == 0 {
        return Err(MathError::Unsupported("matmul 不接受零维标量"));
    }
    let lhs_shape = lhs.shape();
    let rhs_shape = rhs.shape();
    let lhs_is_vector = lhs_shape.len() == 1;
    let rhs_is_vector = rhs_shape.len() == 1;

    // 一维操作数按 NumPy 口径临时补成矩阵：左 → (1, k)，右 → (k, 1)。
    let (rows, inner) = if lhs_is_vector {
        (1usize, lhs_shape[0])
    } else {
        (
            lhs_shape[lhs_shape.len() - 2],
            lhs_shape[lhs_shape.len() - 1],
        )
    };
    let (inner_rhs, cols, rhs_batch) = if rhs_is_vector {
        (rhs_shape[0], 1usize, Vec::new())
    } else {
        let rank = rhs_shape.len();
        (
            rhs_shape[rank - 2],
            rhs_shape[rank - 1],
            rhs_shape[..rank - 2].to_vec(),
        )
    };
    let lhs_batch = if lhs_is_vector {
        Vec::new()
    } else {
        lhs_shape[..lhs_shape.len() - 2].to_vec()
    };
    if inner != inner_rhs {
        return Err(MathError::ShapeMismatch {
            lhs: lhs_shape.to_vec(),
            rhs: rhs_shape.to_vec(),
        });
    }
    let batch = crate::broadcast::broadcast_shapes(&lhs_batch, &rhs_batch)?;

    Ok(MatmulPlan {
        rows,
        inner,
        cols,
        lhs_batch,
        rhs_batch,
        batch,
        lhs_is_vector,
        rhs_is_vector,
    })
}

/// 按规划把矩阵乘结果写进 `out_data`（长度须等于 `plan.total()`）。
///
/// 零拷贝：直接读两边的原始数据，按各自的批量步长（广播维步长 0）定位每一批矩阵；
/// 不 clone 操作数、也不先 `broadcast_to` 出两份整块拷贝。
fn fill_matmul(
    plan: &MatmulPlan,
    lhs: &crate::array::Array,
    rhs: &crate::array::Array,
    out_data: &mut [f64],
) {
    let MatmulPlan {
        rows,
        inner,
        cols,
        lhs_batch,
        rhs_batch,
        batch,
        ..
    } = plan;
    let (rows, inner, cols) = (*rows, *inner, *cols);
    let lhs_one = rows * inner;
    let rhs_one = inner * cols;
    let out_one = rows * cols;
    let lhs_batch_strides = batch_strides(batch, lhs_batch, lhs_one);
    let rhs_batch_strides = batch_strides(batch, rhs_batch, rhs_one);
    let lhs_data = lhs.data();
    let rhs_data = rhs.data();
    let batch_count: usize = batch.iter().copied().product::<usize>();

    if batch.is_empty() {
        mat_mul_block(lhs_data, rhs_data, out_data, rows, inner, cols);
        return;
    }
    let mut idx = vec![0usize; batch.len()];
    let mut lhs_off = 0usize;
    let mut rhs_off = 0usize;
    for batch_index in 0..batch_count {
        let lhs_mat = &lhs_data[lhs_off..lhs_off + lhs_one];
        let rhs_mat = &rhs_data[rhs_off..rhs_off + rhs_one];
        let out_base = batch_index * out_one;
        mat_mul_block(
            lhs_mat,
            rhs_mat,
            &mut out_data[out_base..out_base + out_one],
            rows,
            inner,
            cols,
        );
        for axis in (0..batch.len()).rev() {
            idx[axis] += 1;
            lhs_off += lhs_batch_strides[axis];
            rhs_off += rhs_batch_strides[axis];
            if idx[axis] < batch[axis] {
                break;
            }
            idx[axis] = 0;
            lhs_off -= lhs_batch_strides[axis] * batch[axis];
            rhs_off -= rhs_batch_strides[axis] * batch[axis];
        }
    }
}

/// 批量维在操作数数据里的元素步长（右对齐；缺失维或长度为 1 的广播维记 0）。
///
/// `matrix_elems` 是单批矩阵占的元素数（`rows*inner` 或 `inner*cols`），批量最内维步长从它起步。
fn batch_strides(batch: &[usize], operand_batch: &[usize], matrix_elems: usize) -> Vec<usize> {
    let bnd = batch.len();
    let ond = operand_batch.len();
    let mut op_strides = vec![0usize; ond];
    let mut acc = matrix_elems;
    for i in (0..ond).rev() {
        op_strides[i] = acc;
        acc *= operand_batch[i];
    }
    let mut out = vec![0usize; bnd];
    if ond == 0 {
        return out;
    }
    let pad = bnd.saturating_sub(ond);
    for (axis, slot) in out.iter_mut().enumerate().skip(pad) {
        let oi = axis - pad;
        if operand_batch[oi] != 1 {
            *slot = op_strides[oi];
        }
    }
    out
}

/// 单批矩阵乘 `out[(rows×cols)] = lhs[(rows×inner)] · rhs[(inner×cols)]`（行主序）。
///
/// 热路径 `inner == 4 && cols == 4`（`(N,4)×(4,4)` 顶点变换）按行展开成 16 次乘加，
/// 不经通用循环；其余形状走通用循环，按行先切出连续小片再累加。
fn mat_mul_block(
    lhs: &[f64],
    rhs: &[f64],
    out: &mut [f64],
    rows: usize,
    inner: usize,
    cols: usize,
) {
    if inner == 4 && cols == 4 && rhs.len() >= 16 {
        let m = &rhs[..16];
        let (m00, m01, m02, m03) = (m[0], m[1], m[2], m[3]);
        let (m10, m11, m12, m13) = (m[4], m[5], m[6], m[7]);
        let (m20, m21, m22, m23) = (m[8], m[9], m[10], m[11]);
        let (m30, m31, m32, m33) = (m[12], m[13], m[14], m[15]);
        for (lrow, orow) in lhs.chunks_exact(4).zip(out.chunks_exact_mut(4)).take(rows) {
            let (x0, x1, x2, x3) = (lrow[0], lrow[1], lrow[2], lrow[3]);
            orow[0] = x0 * m00 + x1 * m10 + x2 * m20 + x3 * m30;
            orow[1] = x0 * m01 + x1 * m11 + x2 * m21 + x3 * m31;
            orow[2] = x0 * m02 + x1 * m12 + x2 * m22 + x3 * m32;
            orow[3] = x0 * m03 + x1 * m13 + x2 * m23 + x3 * m33;
        }
        return;
    }
    for r in 0..rows {
        let lrow = &lhs[r * inner..r * inner + inner];
        let orow = &mut out[r * cols..r * cols + cols];
        if inner == 1 {
            let x = lrow[0];
            for (c, slot) in orow.iter_mut().enumerate() {
                *slot = x * rhs[c];
            }
            continue;
        }
        for (c, slot) in orow.iter_mut().enumerate() {
            let mut acc = 0.0;
            for (k, &lv) in lrow.iter().enumerate() {
                acc += lv * rhs[k * cols + c];
            }
            *slot = acc;
        }
    }
}

/// 范数口径。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NormOrder {
    /// 元素绝对值之和（矩阵的 1-范数取列和的最大值，这里统一按"元素口径"）。
    L1,
    /// 欧氏范数。
    L2,
    /// 最大绝对值（无穷范数）。
    Inf,
    /// Frobenius 范数（与元素口径 L2 同值，保留独立名字以便对齐数学写法）。
    Frobenius,
}

/// 方阵行列式（部分主元高斯消元，任意阶）。
pub fn det(matrix: &crate::array::Array) -> MathResult<f64> {
    let n = crate::decompose::require_square(matrix)?;
    let mut a = matrix.data().to_vec();
    let mut scale = 0.0f64;
    for &value in &a {
        if value.is_finite() {
            scale = scale.max(value.abs());
        }
    }
    let tolerance = PIVOT_EPS * scale;
    let mut det = 1.0;
    for col in 0..n {
        let mut pivot = col;
        for r in (col + 1)..n {
            if a[r * n + col].abs() > a[pivot * n + col].abs() {
                pivot = r;
            }
        }
        let pivot_value = a[pivot * n + col];
        if !pivot_value.is_finite() {
            return Ok(f64::NAN);
        }
        if pivot_value == 0.0 || pivot_value.abs() <= tolerance {
            return Ok(0.0);
        }
        if pivot != col {
            for c in 0..n {
                a.swap(pivot * n + c, col * n + c);
            }
            det = -det;
        }
        let pivot_value = a[col * n + col];
        det *= pivot_value;
        for r in (col + 1)..n {
            let factor = a[r * n + col] / pivot_value;
            for c in col..n {
                a[r * n + c] -= factor * a[col * n + c];
            }
        }
    }
    Ok(det)
}

/// 范数（按元素口径，与 NumPy `linalg.norm(a)` 默认行为一致）。
pub fn norm(array: &crate::array::Array, order: NormOrder) -> MathResult<f64> {
    if array.is_empty() {
        return Ok(0.0);
    }
    Ok(match order {
        NormOrder::L1 => array.data().iter().map(|v| v.abs()).sum(),
        NormOrder::L2 | NormOrder::Frobenius => {
            array.data().iter().map(|v| v * v).sum::<f64>().sqrt()
        }
        NormOrder::Inf => array.data().iter().fold(0.0f64, |acc, v| acc.max(v.abs())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec(x: f64, y: f64, z: f64) -> Vector3 {
        Vector3 { x, y, z }
    }

    #[test]
    fn mat4_translation_uses_last_row() {
        let m = Mat4::translation(vec(1.0, 2.0, 3.0));
        let p = m.mul_point(Point3D {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        });
        assert_eq!(
            p,
            Point3D {
                x: 1.0,
                y: 2.0,
                z: 3.0
            }
        );
        // 方向不受平移影响
        let v = m.mul_vector(vec(1.0, 0.0, 0.0));
        assert_eq!(v, vec(1.0, 0.0, 0.0));
        assert!(m.is_affine());
    }

    #[test]
    fn mat4_inverse_round_trip() {
        let m = Mat4::translation(vec(1.0, -2.0, 0.5))
            .mul(&Mat4::rotation_y(30.0))
            .mul(&Mat4::scaling(vec(2.0, 1.0, 0.5)));
        let inv = m.inverse().unwrap();
        let id = m.mul(&inv);
        for r in 0..4 {
            for c in 0..4 {
                let expect = if r == c { 1.0 } else { 0.0 };
                assert!((id.rows[r][c] - expect).abs() < 1e-9);
            }
        }
        assert!(Mat4::from_rows([[0.0; 4]; 4]).inverse().is_none());
    }

    #[test]
    fn mat3_rotation_and_vector_helpers() {
        let r = Mat3::from_axis_angle(vec(0.0, 1.0, 0.0), 90.0);
        let out = r.mul_vec(vec(1.0, 0.0, 0.0));
        assert!(out.x.abs() < 1e-9);
        assert!((out.z + 1.0).abs() < 1e-9, "右手绕 Y 把 +X 转到 -Z");

        assert_eq!(
            cross(vec(1.0, 0.0, 0.0), vec(0.0, 1.0, 0.0)),
            vec(0.0, 0.0, 1.0)
        );
        assert_eq!(normalize(vec(0.0, 0.0, 0.0)), None);
        assert!((length(vec(3.0, 4.0, 0.0)) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn matmul_array() {
        use crate::array::Array;
        let a = Array::from_slice(&[2, 2], &[1.0, 2.0, 3.0, 4.0]).unwrap();
        let b = Array::from_slice(&[2, 2], &[5.0, 6.0, 7.0, 8.0]).unwrap();
        let c = matmul(&a, &b).unwrap();
        assert_eq!(c.data(), &[19.0, 22.0, 43.0, 50.0]);

        // 1D · 1D → 标量（内积）
        let x = Array::vector(vec![1.0, 2.0, 3.0]);
        let y = Array::vector(vec![4.0, 5.0, 6.0]);
        let dot = matmul(&x, &y).unwrap();
        assert_eq!(dot.shape(), &[] as &[usize]);
        assert_eq!(dot.data(), &[32.0]);

        // 2D · 1D → 1D；1D · 2D → 1D
        let column = matmul(&a, &Array::vector(vec![1.0, 2.0])).unwrap();
        assert_eq!(column.shape(), &[2]);
        assert_eq!(column.data(), &[5.0, 11.0]);
        let row = matmul(&Array::vector(vec![1.0, 2.0]), &a).unwrap();
        assert_eq!(row.shape(), &[2]);
        assert_eq!(row.data(), &[7.0, 10.0]);

        // 批量广播：b 为 2×2×2 的堆叠，a 为单个 2×2 矩阵；再做 (1×2×2)·(2×2) 的外广播。
        let stacked =
            Array::from_slice(&[2, 2, 2], &[1.0, 0.0, 0.0, 1.0, 2.0, 0.0, 0.0, 2.0]).unwrap();
        let batched = matmul(&a, &stacked).unwrap();
        assert_eq!(batched.shape(), &[2, 2, 2]);
        assert_eq!(&batched.data()[..4], &[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(&batched.data()[4..], &[2.0, 4.0, 6.0, 8.0]);
        let outer_batch = matmul(&stacked, &b).unwrap();
        assert_eq!(outer_batch.shape(), &[2, 2, 2]);
        assert_eq!(&outer_batch.data()[..4], &[5.0, 6.0, 7.0, 8.0]);

        // 形状对不上、或传标量：报错而不是静默补零
        assert!(matmul(&x, &Array::vector(vec![1.0, 2.0])).is_err());
        assert!(matmul(&Array::scalar(2.0), &a).is_err());

        // 零分配热路径：与分配版逐位一致；输出形状不符报错。
        let mut out = Array::zeros(&[2, 2]);
        matmul_into(&a, &b, &mut out).unwrap();
        assert_eq!(out.data(), c.data());
        assert!(matmul_into(&a, &b, &mut Array::zeros(&[4])).is_err());
        let mut batched_out = Array::zeros(&[2, 2, 2]);
        matmul_into(&a, &stacked, &mut batched_out).unwrap();
        assert_eq!(batched_out.data(), batched.data());
    }

    #[test]
    fn det_and_norm_orders() {
        let square = crate::array::Array::from_slice(&[2, 2], &[4.0, 3.0, 6.0, 3.0]).unwrap();
        assert!((det(&square).unwrap() + 6.0).abs() < 1e-12);
        // 奇异矩阵行列式为 0
        let singular = crate::array::Array::from_slice(&[2, 2], &[1.0, 2.0, 2.0, 4.0]).unwrap();
        assert!(det(&singular).unwrap().abs() < 1e-12);
        assert!(det(&crate::array::Array::vector(vec![1.0, 2.0])).is_err());

        let wide = crate::array::Array::from_slice(&[2, 2], &[3.0, -4.0, 0.0, 12.0]).unwrap();
        assert!(crate::error::approx_eq(
            norm(&wide, NormOrder::Frobenius).unwrap(),
            13.0
        ));
        assert!(crate::error::approx_eq(
            norm(&wide, NormOrder::L2).unwrap(),
            13.0
        ));
        assert_eq!(norm(&wide, NormOrder::L1).unwrap(), 19.0);
        assert_eq!(norm(&wide, NormOrder::Inf).unwrap(), 12.0);
        assert_eq!(
            norm(&crate::array::Array::zeros(&[0]), NormOrder::L2).unwrap(),
            0.0
        );
    }

    #[test]
    fn outer_product_and_dot_slice() {
        let lhs = crate::array::Array::vector(vec![1.0, 2.0]);
        let rhs = crate::array::Array::vector(vec![3.0, 4.0, 5.0]);
        let product = outer(&lhs, &rhs).unwrap();
        assert_eq!(product.shape(), &[2, 3]);
        assert_eq!(product.data(), &[3.0, 4.0, 5.0, 6.0, 8.0, 10.0]);
        // 标量参与时为按比例缩放
        let scaled = outer(&crate::array::Array::scalar(2.0), &rhs).unwrap();
        assert_eq!(scaled.shape(), &[1, 3]);
        assert_eq!(scaled.data(), &[6.0, 8.0, 10.0]);
        assert!(outer(&product, &rhs).is_err());

        assert_eq!(dot_slice(&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]).unwrap(), 32.0);
        assert!(dot_slice(&[1.0], &[1.0, 2.0]).is_err());
    }

    #[test]
    fn small_scale_matrices_and_tiny_vectors_are_not_treated_as_singular() {
        let m3 = Mat3::from_rows([[1.0e-5, 0.0, 0.0], [0.0, 1.0e-5, 0.0], [0.0, 0.0, 1.0e-5]]);
        let inv3 = m3.inverse().expect("均匀小尺度矩阵可逆");
        let unit = vec(1.0e-5, 0.0, 0.0);
        assert!(approx_vec(inv3.mul_vec(m3.mul_vec(unit)), unit));
        let m4 = Mat4::from_rows([
            [1.0e-13, 0.0, 0.0, 0.0],
            [0.0, 1.0e-13, 0.0, 0.0],
            [0.0, 0.0, 1.0e-13, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        assert!(m4.inverse().is_some());
        assert!((m4.determinant() - 1.0e-39).abs() < 1.0e-50);
        assert!(Mat2::from_rows([[1.0e-10, 0.0], [0.0, 1.0e-10]])
            .inverse()
            .is_some());
        assert!(Mat3::from_rows([[0.0; 3]; 3]).inverse().is_none());
        assert!(Mat4::from_rows([[0.0; 4]; 4]).inverse().is_none());

        let tiny = normalize(vec(1.0e-14, 0.0, 0.0)).expect("微小非零向量可归一化");
        assert!((tiny.x - 1.0).abs() < 1e-12);
        let huge = normalize(vec(1.0e300, 1.0e300, 0.0)).expect("巨大向量可归一化");
        assert!((length(huge) - 1.0).abs() < 1e-12);
        assert!(normalize(vec(f64::NAN, 0.0, 0.0)).is_none());
        assert!(normalize(vec(f64::INFINITY, 0.0, 0.0)).is_none());
    }

    #[test]
    fn matmul_with_zero_sized_batch_returns_empty() {
        use crate::array::Array;
        let lhs = Array::zeros(&[0, 2, 3]);
        let rhs = Array::zeros(&[3, 4]);
        let out = matmul(&lhs, &rhs).expect("零 batch 维应返回空数组");
        assert_eq!(out.shape(), &[0, 2, 4]);
        assert!(out.is_empty());
        let mut out_buf = Array::zeros(&[0, 2, 4]);
        matmul_into(&lhs, &rhs, &mut out_buf).unwrap();
    }
}
