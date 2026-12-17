// USD 符合性待核：未过契约 §21 三闸
//! 是什么：变换 Transform（平移旋转缩放）与父子变换栈。
//! 参数和返回：Transform { translation, rotation, scale }；to_mat4()；栈的 push/pop 与累积矩阵。
//! 一般用法：场景树每个节点存一个 Transform，遍历时压栈求世界矩阵。
//! 用在案例：暂无
//! 公式：M = T(t)·R(q)·S(s)；v_w = M_parent·M_local·v；p' = R·(S·p) + t
//! 符号：t 平移向量；q 旋转四元数；s 缩放向量；M_parent 父节点世界矩阵；p 局部坐标点
//! 核心思想：TRS 顺序写死（先缩放、再旋转、最后平移）；父子用矩阵连乘累积世界矩阵，矩阵栈 push/pop 让一次遍历算完整棵树

use super::mat::Mat4;
use super::quat::Quat;
use super::vec::Vec3;

/// 平移 + 旋转 + 缩放。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    pub const fn from_translation(t: Vec3) -> Self {
        Self {
            translation: t,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }

    pub const fn from_rotation(r: Quat) -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: r,
            scale: Vec3::ONE,
        }
    }

    pub const fn from_scale(s: Vec3) -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: s,
        }
    }

    /// 组合成矩阵：`T * R * S`。
    pub fn to_mat4(&self) -> Mat4 {
        Mat4::translation(self.translation)
            * Mat4::from_quat(self.rotation)
            * Mat4::scale_non_uniform(self.scale)
    }

    /// 逆变换。
    ///
    /// 纯刚体（各向同性缩放）时结果精确；有非均匀缩放 + 旋转时矩阵本身含切变，
    /// 无法用 TRS 表示，此时返回最小二乘意义上的近似——需要精确结果请用
    /// `self.to_mat4().inverse()`。
    pub fn inverse(&self) -> Self {
        let inv_rot = self.rotation.inverse();
        // 各轴倒数；某轴为 0 时该轴不可逆，置 0（随后矩阵会退化，调用方能从结果看出来）。
        let inv_scale = Vec3::new(
            reciprocal_or_zero(self.scale.x),
            reciprocal_or_zero(self.scale.y),
            reciprocal_or_zero(self.scale.z),
        );
        let inv_translation = inv_rot.rotate_vec3(-self.translation).mul_components(inv_scale);
        Self {
            translation: inv_translation,
            rotation: inv_rot,
            scale: inv_scale,
        }
    }

    /// 父变换复合子变换：`self * child`（先子后父）。
    pub fn mul(&self, child: &Self) -> Self {
        let rotated = self.rotation.rotate_vec3(child.translation.mul_components(self.scale));
        Self {
            translation: self.translation + rotated,
            rotation: (self.rotation * child.rotation).normalized(),
            scale: self.scale.mul_components(child.scale),
        }
    }

    /// 逐分量插值：平移与缩放线性插值，旋转走 `slerp`（匀速）。
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: self.rotation.slerp(other.rotation, t),
            scale: self.scale.lerp(other.scale, t),
        }
    }

    /// 变换一个点（先缩放、再旋转、再平移）。
    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        self.rotation
            .rotate_vec3(p.mul_components(self.scale))
            + self.translation
    }

    /// 变换一个方向（不含平移）。
    pub fn transform_dir(&self, d: Vec3) -> Vec3 {
        self.rotation.rotate_vec3(d.mul_components(self.scale))
    }
}

fn reciprocal_or_zero(v: f32) -> f32 {
    if v == 0.0 { 0.0 } else { 1.0 / v }
}

/// 父子变换栈：维护「当前世界矩阵」，进入子节点时压栈、离开时弹栈。
///
/// 只存矩阵，不存节点：对应的是「渲染某一层时临时需要的世界矩阵」，
/// 不是场景图的持久状态。
#[derive(Clone, Debug, Default)]
pub struct TransformStack {
    /// 栈顶就是当前世界矩阵；空栈时 `current()` 返回单位矩阵。
    stack: Vec<Mat4>,
}

impl TransformStack {
    pub fn new() -> Self {
        Self { stack: Vec::new() }
    }

    /// 预分配 `depth` 层，避免渲染循环里反复扩容。
    pub fn with_capacity(depth: usize) -> Self {
        Self {
            stack: Vec::with_capacity(depth),
        }
    }

    /// 当前世界矩阵（栈空时为单位矩阵）。
    pub fn current(&self) -> Mat4 {
        self.stack.last().copied().unwrap_or(Mat4::IDENTITY)
    }

    /// 压入一个局部变换：`world = current * local`。
    pub fn push(&mut self, local: &Transform) {
        let world = self.current() * local.to_mat4();
        self.stack.push(world);
    }

    /// 直接压入一个矩阵（调用方已算好世界矩阵时用，省一次乘法）。
    pub fn push_matrix(&mut self, world: Mat4) {
        self.stack.push(world);
    }

    /// 弹出一层。栈空时返回 `None`（不 panic：渲染路径上 panic 等于整个应用退出）。
    pub fn pop(&mut self) -> Option<Mat4> {
        self.stack.pop()
    }

    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    /// 清空栈。
    pub fn reset(&mut self) {
        self.stack.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::scalar::approx_eq_abs;

    fn approx_vec3(a: Vec3, b: Vec3) -> bool {
        approx_eq_abs(a.x, b.x) && approx_eq_abs(a.y, b.y) && approx_eq_abs(a.z, b.z)
    }

    #[test]
    fn trs_order_is_translate_rotate_scale() {
        let t = Transform {
            translation: Vec3::new(10.0, 0.0, 0.0),
            rotation: Quat::from_axis_angle(Vec3::Z, core::f32::consts::FRAC_PI_2),
            scale: Vec3::splat(2.0),
        };
        // 先缩放：1 → 2；再旋转 90°：X → Y；最后平移：+10X。
        let out = t.transform_point(Vec3::X);
        assert!(approx_vec3(out, Vec3::new(10.0, 2.0, 0.0)), "got {out:?}");
    }

    #[test]
    fn matrix_matches_trs() {
        let t = Transform::from_translation(Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(t.to_mat4().cols[3], [1.0, 2.0, 3.0, 1.0]);
    }

    #[test]
    fn inverse_round_trips_for_rigid_transform() {
        let t = Transform {
            translation: Vec3::new(3.0, -2.0, 7.0),
            rotation: Quat::from_axis_angle(Vec3::new(0.3, 1.0, -0.2), 0.8),
            scale: Vec3::splat(2.5),
        };
        let p = Vec3::new(0.4, 0.9, -1.3);
        let round = t.inverse().transform_point(t.transform_point(p));
        assert!(approx_vec3(round, p), "got {round:?}");
    }

    #[test]
    fn parent_child_composition() {
        let parent = Transform::from_translation(Vec3::new(5.0, 0.0, 0.0));
        let child = Transform::from_translation(Vec3::new(1.0, 0.0, 0.0));
        let combined = parent.mul(&child);
        assert!(approx_vec3(
            combined.transform_point(Vec3::ZERO),
            Vec3::new(6.0, 0.0, 0.0)
        ));
    }

    #[test]
    fn stack_composes_and_unwinds() {
        let mut stack = TransformStack::with_capacity(4);
        assert_eq!(stack.current(), Mat4::IDENTITY);

        stack.push(&Transform::from_translation(Vec3::new(1.0, 0.0, 0.0)));
        stack.push(&Transform::from_translation(Vec3::new(0.0, 2.0, 0.0)));
        assert_eq!(stack.depth(), 2);
        let p = stack.current().transform_point3(Vec3::ZERO);
        assert!(approx_vec3(p, Vec3::new(1.0, 2.0, 0.0)));

        assert!(stack.pop().is_some());
        let p = stack.current().transform_point3(Vec3::ZERO);
        assert!(approx_vec3(p, Vec3::new(1.0, 0.0, 0.0)));

        stack.reset();
        assert!(stack.is_empty());
        assert!(stack.pop().is_none());
        assert_eq!(stack.current(), Mat4::IDENTITY);
    }

    #[test]
    fn lerp_endpoints() {
        let a = Transform::IDENTITY;
        let b = Transform::from_translation(Vec3::new(10.0, 0.0, 0.0));
        assert!(approx_vec3(a.lerp(&b, 0.0).translation, Vec3::ZERO));
        assert!(approx_vec3(a.lerp(&b, 1.0).translation, Vec3::new(10.0, 0.0, 0.0)));
        assert!(approx_vec3(a.lerp(&b, 0.5).translation, Vec3::new(5.0, 0.0, 0.0)));
    }
}