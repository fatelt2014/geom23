// USD 符合性待核：未过契约 §21 三闸
//! 是什么：把手的屏幕空间拾取（鼠标靠近哪根轴就选哪根）。
//! 参数和返回：`pick(&TransformHandles, camera, viewport_px, cursor_px)` → `Option<Axis>`。
//! 一般用法：鼠标移动时调一次刷新 `hot`；按下时用同一个结果开始拖。
//! 用在案例：`demo_editmod` 的视口交互。
//! 公式：屏幕距离 `d = min_i dist(cursor, seg_i(屏幕投影))`，判据 `d <= 5 px`。
//! 符号：`seg_i` = 该轴折线的第 i 段（移动/缩放取主轴段，旋转取 64 段圆环）。
//! 核心思想：把手永远是 2 px 的细线，靠「几何相交」拾取几乎点不中，
//! 所以按 Blender 的做法给一个 5 px 的容差（`ARROW_SELECT_THRESHOLD_PX = 5`），且在**屏幕空间**比距离。
//! 边界：不做遮挡剔除（Blender 的把手本来就不吃深度）；不处理轴之间的优先级（同距取先枚举的 X/Y/Z）。

use geom23_core::math::{Vec2, Vec3};
use geom23_render::Camera;

use crate::geom::ring;
use crate::transform::{Axis, Mode, TransformHandles};

/// 拾取容差（像素）。
///
/// 来源：`arrow3d_gizmo.cc` 第 59 行 `ARROW_SELECT_THRESHOLD_PX (5)`，原本配 2 px 细杆。
/// 现在这个值住在 `style.rs`（[`crate::style::PICK_RADIUS_PX`]），这里只做转出口：
/// 改容差请去 `style.rs`，别在两处各写一个。
pub use crate::style::PICK_RADIUS_PX;

/// 屏幕坐标：`0..w`、`0..h`，左上原点、`y` 向下（与 `ScreenVertex` 同向）。
pub fn world_to_screen(camera: &Camera, p: Vec3, viewport_px: (u32, u32)) -> Option<Vec2> {
    let ndc = camera.world_to_ndc(p)?;
    if !(ndc.x.is_finite() && ndc.y.is_finite()) {
        return None;
    }
    let w = viewport_px.0 as f32;
    let h = viewport_px.1 as f32;
    Some(Vec2::new((ndc.x * 0.5 + 0.5) * w, (0.5 - ndc.y * 0.5) * h))
}

/// 点到线段距离（屏幕空间）。
fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    if len2 <= f32::EPSILON {
        return (p - a).length();
    }
    let t = (((p - a).x * ab.x + (p - a).y * ab.y) / len2).clamp(0.0, 1.0);
    let q = a + ab * t;
    (p - q).length()
}

/// 该轴在屏幕上的折线（世界空间点列）。
fn axis_polyline(h: &TransformHandles, axis: Axis) -> Vec<Vec3> {
    let d = axis.dir();
    match h.mode {
        // 箭头的杆长可以跟 `size` 不同（`with_shaft`），拾取跟着**画出来的长度**走，
        // 否则「看得见的那截杆」点不中、看不见的地方反而能点中。锥也算进去（`arrow_tip`）。
        Mode::Move => vec![h.origin, h.origin + d * h.arrow_tip()],
        Mode::Scale => vec![h.origin, h.origin + d * h.size],
        Mode::Rotate => {
            let mut pts = Vec::with_capacity(65);
            for s in ring(h.origin, d, h.size, 64, axis.color()) {
                pts.push(s.a);
            }
            pts.push(pts[0]);
            pts
        }
    }
}

/// 拾取：返回容差内最近的轴。
pub fn pick(
    h: &TransformHandles,
    camera: &Camera,
    viewport_px: (u32, u32),
    cursor_px: Vec2,
) -> Option<Axis> {
    if !(h.size.is_finite() && h.size > 0.0) || viewport_px.0 == 0 || viewport_px.1 == 0 {
        return None;
    }
    let mut best: Option<(Axis, f32)> = None;
    for axis in Axis::XYZ {
        let pts = axis_polyline(h, axis);
        let screen: Vec<Vec2> = pts
            .iter()
            .filter_map(|p| world_to_screen(camera, *p, viewport_px))
            .collect();
        if screen.len() < 2 {
            continue;
        }
        let mut d = f32::MAX;
        for w in screen.windows(2) {
            d = d.min(dist_to_segment(cursor_px, w[0], w[1]));
        }
        if d <= PICK_RADIUS_PX && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((axis, d));
        }
    }
    best.map(|(a, _)| a)
}

/// 光标离 **AABB 的 12 条棱**有多远（屏幕像素）：盒子本身也是一个能碰的目标。
///
/// 判据与画面用同一份外扩（[`crate::geom::aabb_half`]）——画出来的盒子歪 1 px，手感就歪 1 px。
/// 返回 `f32::MAX` = 这个盒子一个角都投影不出来（在眼睛后面）。
pub fn dist_to_aabb_px(
    center: Vec3,
    half: Vec3,
    px: f32,
    camera: &Camera,
    viewport_px: (u32, u32),
    cursor_px: Vec2,
) -> f32 {
    if viewport_px.0 == 0 || viewport_px.1 == 0 {
        return f32::MAX;
    }
    let mut best = f32::MAX;
    for s in crate::geom::box_edges(center, crate::geom::aabb_half(half, px), crate::theme::SELECT) {
        let (Some(a), Some(b)) = (
            world_to_screen(camera, s.a, viewport_px),
            world_to_screen(camera, s.b, viewport_px),
        ) else {
            continue;
        };
        best = best.min(dist_to_segment(cursor_px, a, b));
    }
    best
}

/// 光标是否压在 AABB 棱上（`PICK_RADIUS_PX` 容差内）：悬停 / 点击盒子都有反馈。
pub fn on_aabb(
    center: Vec3,
    half: Vec3,
    px: f32,
    camera: &Camera,
    viewport_px: (u32, u32),
    cursor_px: Vec2,
) -> bool {
    dist_to_aabb_px(center, half, px, camera, viewport_px, cursor_px) <= PICK_RADIUS_PX
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::Mode;
    use geom23_core::math::Perspective;

    fn cam() -> Camera {
        let p = Perspective::new(std::f32::consts::FRAC_PI_4, 1.0, 0.1, 100.0);
        Camera::from_look_at(Vec3::new(0.0, -8.0, 0.0), Vec3::ZERO, Vec3::Z, &p)
    }

    /// 光标压在 X 轴中点 → 拾到 X。
    #[test]
    fn cursor_on_axis_picks_that_axis() {
        let h = TransformHandles::new(Mode::Move, Vec3::ZERO, 1.0);
        let vp = (800, 600);
        let mid = h.origin + Vec3::X * 0.5;
        let c = world_to_screen(&cam(), mid, vp).unwrap();
        assert_eq!(pick(&h, &cam(), vp, c), Some(Axis::X));
    }

    /// 光标离把手很远 → 拾不到。
    #[test]
    fn cursor_far_away_picks_nothing() {
        let h = TransformHandles::new(Mode::Move, Vec3::ZERO, 1.0);
        let vp = (800, 600);
        assert_eq!(pick(&h, &cam(), vp, Vec2::new(5.0, 5.0)), None);
    }

    /// **AABB 的棱也是能碰的目标**：棱上算碰到，盒子里头不算（那是物体本体）。
    #[test]
    fn the_aabb_edges_are_a_hit_target() {
        let half = Vec3::splat(0.5);
        let px = 0.001; // 外扩 12 px ⇒ 12·px 世界，够小
        let cam = cam();
        let vp = (800, 600);
        // 取一条棱上的中点（沿 Y 走到顶的那条柱子）。
        let on_edge = Vec3::new(
            crate::geom::aabb_half(half, px).x,
            crate::geom::aabb_half(half, px).y,
            0.0,
        );
        let c = world_to_screen(&cam, on_edge, vp).unwrap();
        assert!(on_aabb(Vec3::ZERO, half, px, &cam, vp, c), "棱上应算碰到");
        // 原点（盒子正中）在屏幕上离任何一条棱都很远。
        let mid = world_to_screen(&cam, Vec3::ZERO, vp).unwrap();
        assert!(!on_aabb(Vec3::ZERO, half, px, &cam, vp, mid), "中间不该算碰到");
    }
}
