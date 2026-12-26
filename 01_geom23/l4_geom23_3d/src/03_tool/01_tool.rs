// 代码风格鸿蒙化
// USD 未涉及：本文件只处理 3D 编辑工具流程；USD 节点读写在 document/object 模块。
//! 3D 工具流程：`2d.md` §5.4 的五类工具 + 场景类、§3 的操作六步。
//!
//! 交互预览（按下 / 拖动 / 松开）由 [`ToolSession`] 管理，不直接改文档；建模与雕刻的
//! 一次提交由本模块调用 `geom23_mesh`、写回节点网格并标记改动，[`crate::pipeline`]
//! 负责按操作派发。撤销栈、整笔命令与选择集仍由后续 `geom23_editor` 命令层统一承接。

use geom23_contracts::base::{Quat, Vector3};
use geom23_contracts::camera::CameraParams;
use geom23_mesh::brush::SculptBrush;
use geom23_mesh::sculpt::{SculptSession, StrokeDelta, SurfaceHit};
use geom23_mesh::select::Selection;
use geom23_mesh::tool::ToolResult as MeshToolResult;
use geom23_scene3d::node::{NodeId, NodeKind};
use geom23_scene3d::pick::{pick, PickHit, Viewport};
use geom23_scene3d::xform_op::XformOp;

use crate::document::Document3d;
use crate::error::{Error3d, Result};
use crate::object::{self, PrimitiveKind, SceneObject};

/// 选择模式（`2d.md` §5.4：对象 / 点 / 线 / 面四级）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectMode {
    /// 对象级。
    Object,
    /// 点级。
    Vertex,
    /// 线级。
    Edge,
    /// 面级。
    Face,
}

/// 工具大类（`2d.md` §5.4 的六行）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolGroup {
    /// 选择。
    Selection,
    /// 变换。
    Transform,
    /// 建模。
    Modeling,
    /// 原始体。
    Primitive,
    /// 雕刻。
    Sculpt,
    /// 场景：相机、灯光、测量。
    Scene,
}

/// 3D 工具（逐项对应 `2d.md` §5.4 的工具表）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    /// 点选。
    PointSelect,
    /// 框选。
    BoxSelect,
    /// 按类型选。
    SelectByType,
    /// 变换：移动。
    Move,
    /// 变换：旋转。
    Rotate,
    /// 变换：缩放。
    Scale,
    /// 建模：挤出。
    Extrude,
    /// 建模：倒角。
    Bevel,
    /// 建模：桥接。
    Bridge,
    /// 建模：切刀。
    Knife,
    /// 建模：环切。
    LoopCut,
    /// 建模：合并。
    Merge,
    /// 建模：分离。
    Separate,
    /// 原始体：立方体。
    Cube,
    /// 原始体：球。
    Sphere,
    /// 原始体：圆柱。
    Cylinder,
    /// 原始体：平面。
    Plane,
    /// 雕刻笔刷系列。
    Sculpt,
    /// 场景：相机。
    Camera,
    /// 场景：灯光。
    Light,
    /// 场景：测量。
    Measure,
}

impl ToolKind {
    /// 所属大类。
    pub fn group(self) -> ToolGroup {
        match self {
            Self::PointSelect | Self::BoxSelect | Self::SelectByType => ToolGroup::Selection,
            Self::Move | Self::Rotate | Self::Scale => ToolGroup::Transform,
            Self::Extrude
            | Self::Bevel
            | Self::Bridge
            | Self::Knife
            | Self::LoopCut
            | Self::Merge
            | Self::Separate => ToolGroup::Modeling,
            Self::Cube | Self::Sphere | Self::Cylinder | Self::Plane => ToolGroup::Primitive,
            Self::Sculpt => ToolGroup::Sculpt,
            Self::Camera | Self::Light | Self::Measure => ToolGroup::Scene,
        }
    }

    /// 原始体类工具对应的形状；其余工具返回 `None`。
    pub fn primitive(self) -> Option<PrimitiveKind> {
        match self {
            Self::Cube => Some(PrimitiveKind::Cube),
            Self::Sphere => Some(PrimitiveKind::Sphere),
            Self::Cylinder => Some(PrimitiveKind::Cylinder),
            Self::Plane => Some(PrimitiveKind::Plane),
            _ => None,
        }
    }

    /// 该工具是否需要点 / 线 / 面级选择（建模与雕刻在网格元素上操作）。
    pub fn needs_element_select(self) -> bool {
        matches!(self.group(), ToolGroup::Modeling | ToolGroup::Sculpt)
    }

    /// 是否需要拖动超过一次（点选这类「按一下即完」的工具不需要）。
    pub fn is_drag(self) -> bool {
        !matches!(
            self,
            Self::PointSelect | Self::SelectByType | Self::Camera | Self::Light
        )
    }
}

/// 操作阶段（`2d.md` §3 六步在本层可见的四态）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolPhase {
    /// 未开始。
    Idle,
    /// 拖动中：手柄 / 预览只显示，文档不变。
    Preview,
    /// 松开后已出结果，等待 `commit`。
    Finished,
    /// 已取消（Esc），预览清除、文档不变。
    Cancelled,
}

/// 一次工具会话：阶段迁移只走这里，会话本身不碰文档。
#[derive(Clone, Debug)]
pub struct ToolSession {
    /// 当前工具。
    pub tool: ToolKind,
    /// 当前选择模式（由 `geom23_editor` 提供，本层只读）。
    pub select_mode: SelectMode,
    /// 当前阶段。
    pub phase: ToolPhase,
    points: Vec<[f64; 2]>,
}

impl ToolSession {
    /// 操作开始（`2d.md` §3 第 1–2 步）。
    pub fn begin(_doc: &Document3d, tool: ToolKind, select_mode: SelectMode) -> Result<Self> {
        if tool.needs_element_select() && select_mode == SelectMode::Object {
            // 建模 / 雕刻要求元素级选择；对象级选择下直接开始是文档没写的行为，宁可报错
            return Err(Error3d::InvalidParam(
                "tool: modeling needs element select mode",
            ));
        }
        Ok(Self {
            tool,
            select_mode,
            phase: ToolPhase::Preview,
            points: Vec::new(),
        })
    }

    /// 按下点：一进来就落一个点（`2d.md` §3 第 3 步起点）。
    pub fn press(&mut self, point: [f64; 2]) -> Result<()> {
        if self.phase == ToolPhase::Preview {
            self.points.push(point);
            Ok(())
        } else {
            Err(Error3d::InvalidParam("tool: press after the session ended"))
        }
    }

    /// 拖动过程：只累落点（手柄 / 笔刷预览），不写文档（`2d.md` §3 第 3 步）。
    pub fn drag(&mut self, point: [f64; 2]) -> Result<()> {
        if self.phase != ToolPhase::Preview {
            return Err(Error3d::InvalidParam("tool: drag without an active press"));
        }
        self.points.push(point);
        Ok(())
    }

    /// 松开鼠标生成最终结果（`2d.md` §3 第 4 步）。结果本身由调用方去取。
    pub fn finish(&mut self) -> Result<()> {
        if self.phase != ToolPhase::Preview {
            return Err(Error3d::InvalidParam(
                "tool: finish without an active session",
            ));
        }
        self.phase = ToolPhase::Finished;
        Ok(())
    }

    /// Esc：清预览，文档不变（`2d.md` §3）。
    pub fn cancel(&mut self) -> Result<()> {
        if self.phase == ToolPhase::Finished {
            return Err(Error3d::InvalidParam("tool: cancel after finish"));
        }
        self.points.clear();
        self.phase = ToolPhase::Cancelled;
        Ok(())
    }

    /// 原始落点（屏幕坐标）。
    pub fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    /// 落点包围盒（`[min, max]`），一个点都没有时为 `None`。
    pub fn bounds(&self) -> Option<[[f64; 2]; 2]> {
        let first = *self.points.first()?;
        let mut min = first;
        let mut max = first;
        for point in &self.points[1..] {
            min[0] = min[0].min(point[0]);
            min[1] = min[1].min(point[1]);
            max[0] = max[0].max(point[0]);
            max[1] = max[1].max(point[1]);
        }
        Some([min, max])
    }

    /// 是否需要点 / 线 / 面级选择。
    pub fn needs_element_select(&self) -> bool {
        self.tool.needs_element_select()
    }
}

/// 屏幕点选命中（`2d.md` §5.4「选择」一行）：网格节点 → 所属对象。
///
/// 射线与求交归 `geom23_scene3d::pick`，本层只把命中节点翻成对象视图。
pub fn pick_object(
    doc: &Document3d,
    camera: &CameraParams,
    viewport: &Viewport,
    point: [f64; 2],
) -> Result<Option<SceneObject>> {
    let hit: Option<PickHit> = pick(&doc.scene, camera, viewport, point)?;
    let Some(hit) = hit else {
        return Ok(None);
    };
    // 命中的是网格节点；对象是它的父节点（`object` 模块的固定结构）
    let node = doc.scene.node(hit.node)?;
    let owner = match node.parent {
        Some(parent) if matches!(doc.scene.kind(parent), Ok(NodeKind::Xform(_))) => parent,
        _ => hit.node,
    };
    object::view(doc, owner).map(Some)
}

/// 按 USD 类型名选（`2d.md` §5.4「按类型选」）：返回命中的节点。
pub fn select_by_type(doc: &Document3d, type_name: &str) -> Vec<NodeId> {
    let root = doc.scene.root;
    let Ok(nodes) = doc.scene.descendants(root) else {
        return Vec::new();
    };
    nodes
        .into_iter()
        .filter(|node| {
            doc.scene
                .node(*node)
                .ok()
                .and_then(|data| {
                    data.source
                        .as_ref()
                        .map(|s| s.type_name.as_deref() == Some(type_name))
                })
                .unwrap_or(false)
        })
        .collect()
}

/// 对象级变换：追加一条 `xformOp:translate`（`2d.md` §5.4「移动」）。
pub fn translate(doc: &mut Document3d, object: NodeId, offset: Vector3) -> Result<()> {
    push_op(doc, object, XformOp::Translate(offset))
}

/// 对象级旋转：追加一条 `xformOp:rotateQuat`（轴须归一，度数制）。
pub fn rotate(doc: &mut Document3d, object: NodeId, axis: Vector3, degrees: f64) -> Result<()> {
    let length = (axis.x * axis.x + axis.y * axis.y + axis.z * axis.z).sqrt();
    if !(length.is_finite() && length > f64::EPSILON) {
        return Err(Error3d::InvalidParam("tool: rotate needs a non-zero axis"));
    }
    let half = degrees.to_radians() / 2.0;
    let sin = half.sin();
    let quat = Quat {
        w: half.cos(),
        x: axis.x / length * sin,
        y: axis.y / length * sin,
        z: axis.z / length * sin,
    };
    push_op(doc, object, XformOp::Rotate(quat))
}

/// 对象级缩放：追加一条 `xformOp:scale`（`2d.md` §5.4「缩放」）。
pub fn scale(doc: &mut Document3d, object: NodeId, factor: Vector3) -> Result<()> {
    if factor.x == 0.0 || factor.y == 0.0 || factor.z == 0.0 {
        return Err(Error3d::InvalidParam("tool: scale factor must be non-zero"));
    }
    push_op(doc, object, XformOp::Scale(factor))
}

fn push_op(doc: &mut Document3d, object: NodeId, op: XformOp) -> Result<()> {
    object::view(doc, object)?;
    let node = doc.scene.node_mut(object)?;
    let NodeKind::Xform(ops) = &mut node.kind else {
        return Err(Error3d::InvalidParam("tool: object node is not an xform"));
    };
    ops.push(op);
    Ok(())
}

/// 建模工具的一步（参数各自带 `Default`，由调用方给具体值）。
pub enum ModelingOp {
    /// 挤出。
    Extrude(geom23_mesh::extrude::ExtrudeParams),
    /// 内插。
    Inset(geom23_mesh::inset::InsetParams),
    /// 倒角。
    Bevel(geom23_mesh::bevel::BevelParams),
    /// 切刀。
    Knife(geom23_mesh::knife::KnifeParams),
    /// 桥接。
    Bridge(geom23_mesh::bridge::BridgeParams),
    /// 连接。
    Connect(geom23_mesh::connect::ConnectParams),
    /// 分离。
    Split(geom23_mesh::split::SplitParams),
    /// 合并。
    Merge(geom23_mesh::merge::MergeParams),
    /// 补面。
    Fill(geom23_mesh::fill::FillParams),
    /// 删除元素。
    Delete(geom23_mesh::delete::DeleteParams),
    /// 翻面。
    Flip(geom23_mesh::flip::FlipParams),
    /// 平滑。
    Smooth(geom23_mesh::smooth::SmoothParams),
}

impl ModelingOp {
    /// 对应的工具项（用于分发）。
    pub fn tool(&self) -> ToolKind {
        match self {
            Self::Extrude(_) => ToolKind::Extrude,
            Self::Inset(_) => ToolKind::Extrude,
            Self::Bevel(_) => ToolKind::Bevel,
            Self::Knife(_) => ToolKind::Knife,
            Self::Bridge(_) => ToolKind::Bridge,
            Self::Connect(_) => ToolKind::Knife,
            Self::Split(_) => ToolKind::Separate,
            Self::Merge(_) => ToolKind::Merge,
            Self::Fill(_) => ToolKind::Extrude,
            Self::Delete(_) => ToolKind::Separate,
            Self::Flip(_) => ToolKind::Extrude,
            Self::Smooth(_) => ToolKind::Extrude,
        }
    }
}

/// 在对象网格上跑一步建模（`2d.md` §5.4「建模」）：执行归 `geom23_mesh`，
/// 本层只把结果写回节点并记一次改动。
pub fn apply_modeling(
    doc: &mut Document3d,
    object: NodeId,
    selection: &Selection,
    op: &ModelingOp,
) -> Result<MeshToolResult> {
    use geom23_mesh::tool::MeshTool;

    let mesh = object::mesh_mut(doc, object)?;
    let result = match op {
        ModelingOp::Extrude(params) => geom23_mesh::extrude::Extrude.apply(mesh, selection, params),
        ModelingOp::Inset(params) => geom23_mesh::inset::Inset.apply(mesh, selection, params),
        ModelingOp::Bevel(params) => geom23_mesh::bevel::Bevel.apply(mesh, selection, params),
        ModelingOp::Knife(params) => geom23_mesh::knife::Knife.apply(mesh, selection, params),
        ModelingOp::Bridge(params) => geom23_mesh::bridge::Bridge.apply(mesh, selection, params),
        ModelingOp::Connect(params) => geom23_mesh::connect::Connect.apply(mesh, selection, params),
        ModelingOp::Split(params) => geom23_mesh::split::Split.apply(mesh, selection, params),
        ModelingOp::Merge(params) => geom23_mesh::merge::Merge.apply(mesh, selection, params),
        ModelingOp::Fill(params) => geom23_mesh::fill::Fill.apply(mesh, selection, params),
        ModelingOp::Delete(params) => geom23_mesh::delete::Delete.apply(mesh, selection, params),
        ModelingOp::Flip(params) => geom23_mesh::flip::Flip.apply(mesh, selection, params),
        ModelingOp::Smooth(params) => geom23_mesh::smooth::Smooth.apply(mesh, selection, params),
    };
    match result {
        Ok(result) => {
            doc.mark_changed();
            Ok(result)
        }
        Err(err) => Err(Error3d::from(err)),
    }
}

/// 雕刻一次采样（`2d.md` §5.4「雕刻」：`geom23_mesh` 修改顶点，松开时提交）。
///
/// 本函数对应一次落笔/拖动采样：从对象网格建立 `SculptSession`，执行
/// [`SculptSession::stroke`]，成功后把当前网格写回节点并记一次文档改动；失败时
/// 会话只存在于局部，节点网格和 revision 都不会改变。
///
/// 连续拖动时，上层可在按下时建立会话、拖动时复用并在松开时统一写回；当前最小
/// 接线按「每次采样都提交」实现，撤销栈与整笔回退仍由后续 editor 命令层负责。
pub fn apply_sculpt(
    doc: &mut Document3d,
    object: NodeId,
    brush: &SculptBrush,
    hit: &SurfaceHit,
    delta: &StrokeDelta,
) -> Result<()> {
    let mesh = object::mesh_mut(doc, object)?.clone();
    let mut session = SculptSession::new(mesh);
    session.stroke(brush, hit, delta).map_err(Error3d::from)?;

    let updated = session.finish_stroke();
    *object::mesh_mut(doc, object)? = updated;
    doc.mark_changed();
    Ok(())
}

/// 会话结束后落到文档上的结果（`2d.md` §3 第 4 步结果的载体）。
#[derive(Clone, Debug, PartialEq)]
pub struct ToolResult {
    /// 用的工具。
    pub tool: ToolKind,
    /// 落点包围盒（`[min, max]`，屏幕坐标）。
    pub bounds: Option<[[f64; 2]; 2]>,
    /// 落点数。
    pub points: usize,
}

impl ToolResult {
    /// 由已完成的会话取出结果。
    pub fn from_session(session: &ToolSession) -> Result<Self> {
        if session.phase != ToolPhase::Finished {
            return Err(Error3d::InvalidParam("tool: session is not finished"));
        }
        Ok(Self {
            tool: session.tool,
            bounds: session.bounds(),
            points: session.points.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_lands_in_exactly_one_group() {
        use ToolGroup::*;
        assert_eq!(ToolKind::PointSelect.group(), Selection);
        assert_eq!(ToolKind::Rotate.group(), Transform);
        assert_eq!(ToolKind::LoopCut.group(), Modeling);
        assert_eq!(ToolKind::Cylinder.group(), Primitive);
        assert_eq!(ToolKind::Sculpt.group(), Sculpt);
        assert_eq!(ToolKind::Measure.group(), Scene);
    }

    #[test]
    fn primitives_map_to_object_kinds() {
        assert_eq!(ToolKind::Sphere.primitive(), Some(PrimitiveKind::Sphere));
        assert_eq!(ToolKind::Move.primitive(), None);
    }

    #[test]
    fn modeling_tools_reject_object_level_selection() {
        let doc = Document3d::new().unwrap();
        assert!(matches!(
            ToolSession::begin(&doc, ToolKind::Extrude, SelectMode::Object),
            Err(Error3d::InvalidParam(_))
        ));
        assert!(ToolSession::begin(&doc, ToolKind::Extrude, SelectMode::Face).is_ok());
    }

    #[test]
    fn session_walks_preview_finish_and_cancel() {
        let doc = Document3d::new().unwrap();
        let mut session =
            ToolSession::begin(&doc, ToolKind::BoxSelect, SelectMode::Object).unwrap();
        assert_eq!(session.phase, ToolPhase::Preview);
        session.press([4.0, 6.0]).unwrap();
        session.drag([1.0, 2.0]).unwrap();
        session.drag([8.0, 9.0]).unwrap();
        assert_eq!(session.bounds(), Some([[1.0, 2.0], [8.0, 9.0]]));
        session.finish().unwrap();
        let outcome = ToolResult::from_session(&session).unwrap();
        assert_eq!(outcome.tool, ToolKind::BoxSelect);
        assert_eq!(outcome.points, 3);
        assert!(session.cancel().is_err(), "结束后不许再取消");
    }

    #[test]
    fn cancel_clears_the_preview_and_document() {
        let doc = Document3d::new().unwrap();
        let mut session = ToolSession::begin(&doc, ToolKind::Move, SelectMode::Object).unwrap();
        session.press([0.0, 0.0]).unwrap();
        session.cancel().unwrap();
        assert_eq!(session.phase, ToolPhase::Cancelled);
        assert!(session.points().is_empty());
        assert!(matches!(
            ToolResult::from_session(&session),
            Err(Error3d::InvalidParam(_))
        ));
    }

    #[test]
    fn transform_ops_are_appended_to_the_object() {
        use crate::object;
        use geom23_contracts::mesh::Mesh;
        let mut doc = Document3d::new().unwrap();
        let made = object::create_with_mesh(&mut doc, Mesh::new(), "Cube1").unwrap();
        translate(
            &mut doc,
            made.node,
            Vector3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        )
        .unwrap();
        rotate(
            &mut doc,
            made.node,
            Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            90.0,
        )
        .unwrap();
        scale(
            &mut doc,
            made.node,
            Vector3 {
                x: 2.0,
                y: 2.0,
                z: 2.0,
            },
        )
        .unwrap();
        let ops: Vec<_> = doc
            .scene
            .node(made.node)
            .unwrap()
            .xform_ops()
            .unwrap()
            .identifiers();
        assert_eq!(ops.len(), 3);
        assert_eq!(ops[0], "xformOp:translate");
        assert_eq!(ops[1], "xformOp:rotateQuat");
    }

    #[test]
    fn empty_selection_is_reported_as_a_parameter_error() {
        let mut doc = Document3d::new().unwrap();
        let made =
            crate::object::create_with_mesh(&mut doc, geom23_contracts::mesh::Mesh::new(), "M")
                .unwrap();
        let selection = Selection::new();
        let op = ModelingOp::Extrude(geom23_mesh::extrude::ExtrudeParams::default());

        let err = apply_modeling(&mut doc, made.node, &selection, &op).unwrap_err();
        assert!(matches!(
            err,
            Error3d::InvalidParam(text) if text.contains("empty selection")
        ));
    }

    #[test]
    fn sculpt_stroke_moves_vertices_and_commits_the_mesh() {
        let mut doc = Document3d::new().unwrap();
        let made = crate::object::create(&mut doc, PrimitiveKind::Cube, "Cube1").unwrap();
        let before = object::mesh_of(&doc, made.node).unwrap().clone();
        let revision_before = doc.revision();

        let brush = SculptBrush {
            radius: 10.0,
            strength: 0.1,
            ..SculptBrush::default()
        };
        let hit = SurfaceHit {
            point: [0.0, 0.0, 1.0],
            normal: [0.0, 0.0, 1.0],
            face: 0,
        };
        apply_sculpt(&mut doc, made.node, &brush, &hit, &StrokeDelta::default()).unwrap();

        let after = object::mesh_of(&doc, made.node).unwrap();
        assert_eq!(after.face_count(), before.face_count());
        assert_eq!(
            after.face_vertex_indices, before.face_vertex_indices,
            "雕刻只动顶点，不能改拓扑"
        );
        assert!(
            after
                .points
                .iter()
                .zip(before.points.iter())
                .any(|(next, previous)| (next[2] - previous[2]).abs() > f64::EPSILON),
            "笔刷范围内应至少有一个顶点移动"
        );
        assert!(
            after
                .points
                .iter()
                .zip(before.points.iter())
                .all(|(next, previous)| next[2] > previous[2]),
            "正面命中且法线朝 +Z 时，范围内顶点应向 +Z 移动"
        );
        assert_eq!(doc.revision(), revision_before + 1);

        let invalid_brush = SculptBrush {
            radius: 0.0,
            ..SculptBrush::default()
        };
        let invalid_err = apply_sculpt(
            &mut doc,
            made.node,
            &invalid_brush,
            &hit,
            &StrokeDelta::default(),
        )
        .unwrap_err();
        assert!(matches!(invalid_err, Error3d::InvalidParam(_)));
        assert_eq!(
            doc.revision(),
            revision_before + 1,
            "非法落笔不得产生第二次提交"
        );
    }

    #[test]
    fn flip_and_smooth_run_through_the_mesh_tools() {
        use geom23_mesh::flip::{Flip, FlipParams};
        use geom23_mesh::smooth::{Smooth, SmoothParams};

        let mut doc = Document3d::new().unwrap();
        let made =
            crate::object::create(&mut doc, crate::object::PrimitiveKind::Cube, "C1").unwrap();
        let before = crate::object::mesh_of(&doc, made.node).unwrap().clone();

        // 整份翻面（不选面 → selected_only 关掉）。
        let flip = ModelingOp::Flip(FlipParams {
            selected_only: false,
            recalc_outward: false,
        });
        apply_modeling(&mut doc, made.node, &Selection::new(), &flip).unwrap();
        let flipped = crate::object::mesh_of(&doc, made.node).unwrap().clone();
        assert_ne!(flipped.face_vertex_indices, before.face_vertex_indices);

        // 平滑一次：点动了、面数不变。
        let smooth = ModelingOp::Smooth(SmoothParams {
            iterations: 1,
            factor: 0.25,
            preserve_boundary: true,
        });
        apply_modeling(&mut doc, made.node, &Selection::new(), &smooth).unwrap();
        let smoothed = crate::object::mesh_of(&doc, made.node).unwrap();
        assert_eq!(smoothed.face_count(), before.face_count());
        assert_ne!(smoothed.points, flipped.points);
        // 工具本身没被绕过：两个工具的单例还能直接用。
        let _ = Flip;
        let _ = Smooth;
    }
}
