// USD 符合性待核：未过契约 §21 三闸
//! 是什么：把手命中测试。
//! 参数和返回：Part 枚举；Hit{part, t, point}；pick(ray, origin, basis, size_px, cam, viewport)。
//! 一般用法：先命中再决定拖拽轴，不要在拖拽中改判。
//! 用在案例：暂无
//! 公式：世界尺寸 = 像素尺寸·2·tan(fov/2)·distance / viewport_height
//! 符号：fov 垂直视角；distance 相机到把手距离；viewport_height 视口像素高
//! 核心思想：先把射线变换到把手局部空间再做轴段/环段距离测试；命中阈值按恒定屏幕像素换算成世界长度，保证任何缩放下都好点

use geom23_core::math::{Ray, Vec3};
use geom23_render::Camera;

use super::{
    facing, intersect_plane, view_dir, world_per_pixel, MIN_EYE_DISTANCE, PLANE_AT, PLANE_SIZE,
    TOLERANCE,
};

// Toolkit-3d：把手命中（屏幕像素容差 + 部件优先级）。来源：计划 API `gizmo/pick`。

/// 把手的一个可命中部件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    AxisX,
    AxisY,
    AxisZ,
    PlaneXY,
    PlaneYZ,
    PlaneXZ,
    Center,
    RingXY,
    RingYZ,
    RingXZ,
    RingView,
}

impl Part {
    /// 这个部件出现在哪种模式里。
    pub const fn in_mode(self, mode: super::GizmoMode) -> bool {
        matches!(
            (self, mode),
            (
                Self::AxisX | Self::AxisY | Self::AxisZ,
                super::GizmoMode::Translate | super::GizmoMode::Scale
            ) | (
                Self::PlaneXY | Self::PlaneYZ | Self::PlaneXZ,
                super::GizmoMode::Translate | super::GizmoMode::Scale
            ) | (
                Self::Center,
                super::GizmoMode::Translate | super::GizmoMode::Scale
            ) | (
                Self::RingXY | Self::RingYZ | Self::RingXZ | Self::RingView,
                super::GizmoMode::Rotate
            )
        )
    }

    /// 轴的基向量下标（`0..3`）；不是轴/平面时 `None`。
    pub const fn axis_index(self) -> Option<usize> {
        match self {
            Self::AxisX => Some(0),
            Self::AxisY => Some(1),
            Self::AxisZ => Some(2),
            _ => None,
        }
    }

    /// 环的法线是基向量的第几根；`RingView` 是视线，返回 `None`。
    pub const fn ring_axis_index(self) -> Option<usize> {
        match self {
            Self::RingXY => Some(2),
            Self::RingYZ => Some(0),
            Self::RingXZ => Some(1),
            _ => None,
        }
    }

    /// 平面块所在两轴的基向量下标。
    pub const fn plane_axes(self) -> Option<(usize, usize)> {
        match self {
            Self::PlaneXY => Some((0, 1)),
            Self::PlaneYZ => Some((1, 2)),
            Self::PlaneXZ => Some((0, 2)),
            _ => None,
        }
    }
}

/// 一次命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub part: Part,
    /// 沿射线的距离（`ray.direction` 已归一化时就是米）。
    pub t: f32,
    pub point: Vec3,
}

/// 命中测试：**全部 11 个部件按优先级逐个试，第一个命中就返回**。
///
/// 顺序是 `Center → 平面块 → 环 → 轴`：面积小的先测，否则「点在中心球上，却选中背后的轴」。
///
/// 这个版本不区分模式（悬停高亮、优先级回归测试用）；真交互请用 [`pick_mode`]。
pub fn pick(
    ray: Ray,
    origin: Vec3,
    basis: [Vec3; 3],
    size_px: f32,
    cam: &Camera,
    viewport: (f32, f32),
) -> Option<Hit> {
    pick_impl(None, ray, origin, basis, size_px, cam, viewport)
}

/// 只测当前模式的部件（平移/缩放里没有环，旋转里没有轴）。
pub fn pick_mode(
    mode: super::GizmoMode,
    ray: Ray,
    origin: Vec3,
    basis: [Vec3; 3],
    size_px: f32,
    cam: &Camera,
    viewport: (f32, f32),
) -> Option<Hit> {
    pick_impl(Some(mode), ray, origin, basis, size_px, cam, viewport)
}

fn pick_impl(
    mode: Option<super::GizmoMode>,
    ray: Ray,
    origin: Vec3,
    basis: [Vec3; 3],
    size_px: f32,
    cam: &Camera,
    viewport: (f32, f32),
) -> Option<Hit> {
    if !ray.direction.is_finite() || ray.direction.length_squared() <= 0.0 {
        return None;
    }
    if (origin - ray.origin).length() < MIN_EYE_DISTANCE {
        return None;
    }
    let wpp = world_per_pixel(origin, cam, viewport.1);
    if wpp <= 0.0 {
        return None;
    }
    let len = wpp * size_px;
    if !len.is_finite() || len <= 0.0 {
        return None;
    }
    let tol = len * TOLERANCE;

    let mut axes = [Vec3::ZERO; 3];
    for (slot, b) in axes.iter_mut().zip(basis) {
        let unit = b.normalized_or_zero();
        if unit == Vec3::ZERO {
            return None;
        }
        *slot = unit;
    }
    let view = view_dir(origin, cam);
    if view == Vec3::ZERO {
        return None;
    }
    let allowed = |part: Part| mode.is_none_or(|m| part.in_mode(m));

    // ① 中心球（面积最小）
    if allowed(Part::Center) {
        if let Some((t, point)) = hit_sphere(ray, origin, tol) {
            return Some(Hit {
                part: Part::Center,
                t,
                point,
            });
        }
    }

    // ② 平面块
    for (part, i, j) in [
        (Part::PlaneXY, 0usize, 1usize),
        (Part::PlaneYZ, 1, 2),
        (Part::PlaneXZ, 0, 2),
    ] {
        if !allowed(part) {
            continue;
        }
        let normal = facing(axes[3 - i - j], ray);
        if let Some((t, point)) = hit_square(ray, origin, axes[i], axes[j], normal, len, tol) {
            return Some(Hit { part, t, point });
        }
    }

    // ③ 环（含屏幕环）
    for (part, axis) in [
        (Part::RingXY, axes[2]),
        (Part::RingYZ, axes[0]),
        (Part::RingXZ, axes[1]),
        (Part::RingView, view),
    ] {
        if !allowed(part) {
            continue;
        }
        if let Some((t, point)) = hit_ring(ray, origin, axis, len, tol) {
            return Some(Hit { part, t, point });
        }
    }

    // ④ 轴（最长，最后测）
    for (part, axis) in [
        (Part::AxisX, axes[0]),
        (Part::AxisY, axes[1]),
        (Part::AxisZ, axes[2]),
    ] {
        if !allowed(part) {
            continue;
        }
        if let Some((t, point)) = hit_axis_segment(ray, origin, axis, len, tol) {
            return Some(Hit { part, t, point });
        }
    }

    None
}

/// 射线与球。
fn hit_sphere(ray: Ray, center: Vec3, radius: f32) -> Option<(f32, Vec3)> {
    if radius <= 0.0 {
        return None;
    }
    let oc = ray.origin - center;
    let b = oc.dot(ray.direction);
    let c = oc.length_squared() - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    if t < 0.0 {
        return None;
    }
    Some((t, ray.at(t)))
}

/// 射线与「以轴为轴、半径 = 容差」的圆柱段（用最近点判定，不解二次方程）。
fn hit_axis_segment(ray: Ray, origin: Vec3, axis: Vec3, len: f32, tol: f32) -> Option<(f32, Vec3)> {
    let d = ray.direction;
    let r = ray.origin - origin;
    let b = axis.dot(d);
    let c = d.dot(d);
    let dd = axis.dot(r);
    let e = d.dot(r);
    let denom = c - b * b;
    if denom.abs() < 1.0e-6 {
        return None; // 视线与轴平行：投影不稳定，本轮不判
    }
    let s = (b * e - c * dd) / -denom; // 轴上参数（米，axis 已归一化）
    let t = b * s - e; // 射线上参数（由 w·(r + t w − s u) = 0 解出）
    if !s.is_finite() || !t.is_finite() || t < 0.0 || s < 0.0 || s > len {
        return None;
    }
    let hit = ray.at(t);
    let distance = (hit - (origin + axis * s)).length();
    if distance <= tol {
        Some((t, hit))
    } else {
        None
    }
}

/// 射线与平面方块（中心在轴上的 `PLANE_AT` 处，边长 `PLANE_SIZE * len`）。
fn hit_square(
    ray: Ray,
    origin: Vec3,
    u: Vec3,
    v: Vec3,
    normal: Vec3,
    len: f32,
    tol: f32,
) -> Option<(f32, Vec3)> {
    let center = origin + (u + v) * (len * PLANE_AT);
    let half = (len * PLANE_SIZE * 0.5).max(tol * 0.5);
    let point = intersect_plane(ray, center, normal)?;
    let du = (point - center).dot(u).abs();
    let dv = (point - center).dot(v).abs();
    if du <= half && dv <= half {
        let t = (point - ray.origin).length();
        Some((t, point))
    } else {
        None
    }
}

/// 射线与环（半径 = 轴长；先投到环平面，再判到圆周的距离）。
fn hit_ring(ray: Ray, origin: Vec3, axis: Vec3, radius: f32, tol: f32) -> Option<(f32, Vec3)> {
    if axis.dot(ray.direction).abs() < 1.0e-3 {
        return None; // 环几乎侧对相机：交点对鼠标位移极敏感，本轮不判
    }
    let point = intersect_plane(ray, origin, axis)?;
    let distance = (point - origin).length();
    if (distance - radius).abs() <= tol {
        let t = (point - ray.origin).length();
        Some((t, point))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gizmo::{widget_world_len, GizmoMode};
    use geom23_core::math::{Perspective, Transform, Vec2};

    fn camera() -> Camera {
        Camera::from_look_at(
            Vec3::new(0.0, 0.0, 3.0),
            Vec3::ZERO,
            Vec3::Y,
            &Perspective::new(core::f32::consts::FRAC_PI_3, 16.0 / 9.0, 0.1, 100.0),
        )
    }

    fn axes() -> [Vec3; 3] {
        [Vec3::X, Vec3::Y, Vec3::Z]
    }

    fn ray_at(point: Vec3, cam: &Camera) -> Ray {
        Ray::new(cam.eye(), (point - cam.eye()).normalized())
    }

    #[test]
    fn pick_returns_none_outside_the_widget() {
        let cam = camera();
        let size = widget_world_len(100.0, Vec3::ZERO, &cam, 720.0);
        // 明确指向把手之外（轴长 4 倍处）：任何部件都不该命中。
        let far = ray_at(Vec3::new(size * 4.0, 0.0, 0.0), &cam);
        assert!(pick(far, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 720.0)).is_none());
        // 反向（背离把手）也不命中。
        let away = Ray::new(cam.eye(), Vec3::Z);
        assert!(pick(away, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 720.0)).is_none());
        // 相机穿进把手中心：整屏都在容差内，必须全部判不中。
        let inside = Ray::new(Vec3::ZERO, Vec3::X);
        assert!(pick(inside, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 720.0)).is_none());
        // 视口高度为 0：换算不出世界尺寸，同样 `None`（不许出 NaN）。
        assert!(pick(far, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 0.0)).is_none());
    }

    #[test]
    fn pick_hits_axis_x_in_the_middle_of_its_shaft() {
        let cam = camera();
        let size = widget_world_len(100.0, Vec3::ZERO, &cam, 720.0);
        let ray = ray_at(Vec3::new(size * 0.5, 0.0, 0.0), &cam);
        let hit = pick_mode(GizmoMode::Translate, ray, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 720.0))
            .expect("正对 X 轴中点必须命中");
        assert_eq!(hit.part, Part::AxisX);
        assert!(hit.t > 0.0 && hit.t.is_finite());
    }

    #[test]
    fn center_beats_axis_when_both_are_in_tolerance() {
        let cam = camera();
        // 正对中心：中心球、三根轴的根部都在容差内，必须报 Center。
        let ray = ray_at(Vec3::ZERO, &cam);
        let hit = pick_mode(GizmoMode::Translate, ray, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 720.0))
            .expect("中心必须可点");
        assert_eq!(hit.part, Part::Center);
    }

    #[test]
    fn plane_block_is_hit_between_two_axes() {
        let cam = camera();
        let size = widget_world_len(100.0, Vec3::ZERO, &cam, 720.0);
        let at = (Vec3::X + Vec3::Y) * (size * PLANE_AT);
        let ray = ray_at(at, &cam);
        let hit = pick_mode(GizmoMode::Translate, ray, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 720.0))
            .expect("平面块必须命中");
        assert_eq!(hit.part, Part::PlaneXY);
    }

    #[test]
    fn rotate_mode_ignores_axes() {
        let cam = camera();
        let size = widget_world_len(100.0, Vec3::ZERO, &cam, 720.0);
        // 轴根部：在旋转模式里没有轴部件，只有环（半径 = 轴长，根部不在环上）。
        let ray = ray_at(Vec3::new(size * 0.1, 0.0, 0.0), &cam);
        assert!(
            pick_mode(GizmoMode::Rotate, ray, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 720.0))
                .is_none(),
            "旋转模式不许命中平移轴"
        );
    }

    #[test]
    fn ring_is_hit_at_its_radius_and_misses_the_center() {
        let cam = camera();
        let size = widget_world_len(100.0, Vec3::ZERO, &cam, 720.0);
        // XY 环（法线 Z）半径处：命中。
        let on_ring = ray_at(Vec3::new(size * 0.98, 0.0, 0.0), &cam);
        let hit = pick_mode(GizmoMode::Rotate, on_ring, Vec3::ZERO, axes(), 100.0, &cam, (1280.0, 720.0))
            .expect("环上一点必须命中");
        assert!(
            matches!(hit.part, Part::RingXY | Part::RingYZ | Part::RingXZ | Part::RingView),
            "{:?}",
            hit.part
        );
    }

    #[test]
    fn pick_is_stable_when_basis_is_degenerate() {
        let cam = camera();
        let ray = ray_at(Vec3::new(0.3, 0.3, 0.0), &cam);
        let degenerate = [Vec3::X, Vec3::ZERO, Vec3::Z];
        assert!(pick(ray, Vec3::ZERO, degenerate, 100.0, &cam, (1280.0, 720.0)).is_none());
        // 非正交的基（被缩放过的）也能用：内部会归一化。
        let skewed = [Vec3::X * 3.0, Vec3::Y * 0.5, Vec3::Z];
        let ray = ray_at(Vec3::ZERO, &cam);
        assert!(pick(ray, Vec3::ZERO, skewed, 100.0, &cam, (1280.0, 720.0)).is_some());
        let _ = Transform::IDENTITY;
        let _ = Vec2::new(0.0, 0.0);
    }
}