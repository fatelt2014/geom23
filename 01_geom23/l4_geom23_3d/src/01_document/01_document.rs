// 代码风格鸿蒙化
// USD 涉及：本文件同时包含 USD 场景读写；本次仅接通网格导出的对象选择与格式分派。
//! 文档：新建、打开与保存 USD、导出网格（`2d.md` §5.1 §5.5）。
//!
//! 文档本身只持「一棵 3D 场景树 + 来源路径」；USD 读写归 `geom23_usd`、
//! 网格生成与导出归 `geom23_mesh`、节点树组织归 `geom23_scene3d`。
//!
//! 两条通路：
//!
//! | 通路 | 入口 | 说明 |
//! | --- | --- | --- |
//! | 描述级 | [`Document3d::open_usd_specs`] / [`Document3d::save_usd_specs`] | 节点树 ⇄ `UsdNodeSpec`（走 `geom23_scene3d` 的 `read_from_usd` / `write_to_usd`） |
//! | 文件级 | [`Document3d::open_usd`] / [`Document3d::save_usd`] | `.usda` 字节 ⇄ `geom23_usd::Stage`，中间过一层 `UsdNodeSpec` 桥 |
//!
//! 桥在两侧各读一次真数据：保存时按 `UsdNodeSpec` 逐 prim 调 `geom23_usd` 的 schema
//! 写出（网格 / 变换 / 相机 / 灯光 / 材质绑定）；打开时按 prim 的类型名把属性读回
//! `UsdNodeSpec`。本层仍不认识的类型只留「路径 + 类型名」，保存时原样写回。

use geom23_contracts::format::FormatId;
use geom23_mesh::io::NamedMesh;
use geom23_scene3d::node::NodeId;
use geom23_scene3d::object::{read_from_usd, write_to_usd, UsdNodeSpec};
use geom23_scene3d::scene::Scene3d;
use geom23_scene3d::xform_op::{XformOp, XformOps};
use geom23_usd::path::SdfPath;
use geom23_usd::prim::Prim;
use geom23_usd::stage::{Stage, DEFAULT_VERSION};

use crate::error::{Error3d, Result};
use crate::object;

/// 文档来源。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentSource {
    /// 新建，没有来源文件。
    New,
    /// 从 USD 文件打开（保存的是文件路径）。
    Usd(String),
}

/// 一份 3D 文档。
#[derive(Clone, Debug)]
pub struct Document3d {
    /// 场景树（组织归 `geom23_scene3d`）。
    pub scene: Scene3d,
    source: DocumentSource,
    revision: u64,
}

impl Document3d {
    /// 新建：建立空的 3D 场景（`2d.md` §5.5「新建」）。
    pub fn new() -> Result<Self> {
        Ok(Self {
            scene: Scene3d::new(),
            source: DocumentSource::New,
            revision: 0,
        })
    }

    /// 文档来源。
    pub fn source(&self) -> &DocumentSource {
        &self.source
    }

    /// 文档改动计数（任何改动都 +1，`2d.md` §3 的 `mark_changed` 由上层调用）。
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 记一次改动。
    pub fn mark_changed(&mut self) {
        self.revision += 1;
        self.scene.touch();
    }

    /// 打开 USD：`.usda` 字节 → `geom23_usd::Stage` → prim 描述 → 节点树
    /// （`2d.md` §5.5）。
    ///
    /// 只认 `.usda` 文本层（二进制 `.usdc` / 包 `.usdz` 由 `geom23_usd` 报 `Unsupported`，
    /// 本层不换口径）。
    pub fn open_usd(bytes: &[u8], path: &str) -> Result<Self> {
        let text = core::str::from_utf8(bytes)
            .map_err(|_| Error3d::InvalidParam("document: .usda 必须是 UTF-8 文本"))?;
        let stage = Stage::from_text(text, path)?;
        let specs = specs_from_stage(&stage)?;
        Self::open_usd_specs(&specs, path)
    }

    /// 把 `geom23_usd` 读出的 prim 描述装成文档（`2d.md` §5.5 第二步）。
    ///
    /// 描述 → 节点树归 `geom23_scene3d::object::read_from_usd`，本层只起文档、记来源。
    pub fn open_usd_specs(specs: &[UsdNodeSpec], path: &str) -> Result<Self> {
        let mut doc = Self::new()?;
        let root = doc.scene.root;
        read_from_usd(&mut doc.scene, root, specs)?;
        doc.source = DocumentSource::Usd(path.to_string());
        Ok(doc)
    }

    /// 保存 USD：场景 → prim 描述 → `geom23_usd::Stage` → `.usda` 字节
    /// （`2d.md` §5.5：不支持的内容原样保留）。
    ///
    /// 变换一律经 `geom23_usd::xform::Xformable` 落盘：translate / rotateXYZ / scale 三件套
    /// 与 `xformOp:transform`（整矩阵 `matrix4d`）都写得进去。
    pub fn save_usd(&self) -> Result<Vec<u8>> {
        let specs = self.save_usd_specs()?;
        let mut stage = Stage::create()?;
        for spec in &specs {
            let prim = stage.define_prim(spec.path.as_str(), &spec.type_name)?;
            if let Some(xform) = &spec.xform {
                write_xform(&prim, xform)?;
            }
            if let Some(mesh) = &spec.mesh {
                geom23_usd::mesh_schema::UsdMesh::new(&prim).write(mesh)?;
            }
            if let Some(camera) = &spec.camera {
                geom23_usd::camera::write(&prim, camera)?;
            }
            if let Some(light) = &spec.light {
                geom23_usd::light::set_intensity(&prim, light.intensity)?;
                geom23_usd::light::set_color(&prim, light.color)?;
            }
            if let Some(material) = &spec.material {
                if let Some(target) = &material.path {
                    geom23_usd::material::bind_material(&prim, target)?;
                }
            }
        }
        let text = stage.to_text(DEFAULT_VERSION)?;
        Ok(text.into_bytes())
    }

    /// 场景 → prim 描述列表（`2d.md` §5.5 第一步）。
    ///
    /// 起点固定为 `/World`；本层不认识的 USD 类型由 `read_from_usd` 侧留成空节点 +
    /// 原类型名，写出来照样是原类型名，不丢数据。
    pub fn save_usd_specs(&self) -> Result<Vec<UsdNodeSpec>> {
        let root = self.scene.root;
        let path = SdfPath::parse("/World").map_err(Error3d::from)?;
        write_to_usd(&self.scene, root, &path).map_err(Error3d::from)
    }

    /// 导出网格：按传入的对象节点取本地网格、组装 [`NamedMesh`]，再交给
    /// `geom23_mesh::io` 按格式写出（`2d.md` §5.5）。
    ///
    /// 节点不存在、传入网格子节点或其他非对象节点时直接报错，不静默跳过。
    /// 导出是只读操作：不写场景、不增加文档 revision。当前 OBJ 可写出；
    /// glTF/GLB/FBX 等格式的归属与未完成原因由下层错误明确返回。
    pub fn export_mesh(&self, objects: &[NodeId], format: FormatId) -> Result<Vec<u8>> {
        let mut named_meshes = Vec::with_capacity(objects.len());
        for object_id in objects {
            let view = object::view(self, *object_id)?;
            let mesh = object::mesh_of(self, view.node)?;
            named_meshes.push(NamedMesh::new(view.name, mesh.clone()));
        }
        geom23_mesh::io::export(format, &named_meshes).map_err(Error3d::from)
    }

    /// 场景里能写进 USD 的 prim 数（验收用）。
    pub fn prim_count(&self) -> usize {
        self.save_usd_specs().map(|specs| specs.len()).unwrap_or(0)
    }
}

/// `Stage` → prim 描述列表（文件级打开的桥）。
fn specs_from_stage(stage: &Stage) -> Result<Vec<UsdNodeSpec>> {
    let mut specs = Vec::new();
    for path in stage.prim_paths() {
        if path.is_root() {
            continue;
        }
        let prim = stage.prim_at(path.as_str())?;
        let type_name = prim.type_name()?;
        let mut spec = UsdNodeSpec::new(path.clone(), type_name.clone());
        match type_name.as_str() {
            "Mesh" => {
                if prim.attr("points").has_value()? {
                    spec.mesh = Some(geom23_usd::mesh_schema::UsdMesh::new(&prim).read()?);
                }
            }
            "Camera" => spec.camera = Some(geom23_usd::camera::read(&prim)?),
            "Xform" | "Scope" => spec.xform = Some(read_xform(&prim)?),
            _ => {
                // 灯光类型名不在本层白名单里也会走到这一支：能读强度/颜色就当灯光。
                if let Ok(kind) = geom23_usd::light::kind(&prim) {
                    let intensity = geom23_usd::light::intensity(&prim)?;
                    let color = geom23_usd::light::color(&prim)?;
                    spec.light = Some(geom23_scene3d::binding::LightBinding {
                        kind,
                        intensity,
                        color,
                    });
                } else {
                    spec.unsupported = true;
                }
            }
        }
        if let Some(target) = geom23_usd::material::material_binding(&prim)? {
            let name = target.name().unwrap_or_default().to_string();
            spec.material = Some(geom23_scene3d::binding::MaterialRef::with_path(
                name, target,
            ));
        }
        specs.push(spec);
    }
    Ok(specs)
}

/// 变换堆栈 → `xformOp:*` 属性（交给 `geom23_usd` 的 xform schema，本层不手拼属性名）。
///
/// 旋转一律落 `xformOp:rotateXYZ`（USD 的角度制 op）：`scene3d` 的变换栈里转的是四元数，
/// 这里换成欧拉角再写，读回来同样还原成四元数——与 `xformOp:rotateQuat` 的差别只在
/// 存储形态，不动旋转本身。
fn write_xform(prim: &Prim, xform: &XformOps) -> Result<()> {
    let xformable = geom23_usd::xform::Xformable::new(prim);
    let mut authored: Vec<&str> = Vec::with_capacity(xform.ops.len());
    for op in &xform.ops {
        match op {
            XformOp::Translate(offset) => {
                xformable.set_translate(*offset)?;
                authored.push(geom23_usd::xform::OP_TRANSLATE);
            }
            XformOp::Rotate(quat) => {
                let degrees = geom23_usd::xform::euler_xyz_deg_from_quat(*quat);
                xformable.set_rotate_xyz_deg(degrees)?;
                authored.push(geom23_usd::xform::OP_ROTATE_XYZ);
            }
            XformOp::Scale(scale) => {
                xformable.set_scale(*scale)?;
                authored.push(geom23_usd::xform::OP_SCALE);
            }
            XformOp::Transform(matrix) => {
                xformable.set_matrix_transform(matrix)?;
                authored.push(geom23_usd::xform::OP_TRANSFORM);
            }
        }
    }
    if !authored.is_empty() {
        xformable.set_op_order(&authored)?;
    }
    if xform.reset_stack {
        xformable.reset_xform_stack()?;
    }
    Ok(())
}

/// `xformOp:*` 属性 → 变换堆栈（顺序固定 translate → rotate → scale，与写出侧一致）。
fn read_xform(prim: &Prim) -> Result<XformOps> {
    let xformable = geom23_usd::xform::Xformable::new(prim);
    let order = xformable.op_order()?;
    if order.is_empty() {
        // USD 的口径：没有 `xformOpOrder` 就等于没有变换。作者写了 op 却没写顺序，
        // 静默丢掉会悄悄改场景，故如实上报，让上游补 `xformOpOrder` 或自行决定。
        for name in [
            geom23_usd::xform::OP_TRANSLATE,
            geom23_usd::xform::OP_ROTATE_XYZ,
            geom23_usd::xform::OP_SCALE,
        ] {
            if prim.attr(name).has_value()? {
                return Err(Error3d::Unsupported(
                    "document: 节点写了 xformOp 但缺 xformOpOrder，按 USD 口径这些 op 不生效",
                ));
            }
        }
        return Ok(XformOps::with_ops(Vec::new()));
    }
    let mut ops = Vec::new();
    for op in order {
        match op.as_str() {
            geom23_usd::xform::OP_TRANSLATE => {
                ops.push(XformOp::Translate(xformable.translate()?));
            }
            geom23_usd::xform::OP_ROTATE_XYZ => {
                let degrees = xformable.rotate_xyz_deg()?;
                ops.push(XformOp::Rotate(geom23_usd::xform::quat_from_euler_xyz_deg(
                    degrees,
                )));
            }
            geom23_usd::xform::OP_SCALE => ops.push(XformOp::Scale(xformable.scale()?)),
            geom23_usd::xform::OP_TRANSFORM => {
                ops.push(XformOp::Transform(xformable.matrix_transform()?))
            }
            // 底座不认识的 op（rotateQuat / orient）不静默跳过，交给上层决定。
            _ => {
                return Err(Error3d::Unsupported(
                    "document: 读到了本层还不支持的 xformOp",
                ))
            }
        }
    }
    Ok(XformOps::with_ops(ops))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{self, PrimitiveKind};
    use geom23_contracts::mesh::Mesh;

    fn sample_mesh() -> Mesh {
        Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        }
    }

    #[test]
    fn new_document_starts_empty() {
        let doc = Document3d::new().unwrap();
        assert_eq!(doc.scene.node_count(), 1);
        assert_eq!(doc.source(), &DocumentSource::New);
        assert_eq!(doc.revision(), 0);
    }

    #[test]
    fn specs_roundtrip_keeps_objects_and_world_paths() {
        let mut doc = Document3d::new().unwrap();
        let created = object::create_with_mesh(&mut doc, sample_mesh(), "Cube1").unwrap();
        let specs = doc.save_usd_specs().unwrap();
        // `/World`（Scope）+ `/World/Cube1`（Xform）+ `/World/Cube1/Cube1Mesh`（Mesh）
        assert_eq!(specs.len(), 3);
        assert_eq!(specs[0].path.as_str(), "/World");
        assert_eq!(specs[1].path.as_str(), "/World/Cube1");
        assert_eq!(specs[1].type_name, "Xform");

        let reopened = Document3d::open_usd_specs(&specs, "a.usda").unwrap();
        assert_eq!(
            reopened.source(),
            &DocumentSource::Usd("a.usda".to_string())
        );
        let objects = object::list(&reopened).unwrap();
        assert!(!objects.is_empty());
        let _ = created;
    }

    #[test]
    fn file_level_save_produces_readable_usda() {
        let mut doc = Document3d::new().unwrap();
        object::create_with_mesh(&mut doc, sample_mesh(), "Cube1").unwrap();
        let bytes = doc.save_usd().unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with("#usda 1.0"));
        // `/World` 是 Scope（根分组不参与变换继承），对象是 Xform，网格是它的子节点。
        assert!(text.contains("def Scope \"World\""));
        assert!(text.contains("def Xform \"Cube1\""));
        assert!(text.contains("def Mesh \"Cube1Mesh\""));
        assert!(text.contains("point3f[] points"));
    }

    #[test]
    fn file_level_open_reads_objects_and_meshes_back() {
        let usda = "#usda 1.0\n\ndef Xform \"World\"\n{\n    uniform token[] xformOpOrder = [\"xformOp:translate\"]\n    double3 xformOp:translate = (1, 2, 3)\n    def Mesh \"Cube1Mesh\"\n    {\n        point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 0, 1)]\n        int[] faceVertexCounts = [3]\n        int[] faceVertexIndices = [0, 1, 2]\n    }\n}\n";
        let doc = Document3d::open_usd(usda.as_bytes(), "scene.usda").unwrap();
        assert_eq!(doc.source(), &DocumentSource::Usd("scene.usda".to_string()));
        let objects = object::list(&doc).unwrap();
        assert!(!objects.is_empty());
        // 再存一次：网格顶点必须还在（未被类型名保真掩盖）
        let text = String::from_utf8(doc.save_usd().unwrap()).unwrap();
        assert!(text.contains("point3f[] points"));
        assert!(text.contains("xformOp:translate"));
    }

    #[test]
    fn xform_op_without_order_is_reported_not_dropped() {
        // USD 口径：没有 xformOpOrder 时 op 不生效；本层不静默丢数据，如实上报。
        let usda =
            "#usda 1.0\n\ndef Xform \"World\"\n{\n    double3 xformOp:translate = (1, 2, 3)\n}\n";
        assert!(matches!(
            Document3d::open_usd(usda.as_bytes(), "no-order.usda"),
            Err(Error3d::Unsupported(_))
        ));
    }

    #[test]
    fn open_rejects_non_utf8_bytes() {
        assert!(matches!(
            Document3d::open_usd(&[0xff, 0xfe], "bad.usda"),
            Err(Error3d::InvalidParam(_))
        ));
    }

    #[test]
    fn matrix_xform_op_round_trips_as_matrix4d() {
        use geom23_contracts::space::AffineTransform;
        let mut doc = Document3d::new().unwrap();
        let created = object::create_with_mesh(&mut doc, sample_mesh(), "Cube1").unwrap();
        // 带切变的矩阵拆不成 TRS，走 `xformOp:transform` 整矩阵通道。
        let shear = AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.5, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [2.0, 3.0, 4.0, 1.0],
        ]);
        object::set_transform(
            &mut doc,
            created.node,
            XformOps::with_ops(vec![XformOp::Transform(shear)]),
        )
        .unwrap();
        let text = doc.save_usd().unwrap();
        let text = String::from_utf8(text).unwrap();
        assert!(
            text.contains("matrix4d xformOp:transform"),
            "整矩阵没有落盘：\n{text}"
        );

        let reopened = Document3d::open_usd(text.as_bytes(), "matrix.usda").unwrap();
        let object_id = object::list(&reopened).unwrap()[0].node;
        let ops = object::transform_of(&reopened, object_id).unwrap();
        assert_eq!(ops.ops.len(), 1);
        match &ops.ops[0] {
            XformOp::Transform(back) => {
                for (row_a, row_b) in back.rows().iter().zip(shear.rows().iter()) {
                    for col in 0..4 {
                        assert!((row_a[col] - row_b[col]).abs() < 1e-9);
                    }
                }
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn export_mesh_writes_selected_objects_without_revision_change() {
        let mut doc = Document3d::new().unwrap();
        let created = object::create(&mut doc, PrimitiveKind::Cube, "Cube1").unwrap();
        let revision_before = doc.revision();

        let bytes = doc.export_mesh(&[created.node], FormatId::OBJ).unwrap();
        let text = String::from_utf8(bytes).unwrap();

        assert!(text.starts_with("o Cube1\n"), "OBJ 分组名错误：\n{text}");
        assert_eq!(
            text.lines().filter(|line| line.starts_with("v ")).count(),
            8
        );
        assert_eq!(
            text.lines().filter(|line| line.starts_with("f ")).count(),
            6
        );
        assert!(text.contains("\nf 1 "), "OBJ 面索引必须为 1 基：\n{text}");
        assert_eq!(doc.revision(), revision_before);
    }

    #[test]
    fn export_mesh_rejects_missing_and_non_object_nodes() {
        let mut doc = Document3d::new().unwrap();
        let created = object::create(&mut doc, PrimitiveKind::Cube, "Cube1").unwrap();

        let missing = doc
            .export_mesh(&[NodeId::from_index(999)], FormatId::OBJ)
            .unwrap_err();
        assert!(matches!(missing, Error3d::NotFound(node) if node.index() == 999));

        let mesh_child = doc.export_mesh(&[created.mesh], FormatId::OBJ).unwrap_err();
        assert!(matches!(mesh_child, Error3d::InvalidParam(_)));
    }

    #[test]
    fn export_mesh_keeps_unsupported_format_owner_text() {
        let doc = Document3d::new().unwrap();
        let err = doc.export_mesh(&[], FormatId::GLB).unwrap_err();
        assert!(matches!(err, Error3d::Unsupported(text) if text.contains("glTF")));

        let fbx = doc.export_mesh(&[], FormatId::FBX).unwrap_err();
        assert!(matches!(fbx, Error3d::Unsupported(text) if text.contains("FBX")));
    }

    #[test]
    fn primitive_creation_reaches_the_mesh_crate() {
        let mut doc = Document3d::new().unwrap();
        let created = object::create(&mut doc, PrimitiveKind::Sphere, "S1").unwrap();
        // UV 球缺省 32×16：两极各一点 + 15 圈 × 32
        let mesh = object::mesh_of(&doc, created.node).unwrap();
        assert_eq!(mesh.points.len(), 2 + 15 * 32);
    }
}
