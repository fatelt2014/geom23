// 代码风格鸿蒙化
// USD 涉及：对象节点使用 USD prim 路径与类型引用；本次仅修正基本体已接通的注释。
//! 对象：增删、复制、改名、父子关系、变换、显示与隐藏（`2d.md` §5.1 §5.3）。
//!
//! 对象在本层是「变换节点 + 网格子节点」的组合（USD 里 Mesh prim 自己带
//! `xformOpOrder`，而 `geom23_scene3d` 把变换与网格分成两种节点，这里按后者的口径拼）。
//! 网格数据归 `geom23_mesh`、节点树归 `geom23_scene3d`、USD 侧「不支持的内容原样保留」。

use geom23_contracts::mesh::Mesh;
use geom23_scene3d::binding::MeshBinding;
use geom23_scene3d::node::{NodeId, NodeKind, UsdPrimRef};
use geom23_scene3d::xform_op::XformOps;
use geom23_usd::path::SdfPath;

use crate::document::Document3d;
use crate::error::{Error3d, Result};

/// 原始体（`2d.md` §5.4「原始体」一行）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveKind {
    /// 立方体。
    Cube,
    /// 球。
    Sphere,
    /// 圆柱。
    Cylinder,
    /// 平面。
    Plane,
}

impl PrimitiveKind {
    /// 建网格时用的名字前缀。
    pub fn name(self) -> &'static str {
        match self {
            Self::Cube => "Cube",
            Self::Sphere => "Sphere",
            Self::Cylinder => "Cylinder",
            Self::Plane => "Plane",
        }
    }

    /// 交给 `geom23_mesh` 生成网格（`2d.md` §5.3「新建对象」第一步）。
    ///
    /// 基本体生成已在下层写实；参数或几何错误经 `Error3d::from` 原样上抛，本层不拼顶点。
    pub fn build_mesh(self) -> Result<Mesh> {
        let mesh = match self {
            Self::Cube => geom23_mesh::cube::build(&geom23_mesh::cube::CubeSpec::default()),
            Self::Sphere => geom23_mesh::sphere::build(&geom23_mesh::sphere::SphereSpec::default()),
            Self::Cylinder => {
                geom23_mesh::cylinder::build(&geom23_mesh::cylinder::CylinderSpec::default())
            }
            Self::Plane => geom23_mesh::plane::build(&geom23_mesh::plane::PlaneSpec::default()),
        };
        mesh.map_err(Error3d::from)
    }
}

/// 对象视图：变换节点 + 网格节点 + 名字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneObject {
    /// 变换节点（对象本体，`xformOpOrder` 挂在这里）。
    pub node: NodeId,
    /// 网格子节点。
    pub mesh: NodeId,
    /// 对象名（同时是 USD prim 名的来源）。
    pub name: String,
}

/// 新建对象：`geom23_mesh` 生成网格 → 场景树加节点 → 选中新节点（`2d.md` §5.3）。
pub fn create(doc: &mut Document3d, kind: PrimitiveKind, name: &str) -> Result<SceneObject> {
    let mesh = kind.build_mesh()?;
    create_with_mesh(doc, mesh, name)
}

/// 用现成网格建对象（原始体求值通了之后 `create` 就走这条）。
pub fn create_with_mesh(doc: &mut Document3d, mesh: Mesh, name: &str) -> Result<SceneObject> {
    validate_name(name)?;
    if find(doc, name).is_some() {
        return Err(Error3d::InvalidParam("object: duplicate name"));
    }
    let root = doc.scene.root;
    let object = doc
        .scene
        .add_child(root, NodeKind::Xform(XformOps::new()))?;
    let object_path = prim_path(name)?;
    doc.scene.node_mut(object)?.source = Some(UsdPrimRef::with_type(object_path.clone(), "Xform"));
    let mesh_node = doc
        .scene
        .add_child(object, NodeKind::mesh(MeshBinding::new(mesh)))?;
    let mesh_path = append_path(&object_path, &format!("{name}Mesh"))?;
    doc.scene.node_mut(mesh_node)?.source = Some(UsdPrimRef::with_type(mesh_path, "Mesh"));
    Ok(SceneObject {
        node: object,
        mesh: mesh_node,
        name: name.to_string(),
    })
}

/// 复制网格数据与节点 → 落在原对象**同一个父**下（`2d.md` §5.3「复制」，与 Blender 一致：
/// 复制件和原件平级，不挂成子节点，否则原件一删复制件跟着没）。
pub fn duplicate(doc: &mut Document3d, object: NodeId) -> Result<SceneObject> {
    let source = view(doc, object)?;
    let mesh = mesh_of(doc, object)?.clone();
    let new_name = format!("{}Copy", source.name);
    let parent = doc.scene.node(object)?.parent.unwrap_or(doc.scene.root);
    let copy = doc
        .scene
        .add_child(parent, NodeKind::Xform(XformOps::new()))?;
    let base = if parent == doc.scene.root {
        SdfPath::parse("/World").map_err(Error3d::from)?
    } else {
        path_of(doc, parent)?
    };
    let copy_path = append_path(&base, &new_name).unwrap_or_else(|_| SdfPath::root());
    doc.scene.node_mut(copy)?.source = Some(UsdPrimRef::with_type(copy_path.clone(), "Xform"));
    let mesh_node = doc
        .scene
        .add_child(copy, NodeKind::mesh(MeshBinding::new(mesh)))?;
    let mesh_path = append_path(&copy_path, &format!("{new_name}Mesh"))?;
    doc.scene.node_mut(mesh_node)?.source = Some(UsdPrimRef::with_type(mesh_path, "Mesh"));
    Ok(SceneObject {
        node: copy,
        mesh: mesh_node,
        name: new_name,
    })
}

/// 从场景树移除节点；USD 节点只做删除标记（`2d.md` §5.3「删除」）。
///
/// 「删除标记」要落到 Stage 上才算数（`geom23_usd` 的 Stage 还没通），
/// 所以这里只做场景树侧的移除，标记留给 USD 侧补齐（见协作看板）。
pub fn delete(doc: &mut Document3d, object: NodeId) -> Result<()> {
    doc.scene.remove(object).map_err(Error3d::from)
}

/// 改名（`2d.md` §5.3「改名、改父子」）。
pub fn rename(doc: &mut Document3d, object: NodeId, name: &str) -> Result<()> {
    validate_name(name)?;
    if let Some(existing) = find(doc, name) {
        if existing.node != object {
            return Err(Error3d::InvalidParam("object: duplicate name"));
        }
    }
    let new_path = prim_path(name)?;
    doc.scene.node_mut(object)?.source = Some(UsdPrimRef::with_type(new_path.clone(), "Xform"));
    let mesh_node = view(doc, object)?.mesh;
    let mesh_path = append_path(&new_path, &format!("{name}Mesh"))?;
    doc.scene.node_mut(mesh_node)?.source = Some(UsdPrimRef::with_type(mesh_path, "Mesh"));
    Ok(())
}

/// 改父子关系（`2d.md` §5.3「改名、改父子」）。
pub fn reparent(doc: &mut Document3d, object: NodeId, parent: NodeId) -> Result<()> {
    doc.scene.reparent(object, parent).map_err(Error3d::from)
}

/// 改节点变换：整份 `xformOpOrder` 替换（`2d.md` §5.3「变换」）。
pub fn set_transform(doc: &mut Document3d, object: NodeId, ops: XformOps) -> Result<()> {
    doc.scene.node_mut(object)?.kind = NodeKind::Xform(ops);
    Ok(())
}

/// 读回节点变换（[`set_transform`] 的反向）；节点不是对象时如实报错。
pub fn transform_of(doc: &Document3d, object: NodeId) -> Result<XformOps> {
    match &doc.scene.node(object).map_err(Error3d::from)?.kind {
        NodeKind::Xform(ops) => Ok(ops.clone()),
        _ => Err(Error3d::InvalidParam("object: not an object node")),
    }
}

/// 显示与隐藏：修改节点的可见性（`2d.md` §5.3）。
pub fn set_visible(doc: &mut Document3d, object: NodeId, visible: bool) -> Result<()> {
    doc.scene
        .set_visible(object, visible)
        .map_err(Error3d::from)
}

/// 列出场景里的对象（先序遍历，一个 `Xform` 节点 + 网格子节点算一个对象）。
pub fn list(doc: &Document3d) -> Result<Vec<SceneObject>> {
    let root = doc.scene.root;
    let mut objects = Vec::new();
    for node in doc.scene.descendants(root).map_err(Error3d::from)? {
        let data = doc.scene.node(node)?;
        if !matches!(data.kind, NodeKind::Xform(_)) {
            continue;
        }
        let mesh = data.children.iter().copied().find(|child| {
            matches!(
                doc.scene.node(*child).map(|c| &c.kind),
                Ok(NodeKind::Mesh(_))
            )
        });
        if let Some(mesh) = mesh {
            objects.push(SceneObject {
                node,
                mesh,
                name: name_of(doc, node),
            });
        }
    }
    Ok(objects)
}

/// 按名字找对象。
pub fn find(doc: &Document3d, name: &str) -> Option<SceneObject> {
    list(doc)
        .ok()
        .and_then(|objects| objects.into_iter().find(|object| object.name == name))
}

/// 取对象组合（校验它确实是对象）。
pub fn view(doc: &Document3d, object: NodeId) -> Result<SceneObject> {
    let data = doc.scene.node(object).map_err(Error3d::from)?;
    if !matches!(data.kind, NodeKind::Xform(_)) {
        return Err(Error3d::InvalidParam("object: not an object node"));
    }
    let mesh = data
        .children
        .iter()
        .copied()
        .find(|child| {
            matches!(
                doc.scene.node(*child).map(|c| &c.kind),
                Ok(NodeKind::Mesh(_))
            )
        })
        .ok_or(Error3d::InvalidParam("object: object has no mesh child"))?;
    Ok(SceneObject {
        node: object,
        mesh,
        name: name_of(doc, object),
    })
}

/// 取对象网格的可写引用。
pub fn mesh_mut(doc: &mut Document3d, object: NodeId) -> Result<&mut Mesh> {
    let mesh_node = view(doc, object)?.mesh;
    match &mut doc.scene.node_mut(mesh_node)?.kind {
        NodeKind::Mesh(binding) => Ok(&mut binding.mesh.mesh),
        _ => Err(Error3d::InvalidParam("object: mesh child is not a mesh")),
    }
}

/// 取对象网格。
pub fn mesh_of(doc: &Document3d, object: NodeId) -> Result<&Mesh> {
    let mesh_node = view(doc, object)?.mesh;
    match &doc.scene.node(mesh_node)?.kind {
        NodeKind::Mesh(binding) => Ok(&binding.mesh.mesh),
        _ => Err(Error3d::InvalidParam("object: mesh child is not a mesh")),
    }
}

/// 场景里的对象数。
pub fn count(doc: &Document3d) -> usize {
    list(doc).map(|objects| objects.len()).unwrap_or(0)
}

/// 名字不能为空，也不能带 `/`（要当 prim 名用）。
fn validate_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(Error3d::InvalidParam("object: empty name"));
    }
    if name.contains('/') {
        return Err(Error3d::InvalidParam("object: name contains slash"));
    }
    Ok(())
}

fn prim_path(name: &str) -> Result<SdfPath> {
    SdfPath::parse(&format!("/World/{name}")).map_err(Error3d::from)
}

/// 挂一个子节点：契约 `SdfPath` 只给 `child`（返回 `ContractError`），这里折成本层错误档。
fn append_path(parent: &SdfPath, name: &str) -> Result<SdfPath> {
    parent
        .child(name)
        .map_err(|err| Error3d::Backend(err.to_string()))
}

fn path_of(doc: &Document3d, node: NodeId) -> Result<SdfPath> {
    Ok(doc
        .scene
        .node(node)?
        .source
        .as_ref()
        .map(|source| source.path.clone())
        .unwrap_or_else(SdfPath::root))
}

fn name_of(doc: &Document3d, node: NodeId) -> String {
    path_of(doc, node)
        .map(|path| path.name().unwrap_or_default().to_string())
        .unwrap_or_else(|_| format!("Node{}", node.index()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document3d;

    fn doc() -> Document3d {
        Document3d::new().unwrap()
    }

    fn sample_mesh() -> Mesh {
        Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        }
    }

    #[test]
    fn create_with_mesh_builds_an_object_pair() {
        let mut d = doc();
        let object = create_with_mesh(&mut d, sample_mesh(), "Cube1").unwrap();
        assert_eq!(object.name, "Cube1");
        assert_eq!(mesh_of(&d, object.node).unwrap().face_count(), 1);
        assert_eq!(list(&d).unwrap().len(), 1);
        assert_eq!(
            d.scene
                .node(object.node)
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .path
                .as_str(),
            "/World/Cube1"
        );
    }

    #[test]
    fn duplicate_lands_beside_the_source_object() {
        let mut d = doc();
        let object = create_with_mesh(&mut d, sample_mesh(), "Cube1").unwrap();
        let copy = duplicate(&mut d, object.node).unwrap();
        assert_eq!(copy.name, "Cube1Copy");
        assert_eq!(d.scene.node(copy.node).unwrap().parent, Some(d.scene.root));
        assert_eq!(
            d.scene
                .node(copy.node)
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .path
                .as_str(),
            "/World/Cube1Copy"
        );
        assert_eq!(mesh_of(&d, copy.node).unwrap().face_count(), 1);
        // 删原件不影响复制件
        delete(&mut d, object.node).unwrap();
        assert_eq!(count(&d), 1);
    }

    #[test]
    fn duplicate_names_and_slashes_are_rejected() {
        let mut d = doc();
        create_with_mesh(&mut d, sample_mesh(), "Cube1").unwrap();
        assert!(matches!(
            create_with_mesh(&mut d, sample_mesh(), "Cube1"),
            Err(Error3d::InvalidParam(_))
        ));
        assert!(matches!(
            create_with_mesh(&mut d, sample_mesh(), "a/b"),
            Err(Error3d::InvalidParam(_))
        ));
    }

    #[test]
    fn rename_rebuilds_the_prim_paths() {
        let mut d = doc();
        let object = create_with_mesh(&mut d, sample_mesh(), "Cube1").unwrap();
        rename(&mut d, object.node, "Box").unwrap();
        assert_eq!(
            d.scene
                .node(object.node)
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .path
                .as_str(),
            "/World/Box"
        );
        assert_eq!(
            d.scene
                .node(object.mesh)
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .path
                .as_str(),
            "/World/Box/BoxMesh"
        );
    }

    #[test]
    fn transform_visibility_and_delete_work_on_the_tree() {
        let mut d = doc();
        let object = create_with_mesh(&mut d, sample_mesh(), "Cube1").unwrap();
        let ops = XformOps::with_ops(vec![geom23_scene3d::xform_op::XformOp::Scale(
            geom23_contracts::base::Vector3 {
                x: 2.0,
                y: 2.0,
                z: 2.0,
            },
        )]);
        set_transform(&mut d, object.node, ops).unwrap();
        assert_eq!(
            d.scene
                .node(object.node)
                .unwrap()
                .xform_ops()
                .unwrap()
                .len(),
            1
        );
        set_visible(&mut d, object.node, false).unwrap();
        assert!(!d.scene.node(object.node).unwrap().visible);
        delete(&mut d, object.node).unwrap();
        assert_eq!(count(&d), 0);
        assert!(d.scene.node(object.mesh).is_err());
    }

    #[test]
    fn primitive_creation_evaluates_through_the_mesh_crate() {
        let mut d = doc();
        // 求值走 `geom23_mesh` 的建体入口：顶点来自 SDK，本层不自己拼。
        let object = create(&mut d, PrimitiveKind::Cube, "Cube1").unwrap();
        assert_eq!(count(&d), 1);
        let mesh = mesh_of(&d, object.node).unwrap();
        assert_eq!(mesh.points.len(), 8);
        assert_eq!(mesh.face_vertex_counts.len(), 6);
    }
}
