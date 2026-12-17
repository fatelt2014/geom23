// USD 符合性待核：未过契约 §21 三闸
//! 是什么：矩阵 Mat2/Mat3/Mat4，列主序 cols[列][行]，与 SPIR-V 对齐。
//! 参数和返回：Mat4::identity()、mul、from_cols、transpose、inverse；索引 m[col][row]。
//! 一般用法：上传 GPU 时按 [[f32;4];4] 的内存布局直接送，不需要转置。
//! 用在案例：暂无
//! 公式：C = A·B，c_ij = Σ_k a_ik·b_kj（列主序 cols[列][行]）；M = T·R·S；det(A) = Σ_j a_ij·C_ij；法线矩阵 N = (M⁻¹)ᵀ
//! 符号：A、B 矩阵；a_ik 第 i 行 k 列元素；T、R、S 平移、旋转、缩放矩阵；C_ij 代数余子式；det 行列式；ᵀ 转置
//! 核心思想：固定「右乘先生效」顺序（先缩放、再旋转、最后平移）；求逆先算行列式，接近 0 判不可逆返回 None 而不是给出 Inf 矩阵；法线用逆转置抵消非均匀缩放造成的方向畸变

use core::ops::Mul;

use super::quat::Quat;
use super::vec::{Vec2, Vec3, Vec4};

/// 判定行列式「接近 0」的阈值。相对值是 `|det| <= eps * scale^3`。
const DET_EPSILON: f32 = 1.0e-8;

/// 2x2 矩阵，列主序。2D 旋转缩放与线性方程组用。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat2 {
    pub cols: [[f32; 2]; 2],
}

/// 3x3 矩阵，列主序。法线矩阵与 2D 仿射用。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3 {
    pub cols: [[f32; 3]; 3],
}

/// 4x4 矩阵，列主序。与 Vulkan / SPIR-V 的 `mat4` 布局一致。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    pub cols: [[f32; 4]; 4],
}

impl Default for Mat2 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Default for Mat3 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat2 {
    pub const IDENTITY: Self = Self {
        cols: [[1.0, 0.0], [0.0, 1.0]],
    };

    pub const ZERO: Self = Self {
        cols: [[0.0; 2]; 2],
    };

    pub const fn from_cols(c0: [f32; 2], c1: [f32; 2]) -> Self {
        Self { cols: [c0, c1] }
    }

    pub const fn from_diagonal(d: [f32; 2]) -> Self {
        Self {
            cols: [[d[0], 0.0], [0.0, d[1]]],
        }
    }

    pub fn rotation(radians: f32) -> Self {
        let (s, c) = radians.sin_cos();
        Self::from_cols([c, s], [-s, c])
    }

    pub fn scale(s: f32) -> Self {
        Self::from_diagonal([s, s])
    }

    pub fn scale_non_uniform(sx: f32, sy: f32) -> Self {
        Self::from_diagonal([sx, sy])
    }

    pub fn determinant(&self) -> f32 {
        self.cols[0][0] * self.cols[1][1] - self.cols[1][0] * self.cols[0][1]
    }

    pub fn transpose(&self) -> Self {
        Self {
            cols: [
                [self.cols[0][0], self.cols[1][0]],
                [self.cols[0][1], self.cols[1][1]],
            ],
        }
    }

    pub fn inverse(&self) -> Option<Self> {
        let det = self.determinant();
        if det.abs() <= DET_EPSILON {
            return None;
        }
        let inv = 1.0 / det;
        Some(Self::from_cols(
            [self.cols[1][1] * inv, -self.cols[0][1] * inv],
            [-self.cols[1][0] * inv, self.cols[0][0] * inv],
        ))
    }

    /// 乘列向量。
    pub fn mul_vec2(&self, v: Vec2) -> Vec2 {
        Vec2::new(
            self.cols[0][0] * v.x + self.cols[1][0] * v.y,
            self.cols[0][1] * v.x + self.cols[1][1] * v.y,
        )
    }

    pub const fn to_array(self) -> [[f32; 2]; 2] {
        self.cols
    }
}

impl Mat3 {
    pub const IDENTITY: Self = Self {
        cols: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };

    pub const ZERO: Self = Self {
        cols: [[0.0; 3]; 3],
    };

    pub const fn from_cols(c0: [f32; 3], c1: [f32; 3], c2: [f32; 3]) -> Self {
        Self {
            cols: [c0, c1, c2],
        }
    }

    pub const fn from_diagonal(d: [f32; 3]) -> Self {
        Self {
            cols: [
                [d[0], 0.0, 0.0],
                [0.0, d[1], 0.0],
                [0.0, 0.0, d[2]],
            ],
        }
    }

    /// 取 `Mat4` 的左上 3x3（丢平移）。
    pub fn from_mat4(m: &Mat4) -> Self {
        Self::from_cols(
            [m.cols[0][0], m.cols[0][1], m.cols[0][2]],
            [m.cols[1][0], m.cols[1][1], m.cols[1][2]],
            [m.cols[2][0], m.cols[2][1], m.cols[2][2]],
        )
    }

    /// 法线矩阵：`transpose(inverse(upper_left_3x3))`。
    ///
    /// 非均匀缩放下法线必须用它，直接用原矩阵会让法线方向偏斜。
    /// 矩阵不可逆时退回原 3x3（退化变换，法线无意义，但不应 panic）。
    pub fn normal_matrix(m: &Mat4) -> Self {
        let base = Self::from_mat4(m);
        base.inverse().map(|i| i.transpose()).unwrap_or(base)
    }

    pub fn determinant(&self) -> f32 {
        let c = &self.cols;
        c[0][0] * (c[1][1] * c[2][2] - c[2][1] * c[1][2])
            - c[1][0] * (c[0][1] * c[2][2] - c[2][1] * c[0][2])
            + c[2][0] * (c[0][1] * c[1][2] - c[1][1] * c[0][2])
    }

    pub fn transpose(&self) -> Self {
        let c = &self.cols;
        Self::from_cols(
            [c[0][0], c[1][0], c[2][0]],
            [c[0][1], c[1][1], c[2][1]],
            [c[0][2], c[1][2], c[2][2]],
        )
    }

    pub fn inverse(&self) -> Option<Self> {
        let det = self.determinant();
        let scale = self
            .cols
            .iter()
            .flat_map(|c| c.iter())
            .fold(0.0_f32, |acc, v| acc.max(v.abs()))
            .max(1.0);
        if det.abs() <= DET_EPSILON * scale * scale * scale {
            return None;
        }
        let inv_det = 1.0 / det;
        let c = &self.cols;

        // 余子式矩阵的转置（即伴随矩阵），再乘 1/det。
        let a00 = (c[1][1] * c[2][2] - c[2][1] * c[1][2]) * inv_det;
        let a01 = (c[2][1] * c[0][2] - c[0][1] * c[2][2]) * inv_det;
        let a02 = (c[0][1] * c[1][2] - c[1][1] * c[0][2]) * inv_det;
        let a10 = (c[2][0] * c[1][2] - c[1][0] * c[2][2]) * inv_det;
        let a11 = (c[0][0] * c[2][2] - c[2][0] * c[0][2]) * inv_det;
        let a12 = (c[1][0] * c[0][2] - c[0][0] * c[1][2]) * inv_det;
        let a20 = (c[1][0] * c[2][1] - c[2][0] * c[1][1]) * inv_det;
        let a21 = (c[2][0] * c[0][1] - c[0][0] * c[2][1]) * inv_det;
        let a22 = (c[0][0] * c[1][1] - c[1][0] * c[0][1]) * inv_det;

        Some(Self::from_cols([a00, a01, a02], [a10, a11, a12], [a20, a21, a22]))
    }

    pub fn mul_vec3(&self, v: Vec3) -> Vec3 {
        let c = &self.cols;
        Vec3::new(
            c[0][0] * v.x + c[1][0] * v.y + c[2][0] * v.z,
            c[0][1] * v.x + c[1][1] * v.y + c[2][1] * v.z,
            c[0][2] * v.x + c[1][2] * v.y + c[2][2] * v.z,
        )
    }

    pub const fn to_array(self) -> [[f32; 3]; 3] {
        self.cols
    }
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        cols: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    pub const ZERO: Self = Self {
        cols: [[0.0; 4]; 4],
    };

    pub const fn from_cols(c0: [f32; 4], c1: [f32; 4], c2: [f32; 4], c3: [f32; 4]) -> Self {
        Self {
            cols: [c0, c1, c2, c3],
        }
    }

    pub const fn from_diagonal(d: [f32; 4]) -> Self {
        Self {
            cols: [
                [d[0], 0.0, 0.0, 0.0],
                [0.0, d[1], 0.0, 0.0],
                [0.0, 0.0, d[2], 0.0],
                [0.0, 0.0, 0.0, d[3]],
            ],
        }
    }

    /// 平移矩阵。
    pub const fn translation(t: Vec3) -> Self {
        Self::from_cols(
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [t.x, t.y, t.z, 1.0],
        )
    }

    /// 各向同性缩放。
    pub const fn scale(s: f32) -> Self {
        Self::scale_non_uniform(Vec3::new(s, s, s))
    }

    /// 非均匀缩放。
    pub const fn scale_non_uniform(s: Vec3) -> Self {
        Self::from_diagonal([s.x, s.y, s.z, 1.0])
    }

    /// 绕 X 轴旋转（右手系，逆时针为正）。
    pub fn rotation_x(radians: f32) -> Self {
        let (s, c) = radians.sin_cos();
        Self::from_cols(
            [1.0, 0.0, 0.0, 0.0],
            [0.0, c, s, 0.0],
            [0.0, -s, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        )
    }

    /// 绕 Y 轴旋转。
    pub fn rotation_y(radians: f32) -> Self {
        let (s, c) = radians.sin_cos();
        Self::from_cols(
            [c, 0.0, -s, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [s, 0.0, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        )
    }

    /// 绕 Z 轴旋转。
    pub fn rotation_z(radians: f32) -> Self {
        let (s, c) = radians.sin_cos();
        Self::from_cols(
            [c, s, 0.0, 0.0],
            [-s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        )
    }

    /// 由四元数构造旋转矩阵。
    pub fn from_quat(q: Quat) -> Self {
        let (x, y, z, w) = (q.x, q.y, q.z, q.w);
        let (x2, y2, z2) = (x + x, y + y, z + z);
        let (xx, xy, xz) = (x * x2, x * y2, x * z2);
        let (yy, yz, zz) = (y * y2, y * z2, z * z2);
        let (wx, wy, wz) = (w * x2, w * y2, w * z2);

        Self::from_cols(
            [1.0 - (yy + zz), xy + wz, xz - wy, 0.0],
            [xy - wz, 1.0 - (xx + zz), yz + wx, 0.0],
            [xz + wy, yz - wx, 1.0 - (xx + yy), 0.0],
            [0.0, 0.0, 0.0, 1.0],
        )
    }

    /// 平移 + 旋转 + 缩放（`T * R * S`，列主序）。
    ///
    /// 先按 `scale` 缩放、再按 `rotation` 旋转、最后平移到 `translation`。这就是「对象空间
    /// → 世界空间」的模型矩阵，也是任何「把一个实例摆到场景里」的调用方要的那一个。
    ///
    /// - **非等比缩放会破坏法线**：算光照要用 [`Mat3::normal_matrix`]，不是 `Mat3::from_mat4`。
    /// - `rotation` 按单位四元数用；`scale` 为负是镜像，照样成立。
    /// - 与 `translation(..) * rotation_*(..) * scale(..)` 同解（`Mat4: Mul` 已落地，两边可互相验），
    ///   但这里直接按轴缩放旋转矩阵的三列、再填平移列：少两次 4×4 乘法，且不经过中间矩阵。
    pub fn from_trs(translation: Vec3, rotation: Quat, scale: Vec3) -> Self {
        // sdk · Mat4::from_quat(q: Quat) -> Mat4｜来源 01_geom23_sdk/core/src/math/mat.rs
        //   取纯旋转矩阵（列主序、右手系）；下面按轴缩放它的三列，再填平移列。
        let r = Self::from_quat(rotation);
        Self::from_cols(
            [
                r.cols[0][0] * scale.x,
                r.cols[0][1] * scale.x,
                r.cols[0][2] * scale.x,
                0.0,
            ],
            [
                r.cols[1][0] * scale.y,
                r.cols[1][1] * scale.y,
                r.cols[1][2] * scale.y,
                0.0,
            ],
            [
                r.cols[2][0] * scale.z,
                r.cols[2][1] * scale.z,
                r.cols[2][2] * scale.z,
                0.0,
            ],
            [translation.x, translation.y, translation.z, 1.0],
        )
    }

    /// [`Mat4::from_trs`] 的逆运算：把模型阵拆回「平移 / 旋转 / 缩放」三件。
    ///
    /// 顺序与 `from_trs` 一致（`T * R * S`）：平移取第 4 列，缩放取三个基向量的长度，
    /// 旋转取「去掉缩放之后」的 3×3 正交部分。
    ///
    /// - **为什么放在这里**：反解是矩阵自己的事。谁要读「这物体现在多高、转了多少度」，
    ///   都该问矩阵一句，而不是各自在业务模块里拼 `transform_dir3(X).length()` 三行——
    ///   那是把同一条公式复制到每个调用方。
    /// - **退化列**（某轴长度为 0，等于把物体压成一片）：该轴缩放给 `1`。
    ///   除零会得到 `inf` / `NaN`，再传给 `Quat::from_mat4` 就是整块朝向变 `NaN`；
    ///   压扁的物体本来也没有「绕这一轴转了多少度」可言，给单位值最不容易炸。
    /// - **负缩放（镜像）**：长度恒正，符号在旋转里表现为「右手系被翻成左手系」。
    ///   本函数不做手性修正（那要选一根轴翻号，选哪根都是猜）；调用方要镜像就得自己记着。
    ///
    /// 用在哪：`00_scene` 的 `Part` 重建矩阵时取回缩放；以后的编辑器「读回当前变换」也走这条。
    pub fn decompose(&self) -> (Vec3, Quat, Vec3) {
        let t = Vec3::new(self.cols[3][0], self.cols[3][1], self.cols[3][2]);
        let basis = [
            Vec3::new(self.cols[0][0], self.cols[0][1], self.cols[0][2]),
            Vec3::new(self.cols[1][0], self.cols[1][1], self.cols[1][2]),
            Vec3::new(self.cols[2][0], self.cols[2][1], self.cols[2][2]),
        ];
        let mut s = Vec3::new(
            basis[0].length(),
            basis[1].length(),
            basis[2].length(),
        );
        // 退化列给 1：除零会把整块朝向变成 `NaN`，而压扁的轴本来也没有旋转可言。
        for axis in [&mut s.x, &mut s.y, &mut s.z] {
            if !(*axis).is_finite() || *axis <= f32::EPSILON {
                *axis = 1.0;
            }
        }
        let inv = Vec3::new(1.0 / s.x, 1.0 / s.y, 1.0 / s.z);
        let orthonormal = Self::from_cols(
            [basis[0].x * inv.x, basis[0].y * inv.x, basis[0].z * inv.x, 0.0],
            [basis[1].x * inv.y, basis[1].y * inv.y, basis[1].z * inv.y, 0.0],
            [basis[2].x * inv.z, basis[2].y * inv.z, basis[2].z * inv.z, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        );
        (t, Quat::from_mat4(&orthonormal), s)
    }

    /// 右手系视图矩阵：视线 = 相机局部 `−Z`，`up` 为局部 `+Y` 的提示（世界 up 恒 `+Z`，§27.1）。
    ///
    /// `eye == center` 或 `up` 与视线平行时退回单位矩阵——这种情况下任何朝向都同样
    /// 无意义，返回 `Option` 只会让每个调用点写 `unwrap` 或兜底，得不偿失。
    pub fn look_at_rh(eye: Vec3, center: Vec3, up: Vec3) -> Self {
        let forward = (center - eye).normalized();
        if forward == Vec3::ZERO {
            return Self::IDENTITY;
        }
        let right = match forward.cross(up).try_normalized() {
            Some(r) => r,
            None => return Self::IDENTITY,
        };
        let true_up = right.cross(forward);

        Self::from_cols(
            [right.x, true_up.x, -forward.x, 0.0],
            [right.y, true_up.y, -forward.y, 0.0],
            [right.z, true_up.z, -forward.z, 0.0],
            [
                -right.dot(eye),
                -true_up.dot(eye),
                forward.dot(eye),
                1.0,
            ],
        )
    }

    pub fn determinant(&self) -> f32 {
        let m = &self.cols;
        let a = |r: usize, c: usize| m[c][r];

        let m00 = a(0, 0);
        let m01 = a(0, 1);
        let m02 = a(0, 2);
        let m03 = a(0, 3);
        let m10 = a(1, 0);
        let m11 = a(1, 1);
        let m12 = a(1, 2);
        let m13 = a(1, 3);
        let m20 = a(2, 0);
        let m21 = a(2, 1);
        let m22 = a(2, 2);
        let m23 = a(2, 3);
        let m30 = a(3, 0);
        let m31 = a(3, 1);
        let m32 = a(3, 2);
        let m33 = a(3, 3);

        m00 * (m11 * (m22 * m33 - m32 * m23) - m21 * (m12 * m33 - m32 * m13)
            + m31 * (m12 * m23 - m22 * m13))
            - m10 * (m01 * (m22 * m33 - m32 * m23) - m21 * (m02 * m33 - m32 * m03)
                + m31 * (m02 * m23 - m22 * m03))
            + m20 * (m01 * (m12 * m33 - m32 * m13) - m11 * (m02 * m33 - m32 * m03)
                + m31 * (m02 * m13 - m12 * m03))
            - m30 * (m01 * (m12 * m23 - m22 * m13) - m11 * (m02 * m23 - m22 * m03)
                + m21 * (m02 * m13 - m12 * m03))
    }

    pub fn transpose(&self) -> Self {
        let mut out = Self::ZERO;
        for c in 0..4 {
            for r in 0..4 {
                out.cols[c][r] = self.cols[r][c];
            }
        }
        out
    }

    /// 求逆。奇异矩阵返回 `None`（与 `Mat3::inverse` 同一口径）。
    ///
    /// 用余子式逐项求（`inv[r][c] = cofactor(c, r) / det`），比手写 16 个展开式短，
    /// 也不会因为抄错某一个下标而整体转置——这类错误在单个用例里很难看出来。
    pub fn inverse(&self) -> Option<Self> {
        let det = self.determinant();
        let scale = self
            .cols
            .iter()
            .flat_map(|col| col.iter())
            .fold(0.0_f32, |acc, v| acc.max(v.abs()))
            .max(1.0);
        if det.abs() <= DET_EPSILON * scale * scale * scale * scale {
            return None;
        }
        let inv_det = 1.0 / det;

        // minor(r, c)：划掉第 r 行、第 c 列后的 3x3 行列式。
        let minor = |r: usize, c: usize| -> f32 {
            let rows: Vec<usize> = (0..4).filter(|&i| i != r).collect();
            let cols: Vec<usize> = (0..4).filter(|&j| j != c).collect();
            let el = |i: usize, j: usize| self.cols[cols[j]][rows[i]];
            el(0, 0) * (el(1, 1) * el(2, 2) - el(1, 2) * el(2, 1))
                - el(0, 1) * (el(1, 0) * el(2, 2) - el(1, 2) * el(2, 0))
                + el(0, 2) * (el(1, 0) * el(2, 1) - el(1, 1) * el(2, 0))
        };

        let mut out = Self::ZERO;
        for (c, col) in out.cols.iter_mut().enumerate() {
            for (r, cell) in col.iter_mut().enumerate() {
                let sign = if (r + c) % 2 == 0 { 1.0 } else { -1.0 };
                // 伴随矩阵是余子式矩阵的转置：inv[r][c] = C[c][r] / det。
                *cell = sign * minor(c, r) * inv_det;
            }
        }
        Some(out)
    }

    /// 变换点（`w = 1`），**不做**透视除法。适用于仿射变换。
    pub fn transform_point3(&self, p: Vec3) -> Vec3 {
        let c = &self.cols;
        Vec3::new(
            c[0][0] * p.x + c[1][0] * p.y + c[2][0] * p.z + c[3][0],
            c[0][1] * p.x + c[1][1] * p.y + c[2][1] * p.z + c[3][1],
            c[0][2] * p.x + c[1][2] * p.y + c[2][2] * p.z + c[3][2],
        )
    }

    /// 变换方向（`w = 0`）：平移不参与。
    pub fn transform_dir3(&self, d: Vec3) -> Vec3 {
        let c = &self.cols;
        Vec3::new(
            c[0][0] * d.x + c[1][0] * d.y + c[2][0] * d.z,
            c[0][1] * d.x + c[1][1] * d.y + c[2][1] * d.z,
            c[0][2] * d.x + c[1][2] * d.y + c[2][2] * d.z,
        )
    }

    /// 变换点并做齐次除法，返回 NDC 空间坐标（等价于 GLSL 里 `m * p` 后手写 `/ w`）。
    ///
    /// `w == 0`（点在相机平面上）时返回 `None`，不返回无穷大的坐标。
    pub fn mul_point(&self, p: Vec3) -> Option<Vec3> {
        let v = self.mul_vec4(Vec4::new(p.x, p.y, p.z, 1.0));
        if v.w == 0.0 || !v.w.is_finite() {
            return None;
        }
        let inv_w = 1.0 / v.w;
        Some(Vec3::new(v.x * inv_w, v.y * inv_w, v.z * inv_w))
    }

    /// 乘 4 维向量（`w` 原样参与）。
    pub fn mul_vec4(&self, v: Vec4) -> Vec4 {
        let c = &self.cols;
        Vec4::new(
            c[0][0] * v.x + c[1][0] * v.y + c[2][0] * v.z + c[3][0] * v.w,
            c[0][1] * v.x + c[1][1] * v.y + c[2][1] * v.z + c[3][1] * v.w,
            c[0][2] * v.x + c[1][2] * v.y + c[2][2] * v.z + c[3][2] * v.w,
            c[0][3] * v.x + c[1][3] * v.y + c[2][3] * v.z + c[3][3] * v.w,
        )
    }

    pub const fn to_array(self) -> [[f32; 4]; 4] {
        self.cols
    }
}

impl Mul for Mat4 {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        let mut out = Self::ZERO;
        for c in 0..4 {
            for r in 0..4 {
                let mut sum = 0.0;
                for k in 0..4 {
                    sum += self.cols[k][r] * rhs.cols[c][k];
                }
                out.cols[c][r] = sum;
            }
        }
        out
    }
}

impl Mul<Vec4> for Mat4 {
    type Output = Vec4;

    fn mul(self, rhs: Vec4) -> Vec4 {
        self.mul_vec4(rhs)
    }
}

impl Mul for Mat3 {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        let mut out = Self::ZERO;
        for c in 0..3 {
            for r in 0..3 {
                let mut sum = 0.0;
                for k in 0..3 {
                    sum += self.cols[k][r] * rhs.cols[c][k];
                }
                out.cols[c][r] = sum;
            }
        }
        out
    }
}

impl Mul for Mat2 {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self::from_cols(
            [
                self.cols[0][0] * rhs.cols[0][0] + self.cols[1][0] * rhs.cols[0][1],
                self.cols[0][1] * rhs.cols[0][0] + self.cols[1][1] * rhs.cols[0][1],
            ],
            [
                self.cols[0][0] * rhs.cols[1][0] + self.cols[1][0] * rhs.cols[1][1],
                self.cols[0][1] * rhs.cols[1][0] + self.cols[1][1] * rhs.cols[1][1],
            ],
        )
    }
}

impl From<[[f32; 4]; 4]> for Mat4 {
    fn from(cols: [[f32; 4]; 4]) -> Self {
        Self { cols }
    }
}

impl From<[[f32; 3]; 3]> for Mat3 {
    fn from(cols: [[f32; 3]; 3]) -> Self {
        Self { cols }
    }
}

impl From<Quat> for Mat4 {
    fn from(q: Quat) -> Self {
        Self::from_quat(q)
    }
}

impl From<Mat3> for Mat4 {
    fn from(m: Mat3) -> Self {
        Self::from_cols(
            [m.cols[0][0], m.cols[0][1], m.cols[0][2], 0.0],
            [m.cols[1][0], m.cols[1][1], m.cols[1][2], 0.0],
            [m.cols[2][0], m.cols[2][1], m.cols[2][2], 0.0],
            [0.0, 0.0, 0.0, 1.0],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mul_composes_rhs_then_lhs() {
        let t = Mat4::translation(Vec3::new(1.0, 0.0, 0.0));
        let s = Mat4::scale(2.0);
        // `(t * s)(p) == t(s(p))`：先缩放、再平移。
        let got = (t * s).transform_point3(Vec3::new(1.0, 0.0, 0.0));
        assert!((got - Vec3::new(3.0, 0.0, 0.0)).length() < 1e-6, "{got:?}");
    }

    #[test]
    fn from_trs_scales_then_rotates_then_translates() {
        let t = Vec3::new(1.0, 2.0, 3.0);
        let p = Vec3::new(1.0, 0.0, 0.0);

        // 只有缩放 + 平移：与「先 scale 再 translation」同解。
        let m = Mat4::from_trs(t, Quat::IDENTITY, Vec3::new(2.0, 2.0, 2.0));
        let got = m.transform_point3(p);
        assert!((got - Vec3::new(3.0, 2.0, 3.0)).length() < 1e-5, "{got:?}");

        // 绕 Y 轴 90°：x 轴上的点落到 -z 一侧，再叠加平移。
        let q = Quat::from_axis_angle(Vec3::Y, std::f32::consts::FRAC_PI_2);
        let m = Mat4::from_trs(t, q, Vec3::new(1.0, 1.0, 1.0));
        let got = m.transform_point3(p);
        assert!((got - Vec3::new(1.0, 2.0, 2.0)).length() < 1e-5, "{got:?}");
    }
    use crate::math::scalar::approx_eq_abs;
    use core::mem::size_of;

    fn approx_vec3(a: Vec3, b: Vec3) -> bool {
        approx_eq_abs(a.x, b.x) && approx_eq_abs(a.y, b.y) && approx_eq_abs(a.z, b.z)
    }

    #[test]
    fn layout_is_column_major() {
        assert_eq!(size_of::<Mat4>(), 64);
        let m = Mat4::translation(Vec3::new(1.0, 2.0, 3.0));
        // 平移在第 4 列，不是第 4 行。
        assert_eq!(m.cols[3], [1.0, 2.0, 3.0, 1.0]);
        assert_eq!(m.transform_point3(Vec3::ZERO), Vec3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn identity_does_nothing() {
        let p = Vec3::new(4.0, -2.0, 7.5);
        assert!(approx_vec3(Mat4::IDENTITY.transform_point3(p), p));
        assert_eq!(Mat4::IDENTITY * Mat4::IDENTITY, Mat4::IDENTITY);
    }

    #[test]
    fn rotation_composition_matches_quaternion() {
        let q = Quat::from_axis_angle(Vec3::Y, 0.7);
        let m = Mat4::from_quat(q);
        let p = Vec3::new(1.0, 0.0, 0.0);
        assert!(approx_vec3(m.transform_dir3(p), q.rotate_vec3(p)));
    }

    #[test]
    fn inverse_round_trips_for_affine() {
        let m = Mat4::translation(Vec3::new(1.0, 2.0, 3.0))
            * Mat4::rotation_z(0.4)
            * Mat4::scale_non_uniform(Vec3::new(2.0, 3.0, 4.0));
        let inv = m.inverse().expect("affine matrix must be invertible");
        let p = Vec3::new(0.3, -1.2, 2.5);
        let round = inv.transform_point3(m.transform_point3(p));
        assert!(approx_vec3(round, p), "round trip got {round:?}");
        assert!(approx_eq_abs((m * inv).cols[0][0], 1.0));
    }

    #[test]
    fn singular_matrix_has_no_inverse() {
        let m = Mat4::scale(Vec3::new(1.0, 0.0, 1.0).x)
            * Mat4::scale_non_uniform(Vec3::new(1.0, 0.0, 1.0));
        assert!(m.inverse().is_none());
        assert!(Mat3::from_diagonal([1.0, 0.0, 2.0]).inverse().is_none());
        assert!(Mat2::from_diagonal([0.0, 0.0]).inverse().is_none());
    }

    #[test]
    fn normal_matrix_handles_non_uniform_scale() {
        let m = Mat4::scale_non_uniform(Vec3::new(1.0, 4.0, 1.0));
        let n = Mat3::normal_matrix(&m);
        // 非均匀缩放下法线要按逆缩放，而不是按 1/4 的原始缩放。
        let out = n.mul_vec3(Vec3::new(0.0, 1.0, 0.0));
        assert!(approx_eq_abs(out.y, 0.25), "got {out:?}");
    }

    /// deepseek发现问题-20161215：问题 3 的回归——世界空间着色三个方向必须在同一空间。
    ///
    /// 旧版 GPU 用模型空间法线点乘世界空间灯向、CPU 用 `from_mat4(model)` 当法线矩阵：
    /// 模型一旋转，朝光面就整块转走（本例 `n·l` 从 0 变 1）；非等比缩放时法线方向也歪
    ///（本例 45° → 63.4°，两者差 18.4°，椭球上的明暗分界直接歪过去）。
    #[test]
    fn world_space_normal_and_non_uniform_scale_keep_lighting_right() {
        // 1) 绕 Z 转 90°：模型空间法线 (1,0,0) 到世界空间应是 (0,1,0)，
        //    世界灯向也正是 (0,1,0) → `n·l` 必须是 1；旧版拿模型空间法线点乘 → 0（整片背光）。
        let rot = Mat4::from_trs(
            Vec3::ZERO,
            crate::math::Quat::from_axis_angle(Vec3::Z, core::f32::consts::FRAC_PI_2),
            Vec3::ONE,
        );
        let n_world = Mat3::normal_matrix(&rot)
            .mul_vec3(Vec3::new(1.0, 0.0, 0.0))
            .normalized();
        assert!(approx_vec3(n_world, Vec3::new(0.0, 1.0, 0.0)), "got {n_world:?}");
        let nl_new = n_world.dot(Vec3::new(0.0, 1.0, 0.0));
        let nl_old = Vec3::new(1.0, 0.0, 0.0).dot(Vec3::new(0.0, 1.0, 0.0));
        assert!(approx_eq_abs(nl_new, 1.0), "got {nl_new:?}");
        assert!(approx_eq_abs(nl_old, 0.0), "旧式应当算出 0（这正是被修的 bug）");

        // 2) 非等比缩放 (2,1,1)：45° 斜法线 (1,1,0) 按逆转置变成 (0.5,1,0)，
        //    归一化后与 X 轴夹角 63.43°；旧式 `from_mat4` 给 (2,1,0) → 26.57°。
        let scale = Mat4::scale_non_uniform(Vec3::new(2.0, 1.0, 1.0));
        let n = Mat3::normal_matrix(&scale).mul_vec3(Vec3::new(1.0, 1.0, 0.0));
        assert!(approx_eq_abs(n.x / n.y, 0.5), "got {n:?}");
        let angle_new = (n.y / n.x).atan().to_degrees();
        let old = Mat3::from_mat4(&scale).mul_vec3(Vec3::new(1.0, 1.0, 0.0));
        let angle_old = (old.y / old.x).atan().to_degrees();
        assert!((angle_new - 63.4349).abs() < 0.01, "got {angle_new}");
        assert!((angle_old - 26.5651).abs() < 0.01, "got {angle_old}");
    }

    #[test]
    fn look_at_points_forward() {
        let view = Mat4::look_at_rh(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y);
        // 相机看向 -Z，原点在相机前方 5 个单位。
        let p = view.transform_point3(Vec3::ZERO);
        assert!(approx_vec3(p, Vec3::new(0.0, 0.0, -5.0)), "got {p:?}");
    }

    #[test]
    fn exact_number_of_columns_transposed() {
        let m = Mat4::from_cols(
            [1.0, 2.0, 3.0, 4.0],
            [5.0, 6.0, 7.0, 8.0],
            [9.0, 10.0, 11.0, 12.0],
            [13.0, 14.0, 15.0, 16.0],
        );
        let t = m.transpose();
        assert_eq!(t.cols[0], [1.0, 5.0, 9.0, 13.0]);
        assert_eq!(t.cols[3], [4.0, 8.0, 12.0, 16.0]);
        assert_eq!(t.transpose(), m);
    }

    #[test]
    fn mul_point_divides_by_w() {
        let mut m = Mat4::IDENTITY;
        // 手工构造一个 w = 2 的矩阵，验证除法。
        m.cols[3][3] = 2.0;
        let p = m.mul_point(Vec3::new(2.0, 4.0, 6.0)).unwrap();
        assert!(approx_vec3(p, Vec3::new(1.0, 2.0, 3.0)));
        m.cols[3][3] = 0.0;
        assert!(m.mul_point(Vec3::ZERO).is_none());
    }

    #[test]
    fn decompose_inverts_from_trs() {
        let t = Vec3::new(1.5, -2.0, 0.5);
        let q = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), 0.7);
        let s = Vec3::new(2.0, 3.0, 4.0);
        let (dt, dq, ds) = Mat4::from_trs(t, q, s).decompose();

        assert!((dt - t).length() < 1e-6, "平移该原样回来：{dt:?}");
        assert!((ds - s).length() < 1e-6, "缩放该原样回来：{ds:?}");
        // 四元数 q 与 -q 是同一个朝向：比「转出来的方向」而不是比四个分量。
        let probe = Vec3::X;
        let got = dq.rotate_vec3(probe);
        let want = q.rotate_vec3(probe);
        assert!(
            (got - want).length() < 1e-5,
            "旋转该原样回来：{got:?} / {want:?}"
        );
    }

    #[test]
    fn decompose_keeps_a_flattened_axis_at_one() {
        // 把 z 轴压成 0：缩放给 1（不是 0，也不是 NaN），朝向仍要有意义。
        let flat = Mat4::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(1.0, 1.0, 0.0));
        let (_, q, s) = flat.decompose();
        assert_eq!(s.z, 1.0, "退化列给 1，别把除零传到旋转里");
        assert!(q.x.is_finite() && q.y.is_finite() && q.z.is_finite() && q.w.is_finite());
    }
}