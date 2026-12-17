// USD 符合性待核：未过契约 §21 三闸
//! 是什么：3D 视口的**把手层**（handle layer）——移动 / 旋转 / 缩放把手、选中橙色外描边、
//! 灯光外观、编辑模式点 / 线 / 面的把手与选中态，全部是**世界空间的三维几何**。
//! 参数和返回：各模块产 `(Vec<Seg>, Vec<Tri>)`，由 [`Handler`] 收口，`Handler::bake` → `Vec<Overlay>`（网格 + 底色）。
//! 一般用法：
//! ```ignore
//! let mut h = Handler::new();
//! h.push(&TransformHandles::new(Mode::Move, center, size).with_hot(pick));
//! h.push(&LampHandles::new(lamp.pos, LampShape::Sphere { radius: 0.4, shaping: None }, 0.5));
//! let overlays = h.bake(&camera, viewport_height);   // 交给视口上屏
//! ```
//! 用在案例：`03_geom23_demo` 下所有案例的 3D 视口（唯一入口，案例不许自己写把手）。
//! 三层硬约束（都是用户明确要求的）：
//! 1. **是 3D 视口几何，不是 UI 覆盖层**：全部顶点在世界空间，跟着相机透视缩远，不贴屏幕。
//! 2. **CPU 与 GPU 都要看到**：本 crate 只出「网格 + 底色」这种两条链都吃得下的几何，
//!    不依赖任何一条链的私有 API（软光栅 `draw_mesh_unlit` 与 GPU 的 base color 都收）。
//! 3. **导出终图不许出现**：`bake` 的产物由视口在「编辑视口」阶段叠加；导出走
//!    [`Handler::for_export`] —— 一个空把手层，保证终图里没有把手（见下「导出」一节）。
//! 样式来源：`D:\Blender\blender-5.3.1`（主题色板 `userdef_default_theme.c`、把手线宽
//! `transform_gizmo.hh`、箭杆/箭头的比例与拾取容差 `transform_gizmo_3d.cc` / `arrow3d_gizmo.cc`）。
//! 导出：`Handler::for_export()` 返回空层。为什么不是「视口里一个 bool」：导出路径与编辑路径
//! 是两份不同装配，用「空层」表达「不画」，就不会出现「忘了关开关」把把手烤进图里。
//! 边界：不做拾取之外的交互（拖动量、吸附、数值输入都在案例）；不画轴标签 / 角度数字（UI 层）。

pub mod edit;
pub mod geom;
pub mod light;
pub mod outline;
pub mod pick;
/// **把手的全部可调参数**（形状 / 比例 / 明暗 / 颜色 / 线宽 / 拾取）。
/// 想把把手改个长相，只动这一个文件。
pub mod style;
pub mod theme;
pub mod transform;

pub use edit::{Edge, EditElements, Face, Vertex};
pub use geom::{bake, Overlay, Seg, Tri};
pub use light::{LampHandles, LampShape};
pub use outline::outline;
pub use pick::{pick, PICK_RADIUS_PX};
pub use theme::outline_color;
pub use transform::{Axis, Mode, TransformHandles};

use geom23_core::math::Vec3;
use geom23_render::Camera;

/// 把手层：一帧攒下来的线段、三角形，和**描边壳**（三者画法不同，分开存）。
///
/// 为什么描边要单独一栏：线段与三角形是「双面 unlit」（`bake` 正反两遍都写，绕序消失），
/// 而描边壳是「剔正面、只留背面、按场景深度留轮廓」——塞进 `tris` 会把整块物体涂成描边色。
/// 所以描边留在 [`Overlay`] 这一档（带网格、带一种颜色），由渲染器用**另一档**画：
/// 剔正面 + 深度测试开 + 深度写关。
#[derive(Clone, Debug, Default)]
pub struct Handler {
    segs: Vec<Seg>,
    tris: Vec<Tri>,
    outlines: Vec<Overlay>,
}

impl Handler {
    /// 空层。
    pub fn new() -> Self {
        Self { segs: Vec::new(), tris: Vec::new(), outlines: Vec::new() }
    }

    /// 导出终图用的空层：**任何**把手都不会进终图。
    ///
    /// 导出路径必须用它（而不是「照常装配但忘记传空」）：见 crate 头「导出」一节。
    pub fn for_export() -> Self {
        Self::new()
    }

    /// 收一份 `(线段, 三角形)`（各把手模块的产物）。
    pub fn push(&mut self, geometry: &(Vec<Seg>, Vec<Tri>)) -> &mut Self {
        self.segs.extend_from_slice(&geometry.0);
        self.tris.extend_from_slice(&geometry.1);
        self
    }

    /// 直接加线段。
    pub fn line(&mut self, a: Vec3, b: Vec3, color: geom23_core::math::Color) -> &mut Self {
        self.segs.push(Seg::new(a, b, color));
        self
    }

    /// 直接加三角形。
    pub fn triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, color: geom23_core::math::Color) -> &mut Self {
        self.tris.push(Tri::new(a, b, c, color));
        self
    }

    /// 收一份**描边壳**（`outline` 的产物：世界空间网格 + 一种颜色）。
    ///
    /// 存进独立一栏 `outlines`，画法由渲染器定（剔正面 + 深度测试开 + 深度写关）。
    /// 不许并进 `tris`：那一栏烘焙后正反两遍都写，绕序没了，描边会变成实心填充。
    pub fn outline(&mut self, o: Overlay) -> &mut Self {
        if !o.mesh.is_empty() {
            self.outlines.push(o);
        }
        self
    }

    /// 描边壳切片（渲染器与测试用）。
    pub fn outlines(&self) -> &[Overlay] {
        &self.outlines
    }

    /// 描边宽度：**屏幕像素**，与场景缩放无关（渲染器在屏幕空间画环，直接用这个数）。
    ///
    /// 放在这里而不是每个 `Overlay` 上：一份画面只有一条描边口径，
    /// 逐个物体带宽度只会让「同一帧两种粗细」这种事悄悄发生。
    pub fn outline_width_px(&self) -> f32 {
        crate::theme::OUTLINE_WIDTH_PX
    }

    /// 线段数。
    pub fn segment_count(&self) -> usize {
        self.segs.len()
    }

    /// 三角形数。
    pub fn triangle_count(&self) -> usize {
        self.tris.len()
    }

    /// 空层（没东西可画）。
    pub fn is_empty(&self) -> bool {
        self.segs.is_empty() && self.tris.is_empty() && self.outlines.is_empty()
    }

    /// 清空（每帧重攒，避免逐帧重新分配）。
    pub fn clear(&mut self) {
        self.segs.clear();
        self.tris.clear();
        self.outlines.clear();
    }

    /// 线段切片（测试与 HUD 用）。
    pub fn segs(&self) -> &[Seg] {
        &self.segs
    }

    /// 三角形切片（测试与 HUD 用）。
    pub fn tris(&self) -> &[Tri] {
        &self.tris
    }

    /// 烘焙成「每种颜色一份」的网格。`viewport_height` 必须是**像素**高（线宽按它换算）。
    pub fn bake(&self, camera: &Camera, viewport_height: f32) -> Vec<Overlay> {
        bake(&self.segs, &self.tris, camera, viewport_height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::{Color, Perspective};

    fn cam() -> Camera {
        let p = Perspective::new(std::f32::consts::FRAC_PI_4, 1.5, 0.1, 100.0);
        Camera::from_look_at(Vec3::new(0.0, -6.0, 0.0), Vec3::ZERO, Vec3::Y, &p)
    }

    /// 三种把手叠在一个层里，烘出来仍是「按颜色分份」，且顺序稳定。
    #[test]
    fn layer_collects_all_handle_kinds() {
        let mut h = Handler::new();
        h.push(&TransformHandles::new(Mode::Move, Vec3::ZERO, 1.0).build());
        h.push(&LampHandles::new(Vec3::new(0.0, 0.0, 3.0), LampShape::Sphere { radius: 0.4, shaping: None }, 0.4).build());
        let verts = [Vertex::new(Vec3::new(1.0, 0.0, 0.0)).selected(true)];
        h.push(&EditElements::points(&verts).build(&cam(), 600.0));
        assert!(h.segment_count() > 10);
        assert!(!h.is_empty());
        let overlays = h.bake(&cam(), 600.0);
        assert!(overlays.len() >= 4, "X/Y/Z 三色 + 灯光色 + 顶点色");
    }

    /// 导出层必须是空的：这是「终图里没有把手」的机器可验证形式。
    #[test]
    fn export_layer_is_empty_by_construction() {
        let h = Handler::for_export();
        assert!(h.is_empty());
        assert!(h.bake(&cam(), 600.0).is_empty());
    }

    /// `clear` 之后能继续用同一份缓冲（每帧复用）。
    #[test]
    fn clear_reuses_the_same_layer() {
        let mut h = Handler::new();
        h.line(Vec3::ZERO, Vec3::X, Color::WHITE);
        assert_eq!(h.segment_count(), 1);
        h.clear();
        assert!(h.is_empty());
    }
}
