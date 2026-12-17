// USD 符合性待核：未过契约 §21 三闸
//! 是什么：四元数 Quat，x,y,z,w，w 为实部，用于旋转，无万向锁。
//! 参数和返回：from_axis_angle、from_euler、slerp、to_mat3、normalize。
//! 一般用法：变换里用 Quat 存旋转，只有要给界面显示欧拉角时才互转。
//! 用在案例：暂无
//! 公式：q = (x, y, z, w) = (axis·sin(θ/2), cos(θ/2))；slerp(q0,q1,t) = (sin((1−t)Ω)·q0 + sin(tΩ)·q1) / sinΩ，cosΩ = q0·q1
//! 符号：axis 单位旋转轴；θ 旋转角（弧度）；x、y、z 虚部；w 实部；Ω 两四元数夹角；t 插值参数
//! 核心思想：用单位四元数表达旋转以避开欧拉角万向锁；slerp 走最短弧（点积为负时翻转一端），Ω 趋近 0 时退化为 nlerp 规避除零

use core::ops::Mul;

use super::mat::{Mat3, Mat4};
use super::vec::Vec3;

/// 欧拉角顺序。第一个字母是最先施加的轴（内旋）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EulerOrder {
    Xyz,
    Xzy,
    Yxz,
    Yzx,
    Zxy,
    Zyx,
}

impl EulerOrder {
    /// 三个轴的索引序列（0 = X、1 = Y、2 = Z），按施加顺序排列。
    pub const fn axes(self) -> [usize; 3] {
        match self {
            Self::Xyz => [0, 1, 2],
            Self::Xzy => [0, 2, 1],
            Self::Yxz => [1, 0, 2],
            Self::Yzx => [1, 2, 0],
            Self::Zxy => [2, 0, 1],
            Self::Zyx => [2, 1, 0],
        }
    }

    /// 轴序的手性：循环序（XYZ / YZX / ZXY）为 `+1`，反序为 `-1`。
    ///
    /// 反解欧拉角时三个公式都要乘它，否则奇数顺序的符号会整体反掉。
    pub const fn parity(self) -> f32 {
        match self {
            Self::Xyz | Self::Yzx | Self::Zxy => 1.0,
            Self::Xzy | Self::Yxz | Self::Zyx => -1.0,
        }
    }
}

/// 单位四元数表示的旋转。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    /// 绕单位轴 `axis` 旋转 `radians` 弧度。`axis` 为零向量时返回单位四元数。
    pub fn from_axis_angle(axis: Vec3, radians: f32) -> Self {
        match axis.try_normalized() {
            Some(a) => {
                let (s, c) = (radians * 0.5).sin_cos();
                Self::new(a.x * s, a.y * s, a.z * s, c)
            }
            None => Self::IDENTITY,
        }
    }

    /// 由欧拉角（弧度）构造。`order` 决定轴的应用顺序。
    /// `Xyz` ≡ USD `rotateXYZ`（`Rz·Ry·Rx`，§27.6）；分量序 `(x,y,z,w)`，USD 为 `(w,x,y,z)`。
    pub fn from_euler(order: EulerOrder, x: f32, y: f32, z: f32) -> Self {
        let qx = Self::from_axis_angle(Vec3::X, x);
        let qy = Self::from_axis_angle(Vec3::Y, y);
        let qz = Self::from_axis_angle(Vec3::Z, z);
        match order {
            EulerOrder::Xyz => qz * qy * qx,
            EulerOrder::Xzy => qy * qz * qx,
            EulerOrder::Yxz => qz * qx * qy,
            EulerOrder::Yzx => qx * qz * qy,
            EulerOrder::Zxy => qy * qx * qz,
            EulerOrder::Zyx => qx * qy * qz,
        }
    }

    /// 由 3x3 旋转矩阵构造（Shepperd 方法，按最大分量分支避免除零）。
    pub fn from_mat3(m: &Mat3) -> Self {
        let m00 = m.cols[0][0];
        let m01 = m.cols[1][0];
        let m02 = m.cols[2][0];
        let m10 = m.cols[0][1];
        let m11 = m.cols[1][1];
        let m12 = m.cols[2][1];
        let m20 = m.cols[0][2];
        let m21 = m.cols[1][2];
        let m22 = m.cols[2][2];

        let trace = m00 + m11 + m22;
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            Self::new(
                (m21 - m12) / s,
                (m02 - m20) / s,
                (m10 - m01) / s,
                0.25 * s,
            )
        } else if m00 > m11 && m00 > m22 {
            let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
            Self::new(
                0.25 * s,
                (m01 + m10) / s,
                (m02 + m20) / s,
                (m21 - m12) / s,
            )
        } else if m11 > m22 {
            let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
            Self::new(
                (m01 + m10) / s,
                0.25 * s,
                (m12 + m21) / s,
                (m02 - m20) / s,
            )
        } else {
            let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
            Self::new(
                (m02 + m20) / s,
                (m12 + m21) / s,
                0.25 * s,
                (m10 - m01) / s,
            )
        };
        q.normalized()
    }

    /// 由 4x4 矩阵的旋转部分构造（忽略平移与缩放，要求是纯旋转）。
    pub fn from_mat4(m: &Mat4) -> Self {
        Self::from_mat3(&Mat3::from_mat4(m))
    }

    /// 把 `from` 方向转到 `to` 方向的最短旋转。两者需已归一化。
    pub fn from_rotation_to(from: Vec3, to: Vec3) -> Self {
        let d = from.dot(to).clamp(-1.0, 1.0);
        if d > 1.0 - 1.0e-6 {
            return Self::IDENTITY;
        }
        if d < -1.0 + 1.0e-6 {
            // 反向：任取一条垂直轴转 180 度。
            let axis = if from.x.abs() < 0.9 {
                from.cross(Vec3::X)
            } else {
                from.cross(Vec3::Y)
            };
            return Self::from_axis_angle(axis.normalized(), core::f32::consts::PI);
        }
        let axis = from.cross(to);
        let s = ((1.0 + d) * 2.0).sqrt();
        Self::new(axis.x / s, axis.y / s, axis.z / s, s * 0.5).normalized()
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// 归一化。零四元数退回单位四元数（后续乘法不至于把一切变成 0）。
    pub fn normalized(self) -> Self {
        let len = self.length();
        if len > 1.0e-8 && len.is_finite() {
            Self::new(
                self.x / len,
                self.y / len,
                self.z / len,
                self.w / len,
            )
        } else {
            Self::IDENTITY
        }
    }

    pub fn conjugate(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, self.w)
    }

    /// 逆旋转。单位四元数的逆等于共轭。
    pub fn inverse(self) -> Self {
        let n = self.dot(self);
        if n <= 1.0e-12 {
            return Self::IDENTITY;
        }
        let c = self.conjugate();
        Self::new(c.x / n, c.y / n, c.z / n, c.w / n)
    }

    /// 旋转一个向量。
    pub fn rotate_vec3(self, v: Vec3) -> Vec3 {
        // v' = v + 2 * q_v × (q_v × v + w v)
        let qv = Vec3::new(self.x, self.y, self.z);
        let t = qv.cross(v) * 2.0;
        v + t * self.w + qv.cross(t)
    }

    /// 旋转角（弧度，范围 `[0, PI]`）。
    pub fn angle(self) -> f32 {
        let w = self.w.abs().clamp(0.0, 1.0);
        2.0 * w.acos()
    }

    /// 旋转轴（单位向量）。旋转角为 0 时返回 `Vec3::ZERO`。
    pub fn axis(self) -> Vec3 {
        let v = Vec3::new(self.x, self.y, self.z);
        v.try_normalized().unwrap_or(Vec3::ZERO)
    }

    pub fn to_mat3(self) -> Mat3 {
        Mat3::from_mat4(&self.to_mat4())
    }

    pub fn to_mat4(self) -> Mat4 {
        Mat4::from_quat(self)
    }

    /// 线性插值后归一化。`t` 不夹取。廉价但不匀速，适合小角度过渡。
    pub fn nlerp(self, other: Self, t: f32) -> Self {
        let other = if self.dot(other) < 0.0 { -other } else { other };
        self.lerp(other, t).normalized()
    }

    /// 逐分量线性插值，**不归一化**。供 `nlerp` 与调试使用。
    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
            self.z + (other.z - self.z) * t,
            self.w + (other.w - self.w) * t,
        )
    }

    /// 球面插值：匀速旋转，`t` 在 `[0, 1]` 外是外插。
    pub fn slerp(self, other: Self, t: f32) -> Self {
        let mut cos = self.dot(other);
        let mut end = other;
        if cos < 0.0 {
            cos = -cos;
            end = -other;
        }

        // 夹角太小：sin 会趋近 0，退化为线性插值（避免除零与抖动）。
        if cos > 0.9995 {
            return self.nlerp(end, t);
        }

        let theta = cos.clamp(-1.0, 1.0).acos();
        let sin_theta = theta.sin();
        let a = ((1.0 - t) * theta).sin() / sin_theta;
        let b = (t * theta).sin() / sin_theta;
        Self::new(
            self.x * a + end.x * b,
            self.y * a + end.y * b,
            self.z * a + end.z * b,
            self.w * a + end.w * b,
        )
        .normalized()
    }

    /// 四元数 → 欧拉角（弧度）。与 [`Quat::from_euler`] 互逆（万向锁位置除外）。
    ///
    /// 实现方式是通用的 Tait-Bryan 反解：按轴序取旋转矩阵的三个元素，
    /// 只用一组公式覆盖六个顺序，避免六份符号各写一遍——
    /// 六份实现里最容易错的就是「某一个顺序的符号反了」，而那在单个顺序的测试里看不出来。
    pub fn to_euler(self, order: EulerOrder) -> Vec3 {
        let m = self.to_mat3();
        // m 的元素按 (行, 列) 取。
        let e = |r: usize, c: usize| m.cols[c][r];

        let [a_axis, b_axis, c_axis] = order.axes();
        let s = order.parity();

        let sin_b = (-s * e(c_axis, a_axis)).clamp(-1.0, 1.0);
        let b = sin_b.asin();

        let (a, c) = if sin_b.abs() < 0.999_999 {
            (
                (s * e(c_axis, b_axis)).atan2(e(c_axis, c_axis)),
                (s * e(b_axis, a_axis)).atan2(e(a_axis, a_axis)),
            )
        } else {
            // 万向锁：第一与第三轴共线，约定把第三轴置 0，角度全部记到第一轴。
            (
                (-s * e(b_axis, c_axis)).atan2(e(b_axis, b_axis)),
                0.0,
            )
        };

        let mut out = [0.0_f32; 3];
        out[a_axis] = a;
        out[b_axis] = b;
        out[c_axis] = c;
        Vec3::new(out[0], out[1], out[2])
    }
}

impl Mul for Quat {
    type Output = Self;

    /// 旋转复合：`(a * b).rotate_vec3(v) == a.rotate_vec3(b.rotate_vec3(v))`。
    fn mul(self, rhs: Self) -> Self {
        Self::new(
            self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
            self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
        )
    }
}

impl std::ops::Neg for Quat {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, -self.w)
    }
}

impl From<[f32; 4]> for Quat {
    fn from(v: [f32; 4]) -> Self {
        Self::new(v[0], v[1], v[2], v[3])
    }
}

impl From<Quat> for [f32; 4] {
    fn from(q: Quat) -> Self {
        [q.x, q.y, q.z, q.w]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::scalar::{EPSILON, approx_eq_abs};
    use core::mem::size_of;

    fn approx_vec3(a: Vec3, b: Vec3) -> bool {
        approx_eq_abs(a.x, b.x) && approx_eq_abs(a.y, b.y) && approx_eq_abs(a.z, b.z)
    }

    #[test]
    fn layout_and_identity() {
        assert_eq!(size_of::<Quat>(), 16);
        let v = Vec3::new(1.0, 2.0, 3.0);
        assert!(approx_vec3(Quat::IDENTITY.rotate_vec3(v), v));
    }

    #[test]
    fn axis_angle_rotates_quarter_turn() {
        let q = Quat::from_axis_angle(Vec3::Z, core::f32::consts::FRAC_PI_2);
        let out = q.rotate_vec3(Vec3::X);
        assert!(approx_vec3(out, Vec3::Y), "got {out:?}");
        assert!(approx_eq_abs(q.angle(), core::f32::consts::FRAC_PI_2));
    }

    #[test]
    fn multiplication_composes_in_order() {
        let a = Quat::from_axis_angle(Vec3::X, 0.3);
        let b = Quat::from_axis_angle(Vec3::Y, 0.6);
        let v = Vec3::new(0.2, -0.4, 0.9);
        let expected = a.rotate_vec3(b.rotate_vec3(v));
        let combined = (a * b).rotate_vec3(v);
        assert!(approx_vec3(combined, expected), "got {combined:?}");
    }

    #[test]
    fn inverse_undoes_rotation() {
        let q = Quat::from_axis_angle(Vec3::new(1.0, 1.0, 0.0), 0.9);
        let v = Vec3::new(3.0, -1.0, 2.0);
        let round = q.inverse().rotate_vec3(q.rotate_vec3(v));
        assert!(approx_vec3(round, v));
    }

    #[test]
    fn matrix_round_trip() {
        let q = Quat::from_euler(EulerOrder::Xyz, 0.2, -0.5, 0.8);
        let back = Quat::from_mat4(&q.to_mat4());
        let v = Vec3::new(0.1, 0.7, -0.3);
        assert!(approx_vec3(back.rotate_vec3(v), q.rotate_vec3(v)));
    }

    #[test]
    fn slerp_hits_endpoints_and_takes_short_path() {
        let a = Quat::from_axis_angle(Vec3::Y, 0.0);
        let b = Quat::from_axis_angle(Vec3::Y, 1.0);
        let mid = a.slerp(b, 0.5);
        assert!(approx_eq_abs(mid.angle(), 0.5));

        // 取反的四元数表示同一旋转，slerp 必须走最短路径而不是转一大圈。
        let neg = -b;
        let mid_neg = a.slerp(neg, 0.5);
        assert!(approx_eq_abs(mid_neg.angle(), 0.5));
        assert!(approx_vec3(mid.rotate_vec3(Vec3::X), mid_neg.rotate_vec3(Vec3::X)));
    }

    #[test]
    fn rotation_to_aligns_directions() {
        let from = Vec3::X;
        let to = Vec3::new(0.0, 0.0, 1.0);
        let q = Quat::from_rotation_to(from, to);
        assert!(approx_vec3(q.rotate_vec3(from), to));

        // 完全反向也能处理（不能产生 NaN）。
        let q = Quat::from_rotation_to(Vec3::X, -Vec3::X);
        let out = q.rotate_vec3(Vec3::X);
        assert!(out.is_finite());
        assert!(approx_vec3(out, -Vec3::X));
    }

    #[test]
    fn euler_round_trips_for_all_orders() {
        let orders = [
            EulerOrder::Xyz,
            EulerOrder::Xzy,
            EulerOrder::Yxz,
            EulerOrder::Yzx,
            EulerOrder::Zxy,
            EulerOrder::Zyx,
        ];
        let samples = [
            Vec3::new(0.2, -0.4, 0.7),
            Vec3::new(-1.1, 0.3, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.5, -1.2, 0.9),
        ];
        for order in orders {
            for angles in samples {
                let q = Quat::from_euler(order, angles.x, angles.y, angles.z);
                let back = q.to_euler(order);
                let q2 = Quat::from_euler(order, back.x, back.y, back.z);
                let v = Vec3::new(0.3, -0.8, 0.5);
                assert!(
                    approx_vec3(q.rotate_vec3(v), q2.rotate_vec3(v)),
                    "{order:?} {angles:?} -> {back:?}"
                );
            }
        }
    }

    #[test]
    fn degenerate_inputs_fall_back_to_identity() {
        assert_eq!(Quat::from_axis_angle(Vec3::ZERO, 1.0), Quat::IDENTITY);
        assert_eq!(Quat::new(0.0, 0.0, 0.0, 0.0).normalized(), Quat::IDENTITY);
        const _: () = assert!(EPSILON > 0.0);
    }
}