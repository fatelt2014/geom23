// USD 符合性待核：未过契约 §21 三闸
//! 是什么：变换把手入口。
//! 参数和返回：无导出函数；转发 pick、translate、rotate、scale。
//! 一般用法：把手是几何加数值问题，不是纯界面。
//! 用在案例：暂无

use geom23_core::math::{Color, Mat4, Quat, Ray, Transform, Vec3};
use geom23_render::soft::SoftRenderer;
use geom23_render::Camera;

pub mod pick;
pub mod rotate;
pub mod scale;
pub mod translate;

pub use pick::{pick, pick_mode, Hit, Part};
pub use rotate::draw_rotate;
pub use scale::draw_scale;
pub use translate::draw_translate;

/// 平面块中心在轴上的位置（占轴长比例）。三块互相重叠，不能太大。
pub const PLANE_AT: f32 = 0.35;
/// 平面块边长 / 轴长。
pub const PLANE_SIZE: f32 = 0.12;
/// 箭头 / 末端方块尺寸 / 轴长。
pub const TIP_SIZE: f32 = 0.08;
/// 命中容差 / 轴长（100 px 的把手约等于 8 px）。
pub const TOLERANCE: f32 = 0.08;
/// 一个环画多少段（48 段在 100 px 半径下肉眼是圆的）。
pub const RING_SEGMENTS: usize = 48;
/// 相机离把手中心多近就不许选（再近整屏都在容差内，会「点哪儿都在拖」）。
pub const MIN_EYE_DISTANCE: f32 = 0.1;
/// 比例下限：拖过原点时钳住，不让它变负（负缩放会让法线翻转、渲染变黑）。
pub const SCALE_MIN_RATIO: f32 = 0.01;
/// 从把手原点附近开始拖缩放时的拒绝阈值（占轴长比例）。
pub const SCALE_GRAB_GUARD: f32 = 0.05;

/// 三种把手模式。只用来决定「哪些部件在场」，不是渲染状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoMode {
    Translate,
    Rotate,
    Scale,
}

/// 把手样式：**没有默认值**，调用方逐字段构造（颜色是产品口味，不该由库替它定）。
#[derive(Clone, Copy, Debug)]
pub struct GizmoStyle {
    /// 三根轴的线色，按 X / Y / Z。
    pub axis_colors: [Color; 3],
    /// 三个平面块的线色，按 XY / YZ / XZ。
    pub plane_colors: [Color; 3],
    /// 三个环的线色，按 XY / YZ / XZ。
    pub ring_colors: [Color; 3],
    /// 屏幕环（绕视线）的线色。
    pub view_ring_color: Color,
    /// 中心块 / 中心球的线色。
    pub center_color: Color,
    /// 线宽（屏幕像素）。soft 端是 1 px DDA，这里靠「画几条平行线」变粗。
    pub width_px: f32,
}

/// 屏幕上 `size_px` 像素在 `origin` 处对应多少米（透视）。
///
/// `world_len = size_px * 2 * distance * tan(fov_y/2) / viewport_height`
///
/// 相机穿到把手中心（`distance ≈ 0`）、视口高度为 0、参数非有限时返回 `0.0`——
/// 调用方据此跳过本帧，而不是拿到 `NaN` 去算矩阵。
pub fn widget_world_len(
    size_px: f32,
    origin: Vec3,
    cam: &Camera,
    viewport_height: f32,
) -> f32 {
    if !size_px.is_finite() || !viewport_height.is_finite() || viewport_height <= 0.0 {
        return 0.0;
    }
    let distance = (origin - cam.eye()).length();
    if !distance.is_finite() || distance <= 0.0 {
        return 0.0;
    }
    let value =
        size_px * 2.0 * distance * (cam.perspective().fov_y_rad * 0.5).tan() / viewport_height;
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// 1 像素在 `origin` 处对应多少米。
pub fn world_per_pixel(origin: Vec3, cam: &Camera, viewport_height: f32) -> f32 {
    widget_world_len(1.0, origin, cam, viewport_height)
}

/// 把手朝向相机的视线方向（单位向量）：`normalize(origin - eye)`。
pub(crate) fn view_dir(origin: Vec3, cam: &Camera) -> Vec3 {
    (origin - cam.eye()).normalized_or_zero()
}

/// 按屏幕像素线宽画一条世界线段。
///
/// soft 的 `draw_line3` 只有 1 px DDA，所以「粗线」= 沿「垂直于线、垂直于视线」的方向
/// 摆几条平行线。`width_world <= 0` 时就是单线。
pub(crate) fn line(
    soft: &mut SoftRenderer,
    vp: &Mat4,
    from: Vec3,
    to: Vec3,
    color: Color,
    width_world: f32,
    view: Vec3,
) {
    let dir = (to - from).normalized_or_zero();
    let side = dir.cross(view).normalized_or_zero();
    let half = (width_world * 0.5).max(0.0);
    let layers: usize = if half > 0.0 { 3 } else { 1 };
    for k in 0..layers {
        let s = if layers == 1 {
            0.0
        } else {
            k as f32 / (layers as f32 - 1.0) - 0.5
        };
        let offset = side * (s * 2.0 * half);
        soft.draw_line3(from + offset, to + offset, &Mat4::IDENTITY, vp, color);
    }
}

/// 平面块的方框：中心在 `(u+v) * len * PLANE_AT`，边长 `len * PLANE_SIZE`。
///
/// 只画边框不填充——填充会让把手挡住后面的物体，而用户点的是边界区域。
pub(crate) fn square_frame(
    soft: &mut SoftRenderer,
    vp: &Mat4,
    origin: Vec3,
    u: Vec3,
    v: Vec3,
    len: f32,
    color: Color,
    width_world: f32,
    view: Vec3,
) {
    let center = origin + (u + v) * (len * PLANE_AT);
    let hu = u * (len * PLANE_SIZE * 0.5);
    let hv = v * (len * PLANE_SIZE * 0.5);
    let corners = [
        center - hu - hv,
        center + hu - hv,
        center + hu + hv,
        center - hu + hv,
    ];
    for k in 0..4 {
        line(
            soft,
            vp,
            corners[k],
            corners[(k + 1) % 4],
            color,
            width_world,
            view,
        );
    }
}

/// 一个立方体线框（12 条棱）。缩放把手的末端块与中心块用它。
pub(crate) fn cube_frame(
    soft: &mut SoftRenderer,
    vp: &Mat4,
    center: Vec3,
    half: f32,
    color: Color,
    width_world: f32,
    view: Vec3,
) {
    let mut corners = [Vec3::ZERO; 8];
    for (index, corner) in corners.iter_mut().enumerate() {
        let sx = if index & 1 != 0 { 1.0 } else { -1.0 };
        let sy = if index & 2 != 0 { 1.0 } else { -1.0 };
        let sz = if index & 4 != 0 { 1.0 } else { -1.0 };
        *corner = center + Vec3::new(sx * half, sy * half, sz * half);
    }
    // 位掩码差一位就连一条棱：12 条，不重复。
    for (index, from) in corners.iter().enumerate() {
        for bit in [1usize, 2, 4] {
            if index & bit == 0 {
                line(soft, vp, *from, corners[index | bit], color, width_world, view);
            }
        }
    }
}

/// 环上第 `index`（共 `segments`）个点：`origin + (u·cos + v·sin) · radius`。
pub(crate) fn ring_point(    origin: Vec3,
    u: Vec3,
    v: Vec3,
    radius: f32,
    index: usize,
    segments: usize,
) -> Vec3 {
    let step = core::f32::consts::TAU / segments as f32;
    let angle = step * index as f32;
    origin + (u * angle.cos() + v * angle.sin()) * radius
}

/// 射线与平面（过 `point`、法线 `normal`）求交。
///
/// 射线几乎与平面平行（`|dot(dir, n)| < 1e-4`）时返回 `None`——交点跑到无穷远，
/// 这一帧放弃而不是产出巨大数值。
pub(crate) fn intersect_plane(ray: Ray, point: Vec3, normal: Vec3) -> Option<Vec3> {
    let denom = ray.direction.dot(normal);
    if denom.abs() < 1.0e-4 {
        return None;
    }
    let t = (point - ray.origin).dot(normal) / denom;
    if !t.is_finite() || t < 0.0 {
        return None;
    }
    let hit = ray.at(t);
    if hit.is_finite() {
        Some(hit)
    } else {
        None
    }
}

/// 让平面法线**朝相机**：`dot(normal, ray_dir) > 0` 时取反。
pub(crate) fn facing(normal: Vec3, ray: Ray) -> Vec3 {
    if normal.dot(ray.direction) > 0.0 {
        -normal
    } else {
        normal
    }
}

/// 轴向拖动的稳定解：构造「包含轴、且尽量面向相机」的平面，与射线求交后投影到轴参数。
///
/// ```text
/// n = normalize(cross(axis, cross(axis, view))
/// p = ray ∩ plane(origin, n)
/// t = dot(p - origin, axis)
/// ```
///
/// 视线与轴完全平行时 `n` 退化为零，返回 `None`：调用方保持上一帧的值，**不除零**。
pub(crate) fn solve_axis(ray: Ray, origin: Vec3, axis: Vec3, view: Vec3) -> Option<f32> {
    let perp = axis.cross(view);
    let normal = axis.cross(perp).normalized_or_zero();
    if normal == Vec3::ZERO {
        return None;
    }
    let hit = intersect_plane(ray, origin, normal)?;
    let t = (hit - origin).dot(axis);
    if t.is_finite() {
        Some(t)
    } else {
        None
    }
}

/// `a → b` 绕 `axis` 的带符号夹角（右手定则，`|θ| ≤ π`）。
pub(crate) fn signed_angle(a: Vec3, b: Vec3, axis: Vec3) -> f32 {
    a.cross(b).dot(axis).atan2(a.dot(b))
}

/// 垂直于 `axis` 的一组基（用于画环）：尽量用世界 Y 当参考，退化时换 X。
pub(crate) fn ring_basis(axis: Vec3) -> (Vec3, Vec3) {
    let reference = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = reference.cross(axis).normalized_or_zero();
    let u = if u == Vec3::ZERO { Vec3::X } else { u };
    let v = axis.cross(u).normalized_or_zero();
    (u, v)
}

/// 一次拖动会话。
///
/// 语义：`update` **永远返回当前变换**（求解失败时返回上一次的值），
/// 所以调用方不需要处理 `Option`，也不会因为某一帧失败而丢掉整段拖动。
/// 起始值 + 累积量，从不在上一帧的结果上叠加（避免浮点漂移与「松手回弹」）。
pub struct Drag {
    part: Part,
    mode: GizmoMode,
    origin: Vec3,
    basis: [Vec3; 3],
    start: Transform,
    current: Transform,
    session: Session,
}

enum Session {
    /// 沿轴平移：参数 `t`（米）相对起点。
    TranslateAxis { axis: Vec3, t_start: f32 },
    /// 平面内平移：交点相对起点。
    TranslatePlane { normal: Vec3, start_point: Vec3 },
    /// 绕轴旋转：累积角度（跨 ±π 连续，不用绝对差值）。
    Rotate { axis: Vec3, last: Vec3, angle: f32 },
    /// 轴向缩放：`ratio = t / t_start`，只作用在 `mask` 为 1 的分量上。
    ScaleAxis { dir: Vec3, t_start: f32, mask: Vec3 },
    /// 等比缩放：视平面上到原点的距离比值。
    ScaleUniform { normal: Vec3, start_dist: f32 },
}

impl Drag {
    /// 开始一次拖动。几何非法（射线与轴平行、抓在把手原点附近、部件不属于该模式）时返回 `None`。
    ///
    /// `size_world` 是把手的世界长度（＝`widget_world_len(size_px, origin, cam, height)`），
    /// 用来判断「是不是抓在原点附近」以及缩放的拒绝阈值。
    pub fn begin(
        mode: GizmoMode,
        part: Part,
        ray: Ray,
        origin: Vec3,
        basis: [Vec3; 3],
        start: Transform,
        size_world: f32,
    ) -> Option<Self> {
        if !part.in_mode(mode) || !size_world.is_finite() || size_world <= 0.0 {
            return None;
        }
        let mut axes = [Vec3::ZERO; 3];
        for (slot, b) in axes.iter_mut().zip(basis) {
            let unit = b.normalized_or_zero();
            if unit == Vec3::ZERO {
                return None;
            }
            *slot = unit;
        }
        let view = (origin - ray.origin).normalized_or_zero();
        if view == Vec3::ZERO {
            return None;
        }
        let guard = size_world * SCALE_GRAB_GUARD;

        let session = match (mode, part) {
            (GizmoMode::Translate, Part::AxisX) => Session::TranslateAxis {
                axis: axes[0],
                t_start: solve_axis(ray, origin, axes[0], view)?,
            },
            (GizmoMode::Translate, Part::AxisY) => Session::TranslateAxis {
                axis: axes[1],
                t_start: solve_axis(ray, origin, axes[1], view)?,
            },
            (GizmoMode::Translate, Part::AxisZ) => Session::TranslateAxis {
                axis: axes[2],
                t_start: solve_axis(ray, origin, axes[2], view)?,
            },
            (GizmoMode::Translate, Part::PlaneXY) => {
                let normal = facing(axes[2], ray);
                Session::TranslatePlane {
                    normal,
                    start_point: intersect_plane(ray, origin, normal)?,
                }
            }
            (GizmoMode::Translate, Part::PlaneYZ) => {
                let normal = facing(axes[0], ray);
                Session::TranslatePlane {
                    normal,
                    start_point: intersect_plane(ray, origin, normal)?,
                }
            }
            (GizmoMode::Translate, Part::PlaneXZ) => {
                let normal = facing(axes[1], ray);
                Session::TranslatePlane {
                    normal,
                    start_point: intersect_plane(ray, origin, normal)?,
                }
            }
            (GizmoMode::Translate, Part::Center) => {
                let normal = facing(view, ray);
                Session::TranslatePlane {
                    normal,
                    start_point: intersect_plane(ray, origin, normal)?,
                }
            }
            (GizmoMode::Rotate, Part::RingXY) => rotate_session(ray, origin, axes[2])?,
            (GizmoMode::Rotate, Part::RingYZ) => rotate_session(ray, origin, axes[0])?,
            (GizmoMode::Rotate, Part::RingXZ) => rotate_session(ray, origin, axes[1])?,
            (GizmoMode::Rotate, Part::RingView) => rotate_session(ray, origin, view)?,
            (GizmoMode::Scale, Part::AxisX) => scale_axis_session(
                ray, origin, axes[0], Vec3::new(1.0, 0.0, 0.0), view, guard,
            )?,
            (GizmoMode::Scale, Part::AxisY) => scale_axis_session(
                ray, origin, axes[1], Vec3::new(0.0, 1.0, 0.0), view, guard,
            )?,
            (GizmoMode::Scale, Part::AxisZ) => scale_axis_session(
                ray, origin, axes[2], Vec3::new(0.0, 0.0, 1.0), view, guard,
            )?,
            (GizmoMode::Scale, Part::PlaneXY) => scale_axis_session(
                ray,
                origin,
                (axes[0] + axes[1]).normalized_or_zero(),
                Vec3::new(1.0, 1.0, 0.0),
                view,
                guard,
            )?,
            (GizmoMode::Scale, Part::PlaneYZ) => scale_axis_session(
                ray,
                origin,
                (axes[1] + axes[2]).normalized_or_zero(),
                Vec3::new(0.0, 1.0, 1.0),
                view,
                guard,
            )?,
            (GizmoMode::Scale, Part::PlaneXZ) => scale_axis_session(
                ray,
                origin,
                (axes[2] + axes[0]).normalized_or_zero(),
                Vec3::new(1.0, 0.0, 1.0),
                view,
                guard,
            )?,
            (GizmoMode::Scale, Part::Center) => {
                let normal = facing(view, ray);
                let point = intersect_plane(ray, origin, normal)?;
                let start_dist = (point - origin).length();
                if !(start_dist.is_finite()) || start_dist < guard {
                    return None;
                }
                Session::ScaleUniform {
                    normal,
                    start_dist,
                }
            }
            _ => return None,
        };

        Some(Self {
            part,
            mode,
            origin,
            basis: axes,
            start,
            current: start,
            session,
        })
    }

    /// 把射线解算成当前变换。求解失败（射线与平面平行、退化）时返回上一次的值。
    pub fn update(&mut self, ray: Ray) -> Transform {
        let view = (self.origin - ray.origin).normalized_or_zero();
        if view == Vec3::ZERO {
            return self.current;
        }
        let origin = self.origin;
        let start = self.start;
        let next = match &mut self.session {
            Session::TranslateAxis { axis, t_start } => {
                let Some(t) = solve_axis(ray, origin, *axis, view) else {
                    return self.current;
                };
                let mut transform = start;
                transform.translation = start.translation + *axis * (t - *t_start);
                transform
            }
            Session::TranslatePlane {
                normal,
                start_point,
            } => {
                let Some(point) = intersect_plane(ray, origin, *normal) else {
                    return self.current;
                };
                let mut transform = start;
                transform.translation = start.translation + (point - *start_point);
                transform
            }
            Session::Rotate { axis, last, angle } => {
                let Some(point) = intersect_plane(ray, origin, *axis) else {
                    return self.current;
                };
                let current = (point - origin).normalized_or_zero();
                if current == Vec3::ZERO {
                    return self.current;
                }
                let delta = signed_angle(*last, current, *axis);
                if delta.is_finite() {
                    *angle += delta;
                    *last = current;
                }
                let mut transform = start;
                transform.rotation = (Quat::from_axis_angle(*axis, *angle) * start.rotation).normalized();
                transform
            }
            Session::ScaleAxis {
                dir,
                t_start,
                mask,
            } => {
                let Some(t) = solve_axis(ray, origin, *dir, view) else {
                    return self.current;
                };
                let ratio = (t / *t_start).clamp(SCALE_MIN_RATIO, f32::MAX);
                if !ratio.is_finite() {
                    return self.current;
                }
                let mut transform = start;
                transform.scale = start.scale.mul_components(Vec3::new(
                    if mask.x > 0.0 { ratio } else { 1.0 },
                    if mask.y > 0.0 { ratio } else { 1.0 },
                    if mask.z > 0.0 { ratio } else { 1.0 },
                ));
                transform
            }
            Session::ScaleUniform {
                normal,
                start_dist,
            } => {
                let Some(point) = intersect_plane(ray, origin, *normal) else {
                    return self.current;
                };
                let ratio = ((point - origin).length() / *start_dist).clamp(SCALE_MIN_RATIO, f32::MAX);
                if !ratio.is_finite() {
                    return self.current;
                }
                let mut transform = start;
                transform.scale = Vec3::splat(start.scale.dot(Vec3::ONE) / 3.0) * ratio;
                transform
            }
        };
        self.current = next;
        next
    }

    /// 结束拖动，返回最后一次解算出的变换（不重新求解）。
    pub fn end(self) -> Transform {
        self.current
    }

    pub fn part(&self) -> Part {
        self.part
    }

    pub fn mode(&self) -> GizmoMode {
        self.mode
    }

    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    pub fn basis(&self) -> [Vec3; 3] {
        self.basis
    }
}

fn rotate_session(ray: Ray, origin: Vec3, axis: Vec3) -> Option<Session> {
    let point = intersect_plane(ray, origin, axis)?;
    let last = (point - origin).normalized_or_zero();
    if last == Vec3::ZERO {
        return None;
    }
    Some(Session::Rotate {
        axis,
        last,
        angle: 0.0,
    })
}

fn scale_axis_session(
    ray: Ray,
    origin: Vec3,
    dir: Vec3,
    mask: Vec3,
    view: Vec3,
    guard: f32,
) -> Option<Session> {
    if dir == Vec3::ZERO {
        return None;
    }
    let t_start = solve_axis(ray, origin, dir, view)?;
    // 从把手原点附近起拖：分母接近 0，会给出 1000 倍缩放。直接拒绝（提示「从外侧拖」）。
    if t_start.abs() < guard {
        return None;
    }
    Some(Session::ScaleAxis {
        dir,
        t_start,
        mask,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Perspective;
    use geom23_render::Camera;

    pub(crate) fn test_camera() -> Camera {
        Camera::from_look_at(
            Vec3::new(0.0, 0.0, 3.0),
            Vec3::ZERO,
            Vec3::Y,
            &Perspective::new(core::f32::consts::FRAC_PI_3, 16.0 / 9.0, 0.1, 100.0),
        )
    }

    pub(crate) fn world_axes() -> [Vec3; 3] {
        [Vec3::X, Vec3::Y, Vec3::Z]
    }

    #[test]
    fn world_len_shrinks_with_distance() {
        let cam = test_camera();
        let near = widget_world_len(100.0, Vec3::new(0.0, 0.0, 2.0), &cam, 720.0);
        let far = widget_world_len(100.0, Vec3::new(0.0, 0.0, -6.0), &cam, 720.0);
        assert!(near > 0.0 && far > 0.0);
        // 距离 1 m 对 9 m：世界尺寸应当约为 1:9（100 px 屏幕恒定）。
        let ratio = far / near;
        assert!((ratio - 9.0).abs() < 0.5, "ratio={ratio}");
        // 视口高度为 0 / 非有限输入不许出 NaN。
        assert_eq!(widget_world_len(100.0, Vec3::ZERO, &cam, 0.0), 0.0);
        assert_eq!(widget_world_len(f32::NAN, Vec3::ZERO, &cam, 720.0), 0.0);
    }

    #[test]
    fn drag_translate_moves_only_along_axis() {
        let cam = test_camera();
        let origin = Vec3::ZERO;
        let size = widget_world_len(100.0, origin, &cam, 720.0);
        assert!(size > 0.0);

        let grab = Ray::new(cam.eye(), (Vec3::X * (size * 0.2) - cam.eye()).normalized());
        let mut drag = Drag::begin(
            GizmoMode::Translate,
            Part::AxisX,
            grab,
            origin,
            world_axes(),
            Transform::IDENTITY,
            size,
        )
        .expect("抓在轴上的中点附近必须能开始");

        let moved = Ray::new(cam.eye(), (Vec3::X * (size * 0.35) - cam.eye()).normalized());
        let transform = drag.update(moved);

        assert!((transform.translation.x - size * 0.15).abs() < size * 0.02, "{:?}", transform.translation);
        assert_eq!(transform.translation.y, 0.0);
        assert_eq!(transform.translation.z, 0.0);
        assert_eq!(transform.rotation, Quat::IDENTITY);
        assert_eq!(transform.scale, Vec3::ONE);
        // 再拖回起点：起始值 + 增量，不该有累计漂移。
        let back = drag.update(grab);
        assert!(back.translation.length() < size * 0.02, "{:?}", back.translation);
        assert_eq!(drag.end().translation, back.translation);
    }

    #[test]
    fn rotate_and_scale_produce_a_transform_not_a_triple() {
        let cam = test_camera();
        let origin = Vec3::ZERO;
        let size = widget_world_len(100.0, origin, &cam, 720.0);

        // 绕 Z（XY 环）从 +X 拖到 +Y：应当是 +90°。
        let grab = Ray::new(cam.eye(), (Vec3::X * (size * 0.7) - cam.eye()).normalized());
        let mut rotate = Drag::begin(
            GizmoMode::Rotate,
            Part::RingXY,
            grab,
            origin,
            world_axes(),
            Transform::IDENTITY,
            size,
        )
        .expect("环上一点必须能开始旋转");
        let moved = Ray::new(cam.eye(), (Vec3::Y * (size * 0.7) - cam.eye()).normalized());
        let rotated: Transform = rotate.update(moved);
        assert_ne!(rotated.rotation, Quat::IDENTITY, "必须真的转了");
        assert_eq!(rotated.translation, Vec3::ZERO, "旋转不该动位置");
        assert_eq!(rotated.scale, Vec3::ONE, "旋转不该动缩放");
        let angle = rotated.rotation.angle().abs();
        assert!((angle - core::f32::consts::FRAC_PI_2).abs() < 0.05, "angle={angle}");
        let _: Transform = rotate.end();

        // 沿 X 缩放 0.5 → 0.75：比例 1.5，且只改 x。
        let grab = Ray::new(cam.eye(), (Vec3::X * (size * 0.5) - cam.eye()).normalized());
        let mut scale = Drag::begin(
            GizmoMode::Scale,
            Part::AxisX,
            grab,
            origin,
            world_axes(),
            Transform::IDENTITY,
            size,
        )
        .expect("从把手外侧开始缩放");
        let moved = Ray::new(cam.eye(), (Vec3::X * (size * 0.75) - cam.eye()).normalized());
        let scaled: Transform = scale.update(moved);
        assert!((scaled.scale.x - 1.5).abs() < 0.05, "{:?}", scaled.scale);
        assert_eq!(scaled.scale.y, 1.0);
        assert_eq!(scaled.scale.z, 1.0);
        assert_eq!(scaled.translation, Vec3::ZERO);
        assert_eq!(scaled.rotation, Quat::IDENTITY);
    }

    #[test]
    fn scale_refuses_to_start_on_the_origin() {
        let cam = test_camera();
        let origin = Vec3::ZERO;
        let size = widget_world_len(100.0, origin, &cam, 720.0);
        let at_origin = Ray::new(cam.eye(), (Vec3::X * (size * 0.001) - cam.eye()).normalized());
        assert!(
            Drag::begin(
                GizmoMode::Scale,
                Part::AxisX,
                at_origin,
                origin,
                world_axes(),
                Transform::IDENTITY,
                size,
            )
            .is_none(),
            "抓在原点附近会给出天文比例，必须拒绝"
        );
    }

    #[test]
    fn scale_clamps_at_the_minimum_ratio() {
        let cam = test_camera();
        let origin = Vec3::ZERO;
        let size = widget_world_len(100.0, origin, &cam, 720.0);
        let grab = Ray::new(cam.eye(), (Vec3::X * (size * 0.5) - cam.eye()).normalized());
        let mut drag = Drag::begin(
            GizmoMode::Scale,
            Part::AxisX,
            grab,
            origin,
            world_axes(),
            Transform::IDENTITY,
            size,
        )
        .expect("可以开始");
        // 拖过原点（负参数）：比例钳在 SCALE_MIN_RATIO，不许变负。
        let past = Ray::new(cam.eye(), (Vec3::X * (-size * 0.3) - cam.eye()).normalized());
        let transform = drag.update(past);
        assert!(transform.scale.x >= SCALE_MIN_RATIO, "{:?}", transform.scale);
        assert!(transform.scale.x > 0.0);
    }
}