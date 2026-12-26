// 代码风格鸿蒙化
// USD 涉及：流程仍包含 USD 读写操作；本次扩展网格导出对象集合与雕刻落笔参数。
//! 操作流程：规定各类操作依次调用哪些模块（`2d.md` §5.1 §5.3 §5.5）。
//!
//! 一次操作只走这里登记的那条顺序，不临时插步骤（十行提醒 5）。顺序表来自
//! `2d.md` §3 的六步总流程与 §5.3 / §5.4 / §5.5 的逐操作表；六步中的
//! `begin_operation` / `commit` / `cancel_operation` / `mark_changed` 由
//! `geom23_editor` 提供，因此流程里统一记为 [`Step::Editor`]。
//!
//! 操作**带参数**：参数就是用户那一下操作的实际输入（建什么、改哪个、名字是什么），
//! 落库由 [`run`] 按顺序派发到 `object` / `tool` / `document`。

use geom23_contracts::camera::{CameraParams, Projection};
use geom23_contracts::format::FormatId;
use geom23_mesh::brush::SculptBrush;
use geom23_mesh::sculpt::{StrokeDelta, SurfaceHit};
use geom23_scene3d::binding::LightBinding;
use geom23_scene3d::node::{NodeId, NodeKind};
use geom23_scene3d::object::UsdNodeSpec;
use geom23_scene3d::pick::Viewport;
use geom23_scene3d::xform_op::XformOps;

use crate::document::Document3d;
use crate::error::{Error3d, Result};
use crate::object::{self, PrimitiveKind, SceneObject};
use crate::tool::{self, ModelingOp};

/// 流程里可出现的模块调用点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// 本层 `document`：建档、USD 读写、导出。
    Document3d,
    /// 本层 `object`：对象增删与属性。
    Object,
    /// 本层 `tool`：工具预览与出结果。
    Tool,
    /// `geom23_scene3d`：节点树、变换、包围盒、拾取、渲染数据。
    Scene3d,
    /// `geom23_mesh`：网格生成、建模、雕刻、导出。
    Mesh,
    /// `geom23_usd`：USD 数据模型与读写。
    Usd,
    /// `geom23_anim`：动画采样与骨骼。
    Anim,
    /// `geom23_ui_scene`：视图、坐标换算、屏幕拾取、手柄。
    UiScene,
    /// `geom23_editor`：`begin_operation` / `commit` / `cancel_operation` / `mark_changed`。
    Editor,
    /// `geom23_kernel`：把工作登记进当前帧。
    Kernel,
}

/// 一次 3D 编辑操作（`2d.md` §5.3 对象操作 + §5.4 工具结果 + §5.5 文档操作）。
///
/// 参数就是用户那一下的输入；不带参数的文档级操作直接作为单元变体。
pub enum Operation {
    /// 新建文档。
    NewDocument,
    /// 打开 USD（文件路径）。
    OpenUsd(String),
    /// 保存 USD。
    SaveUsd,
    /// 导出选中对象的网格（对象节点列表 + 目标格式）。
    ExportMesh(Vec<NodeId>, FormatId),
    /// 新建对象（原始体 + 名字）。
    CreateObject(PrimitiveKind, String),
    /// 复制对象。
    DuplicateObject(NodeId),
    /// 删除对象。
    DeleteObject(NodeId),
    /// 改名。
    RenameObject(NodeId, String),
    /// 改父子。
    ReparentObject(NodeId, NodeId),
    /// 变换对象（整份 `xformOpOrder`）。
    TransformObject(NodeId, XformOps),
    /// 显示与隐藏。
    SetVisibility(NodeId, bool),
    /// 屏幕点选（相机参数 + 视口 + 屏幕点）。
    Select(CameraParams, Viewport, [f64; 2]),
    /// 按 USD 类型名选。
    SelectByType(String),
    /// 建模。
    Model(NodeId, ModelingOp),
    /// 雕刻一次落笔/拖动采样（对象、笔刷、命中点、位移增量）。
    Sculpt(NodeId, SculptBrush, SurfaceHit, StrokeDelta),
    /// 加入相机。
    AddCamera(String),
    /// 加入灯光。
    AddLight(String),
    /// 测量。
    Measure,
}

const NEW_DOCUMENT: &[Step] = &[Step::Document3d, Step::Scene3d, Step::UiScene, Step::Kernel];
const OPEN_USD: &[Step] = &[
    Step::Document3d,
    Step::Usd,
    Step::Scene3d,
    Step::Editor,
    Step::UiScene,
];
const SAVE_USD: &[Step] = &[Step::Scene3d, Step::Usd, Step::Document3d];
const EXPORT_MESH: &[Step] = &[Step::Mesh, Step::Document3d];
const CREATE_OBJECT: &[Step] = &[
    Step::Mesh,
    Step::Scene3d,
    Step::Object,
    Step::Editor,
    Step::Kernel,
];
const DUPLICATE_OBJECT: &[Step] = &[
    Step::Mesh,
    Step::Scene3d,
    Step::Object,
    Step::Editor,
    Step::Kernel,
];
const DELETE_OBJECT: &[Step] = &[Step::Scene3d, Step::Object, Step::Editor, Step::Kernel];
const RENAME_OBJECT: &[Step] = &[Step::Scene3d, Step::Object, Step::Editor, Step::Kernel];
const REPARENT_OBJECT: &[Step] = &[Step::Scene3d, Step::Object, Step::Editor, Step::Kernel];
const TRANSFORM_OBJECT: &[Step] = &[
    Step::UiScene,
    Step::Tool,
    Step::Scene3d,
    Step::Object,
    Step::Editor,
    Step::Kernel,
];
const SET_VISIBILITY: &[Step] = &[Step::Scene3d, Step::Object, Step::Editor, Step::Kernel];
const SELECT: &[Step] = &[
    Step::UiScene,
    Step::Scene3d,
    Step::Tool,
    Step::Editor,
    Step::Kernel,
];
const MODEL: &[Step] = &[
    Step::UiScene,
    Step::Tool,
    Step::Mesh,
    Step::Scene3d,
    Step::Object,
    Step::Editor,
    Step::Kernel,
];
const SCULPT: &[Step] = &[
    Step::UiScene,
    Step::Tool,
    Step::Mesh,
    Step::Scene3d,
    Step::Editor,
    Step::Kernel,
];
const ADD_CAMERA: &[Step] = &[Step::Scene3d, Step::Object, Step::Editor, Step::Kernel];
const ADD_LIGHT: &[Step] = &[Step::Scene3d, Step::Object, Step::Editor, Step::Kernel];
const MEASURE: &[Step] = &[Step::UiScene, Step::Tool, Step::Scene3d, Step::Kernel];

/// 某条操作的模块调用顺序。
pub fn flow_for(op: &Operation) -> &'static [Step] {
    match op {
        Operation::NewDocument => NEW_DOCUMENT,
        Operation::OpenUsd(_) => OPEN_USD,
        Operation::SaveUsd => SAVE_USD,
        Operation::ExportMesh(..) => EXPORT_MESH,
        Operation::CreateObject(..) => CREATE_OBJECT,
        Operation::DuplicateObject(_) => DUPLICATE_OBJECT,
        Operation::DeleteObject(_) => DELETE_OBJECT,
        Operation::RenameObject(..) => RENAME_OBJECT,
        Operation::ReparentObject(..) => REPARENT_OBJECT,
        Operation::TransformObject(..) => TRANSFORM_OBJECT,
        Operation::SetVisibility(..) => SET_VISIBILITY,
        Operation::Select(..) | Operation::SelectByType(_) => SELECT,
        Operation::Model(..) => MODEL,
        Operation::Sculpt(..) => SCULPT,
        Operation::AddCamera(_) => ADD_CAMERA,
        Operation::AddLight(_) => ADD_LIGHT,
        Operation::Measure => MEASURE,
    }
}

/// 一条操作跑完能交回的东西（按操作类型只填对应那一项）。
#[derive(Default)]
pub struct RunOutput {
    /// 新建 / 选中的对象。
    pub object: Option<SceneObject>,
    /// 命中的节点（按类型选）。
    pub nodes: Vec<NodeId>,
    /// 文件级字节（保存 / 导出）。
    pub bytes: Option<Vec<u8>>,
    /// USD prim 描述（保存前的手上成果）。
    pub specs: Option<Vec<UsdNodeSpec>>,
}

/// 按 [`flow_for`] 的顺序执行一条操作。
///
/// 每一步只调它那一层：网格由 `geom23_mesh` 生成、节点由 `geom23_scene3d` 组织、
/// 文件由 `geom23_usd` 写入；那一层没通的步骤原样返回它的 `Unsupported`。
pub fn run(doc: &mut Document3d, op: Operation) -> Result<RunOutput> {
    match op {
        Operation::NewDocument => {
            *doc = Document3d::new()?;
            doc.mark_changed();
            Ok(RunOutput::default())
        }
        Operation::OpenUsd(_) => Err(Error3d::Unsupported(
            "pipeline: OpenUsd 的字节由上层（l5_geom23_io）读文件后传 Document3d::open_usd，L4 不碰文件系统",
        )),
        Operation::SaveUsd => {
            let bytes = doc.save_usd()?;
            Ok(RunOutput {
                bytes: Some(bytes),
                specs: Some(doc.save_usd_specs()?),
                ..RunOutput::default()
            })
        }
        Operation::ExportMesh(objects, format) => {
            let bytes = doc.export_mesh(&objects, format)?;
            Ok(RunOutput {
                bytes: Some(bytes),
                ..RunOutput::default()
            })
        }
        Operation::CreateObject(kind, name) => {
            let object = object::create(doc, kind, &name)?;
            doc.mark_changed();
            Ok(RunOutput {
                object: Some(object),
                ..RunOutput::default()
            })
        }
        Operation::DuplicateObject(node) => {
            let object = object::duplicate(doc, node)?;
            doc.mark_changed();
            Ok(RunOutput {
                object: Some(object),
                ..RunOutput::default()
            })
        }
        Operation::DeleteObject(node) => {
            object::delete(doc, node)?;
            doc.mark_changed();
            Ok(RunOutput::default())
        }
        Operation::RenameObject(node, name) => {
            object::rename(doc, node, &name)?;
            doc.mark_changed();
            Ok(RunOutput::default())
        }
        Operation::ReparentObject(node, parent) => {
            object::reparent(doc, node, parent)?;
            doc.mark_changed();
            Ok(RunOutput::default())
        }
        Operation::TransformObject(node, ops) => {
            object::set_transform(doc, node, ops)?;
            doc.mark_changed();
            Ok(RunOutput::default())
        }
        Operation::SetVisibility(node, visible) => {
            object::set_visible(doc, node, visible)?;
            doc.mark_changed();
            Ok(RunOutput::default())
        }
        Operation::Select(camera, viewport, point) => {
            let object = tool::pick_object(doc, &camera, &viewport, point)?;
            Ok(RunOutput {
                object,
                ..RunOutput::default()
            })
        }
        Operation::SelectByType(type_name) => Ok(RunOutput {
            nodes: tool::select_by_type(doc, &type_name),
            ..RunOutput::default()
        }),
        Operation::Model(node, op) => {
            // 选择集归 `geom23_editor`；这里按「当前对象全部元素」起步，
            // 元素级选择接通后由 editor 传进来（见协作看板）。
            let selection = geom23_mesh::select::Selection::new();
            tool::apply_modeling(doc, node, &selection, &op)?;
            Ok(RunOutput::default())
        }
        Operation::Sculpt(node, brush, hit, delta) => {
            tool::apply_sculpt(doc, node, &brush, &hit, &delta)?;
            Ok(RunOutput::default())
        }
        Operation::AddCamera(name) => add_camera(doc, &name),
        Operation::AddLight(name) => add_light(doc, &name),
        Operation::Measure => Err(Error3d::Unsupported(
            "pipeline: measure (ui_scene ray and readout are not wired)",
        )),
    }
}

/// 加入一台相机（默认透视、50°、0.1–1000）。
fn add_camera(doc: &mut Document3d, name: &str) -> Result<RunOutput> {
    let params = CameraParams {
        projection: Projection::Perspective,
        horizontal_fov_deg: 50.0,
        clipping_range: (0.1, 1000.0),
        focus_distance: 10.0,
        f_stop: 0.0,
    };
    let node = add_named(doc, name, "Camera", NodeKind::Camera(params))?;
    doc.mark_changed();
    Ok(RunOutput {
        nodes: vec![node],
        ..RunOutput::default()
    })
}

/// 加入一盏灯（`LightBinding::default`）。
fn add_light(doc: &mut Document3d, name: &str) -> Result<RunOutput> {
    let node = add_named(doc, name, "Light", NodeKind::Light(LightBinding::default()))?;
    doc.mark_changed();
    Ok(RunOutput {
        nodes: vec![node],
        ..RunOutput::default()
    })
}

fn add_named(doc: &mut Document3d, name: &str, type_name: &str, kind: NodeKind) -> Result<NodeId> {
    if name.trim().is_empty() {
        return Err(Error3d::InvalidParam("pipeline: empty name"));
    }
    if name_taken(doc, name) {
        return Err(Error3d::InvalidParam("pipeline: duplicate name"));
    }
    let root = doc.scene.root;
    let node = doc.scene.add_child(root, kind)?;
    let path = geom23_usd::path::SdfPath::parse(&format!("/World/{name}"))?;
    doc.scene.node_mut(node)?.source =
        Some(geom23_scene3d::node::UsdPrimRef::with_type(path, type_name));
    Ok(node)
}

/// 名字是否已被某个节点的 prim 路径占用（相机 / 灯光 / 对象共用同一个 `/World` 命名空间）。
fn name_taken(doc: &Document3d, name: &str) -> bool {
    let root = doc.scene.root;
    let Ok(nodes) = doc.scene.descendants(root) else {
        return false;
    };
    nodes.into_iter().any(|node| {
        doc.scene
            .node(node)
            .ok()
            .and_then(|data| {
                data.source
                    .as_ref()
                    .map(|source| source.path.name() == Some(name))
            })
            .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::mesh::Mesh;

    fn sample_mesh() -> Mesh {
        Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        }
    }

    fn doc_with_object() -> (Document3d, SceneObject) {
        let mut doc = Document3d::new().unwrap();
        let object = object::create_with_mesh(&mut doc, sample_mesh(), "Cube1").unwrap();
        (doc, object)
    }

    fn every_operation() -> Vec<Operation> {
        vec![
            Operation::NewDocument,
            Operation::OpenUsd("a.usda".to_string()),
            Operation::SaveUsd,
            Operation::ExportMesh(vec![NodeId::from_index(0)], FormatId::USDA),
            Operation::CreateObject(PrimitiveKind::Cube, "C".to_string()),
            Operation::DuplicateObject(NodeId::from_index(0)),
            Operation::DeleteObject(NodeId::from_index(0)),
            Operation::RenameObject(NodeId::from_index(0), "n".to_string()),
            Operation::ReparentObject(NodeId::from_index(0), NodeId::from_index(0)),
            Operation::TransformObject(NodeId::from_index(0), XformOps::new()),
            Operation::SetVisibility(NodeId::from_index(0), true),
            Operation::SelectByType("Mesh".to_string()),
            Operation::Sculpt(
                NodeId::from_index(0),
                SculptBrush::default(),
                SurfaceHit {
                    point: [0.0, 0.0, 0.0],
                    normal: [0.0, -1.0, 0.0],
                    face: 0,
                },
                StrokeDelta::default(),
            ),
            Operation::AddCamera("Cam".to_string()),
            Operation::AddLight("Key".to_string()),
            Operation::Measure,
        ]
    }

    #[test]
    fn every_operation_has_a_flow() {
        for op in every_operation() {
            assert!(!flow_for(&op).is_empty(), "有操作没有流程");
        }
    }

    #[test]
    fn editing_flows_go_through_editor_and_kernel() {
        for op in [
            Operation::CreateObject(PrimitiveKind::Cube, "C".to_string()),
            Operation::AddLight("L".to_string()),
        ] {
            let flow = flow_for(&op);
            assert!(flow.contains(&Step::Editor));
            assert_eq!(flow.last(), Some(&Step::Kernel));
        }
    }

    #[test]
    fn usd_flows_match_the_document_table() {
        assert_eq!(flow_for(&Operation::OpenUsd(String::new()))[1], Step::Usd);
        assert_eq!(flow_for(&Operation::SaveUsd)[1], Step::Usd);
        assert_eq!(
            flow_for(&Operation::ExportMesh(
                vec![NodeId::from_index(0)],
                FormatId::USDA
            ))[0],
            Step::Mesh
        );
    }

    #[test]
    fn object_operations_land_on_the_tree() {
        let (mut doc, object) = doc_with_object();
        assert_eq!(object::count(&doc), 1);

        let renamed = run(
            &mut doc,
            Operation::RenameObject(object.node, "Box".to_string()),
        )
        .unwrap();
        assert!(renamed.nodes.is_empty());
        assert!(object::find(&doc, "Box").is_some());

        run(&mut doc, Operation::SetVisibility(object.node, false)).unwrap();
        assert!(!doc.scene.node(object.node).unwrap().visible);

        let copied = run(&mut doc, Operation::DuplicateObject(object.node)).unwrap();
        assert_eq!(copied.object.unwrap().name, "BoxCopy");
        assert_eq!(object::count(&doc), 2);

        run(&mut doc, Operation::DeleteObject(object.node)).unwrap();
        assert_eq!(object::count(&doc), 1);
    }

    #[test]
    fn primitive_creation_evaluates_through_the_mesh_crate() {
        let mut doc = Document3d::new().unwrap();
        let output = run(
            &mut doc,
            Operation::CreateObject(PrimitiveKind::Cube, "C".to_string()),
        )
        .unwrap();
        assert!(
            output.nodes.is_empty(),
            "CreateObject 只回文档变更，不回节点列表"
        );
        assert_eq!(object::count(&doc), 1);
    }

    #[test]
    fn usd_save_returns_bytes_alongside_specs() {
        let (mut doc, _) = doc_with_object();
        let output = run(&mut doc, Operation::SaveUsd).unwrap();
        let bytes = output.bytes.expect("SaveUsd 要给出字节");
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with("#usda 1.0"));
        assert!(text.contains("point3f[] points"));
        // `/World` + 对象 + 网格子节点
        assert_eq!(doc.save_usd_specs().unwrap().len(), 3);
    }

    #[test]
    fn export_operation_uses_selected_object_nodes() {
        let (mut doc, object) = doc_with_object();
        let revision_before = doc.revision();

        let output = run(
            &mut doc,
            Operation::ExportMesh(vec![object.node], FormatId::OBJ),
        )
        .unwrap();
        let text = String::from_utf8(output.bytes.unwrap()).unwrap();

        assert!(text.starts_with("o Cube1\n"));
        assert_eq!(
            text.lines().filter(|line| line.starts_with("v ")).count(),
            3
        );
        assert_eq!(
            text.lines().filter(|line| line.starts_with("f ")).count(),
            1
        );
        assert_eq!(doc.revision(), revision_before);
    }

    #[test]
    fn sculpt_operation_runs_through_the_mesh_session() {
        let (mut doc, object) = doc_with_object();
        let before = object::mesh_of(&doc, object.node).unwrap().clone();

        run(
            &mut doc,
            Operation::Sculpt(
                object.node,
                SculptBrush {
                    radius: 10.0,
                    strength: 0.1,
                    ..SculptBrush::default()
                },
                SurfaceHit {
                    point: [0.0, 0.0, 0.0],
                    normal: [0.0, -1.0, 0.0],
                    face: 0,
                },
                StrokeDelta::default(),
            ),
        )
        .unwrap();

        let after = object::mesh_of(&doc, object.node).unwrap();
        assert_eq!(after.face_count(), before.face_count());
        assert!(after
            .points
            .iter()
            .zip(before.points.iter())
            .any(|(next, previous)| (next[1] - previous[1]).abs() > f64::EPSILON));
    }

    #[test]
    fn usd_open_points_at_the_upper_layer_reader() {
        let (mut doc, _) = doc_with_object();
        assert!(matches!(
            run(&mut doc, Operation::OpenUsd("a.usda".to_string())),
            Err(Error3d::Unsupported(_))
        ));
    }

    #[test]
    fn camera_and_light_can_be_added() {
        let mut doc = Document3d::new().unwrap();
        let cam = run(&mut doc, Operation::AddCamera("Cam".to_string())).unwrap();
        assert_eq!(cam.nodes.len(), 1);
        assert!(matches!(
            doc.scene.kind(cam.nodes[0]),
            Ok(NodeKind::Camera(_))
        ));
        let light = run(&mut doc, Operation::AddLight("Key".to_string())).unwrap();
        assert!(matches!(
            doc.scene.kind(light.nodes[0]),
            Ok(NodeKind::Light(_))
        ));
        assert!(matches!(
            run(&mut doc, Operation::AddCamera("Cam".to_string())),
            Err(Error3d::InvalidParam(_))
        ));
    }

    #[test]
    fn select_by_type_finds_bound_prims() {
        let (mut doc, _) = doc_with_object();
        let found = run(&mut doc, Operation::SelectByType("Mesh".to_string())).unwrap();
        assert_eq!(found.nodes.len(), 1);
    }
}
