// USD 符合性待核：未过契约 §21 三闸
//! 是什么：包围盒 Aabb2/Aabb3 与合并、求交、包含。
//! 参数和返回：Aabb3 { min, max }；expand、merge、intersects、contains、center/extent。
//! 一般用法：视锥剔除、拾取、模型导入后计算包围盒都用它。
//! 用在案例：暂无
//! 公式：Aabb = [min, max]；center = (min+max)/2；extents = (max−min)/2；r = ‖extents‖；volume = Π(maxᵢ−minᵢ)
//! 符号：min、max 各轴下上界；center 中心；extents 半长；r 外接球半径；Π 各轴连乘
//! 核心思想：空盒用 min=+∞、max=−∞ 的反向初始值，使第一次 expand 自动变成有效盒；被矩阵变换后重算 8 个角点再取包围盒，而不是直接变换 min/max（旋转后会偏小）

use super::mat::Mat4;
use super::vec::{Vec2, Vec3};

/// 轴对齐包围盒（2D）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb2 {
    pub min: Vec2,
    pub max: Vec2,
}

/// 轴对齐包围盒（3D）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb3 {
    pub min: Vec3,
    pub max: Vec3,
}

impl Default for Aabb2 {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl Default for Aabb3 {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl Aabb2 {
    /// 空盒：还没有任何点。
    pub const EMPTY: Self = Self {
        min: Vec2::new(f32::INFINITY, f32::INFINITY),
        max: Vec2::new(f32::NEG_INFINITY, f32::NEG_INFINITY),
    };

    pub const fn new(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    /// 由两个角点构造（顺序任意，内部会取 min/max）。
    pub fn from_points(a: Vec2, b: Vec2) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    pub fn from_center_extents(center: Vec2, extents: Vec2) -> Self {
        Self {
            min: center - extents,
            max: center + extents,
        }
    }

    /// 把点并入包围盒。
    pub fn expand(&mut self, p: Vec2) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    /// 四周各扩 `radius`。
    pub fn expand_by(&mut self, radius: f32) {
        self.min -= Vec2::splat(radius);
        self.max += Vec2::splat(radius);
    }

    pub fn union(&mut self, other: &Self) {
        if other.is_empty() {
            return;
        }
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }

    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// 半宽高。
    pub fn extents(&self) -> Vec2 {
        (self.max - self.min) * 0.5
    }

    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    pub fn contains(&self, p: Vec2) -> bool {
        !self.is_empty()
            && p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
    }

    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y
    }

    pub fn is_finite(&self) -> bool {
        self.min.is_finite() && self.max.is_finite()
    }

    /// 第 `i` 个角点（0..4，顺序为先 min 角落的四个象限）。
    pub fn corner(&self, i: usize) -> Vec2 {
        let x = if i & 1 == 0 { self.min.x } else { self.max.x };
        let y = if i & 2 == 0 { self.min.y } else { self.max.y };
        Vec2::new(x, y)
    }
}

impl Aabb3 {
    /// 空盒：还没有任何点。
    pub const EMPTY: Self = Self {
        min: Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY),
        max: Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
    };

    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub fn from_points(a: Vec3, b: Vec3) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    pub fn from_center_extents(center: Vec3, extents: Vec3) -> Self {
        Self {
            min: center - extents,
            max: center + extents,
        }
    }

    /// 球的包围盒。
    pub fn from_sphere(center: Vec3, radius: f32) -> Self {
        Self::from_center_extents(center, Vec3::splat(radius))
    }

    pub fn expand(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn expand_by(&mut self, radius: f32) {
        self.min -= Vec3::splat(radius);
        self.max += Vec3::splat(radius);
    }

    pub fn union(&mut self, other: &Self) {
        if other.is_empty() {
            return;
        }
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// 半尺寸。
    pub fn extents(&self) -> Vec3 {
        (self.max - self.min) * 0.5
    }

    /// 全尺寸（宽高深）。
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// 半对角线长度的平方，用于排序与粗筛。
    pub fn radius_squared(&self) -> f32 {
        self.extents().length_squared()
    }

    pub fn volume(&self) -> f32 {
        if self.is_empty() {
            return 0.0;
        }
        let s = self.size();
        s.x * s.y * s.z
    }

    pub fn contains(&self, p: Vec3) -> bool {
        !self.is_empty()
            && p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y || self.min.z > self.max.z
    }

    pub fn is_finite(&self) -> bool {
        self.min.is_finite() && self.max.is_finite()
    }

    /// 第 `i` 个角点（0..8）：ix 取 bit0、iy 取 bit1、iz 取 bit2。
    pub fn corner(&self, i: usize) -> Vec3 {
        Vec3::new(
            if i & 1 == 0 { self.min.x } else { self.max.x },
            if i & 2 == 0 { self.min.y } else { self.max.y },
            if i & 4 == 0 { self.min.z } else { self.max.z },
        )
    }

    /// 变换后重算包围盒：变换 8 个角点再取包围盒。
    ///
    /// 空盒原样返回（否则 `+INF` 经矩阵相乘会得到 NaN）。
    pub fn transform(&self, m: &Mat4) -> Self {
        if self.is_empty() {
            return *self;
        }
        let mut out = Self::EMPTY;
        for i in 0..8 {
            out.expand(m.transform_point3(self.corner(i)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::mat::Mat4;
    use crate::math::scalar::approx_eq_abs;

    #[test]
    fn empty_box_starts_inverted() {
        let b = Aabb3::EMPTY;
        assert!(b.is_empty());
        assert_eq!(b.volume(), 0.0);
        // 空盒 transform 不应产生 NaN。
        assert!(b.transform(&Mat4::IDENTITY).is_empty());
    }

    #[test]
    fn accumulate_points() {
        let mut b = Aabb3::EMPTY;
        b.expand(Vec3::new(1.0, 2.0, 3.0));
        b.expand(Vec3::new(-1.0, 0.0, 5.0));
        assert!(!b.is_empty());
        assert_eq!(b.min, Vec3::new(-1.0, 0.0, 3.0));
        assert_eq!(b.max, Vec3::new(1.0, 2.0, 5.0));
        assert_eq!(b.center(), Vec3::new(0.0, 1.0, 4.0));
        assert_eq!(b.size(), Vec3::new(2.0, 2.0, 2.0));
        assert!(approx_eq_abs(b.volume(), 8.0));
    }

    #[test]
    fn union_ignores_empty_side() {
        let mut a = Aabb3::new(Vec3::ZERO, Vec3::ONE);
        a.union(&Aabb3::EMPTY);
        assert_eq!(a, Aabb3::new(Vec3::ZERO, Vec3::ONE));

        let mut empty = Aabb3::EMPTY;
        empty.union(&a);
        assert_eq!(empty, a);
    }

    #[test]
    fn transform_recomputes_corners() {
        // 旋转 45° 后包围盒必须包住旋转后的角点，而不是只转中心和尺寸。
        let b = Aabb3::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::ONE);
        let rotated = b.transform(&Mat4::rotation_z(core::f32::consts::FRAC_PI_4));
        let expected = 2.0_f32.sqrt();
        assert!(
            approx_eq_abs(rotated.max.x, expected),
            "got {:?}",
            rotated.max
        );
        assert!(approx_eq_abs(rotated.max.z, 1.0));
    }

    #[test]
    fn contains_and_corners() {
        let b = Aabb3::new(Vec3::ZERO, Vec3::ONE);
        assert!(b.contains(Vec3::splat(0.5)));
        assert!(!b.contains(Vec3::splat(1.5)));
        assert_eq!(b.corner(0), Vec3::ZERO);
        assert_eq!(b.corner(7), Vec3::ONE);

        let b2 = Aabb2::new(Vec2::ZERO, Vec2::ONE);
        assert!(b2.contains(Vec2::splat(0.5)));
        assert_eq!(b2.corner(3), Vec2::ONE);
        assert_eq!(b2.extents(), Vec2::splat(0.5));
    }
}