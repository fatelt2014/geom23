// USD 符合性待核：未过契约 §21 三闸
//! 是什么：编辑模式下点 / 线 / 面元素的把手与选中态（含活动元素的外扩高亮）。
//! 参数和返回：`EditElements { verts, edges, faces }` + `.build(camera, viewport_height)` → `(Vec<Seg>, Vec<Tri>)`。
//! 一般用法：编辑模式每帧把当前选择状态装进 `EditElements` 再 `build`。
//! 用在案例：`demo_editmod` 的编辑模式（点 / 边 / 面三种选择模式共用这一份）。
//! 公式：顶点方块边长 `px = vertex_size(3) · world_per_pixel(|p − eye|, fov_y, H)`，方块朝向相机
//!       （用视线的正交基铺四个角）；活动元素再套一层 `1.9×` 的 `editmesh_active` 半透明外扩；
//!       边 = `edge_width(1) px` 的线段；面 = 四边形两片三角，颜色按选中态取 `face / face_select / face_mode_select`。
//! 符号：`px` = 该顶点处「1 屏幕像素」对应的世界长度。
//! 核心思想：点线面的尺寸是**像素**口径，且大小随距离换算——远端顶点不会缩成一个点看不见，
//! 近端点也不会糊住模型；这与 Blender 的 `vertex_size` / `edge_width` 语义一致。
//! 边界：不做遮挡（要不要被模型挡住由调用方的深度测试决定）；不做框选与套索（那是交互层）。

use geom23_core::math::{Color, Vec3};
use geom23_3d::camera::nav::world_per_pixel;
use geom23_render::Camera;

use crate::geom::{quad, Seg, Tri};
use crate::theme;

/// 一个顶点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: Vec3,
    /// 选中（`vertex_select` 橙）。
    pub selected: bool,
    /// 活动元素（多一层 `editmesh_active` halo）。
    pub active: bool,
}

impl Vertex {
    pub const fn new(pos: Vec3) -> Self {
        Self { pos, selected: false, active: false }
    }

    pub const fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub const fn active(mut self, on: bool) -> Self {
        self.active = on;
        self
    }
}

/// 一条边。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub a: Vec3,
    pub b: Vec3,
    /// 选中（`edge_select`）。
    pub selected: bool,
    /// 整条「边模式」被选中（`edge_mode_select`，比 `selected` 更亮）。
    pub mode_selected: bool,
}

impl Edge {
    pub const fn new(a: Vec3, b: Vec3) -> Self {
        Self { a, b, selected: false, mode_selected: false }
    }

    pub const fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub const fn mode_selected(mut self, on: bool) -> Self {
        self.mode_selected = on;
        self
    }

    fn color(&self) -> Color {
        if self.mode_selected {
            theme::EDGE_MODE_SELECT
        } else if self.selected {
            theme::EDGE_SELECT
        } else {
            theme::EDGE
        }
    }
}

/// 一个四边形面（Blender 网格以四边面为主，这里也按四边面收）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub corners: [Vec3; 4],
    pub selected: bool,
    pub mode_selected: bool,
}

impl Face {
    pub const fn new(corners: [Vec3; 4]) -> Self {
        Self { corners, selected: false, mode_selected: false }
    }

    pub const fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    fn color(&self) -> Color {
        if self.mode_selected {
            theme::FACE_MODE_SELECT
        } else if self.selected {
            theme::FACE_SELECT
        } else {
            theme::FACE
        }
    }
}

/// 一帧的编辑模式元素。
#[derive(Clone, Copy, Debug, Default)]
pub struct EditElements<'a> {
    pub verts: &'a [Vertex],
    pub edges: &'a [Edge],
    pub faces: &'a [Face],
}

impl<'a> EditElements<'a> {
    pub const fn new(verts: &'a [Vertex], edges: &'a [Edge], faces: &'a [Face]) -> Self {
        Self { verts, edges, faces }
    }

    /// 只有顶点（点模式）。
    pub const fn points(verts: &'a [Vertex]) -> Self {
        Self { verts, edges: &[], faces: &[] }
    }

    /// 出几何。
    pub fn build(&self, camera: &Camera, viewport_height: f32) -> (Vec<Seg>, Vec<Tri>) {
        let mut segs = Vec::with_capacity(self.edges.len());
        let mut tris = Vec::with_capacity(self.faces.len() * 2 + self.verts.len() * 2);
        let eye = camera.eye();
        let fov_y = camera.perspective().fov_y_rad;

        // 面先铺：半透明片压在点线下面，选中时不会把顶点颜色盖成一片橙。
        for f in self.faces {
            let c = f.color();
            let [a, b, cc, d] = f.corners;
            tris.push(Tri::new(a, b, cc, c));
            tris.push(Tri::new(a, cc, d, c));
        }

        // 边。
        for e in self.edges {
            segs.push(Seg::with_width(e.a, e.b, e.color(), theme::EDGE_WIDTH_PX));
        }

        // 顶点：朝向相机的小方块；活动元素多一层外扩 halo。
        for v in self.verts {
            let dist = (v.pos - eye).length();
            let px = world_per_pixel(dist, fov_y, viewport_height);
            if !(px.is_finite() && px > 0.0) {
                continue;
            }
            let half = 0.5 * theme::VERTEX_SIZE_PX * px;
            let (u, w) = facing_basis(v.pos - eye);
            let color = if v.selected { theme::VERTEX_SELECT } else { theme::VERTEX };
            tris.extend(quad(v.pos, u * half, w * half, color));
            if v.active {
                let halo = half * 0.9;
                tris.extend(quad(v.pos, u * halo, w * halo, theme::EDITMESH_ACTIVE));
            }
        }

        (segs, tris)
    }
}

/// 正对观察方向的平面基（`u × w = view`），用于「朝向相机的小方块」。
fn facing_basis(view: Vec3) -> (Vec3, Vec3) {
    let n = view.try_normalized().unwrap_or(Vec3::Z);
    let seed = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let u = n.cross(seed).try_normalized().unwrap_or(Vec3::X);
    let w = u.cross(n).try_normalized().unwrap_or(Vec3::Y);
    (u, w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Perspective;

    fn cam() -> Camera {
        let p = Perspective::new(std::f32::consts::FRAC_PI_4, 1.5, 0.1, 100.0);
        Camera::from_look_at(Vec3::new(0.0, -8.0, 0.0), Vec3::ZERO, Vec3::Z, &p)
    }

    /// 一个顶点 = 2 片三角；活动顶点再多 2 片 halo。
    #[test]
    fn vertex_dot_is_one_quad_and_active_adds_a_halo() {
        let plain = [Vertex::new(Vec3::ZERO)];
        let (_, tris) = EditElements::points(&plain).build(&cam(), 600.0);
        assert_eq!(tris.len(), 2);
        let active = [Vertex::new(Vec3::ZERO).active(true)];
        let (_, tris) = EditElements::points(&active).build(&cam(), 600.0);
        assert_eq!(tris.len(), 4);
    }

    /// 顶点方块随距离放大：远端的世界半宽必须更大（像素口径不变量）。
    #[test]
    fn vertex_size_is_pixel_constant() {
        let near = [Vertex::new(Vec3::ZERO)];
        let far = [Vertex::new(Vec3::new(0.0, 0.0, -20.0))];
        let width = |v: &[Vertex]| {
            let (_, tris) = EditElements::points(v).build(&cam(), 600.0);
            let xs: Vec<f32> = tris.iter().flat_map(|t| [t.a.x, t.b.x, t.c.x]).collect();
            xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(width(&far) > width(&near) * 1.5);
    }

    /// 三种选中态取三种颜色。
    #[test]
    fn edge_and_face_colors_follow_selection_state() {
        assert_eq!(Edge::new(Vec3::ZERO, Vec3::X).color(), theme::EDGE);
        assert_eq!(Edge::new(Vec3::ZERO, Vec3::X).selected(true).color(), theme::EDGE_SELECT);
        assert_eq!(Edge::new(Vec3::ZERO, Vec3::X).mode_selected(true).color(), theme::EDGE_MODE_SELECT);
        let f = Face::new([Vec3::ZERO; 4]);
        assert_eq!(f.color(), theme::FACE);
        assert_eq!(f.selected(true).color(), theme::FACE_SELECT);
    }
}
