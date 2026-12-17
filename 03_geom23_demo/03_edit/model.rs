// USD 符合性待核：未过契约 §21 三闸
//! 是什么：编辑模式案例的几何内核——**草图 `Sketch`**（SDK 的编辑视图）+ 对象、模式/工具、选区与拾取、
//!   操作参数、一次操作的读数。
//! 参数和返回：`Scene`（对象表 + 模式 + 工具 + 选区 + 参数 + 轨道相机）、`Scene::pick_object` /
//!   `Scene::pick_element`、`Scene::apply_object` / `Scene::apply_edit`、`Scene::run_op`。
//! 一般用法：案例只调 `Scene` 的方法，不自己拼网格；草图一改就 `Object::rebuild`。
//! 用在案例：`geom23-demo-editmod`。
//!
//! ## 这里没有第二份网格
//!
//! 之前这个文件自己写了一份 `EditMesh { positions, faces: Vec<[u32;4]>, edges }`。现在那份东西
//! **搬进了 SDK**（`geom23_3d::geom::edit::Sketch`）：共享顶点 + 多变长多边形面表 + 拓扑索引 +
//! 选区 + 操作注册表。案例只在外面包一层「对象」，把渲染副本（`Mesh`）和变换一起管起来。
//!
//! 为什么必须搬：案例里那份只能存四边面，`poke` / `triangulate` 一动手就存不下。
//! 一搬之后，编缉能力归 SDK、案例只挑用哪些——这正是「SDK 与 toolkit 边界收好」那一条。
//!
//! ## 坐标系
//! 世界与对象空间都是**右手系、Z 向上、列主序**（`11` 号）。模型矩阵走 `Transform::to_mat4()`
//! （`M = T·R·S`），一个点只允许用 `Mat4::transform_point3` 变换——不在这里再写一份矩阵乘法。

use geom23_core::math::{Color, Mat4, Ray, Transform, Vec2, Vec3, Viewport};
use geom23_3d::camera::controller::{OrbitController, OrbitLimits};
use geom23_3d::geom::edit::{
    registry, Counts, ElemKind, OpKind, OpSpec, Params, PolygonTopology, Sel, Sketch,
};
use geom23_3d::geom::mesh::Mesh;
use geom23_3d::geom::ops::Skipped;
use geom23_3d::gizmo::GizmoMode;
use geom23_3d::picking::{pick_scene, ray_through_pixel, Instance};
use geom23_render::soft::{project, ScreenVertex};
use geom23_render::Camera;

/// 新立方体的半边长（米）：1.4 m 见方，和 12 m 的地面配起来大小合适。
pub const CUBE_HALF: f32 = 0.7;
/// 顶点拾取的屏幕容差（物理像素）。
pub const VERTEX_PICK_PX: f32 = 9.0;
/// 边拾取的屏幕容差（物理像素）。
pub const EDGE_PICK_PX: f32 = 6.0;
/// 相邻立方体在 X 上的间距（米）。
const SPACING: f32 = 2.6;

/// 六个配色，按新建立方体的顺序循环：每多一个方块，颜色能一眼分辨。
const PALETTE: [Color; 6] = [
    Color::from_hex(0xE4843A),
    Color::from_hex(0x5AA9E6),
    Color::from_hex(0x6FCF97),
    Color::from_hex(0xC792EA),
    Color::from_hex(0xF2C14E),
    Color::from_hex(0xEB6F92),
];

/// 交互模式：物体模式 / 编辑模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Object,
    Edit,
}

/// 拾取到的一个元素（下标都指向**活动对象**的草图 / 拓扑）。
///
/// 边的下标用 `PolygonTopology` 的稠密序号（`Sel` 的位号就是它），不是端点对。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Vertex(u32),
    Edge(usize),
    Face(usize),
}

impl Pick {
    pub fn kind(self) -> ElemKind {
        match self {
            Pick::Vertex(_) => ElemKind::Vertex,
            Pick::Edge(_) => ElemKind::Edge,
            Pick::Face(_) => ElemKind::Face,
        }
    }

    /// 位图里的位号（点 = 顶点号，边 = 稠密边号，面 = 面表下标）。
    pub fn index(self) -> usize {
        match self {
            Pick::Vertex(v) => v as usize,
            Pick::Edge(e) => e,
            Pick::Face(f) => f,
        }
    }
}

/// 一个可编辑对象：草图 + 拓扑缓存 + 变换 + 配色 + 渲染副本。
pub struct Object {
    pub name: String,
    /// 编辑真值（SDK）：共享顶点 + 多边形面表。
    pub sketch: Sketch,
    /// 对象 → 世界（`M = T·R·S`）。
    pub xf: Transform,
    pub color: Color,
    /// 渲染副本：草图一改就 [`Self::rebuild`]。
    pub render: Mesh,
    /// 拓扑缓存：只存邻接，位置的真值在 `sketch` 里。
    topo: PolygonTopology,
    /// 缓存对应的草图版本号（`Sketch::revision`）。
    topo_rev: u32,
}

impl Object {
    pub fn new(name: String, sketch: Sketch, xf: Transform, color: Color) -> Self {
        let render = sketch.to_mesh();
        let topo = PolygonTopology::build(&sketch);
        let topo_rev = sketch.revision();
        Self {
            name,
            sketch,
            xf,
            color,
            render,
            topo,
            topo_rev,
        }
    }

    /// 草图改过之后重建渲染副本；**结构**变了（`revision` 变了）才重建拓扑。
    ///
    /// 拖动顶点只改位置、不碰面表 → 版本号不变 → 拓扑缓存继续有效。
    pub fn rebuild(&mut self) {
        self.render = self.sketch.to_mesh();
        if self.topo_rev != self.sketch.revision() {
            self.topo = PolygonTopology::build(&self.sketch);
            self.topo_rev = self.sketch.revision();
        }
    }

    /// 换一份草图（操作的结果），顺手重建全部派生数据。
    pub fn set_sketch(&mut self, sketch: Sketch) {
        self.sketch = sketch;
        self.rebuild();
    }

    pub fn topo(&self) -> &PolygonTopology {
        &self.topo
    }

    pub fn vertex_count(&self) -> usize {
        self.sketch.vertex_count()
    }

    pub fn face_count(&self) -> usize {
        self.sketch.face_count()
    }

    pub fn edge_count(&self) -> usize {
        self.topo.edge_count()
    }

    /// 对象 → 世界矩阵。
    pub fn model(&self) -> Mat4 {
        self.xf.to_mat4()
    }

    /// 第 `i` 个顶点在世界空间的位置。
    pub fn world_vertex(&self, i: usize) -> Vec3 {
        self.model().transform_point3(self.sketch.positions()[i])
    }
}

/// 一次编辑模式拖动的**起点快照**：拖动中只读它，从不在上一帧结果上叠加。
pub struct EditSnapshot {
    /// 把手原点（世界空间，选择集中心）。
    pub origin: Vec3,
    /// 对象 → 世界的逆矩阵（世界位移写回对象空间要它）。
    pub inverse_model: Mat4,
    /// 受影响的顶点。
    pub indices: Vec<u32>,
    /// 这些顶点在拖动开始时的**世界**位置。
    pub start: Vec<Vec3>,
}

/// 面板上那三颗滑条的值。键与 `ParamSpec::key` 对齐，别处不许再写一份。
///
/// 字段私有：三个数都要走 [`OpParams::get`] / [`OpParams::set`]（面板按 key 走这一对）
/// 或逐项 `width()` / `set_width()` 这类同名对；量程由操作自己的 `ParamSpec` 定，
/// 裸写字段就等于绕过它（`00_必读/11` §一 条 2）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpParams {
    /// `inset` 的内插宽度（米）。
    width: f32,
    /// `subdivide_face` 的格数。
    cells: f32,
    /// `extrude_region` 的挤出距离（米）。
    distance: f32,
}

impl Default for OpParams {
    fn default() -> Self {
        Self {
            width: 0.15,
            cells: 2.0,
            distance: 0.3,
        }
    }
}

impl OpParams {
    /// 内插宽度（米）。
    pub fn width(&self) -> f32 {
        self.width
    }

    /// 改内插宽度：负数与 `NaN` 忽略（宽度没有意义为负）。
    pub fn set_width(&mut self, width: f32) {
        if width.is_finite() && width >= 0.0 {
            self.width = width;
        }
    }

    /// 细分格数。
    pub fn cells(&self) -> f32 {
        self.cells
    }

    /// 改格数：夹到 `1..=64`（0 格切不出面，64 以上是负载事故），`NaN` 忽略。
    pub fn set_cells(&mut self, cells: f32) {
        if cells.is_finite() {
            self.cells = cells.clamp(1.0, 64.0);
        }
    }

    /// 挤出距离（米）。
    pub fn distance(&self) -> f32 {
        self.distance
    }

    /// 改挤出距离：夹到 `-0.8..=0.8`（负 = 往法线反方向挤，面板滑条两端就是这个量程），`NaN` 忽略。
    pub fn set_distance(&mut self, distance: f32) {
        if distance.is_finite() {
            self.distance = distance.clamp(-0.8, 0.8);
        }
    }

    /// 按参数键读；不认识的键返回 `None`（面板不必知道有哪几颗）。
    pub fn get(&self, key: &str) -> Option<f32> {
        match key {
            "width" => Some(self.width),
            "cells" => Some(self.cells),
            "distance" => Some(self.distance),
            _ => None,
        }
    }

    /// 按参数键写回；不认识的键返回 `false`（面板那边不用关心是哪颗）。
    ///
    /// 这里只做「按 key 分发」，具体夹紧在各自的 setter 里 —— 量程只有一处。
    pub fn set(&mut self, key: &str, value: f32) -> bool {
        match key {
            "width" => self.set_width(value),
            "cells" => self.set_cells(value),
            "distance" => self.set_distance(value),
            _ => return false,
        }
        true
    }

    /// 组装成一次调用要的 `Params`：按 `ParamSpec::key` 对号入座（槽位由操作自己定，案例不猜）。
    pub fn for_spec(&self, spec: &OpSpec) -> Params {
        let mut params = Params::from_specs(spec.params);
        for (slot, meta) in spec.params.iter().enumerate() {
            if let Some(value) = self.get(meta.key) {
                params.set_clamped(slot, value, spec.params);
            }
        }
        params
    }
}

/// 一次操作之后要报给面板的读数（成功与没做成都要说清楚）。
#[derive(Clone, Copy, Debug)]
pub struct OpRun {
    pub kind: OpKind,
    pub label: &'static str,
    pub before: Counts,
    pub after: Option<Counts>,
    pub skipped: Skipped,
    /// 没做成 / 部分跳过时的一句话。
    pub reason: Option<&'static str>,
}

impl OpRun {
    fn blocked(kind: OpKind, label: &'static str, reason: &'static str) -> Self {
        Self {
            kind,
            label,
            before: Counts::ZERO,
            after: None,
            skipped: Skipped::default(),
            reason: Some(reason),
        }
    }

    /// 面板底注那一行。
    pub fn text(&self) -> String {
        let mut text = match self.after {
            Some(after) => format!("{}：{}", self.label, after.delta_text(self.before)),
            None => format!(
                "{}：没做成 —— {}",
                self.label,
                self.reason.unwrap_or("没有可动的元素")
            ),
        };
        if self.skipped.out_of_range > 0 {
            text.push_str(&format!(" · 越界 {}", self.skipped.out_of_range));
        }
        if self.skipped.not_applicable > 0 {
            text.push_str(&format!(" · 跳过 {}", self.skipped.not_applicable));
        }
        text
    }
}

/// 场景：对象表 + 模式 / 工具 / 选区 / 操作参数 + 一台轨道相机。
pub struct Scene {
    pub objects: Vec<Object>,
    /// 活动对象：物体模式里它是被变换的那个，编辑模式里它是被编辑的那个。
    pub active: Option<usize>,
    pub mode: Mode,
    pub tool: GizmoMode,
    pub elem: ElemKind,
    /// 编辑模式的选区（只对活动对象有意义）。
    pub sel: Sel,
    /// 操作参数（面板滑条直接改这里）。
    pub params: OpParams,
    /// 上一次操作的读数（面板底注）。
    pub last: Option<OpRun>,
    pub rig: OrbitController,
    /// 新建立方体的编号，只用于名字。
    next: u32,
}

/// 开局视角：右前上方俯视，枢轴抬到立方体腰部。
fn opening_rig() -> OrbitController {
    OrbitController::from_angles(
        Vec3::new(0.0, 0.0, 0.8),
        6.5,
        -0.9,
        0.42,
        OrbitLimits::new(1.45, 1.2, 60.0),
    )
}

impl Scene {
    /// 开局场景：一台相机 + 一个立方体。
    pub fn new() -> Self {
        let mut scene = Self {
            objects: Vec::new(),
            active: None,
            mode: Mode::Object,
            tool: GizmoMode::Translate,
            elem: ElemKind::Vertex,
            sel: Sel::new(),
            params: OpParams::default(),
            last: None,
            rig: opening_rig(),
            next: 0,
        };
        scene.add_cube();
        scene
    }

    /// 新建一个立方体：沿 X 交替左右排开、底面贴地，并选中它。
    ///
    /// 返回新对象的下标。颜色按 [`PALETTE`] 循环；名字带序号，面板里能对上。
    pub fn add_cube(&mut self) -> usize {
        let n = self.objects.len();
        let x = match n {
            0 => 0.0,
            k => {
                let step = (k.div_ceil(2)) as f32 * SPACING;
                if k % 2 == 1 { step } else { -step }
            }
        };
        // 中心抬到 half：立方体底面正好落在地面（z = 0）上，不是埋进去一半。
        let xf = Transform::from_translation(Vec3::new(x, 0.0, CUBE_HALF));
        let color = PALETTE[n % PALETTE.len()];
        self.next += 1;
        let index = self.objects.len();
        self.objects.push(Object::new(
            format!("立方体 {}", self.next),
            Sketch::cube(CUBE_HALF),
            xf,
            color,
        ));
        self.active = Some(index);
        self.sel.clear();
        self.last = None;
        index
    }

    pub fn active_object(&self) -> Option<&Object> {
        self.active.and_then(|i| self.objects.get(i))
    }

    pub fn active_object_mut(&mut self) -> Option<&mut Object> {
        self.active.and_then(|i| self.objects.get_mut(i))
    }

    /// 活动对象的当前变换（物体模式拖拽的起始值）。
    pub fn active_xf(&self) -> Transform {
        self.active_object()
            .map(|o| o.xf)
            .unwrap_or(Transform::IDENTITY)
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        // 换模式一律清选择：物体模式的选择（对象）与编辑模式的选择（元素）不是一回事，
        // 留着只会让「切过去看见一个橙点」这种鬼状态出现。
        self.sel.clear();
        self.last = None;
    }

    pub fn toggle_mode(&mut self) {
        let next = match self.mode {
            Mode::Object => Mode::Edit,
            Mode::Edit => Mode::Object,
        };
        self.set_mode(next);
    }

    pub fn set_tool(&mut self, tool: GizmoMode) {
        self.tool = tool;
    }

    pub fn set_elem(&mut self, elem: ElemKind) {
        if self.elem == elem {
            return;
        }
        self.elem = elem;
        // 换了元素类型，旧位号指向的是另一种东西，必须清掉。
        self.sel.clear();
        self.sel.set_kind(elem);
    }

    /// 回到开局视角（只动相机）。
    pub fn reset_view(&mut self) {
        self.rig.set_state(Vec3::new(0.0, 0.0, 0.8), 6.5, -0.9, 0.42);
    }

    pub fn camera(&self, aspect: f32) -> Camera {
        self.rig.camera(aspect, Vec3::Z)
    }

    /// 物体模式拾取：返回最近命中的对象下标（复用 `3D::picking::pick_scene`）。
    pub fn pick_object(&self, cam: &Camera, size: (u32, u32), pixel: Vec2) -> Option<usize> {
        let instances: Vec<Instance<'_>> = self
            .objects
            .iter()
            .map(|o| Instance::new(&o.render, o.model()))
            .collect();
        pick_scene(&instances, cam, &Viewport::new(size.0, size.1), pixel)
    }

    /// 编辑模式拾取：按当前 `elem` 只在**活动对象**上找最近的一个元素。
    ///
    /// `tol_scale` 是 DPI 比例：容差常量按 pt 给，物理像素要乘上去，
    /// 否则 200% 缩放下点选会比看到的点小一半。
    pub fn pick_element(
        &self,
        cam: &Camera,
        size: (u32, u32),
        pixel: Vec2,
        tol_scale: f32,
    ) -> Option<Pick> {
        let tol = tol_scale.max(1.0);
        let obj = self.active_object()?;
        let (w, h) = (size.0.max(1), size.1.max(1));
        let mvp = *cam.view_projection() * obj.model();
        let positions = obj.sketch.positions();
        let screen: Vec<Option<ScreenVertex>> = positions
            .iter()
            .map(|p| project(mvp, *p, w, h))
            .collect();

        match self.elem {
            ElemKind::Vertex => {
                let mut best: Option<(usize, f32, f32)> = None;
                for (i, s) in screen.iter().enumerate() {
                    let Some(s) = s else { continue };
                    let d = ((s.x - pixel.x).powi(2) + (s.y - pixel.y).powi(2)).sqrt();
                    if d > VERTEX_PICK_PX * tol {
                        continue;
                    }
                    if best.is_none_or(|(_, bd, bz)| d < bd - 0.01 || ((d - bd).abs() <= 0.01 && s.z > bz))
                    {
                        best = Some((i, d, s.z));
                    }
                }
                best.map(|(i, _, _)| Pick::Vertex(i as u32))
            }
            ElemKind::Edge => {
                let mut best: Option<(usize, f32)> = None;
                for (index, edge) in obj.topo().edges().iter().enumerate() {
                    let (Some(sa), Some(sb)) = (
                        screen.get(edge.id.a as usize).copied().flatten(),
                        screen.get(edge.id.b as usize).copied().flatten(),
                    ) else {
                        continue;
                    };
                    let d = distance_to_segment(pixel, sa, sb);
                    if d <= EDGE_PICK_PX * tol && best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((index, d));
                    }
                }
                best.map(|(index, _)| Pick::Edge(index))
            }
            ElemKind::Face => {
                let viewport = Viewport::new(w, h);
                let ray = ray_through_pixel(cam, &viewport, pixel)?;
                let inverse = obj.model().inverse()?;
                let local = Ray::new(
                    inverse.transform_point3(ray.origin),
                    inverse.transform_dir3(ray.direction),
                );
                let mut best: Option<(usize, f32)> = None;
                for f in 0..obj.sketch.face_count() {
                    let c = obj.sketch.face(f);
                    if c.len() < 3 {
                        continue;
                    }
                    let p0 = positions[c[0] as usize];
                    // 扇形三角化：n 边面切成 n−2 个三角形（与渲染口径一致）。
                    for k in 1..c.len() - 1 {
                        let tri = [p0, positions[c[k] as usize], positions[c[k + 1] as usize]];
                        match local.intersects_triangle(tri[0], tri[1], tri[2]) {
                            Some(t) if best.is_none_or(|(_, bt)| t < bt) => best = Some((f, t)),
                            _ => {}
                        }
                    }
                }
                best.map(|(f, _)| Pick::Face(f))
            }
        }
    }

    /// 点选：`additive`（Shift）时叠加/反选，否则只选这一个；点空白清空。
    pub fn click_select(&mut self, pick: Option<Pick>, additive: bool) {
        match pick {
            None => {
                if !additive {
                    self.sel.clear();
                    self.last = None;
                }
            }
            Some(pick) => {
                let (kind, index) = (pick.kind(), pick.index());
                if self.sel.contains(kind, index) && additive {
                    self.sel.remove(kind, index);
                } else {
                    self.sel.set(kind, index, additive);
                }
            }
        }
    }

    pub fn selection_count(&self) -> usize {
        self.sel.count()
    }

    pub fn selection_is_empty(&self) -> bool {
        self.sel.is_empty()
    }

    /// 清空选区（Esc）：不动对象、不动上一次操作的读数。
    pub fn clear_selection(&mut self) {
        self.sel.clear();
    }

    pub fn is_vertex_selected(&self, v: u32) -> bool {
        self.elem == ElemKind::Vertex && self.sel.contains(ElemKind::Vertex, v as usize)
    }

    pub fn is_edge_selected(&self, index: usize) -> bool {
        self.elem == ElemKind::Edge && self.sel.contains(ElemKind::Edge, index)
    }

    pub fn is_face_selected(&self, f: usize) -> bool {
        self.elem == ElemKind::Face && self.sel.contains(ElemKind::Face, f)
    }

    /// 受影响的顶点：空选择 = **整个对象**（进入编辑模式没点任何东西时，把手拖的就是整体）。
    pub fn affected_vertices(&self) -> Vec<u32> {
        let Some(obj) = self.active_object() else {
            return Vec::new();
        };
        if self.sel.is_empty() {
            return (0..obj.vertex_count() as u32).collect();
        }
        self.sel.affected_vertices(obj.topo())
    }

    /// 把手原点：物体模式 = 对象枢轴；编辑模式 = 受影响顶点的世界中心。
    pub fn gizmo_origin(&self) -> Option<Vec3> {
        let obj = self.active_object()?;
        if self.mode == Mode::Object {
            return Some(obj.xf.translation);
        }
        let indices = self.affected_vertices();
        if indices.is_empty() {
            return Some(obj.xf.translation);
        }
        let model = obj.model();
        let mut sum = Vec3::ZERO;
        for i in &indices {
            sum += model.transform_point3(obj.sketch.positions()[*i as usize]);
        }
        Some(sum * (1.0 / indices.len() as f32))
    }

    /// 开始一次编辑模式拖动：记下受影响顶点的世界起点。
    pub fn begin_edit_snapshot(&self) -> Option<EditSnapshot> {
        let obj = self.active_object()?;
        let indices = self.affected_vertices();
        if indices.is_empty() {
            return None;
        }
        let model = obj.model();
        let inverse_model = model.inverse()?;
        let start: Vec<Vec3> = indices
            .iter()
            .map(|i| obj.world_vertex(*i as usize))
            .collect();
        let origin = self.gizmo_origin()?;
        Some(EditSnapshot {
            origin,
            inverse_model,
            indices,
            start,
        })
    }

    /// 物体模式：把手算出的**绝对**变换直接写回对象。
    pub fn apply_object(&mut self, xf: Transform) {
        if let Some(obj) = self.active_object_mut() {
            obj.xf = xf;
        }
    }

    /// 编辑模式：把「绕 `snapshot.origin` 的一次变换」施加到快照里的顶点上。
    pub fn apply_edit(&mut self, snapshot: &EditSnapshot, xf: Transform) {
        let Some(obj) = self.active_object_mut() else {
            return;
        };
        for (k, i) in snapshot.indices.iter().enumerate() {
            let p0 = snapshot.start[k];
            let world = snapshot.origin + xf.transform_point(p0 - snapshot.origin);
            obj.sketch.positions_mut()[*i as usize] =
                snapshot.inverse_model.transform_point3(world);
        }
        obj.rebuild();
    }

    /// 这个操作现在能不能点（面板据此置灰）。三条全中才行：编辑模式 + 有活动对象 + 选区满足前提。
    pub fn op_can_run(&self, spec: &OpSpec) -> bool {
        self.mode == Mode::Edit
            && self
                .active_object()
                .is_some_and(|o| spec.can_run(&o.sketch, &self.sel))
    }

    /// 这个操作「点了会变成什么样」（面板预览数字）。跑不起来就是 `None`。
    pub fn op_counts(&self, spec: &OpSpec) -> Option<Counts> {
        let obj = self.active_object()?;
        if !self.op_can_run(spec) {
            return None;
        }
        Some((spec.counts)(
            &obj.sketch,
            obj.topo(),
            &self.sel,
            &self.params.for_spec(spec),
        ))
    }

    /// 跑一个操作：调 `apply` → 换草图 → 清选区 → 记读数。
    ///
    /// 这里是**唯一**调 `OpSpec::apply` 的地方。`can_run` 为假时直接返回「没做成」，
    /// 不去碰 `apply`——面板置灰与「点了没效果」必须是同一件事。
    pub fn run_op(&mut self, kind: OpKind) -> OpRun {
        let spec = registry::of(kind);
        let Some(index) = self.active.filter(|i| *i < self.objects.len()) else {
            return OpRun::blocked(kind, spec.label, "没有活动对象");
        };
        if self.mode != Mode::Edit {
            return OpRun::blocked(kind, spec.label, "物体模式没有点线面");
        }
        let params = self.params.for_spec(spec);
        let can_run = self
            .objects
            .get(index)
            .is_some_and(|o| spec.can_run(&o.sketch, &self.sel));
        if !can_run {
            let run = OpRun::blocked(kind, spec.label, "选区不满足这个操作的前提");
            self.last = Some(run);
            return run;
        }
        let (before, out, skipped) = {
            let obj = &self.objects[index];
            let before = Counts::new(obj.vertex_count(), obj.face_count(), obj.edge_count());
            let (out, skipped) = (spec.apply)(&obj.sketch, obj.topo(), &self.sel, &params);
            (before, out, skipped)
        };
        let run = match out {
            Some(next) => {
                self.objects[index].set_sketch(next);
                self.sel.clear();
                let after = {
                    let obj = &self.objects[index];
                    Counts::new(obj.vertex_count(), obj.face_count(), obj.edge_count())
                };
                OpRun {
                    kind,
                    label: spec.label,
                    before,
                    after: Some(after),
                    skipped,
                    reason: None,
                }
            }
            None => OpRun {
                kind,
                label: spec.label,
                before,
                after: None,
                skipped,
                reason: Some("这些元素不适用（原样保留）"),
            },
        };
        self.last = Some(run);
        run
    }
}

/// 屏幕点到线段的距离（像素）。
fn distance_to_segment(p: Vec2, a: ScreenVertex, b: ScreenVertex) -> f32 {
    let (abx, aby) = (b.x - a.x, b.y - a.y);
    let denom = abx * abx + aby * aby;
    let t = if denom <= 1.0e-9 {
        0.0
    } else {
        (((p.x - a.x) * abx + (p.y - a.y) * aby) / denom).clamp(0.0, 1.0)
    };
    let (qx, qy) = (a.x + abx * t, a.y + aby * t);
    ((p.x - qx).powi(2) + (p.y - qy).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::{Perspective, Quat};

    fn camera() -> Camera {
        Camera::from_look_at(
            Vec3::new(3.2, -4.2, 3.4),
            Vec3::new(0.0, 0.0, 0.7),
            Vec3::Z,
            &Perspective::new(1.0, 1.6, 0.1, 100.0),
        )
    }

    fn screen_of(cam: &Camera, size: (u32, u32), world: Vec3) -> Vec2 {
        let s = project(*cam.view_projection(), world, size.0, size.1).expect("顶点应在相机前");
        Vec2::new(s.x, s.y)
    }

    #[test]
    fn a_fresh_cube_is_eight_points_six_faces_twelve_edges() {
        let scene = Scene::new();
        let obj = scene.active_object().unwrap();
        assert_eq!(obj.vertex_count(), 8, "立方体必须是 8 个共享顶点");
        assert_eq!(obj.face_count(), 6);
        assert_eq!(obj.edge_count(), 12);
    }

    #[test]
    fn render_mesh_is_twelve_triangles_with_hard_normals() {
        let scene = Scene::new();
        let render = &scene.objects[0].render;
        assert_eq!(render.triangle_count(), 12);
        assert_eq!(render.view().vertex_count(), 24, "硬边：每面各一份顶点");
    }

    #[test]
    fn add_cube_places_objects_side_by_side_and_selects_the_new_one() {
        let mut scene = Scene::new();
        assert_eq!(scene.objects.len(), 1);
        assert_eq!(scene.active, Some(0));
        let first_z = scene.objects[0].xf.translation.z;
        assert!((first_z - CUBE_HALF).abs() < 1.0e-6, "底面贴地");

        let second = scene.add_cube();
        assert_eq!(second, 1);
        assert_eq!(scene.active, Some(1), "新建后必须选中新对象");
        assert!(
            scene.objects[1].xf.translation.x.abs() > 1.0,
            "第二个立方体不能和第一个重叠"
        );
        assert_ne!(scene.objects[0].color, scene.objects[1].color);
    }

    #[test]
    fn mode_and_element_switch_clear_the_selection() {
        let mut scene = Scene::new();
        scene.click_select(Some(Pick::Vertex(0)), false);
        assert_eq!(scene.selection_count(), 1);
        scene.set_mode(Mode::Edit);
        assert!(scene.selection_is_empty(), "换模式必须清选择");
        scene.click_select(Some(Pick::Vertex(3)), false);
        scene.set_elem(ElemKind::Face);
        assert!(scene.selection_is_empty(), "换元素类型必须清选择");
    }

    #[test]
    fn clicking_a_projected_corner_picks_that_vertex() {
        let scene = Scene::new();
        let cam = camera();
        let size = (960u32, 600u32);
        let obj = scene.active_object().unwrap();
        let world = obj.world_vertex(6);
        let px = screen_of(&cam, size, world);
        assert_eq!(
            scene.pick_element(&cam, size, px, 1.0),
            Some(Pick::Vertex(6)),
            "点在投影后的角上必须选中那个角"
        );
    }

    #[test]
    fn clicking_a_face_center_picks_the_top_face() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        scene.set_elem(ElemKind::Face);
        let cam = camera();
        let size = (960u32, 600u32);
        let obj = scene.active_object().unwrap();
        let center = obj.model().transform_point3(Vec3::new(0.0, 0.0, CUBE_HALF));
        let px = screen_of(&cam, size, center);
        assert_eq!(
            scene.pick_element(&cam, size, px, 1.0),
            Some(Pick::Face(0)),
            "点在顶面中心必须选中 +Z 面"
        );
    }

    #[test]
    fn object_transform_moves_the_model_but_not_local_vertices() {
        let mut scene = Scene::new();
        let before = scene.objects[0].sketch.positions().to_vec();
        let start = scene.active_xf();
        let mut xf = start;
        xf.translation = start.translation + Vec3::new(1.0, 0.0, 0.0);
        scene.apply_object(xf);
        assert_eq!(scene.objects[0].sketch.positions(), before.as_slice(), "局部顶点不该动");
        let moved = scene.objects[0].world_vertex(0);
        assert!((moved.x - (before[0].x + 1.0)).abs() < 1.0e-5);
    }

    #[test]
    fn edit_transform_moves_only_the_selected_vertex() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        scene.click_select(Some(Pick::Vertex(0)), false);
        let snap = scene.begin_edit_snapshot().expect("有一个顶点的快照");
        assert_eq!(snap.indices, vec![0]);
        let before = scene.objects[0].sketch.positions().to_vec();
        let mut xf = Transform::IDENTITY;
        xf.translation = Vec3::new(0.5, 0.0, 0.25);
        scene.apply_edit(&snap, xf);
        let p0 = scene.objects[0].sketch.positions()[0];
        // 对象只有平移、没有旋转缩放：世界位移直接等于对象空间位移。
        assert!((p0 - (before[0] + Vec3::new(0.5, 0.0, 0.25))).length() < 1.0e-4);
        assert_eq!(
            scene.objects[0].sketch.positions()[1],
            before[1],
            "没选中的顶点不许动"
        );
    }

    #[test]
    fn edit_transform_can_rotate_and_scale_the_selection() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        scene.set_elem(ElemKind::Face);
        scene.click_select(Some(Pick::Face(0)), false);
        let snap = scene.begin_edit_snapshot().expect("有一个面的快照");
        let quarter = Transform {
            translation: Vec3::ZERO,
            rotation: Quat::from_axis_angle(Vec3::Z, std::f32::consts::FRAC_PI_2),
            scale: Vec3::ONE,
        };
        scene.apply_edit(&snap, quarter);
        // 顶面绕自身中心转 90°：中心不动，四个角换了位置。
        let top_after = scene.objects[0].sketch.face_centroid(0);
        let top_before = Vec3::new(0.0, 0.0, CUBE_HALF);
        assert!((top_after - top_before).length() < 1.0e-4);

        // 缩放：重新取快照，把四个角到面中心的距离缩一半。
        let corners: Vec<u32> = scene.objects[0].sketch.face(0).to_vec();
        let before: Vec<f32> = corners
            .iter()
            .map(|i| (scene.objects[0].sketch.positions()[*i as usize] - top_before).length())
            .collect();
        let snap = scene.begin_edit_snapshot().unwrap();
        let half = Transform::from_scale(Vec3::new(0.5, 0.5, 0.5));
        scene.apply_edit(&snap, half);
        let positions = scene.objects[0].sketch.positions();
        for (k, i) in corners.iter().enumerate() {
            let d = (positions[*i as usize] - top_before).length();
            assert!(
                (d - before[k] * 0.5).abs() < 1.0e-4,
                "第 {i} 个角到面中心的距离应缩一半：{:.4} → {d:.4}",
                before[k]
            );
        }
    }

    #[test]
    fn empty_selection_affects_the_whole_object() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        assert_eq!(scene.affected_vertices().len(), 8, "空选择 = 整体");
    }

    #[test]
    fn operations_are_gated_by_mode_and_selection_kind() {
        let mut scene = Scene::new();
        let inset = registry::of(OpKind::Inset);
        // 物体模式下任何操作都不能点。
        assert!(!scene.op_can_run(inset));
        scene.set_mode(Mode::Edit);
        // 编辑模式但空选：也不能点。
        assert!(!scene.op_can_run(inset));
        // 选了一个面：内插可点，由点成面不可点。
        scene.set_elem(ElemKind::Face);
        scene.click_select(Some(Pick::Face(0)), false);
        assert!(scene.op_can_run(inset));
        assert!(!scene.op_can_run(registry::of(OpKind::EdgeFaceAdd)));
        // 未实现的操作永远不可点。
        assert!(!scene.op_can_run(registry::of(OpKind::LoopCut)));
    }

    #[test]
    fn running_inset_on_the_top_face_gives_twelve_points_ten_faces() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        scene.set_elem(ElemKind::Face);
        scene.click_select(Some(Pick::Face(0)), false);
        let run = scene.run_op(OpKind::Inset);
        assert!(run.after.is_some(), "内插必须做成：{}", run.text());
        let obj = scene.active_object().unwrap();
        assert_eq!(obj.vertex_count(), 12);
        assert_eq!(obj.face_count(), 10);
        assert_eq!(obj.edge_count(), 20);
        assert!(scene.selection_is_empty(), "做完清选区（旧的位号已经不成立）");
        assert_eq!(scene.last.map(|r| r.kind), Some(OpKind::Inset));
    }

    /// 选一块面时，面域的四颗操作都该是可点的（面板上不许「明明能算却灰着」）。
    #[test]
    fn a_single_selected_face_unlocks_every_face_operation() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        scene.set_elem(ElemKind::Face);
        scene.click_select(Some(Pick::Face(0)), false);
        for kind in [
            OpKind::Poke,
            OpKind::Triangulate,
            OpKind::SubdivideFace,
            OpKind::Inset,
            OpKind::ExtrudeRegion,
        ] {
            assert!(
                scene.op_can_run(registry::of(kind)),
                "{:?} 在一面选中时应当可点",
                kind
            );
        }
    }

    #[test]
    fn running_an_op_without_selection_reports_why() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        let run = scene.run_op(OpKind::Poke);
        assert!(run.after.is_none());
        assert!(run.reason.is_some(), "没做成必须给出原因");
        assert!(run.text().contains("没做成"));
    }
}
