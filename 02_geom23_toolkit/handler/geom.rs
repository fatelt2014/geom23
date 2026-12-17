// USD 符合性待核：未过契约 §21 三闸
//! 是什么：把手层的两个几何原语（世界空间线段 [`Seg`]、世界空间三角形 [`Tri`]）与烘焙器 [`bake`]。
//! 参数和返回：`bake(segs, tris, camera, viewport_height)` → 每种颜色一份 [`Overlay`]（`Mesh` + 底色）。
//! 一般用法：把手模块只产 [`Seg`] / [`Tri`]，最后统一 `bake` 成网格；转换只有这一处。
//! 用在案例：所有案例的 3D 视口（`demo_render` 的视口按 [`Overlay`] 上屏）。
//! 公式：线段 → 屏幕恒定像素宽的四边形，半宽 `w = 0.5 · width_px · world_per_pixel(|mid − eye|, fov_y, H)`，
//!       侧向量 `r = normalize(dir × view)`，四个角 `a ± r`、`b ± r`。
//! 符号：`dir = normalize(b − a)` 线段方向；`view = normalize(mid − eye)` 视线；`H` 视口像素高。
//! 核心思想：Blender 的把手线宽是**像素**口径，世界空间线段必须按到眼睛的距离换成世界半宽，
//! 否则拉远就细成一条、凑近就糊满屏。转角（圆环、锥）一律用折线，段数由调用方给。
//! 边界：不做裁剪（`w <= 0` 的点由光栅器丢弃）；不做遮挡排序（深度测试交给软光栅）；
//! 不在这里判「导出终图要不要画」——那是 [`crate::Handler`] 的事。

use geom23_core::math::{Color, Vec2, Vec3};
use geom23_3d::camera::nav::world_per_pixel;
use geom23_3d::geom::{Mesh, Vertex3D};
use geom23_render::Camera;

use crate::style;
use crate::theme;

/// 一条世界空间线段。
///
/// `width_px` 是**屏幕像素**，烘焙时才按距离换成世界半宽（见文件头公式）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: Vec3,
    pub b: Vec3,
    pub color: Color,
    pub width_px: f32,
}

impl Seg {
    /// 把手线：宽 `GIZMO_AXIS_LINE_WIDTH`（2 px）。
    pub const fn new(a: Vec3, b: Vec3, color: Color) -> Self {
        Self { a, b, color, width_px: theme::LINE_WIDTH_PX }
    }

    /// 细线：编辑模式的边、灯光的虚线（1 px）。
    pub const fn thin(a: Vec3, b: Vec3, color: Color) -> Self {
        Self { a, b, color, width_px: theme::EDGE_WIDTH_PX }
    }

    /// 显式给像素宽（高亮时用 `LINE_WIDTH_PX + LINE_WIDTH_HOT_ADD_PX`）。
    pub const fn with_width(a: Vec3, b: Vec3, color: Color, width_px: f32) -> Self {
        Self { a, b, color, width_px }
    }

    /// 中点（换算世界半宽时用）。
    pub fn mid(&self) -> Vec3 {
        (self.a + self.b) * 0.5
    }
}

/// 一个世界空间三角形（面填充、圆盘、顶点小方块都用它）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tri {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
    pub color: Color,
}

impl Tri {
    pub const fn new(a: Vec3, b: Vec3, c: Vec3, color: Color) -> Self {
        Self { a, b, c, color }
    }

    /// 逆时针换一个起点：绕序不变，只为了让「正反两遍」写起来短。
    pub const fn reversed(self) -> Self {
        Self { a: self.a, b: self.c, c: self.b, color: self.color }
    }

    /// 面法线（退化三角形返回 `+Z`）。
    pub fn normal(&self) -> Vec3 {
        (self.b - self.a).cross(self.c - self.a).try_normalized().unwrap_or(Vec3::Z)
    }
}

/// 一份可上屏的把手几何：一种颜色一份网格。
///
/// 为什么按颜色分：软光栅的 `draw_mesh_unlit` 与 GPU 的 base color 都是**每份网格一个底色**，
/// 顶点色通路在 GPU 侧还没开（见 `09_问题清单` 的「GPU 无 unlit 顶点色通路」条）。
#[derive(Clone, Debug)]
pub struct Overlay {
    /// 已烘焙成世界空间的三角形网格。
    pub mesh: Mesh,
    /// 这一份网格的底色（Blender 主题色）。
    pub base: Color,
}

impl Overlay {
    /// 三角形数（HUD 与测试用）。
    pub fn triangles(&self) -> usize {
        self.mesh.indices().len() / 3
    }
}

/// 累积器：按颜色把三角形塞进若干份网格。
#[derive(Default)]
struct Acc {
    /// 按首次出现顺序排列的（颜色, 顶点, 索引）。
    parts: Vec<(Color, Vec<Vertex3D>, Vec<u32>)>,
}

impl Acc {
    fn part(&mut self, color: Color) -> &mut (Color, Vec<Vertex3D>, Vec<u32>) {
        if let Some(i) = self.parts.iter().position(|p| p.0 == color) {
            return &mut self.parts[i];
        }
        self.parts.push((color, Vec::new(), Vec::new()));
        let last = self.parts.len() - 1;
        &mut self.parts[last]
    }

    /// 加一片三角形。法线用面法线（把手不吃光照，法线只为满足顶点格式）。
    fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, color: Color) {
        let n = (b - a).cross(c - a).try_normalized().unwrap_or(Vec3::Z);
        let part = self.part(color);
        let base = part.1.len() as u32;
        for p in [a, b, c] {
            part.1.push(Vertex3D::new(p, n, Vec2::new(0.0, 0.0), Vec3::X));
        }
        part.2.extend_from_slice(&[base, base + 1, base + 2]);
    }

    fn into_overlays(self) -> Vec<Overlay> {
        self.parts
            .into_iter()
            .filter(|p| !p.2.is_empty())
            .map(|(color, verts, idx)| Overlay { mesh: Mesh::from_triangles(verts, idx), base: color })
            .collect()
    }
}

/// 把线段与三角形烘焙成「每种颜色一份」的网格。
///
/// 线段的四角按文件头公式算；正反两遍都写，这样不论调用方开的是「背面剔除」还是「不剔除」，
/// 把手都看得见（把手是标注，不该因为绕序消失）。
pub fn bake(segs: &[Seg], tris: &[Tri], camera: &Camera, viewport_height: f32) -> Vec<Overlay> {
    let mut acc = Acc::default();
    let eye = camera.eye();
    let fov_y = camera.perspective().fov_y_rad;

    for t in tris {
        acc.tri(t.a, t.b, t.c, t.color);
        let r = t.reversed();
        acc.tri(r.a, r.b, r.c, r.color);
    }

    for s in segs {
        if !(s.width_px.is_finite() && s.width_px > 0.0) {
            continue;
        }
        let Some(dir) = (s.b - s.a).try_normalized() else {
            continue;
        };
        let mid = s.mid();
        let Some(view) = (mid - eye).try_normalized() else {
            continue;
        };
        let half = 0.5 * s.width_px * world_per_pixel((mid - eye).length(), fov_y, viewport_height);
        if !(half.is_finite() && half > 0.0) {
            continue;
        }
        // 侧向量：线段方向与视线叉乘。两者近乎共线（正对眼睛的线）时退到「相机的上方向」。
        let side = dir.cross(view).try_normalized().unwrap_or(Vec3::Y) * half;

        let p0 = s.a - side;
        let p1 = s.a + side;
        let p2 = s.b + side;
        let p3 = s.b - side;
        acc.tri(p0, p1, p2, s.color);
        acc.tri(p0, p2, p3, s.color);
        acc.tri(p2, p1, p0, s.color);
        acc.tri(p3, p2, p0, s.color);
    }

    acc.into_overlays()
}

// ───────────────────────── 折线 / 圆环 / 圆盘 / 盒子 ─────────────────────────

/// 绕 `axis` 的整圈折线（`segs` 段），半径 `radius`。
pub fn ring(center: Vec3, axis: Vec3, radius: f32, segs: usize, color: Color) -> Vec<Seg> {
    dashed_ring(center, axis, radius, segs, color, 1, 0)
}

/// 甜圈式虚线环：每 `on + off` 段里画 `on` 段（`off = 0` 即实线）。
pub fn dashed_ring(
    center: Vec3,
    axis: Vec3,
    radius: f32,
    segs: usize,
    color: Color,
    on: usize,
    off: usize,
) -> Vec<Seg> {
    let segs = segs.max(3);
    let (u, v) = basis(axis);
    let step = on + off;
    let mut out = Vec::with_capacity(segs);
    for i in 0..segs {
        if step > 0 && off > 0 && i % step >= on {
            continue;
        }
        let t0 = i as f32 / segs as f32 * std::f32::consts::TAU;
        let t1 = (i + 1) as f32 / segs as f32 * std::f32::consts::TAU;
        let p = |t: f32| center + (u * t.cos() + v * t.sin()) * radius;
        out.push(Seg::new(p(t0), p(t1), color));
    }
    out
}

/// 圆弧折线（`from`→`to`，弧度），`segs` 段。
pub fn arc(
    center: Vec3,
    axis: Vec3,
    radius: f32,
    from: f32,
    to: f32,
    segs: usize,
    color: Color,
) -> Vec<Seg> {
    let segs = segs.max(1);
    let (u, v) = basis(axis);
    let mut out = Vec::with_capacity(segs);
    for i in 0..segs {
        let t0 = from + (to - from) * i as f32 / segs as f32;
        let t1 = from + (to - from) * (i + 1) as f32 / segs as f32;
        let p = |t: f32| center + (u * t.cos() + v * t.sin()) * radius;
        out.push(Seg::new(p(t0), p(t1), color));
    }
    out
}

/// 圆盘（扇形三角），用于面填充与旋转把手的「扇区」。
pub fn disc(center: Vec3, axis: Vec3, radius: f32, segs: usize, color: Color) -> Vec<Tri> {
    let segs = segs.max(3);
    let (u, v) = basis(axis);
    let mut out = Vec::with_capacity(segs);
    for i in 0..segs {
        let t0 = i as f32 / segs as f32 * std::f32::consts::TAU;
        let t1 = (i + 1) as f32 / segs as f32 * std::f32::consts::TAU;
        let p = |t: f32| center + (u * t.cos() + v * t.sin()) * radius;
        out.push(Tri::new(center, p(t0), p(t1), color));
    }
    out
}

/// 正方形（给定两条边的方向与半长），返回 2 个三角形。
pub fn quad(center: Vec3, ex: Vec3, ey: Vec3, color: Color) -> Vec<Tri> {
    let a = center - ex - ey;
    let b = center + ex - ey;
    let c = center + ex + ey;
    let d = center - ex + ey;
    vec![Tri::new(a, b, c, color), Tri::new(a, c, d, color)]
}

/// 长方体的 12 条棱（缩放把手头部的小方块、物体包围盒）。
///
/// 这是**不带外扩**的原始尺寸版本（缩放手柄那个小方块就用它，外扩会把它撑变形）。
/// AABB 线框（物体 / 选中盒）请用 [`aabb_edges`]。
pub fn box_edges(center: Vec3, half: Vec3, color: Color) -> Vec<Seg> {
    let mut out = Vec::with_capacity(12);
    let s = [
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, -1.0),
        Vec3::new(-1.0, 1.0, -1.0),
        Vec3::new(-1.0, -1.0, 1.0),
        Vec3::new(1.0, -1.0, 1.0),
        Vec3::new(1.0, 1.0, 1.0),
        Vec3::new(-1.0, 1.0, 1.0),
    ];
    let p = |i: usize| center + Vec3::new(s[i].x * half.x, s[i].y * half.y, s[i].z * half.z);
    for (i, j) in [
        (0, 1), (1, 2), (2, 3), (3, 0), // 底面
        (4, 5), (5, 6), (6, 7), (7, 4), // 顶面
        (0, 4), (1, 5), (2, 6), (3, 7), // 立柱
    ] {
        out.push(Seg::thin(p(i), p(j), color));
    }
    out
}

/// **AABB 线框**的标准画法：`half` 自动按 [`crate::theme::AABB_MARGIN_PX`] 往外撑。
///
/// 这是**所有方框通用**的口径（物体包围盒、选中盒都走这里），不是把手专有：
/// `px` = 屏幕上 1 px 对应的世界长度，所以外扩量屏幕恒定；`AABB_MARGIN_PX = 0` 时就是原始尺寸。
pub fn aabb_edges(center: Vec3, half: Vec3, px: f32, color: Color) -> Vec<Seg> {
    box_edges(center, aabb_half(half, px), color)
}

/// AABB 的外扩口径（**画出来和点得中必须是同一个盒子**，所以只有这一处换算）。
///
/// `half` = 物体包围盒半边，`px` = 屏幕上 1 px 的世界长度。
pub fn aabb_half(half: Vec3, px: f32) -> Vec3 {
    half + Vec3::splat(crate::theme::AABB_MARGIN_PX.max(0.0) * px)
}

/// 正对观察方向的平面基（`u × w = view`）：给「朝向相机的小方块 / 原点圆点」用。
pub fn facing_basis(view: Vec3) -> (Vec3, Vec3) {
    let n = view.try_normalized().unwrap_or(Vec3::Z);
    let seed = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let u = n.cross(seed).try_normalized().unwrap_or(Vec3::X);
    let w = u.cross(n).try_normalized().unwrap_or(Vec3::Y);
    (u, w)
}

/// 朝相机的一个小方块（屏幕恒定大小）：Blender 的**原点圆点**就是这种东西，
/// 8 px 以下看着就是圆的。`half` 是半边长（世界长度），`view` = 眼睛 - 中心。
pub fn facing_dot(center: Vec3, view: Vec3, half: f32, color: Color) -> Vec<Tri> {
    if !(half.is_finite() && half > 0.0) {
        return Vec::new();
    }
    let (u, w) = facing_basis(view);
    quad(center, u * half, w * half, color)
}
/// 圆锥侧面（`base` 是底面圆心，`dir` 指向尖端，`len` 锥高，`radius` 底面半径）。
///
/// 只出折线（母线 + 底圈）与可选填充：Blender 的箭头头部是实心锥，填充走 [`disc`] 再抬一点点。
pub fn cone(base: Vec3, dir: Vec3, len: f32, radius: f32, segs: usize, color: Color) -> Vec<Seg> {
    let axis = dir.try_normalized().unwrap_or(Vec3::Z);
    let tip = base + axis * len;
    let mut out = dashed_ring(base, axis, radius, segs, color, 1, 0);
    let (u, v) = basis(axis);
    let segs = segs.max(3);
    for i in 0..segs.min(4) {
        let t = i as f32 / segs.min(4) as f32 * std::f32::consts::TAU;
        out.push(Seg::new(base + (u * t.cos() + v * t.sin()) * radius, tip, color));
    }
    out
}

// ───────────────────────── 体积件（实心管 / 实心锥）─────────────────────────

/// 体积件的一档明暗（**连续**）。
///
/// 把手层是 `draw_mesh_unlit`（不吃光照），三维感只能靠**面法线着色**：按 `n·L`
/// 连续压暗，棱数给够（`style::ARROW_SIDES` = 12）时就看着是圆的。
/// 以前分四档——在 4 px 宽的杆上会变成一条条色带，比线条还脏。
///
/// 光向 [`style::VOLUME_LIGHT`]、暗面底线 [`style::VOLUME_AMBIENT`] 都住在 `style.rs`。
///
/// 代价：每份面颜色都不一样，`bake` 按颜色分组，一件箭头会分出最多 `sides` 份 overlay。
/// 都是几十个三角形的小网格，糊住一个把手不心疼。
fn facet_color(color: Color, normal: Vec3) -> Color {
    let l = style::VOLUME_LIGHT
        .try_normalized()
        .zip(normal.try_normalized())
        .map(|(l, n)| n.dot(l))
        .unwrap_or(1.0);
    let bright = style::VOLUME_AMBIENT + (1.0 - style::VOLUME_AMBIENT) * (l * 0.5 + 0.5);
    let dark = ((1.0 - bright) * 255.0).round().clamp(0.0, 255.0) as u8;
    color.lerp(Color::rgb(0, 0, 0), dark)
}

/// 实心管（圆柱侧面）：`a → b`，半径 `radius`，`sides` 条边。
///
/// 两端不封盖：杆的一端插在物体中心、另一端被锥头盖住，端面永远看不见，
/// 封了只是白花三角形。
pub fn tube(a: Vec3, b: Vec3, radius: f32, sides: usize, color: Color) -> Vec<Tri> {
    let Some(axis) = (b - a).try_normalized() else {
        return Vec::new();
    };
    if !(radius.is_finite() && radius > 0.0) {
        return Vec::new();
    }
    let sides = sides.max(3);
    let (u, v) = basis(axis);
    let mut out = Vec::with_capacity(sides * 2);
    for i in 0..sides {
        let t0 = i as f32 / sides as f32 * std::f32::consts::TAU;
        let t1 = (i + 1) as f32 / sides as f32 * std::f32::consts::TAU;
        let d0 = u * t0.cos() + v * t0.sin();
        let d1 = u * t1.cos() + v * t1.sin();
        let p0 = a + d0 * radius;
        let p1 = a + d1 * radius;
        let q0 = b + d0 * radius;
        let q1 = b + d1 * radius;
        // 面法线取两邻径向量的和：足够定档，不必真做叉乘。
        let c = facet_color(color, d0 + d1);
        out.push(Tri::new(p0, p1, q1, c));
        out.push(Tri::new(p0, q1, q0, c));
    }
    out
}

/// 实心锥（圆锥侧面 + 底盖）：底面圆心 `base`、指向 `dir`、高 `len`、底半径 `radius`。
///
/// 与 [`cone`] 的区别：`cone` 出的是折线（母线与底圈，线宽口径），本函数出**面**。
/// 箭头要「有体积、点得中」，用这一份。
pub fn cone_solid(
    base: Vec3,
    dir: Vec3,
    len: f32,
    radius: f32,
    sides: usize,
    color: Color,
) -> Vec<Tri> {
    let axis = dir.try_normalized().unwrap_or(Vec3::Z);
    if !(len.is_finite() && len > 0.0) || !(radius.is_finite() && radius > 0.0) {
        return Vec::new();
    }
    let tip = base + axis * len;
    let (u, v) = basis(axis);
    let sides = sides.max(3);
    let mut out = Vec::with_capacity(sides * 2);
    let cap = facet_color(color, -axis);
    for i in 0..sides {
        let t0 = i as f32 / sides as f32 * std::f32::consts::TAU;
        let t1 = (i + 1) as f32 / sides as f32 * std::f32::consts::TAU;
        let d0 = u * t0.cos() + v * t0.sin();
        let d1 = u * t1.cos() + v * t1.sin();
        let p0 = base + d0 * radius;
        let p1 = base + d1 * radius;
        // 锥面法线：径向分量与轴向分量按「高 : 半径」合成，侧着的锥面才不会被算成正面。
        let n = (d0 + d1) * len + axis * radius;
        out.push(Tri::new(p0, p1, tip, facet_color(color, n)));
        out.push(Tri::new(base, p1, p0, cap));
    }
    out
}

/// 与 `axis` 正交的一对单位向量（保证右手系）。
pub fn basis(axis: Vec3) -> (Vec3, Vec3) {
    let n = axis.try_normalized().unwrap_or(Vec3::Z);
    // 选一个与 n 夹角最大的世界轴当种子，避免叉乘退化。
    let seed = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let u = n.cross(seed).try_normalized().unwrap_or(Vec3::X);
    let v = n.cross(u).try_normalized().unwrap_or(Vec3::Y);
    (u, v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Perspective;

    fn cam() -> Camera {
        let p = Perspective::new(std::f32::consts::FRAC_PI_4, 1.5, 0.1, 100.0);
        Camera::from_look_at(Vec3::new(0.0, -8.0, 0.0), Vec3::ZERO, Vec3::Z, &p)
    }

    /// 一条线烘出来应当只有一份网格、四个三角形（正反两遍 × 两片）。
    #[test]
    fn one_segment_bakes_into_one_overlay_with_two_quads() {
        let segs = [Seg::new(Vec3::ZERO, Vec3::X, theme::AXIS_X)];
        let overlays = bake(&segs, &[], &cam(), 600.0);
        assert_eq!(overlays.len(), 1, "同色线段应合并成一份网格");
        assert_eq!(overlays[0].triangles(), 4, "两片 × 正反两遍");
    }

    /// 颜色不同就分份，顺序按首次出现。
    #[test]
    fn overlays_split_by_color_in_first_seen_order() {
        let segs = [
            Seg::new(Vec3::ZERO, Vec3::X, theme::AXIS_X),
            Seg::new(Vec3::ZERO, Vec3::Y, theme::AXIS_Y),
            Seg::new(Vec3::Y, Vec3::Z, theme::AXIS_X),
        ];
        let overlays = bake(&segs, &[], &cam(), 600.0);
        assert_eq!(overlays.len(), 2);
        assert_eq!(overlays[0].base, theme::AXIS_X);
        assert_eq!(overlays[1].base, theme::AXIS_Y);
    }

    /// 像素宽必须随距离走：离得越远，世界半宽越大（同一条线在世界里更粗）。
    #[test]
    fn world_half_width_grows_with_distance() {
        let near = Seg::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), theme::AXIS_X);
        let far = Seg::new(Vec3::new(0.0, 0.0, -12.0), Vec3::new(1.0, 0.0, -12.0), theme::AXIS_X);
        let a = bake(&[near], &[], &cam(), 600.0);
        let b = bake(&[far], &[], &cam(), 600.0);
        let span = |o: &[Overlay]| {
            let v = o[0].mesh.vertices();
            let ymin = v.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
            let ymax = v.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
            ymax - ymin
        };
        assert!(span(&b) > span(&a) * 1.5, "远处的同宽线在世界空间应更粗");
    }

    /// 零长度线段、零视口高度都不能产出垃圾三角形。
    #[test]
    fn degenerate_segments_are_dropped() {
        let segs = [Seg::new(Vec3::ZERO, Vec3::ZERO, theme::AXIS_X)];
        assert!(bake(&segs, &[], &cam(), 600.0).is_empty());
        let ok = [Seg::new(Vec3::ZERO, Vec3::X, theme::AXIS_X)];
        assert!(bake(&ok, &[], &cam(), 0.0).is_empty());
    }

    /// 圆环段数、虚实环的跳过规则。
    #[test]
    fn rings_respect_segment_count_and_dashes() {
        let solid = ring(Vec3::ZERO, Vec3::Z, 1.0, 24, theme::AXIS_X);
        assert_eq!(solid.len(), 24);
        let dashed = dashed_ring(Vec3::ZERO, Vec3::Z, 1.0, 24, theme::AXIS_X, 1, 1);
        assert_eq!(dashed.len(), 12);
    }
}
