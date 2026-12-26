//! 对象读写（`3d场景.md` §4 `object`）：节点上的网格 / 相机 / 灯光 / 材质，以及 USD 交接。
//!
//! USD 一侧（`3d场景.md` §11）本层只做「节点 ⇄ USD 数据」的转换：
//! [`write_to_usd`] 把一棵子树摊平成 [`UsdNodeSpec`] 列表交给 `geom23_usd`，
//! [`read_from_usd`] 反过来把 `geom23_usd` 读出的描述装回节点树。
//! 真正的 Stage 打开 / 写入归 `geom23_usd`（它自己的期次），本层不碰文件。
//!
//! 本层暂不支持的 USD 类型按设计保留为**空节点 + 原类型名**（[`UsdNodeSpec::unsupported`]），
//! 保存时原样写回，不丢数据。

use geom23_contracts::camera::CameraParams;
use geom23_contracts::mesh::Mesh;
use geom23_usd::path::SdfPath;

use crate::binding::{LightBinding, MaterialRef, MeshBinding, MeshRef};
use crate::error::{Result, SceneError};
use crate::node::{NodeId, NodeKind, UsdPrimRef};
use crate::scene::Scene3d;
use crate::xform_op::XformOps;

/// 网格绑定（不是网格节点就报参数错误，不猜）。
pub fn mesh(scene: &Scene3d, node: NodeId) -> Result<&MeshBinding> {
    match scene.kind(node)? {
        NodeKind::Mesh(binding) => Ok(binding),
        _ => Err(SceneError::InvalidParam("node is not a mesh")),
    }
}

/// 可改的网格绑定。
pub fn mesh_mut(scene: &mut Scene3d, node: NodeId) -> Result<&mut MeshBinding> {
    match &mut scene.node_mut(node)?.kind {
        NodeKind::Mesh(binding) => Ok(binding),
        _ => Err(SceneError::InvalidParam("node is not a mesh")),
    }
}

/// 相机参数。
pub fn camera(scene: &Scene3d, node: NodeId) -> Result<CameraParams> {
    match scene.kind(node)? {
        NodeKind::Camera(params) => Ok(*params),
        _ => Err(SceneError::InvalidParam("node is not a camera")),
    }
}

/// 灯光参数。
pub fn light(scene: &Scene3d, node: NodeId) -> Result<LightBinding> {
    match scene.kind(node)? {
        NodeKind::Light(binding) => Ok(*binding),
        _ => Err(SceneError::InvalidParam("node is not a light")),
    }
}

/// 改材质绑定（`None` 表示回到默认材质）。
pub fn set_material(
    scene: &mut Scene3d,
    node: NodeId,
    material: Option<MaterialRef>,
) -> Result<()> {
    mesh_mut(scene, node)?.material = material;
    Ok(())
}

/// 交给 `geom23_usd` 的一份节点描述（`3d场景.md` §11「本层把节点转为 USD 数据」）。
///
/// 一份描述对应一个 prim：路径 + 类型名 + 负载。负载按类型只填对应那一项，
/// 其余为 `None`；这样 `geom23_usd` 不必认识本层的节点枚举。
#[derive(Clone, Debug, PartialEq)]
pub struct UsdNodeSpec {
    /// prim 路径。
    pub path: SdfPath,
    /// USD 类型名（暂不支持的类型按原样保留，见 [`Self::unsupported`]）。
    pub type_name: String,
    /// 变换节点：变换操作堆栈（含 `reset_stack`）。
    pub xform: Option<XformOps>,
    /// 网格节点：网格数据。
    pub mesh: Option<Mesh>,
    /// 网格节点：材质引用。
    pub material: Option<MaterialRef>,
    /// 相机节点：参数。
    pub camera: Option<CameraParams>,
    /// 灯光节点：参数。
    pub light: Option<LightBinding>,
    /// 本层不认识这种 USD 类型：空节点 + 原类型名，保存时原样写回。
    pub unsupported: bool,
}

impl UsdNodeSpec {
    /// 由路径与类型名起一份空描述。
    #[must_use]
    pub fn new(path: SdfPath, type_name: impl Into<String>) -> Self {
        Self {
            path,
            type_name: type_name.into(),
            xform: None,
            mesh: None,
            material: None,
            camera: None,
            light: None,
            unsupported: false,
        }
    }

    /// 这份描述对应的节点种类。
    #[must_use]
    pub fn node_kind(&self) -> NodeKind {
        if self.unsupported {
            return NodeKind::Group;
        }
        match self.type_name.as_str() {
            "Xform" => NodeKind::Xform(self.xform.clone().unwrap_or_default()),
            "Mesh" => NodeKind::mesh(MeshBinding {
                mesh: MeshRef::new(self.mesh.clone().unwrap_or_default()),
                material: self.material.clone(),
            }),
            "Camera" => NodeKind::Camera(self.camera.unwrap_or(CameraParams {
                projection: geom23_contracts::camera::Projection::Perspective,
                horizontal_fov_deg: 50.0,
                clipping_range: (0.1, 1000.0),
                focus_distance: 10.0,
                f_stop: 0.0,
            })),
            "Light" => NodeKind::Light(self.light.unwrap_or_default()),
            _ => NodeKind::Group,
        }
    }
}

/// 本层认识、能完整往返的 USD 类型名。
const KNOWN_TYPES: [&str; 5] = ["Xform", "Mesh", "Camera", "Light", "Scope"];

/// 把一棵子树摊平成 USD 描述（先序；`path` 是这个节点自己的 prim 路径）。
pub fn write_to_usd(scene: &Scene3d, node: NodeId, path: &SdfPath) -> Result<Vec<UsdNodeSpec>> {
    let mut out = Vec::new();
    flatten(scene, node, path, &mut out)?;
    Ok(out)
}

fn flatten(
    scene: &Scene3d,
    node: NodeId,
    path: &SdfPath,
    out: &mut Vec<UsdNodeSpec>,
) -> Result<()> {
    let data = scene.node(node)?;
    let mut spec = UsdNodeSpec::new(path.clone(), data.kind.type_name());
    if let Some(source) = &data.source {
        if let Some(type_name) = &source.type_name {
            spec.type_name.clone_from(type_name);
        }
    }
    spec.unsupported = !KNOWN_TYPES.contains(&spec.type_name.as_str());
    match &data.kind {
        NodeKind::Xform(ops) => spec.xform = Some(ops.clone()),
        NodeKind::Mesh(binding) => {
            spec.mesh = Some(binding.mesh.mesh.clone());
            spec.material.clone_from(&binding.material);
        }
        NodeKind::Camera(params) => spec.camera = Some(*params),
        NodeKind::Light(binding) => spec.light = Some(*binding),
        NodeKind::Group => {}
    }
    out.push(spec);

    for child in &data.children {
        let child_path = geom23_usd::path::append_child(path, &child_name(scene, *child)?)?;
        flatten(scene, *child, &child_path, out)?;
    }
    Ok(())
}

/// 子节点在 USD 里的名字：有来源就用来源名，否则按「类型名 + 槽位号」生成。
fn child_name(scene: &Scene3d, node: NodeId) -> Result<String> {
    let data = scene.node(node)?;
    if let Some(source) = &data.source {
        if !source.path.is_root() {
            return Ok(source.path.name().unwrap_or_default().to_string());
        }
    }
    Ok(format!("{}{}", data.kind.type_name(), node.index()))
}

/// 把一份 USD 描述装回节点树（按 prim 路径还原父子层级，返回按列表顺序的新编号）。
///
/// 层级判据是路径：`/World/Holder/Mesh1` 挂到本批里路径为 `/World/Holder` 的那一项下面；
/// 父路径不在本批内的，挂到 `parent` 上。
pub fn read_from_usd(
    scene: &mut Scene3d,
    parent: NodeId,
    specs: &[UsdNodeSpec],
) -> Result<Vec<NodeId>> {
    if scene.node(parent).is_err() {
        return Err(SceneError::NotFound(parent));
    }
    let mut created = Vec::with_capacity(specs.len());
    let mut placed: Vec<(String, NodeId)> = Vec::with_capacity(specs.len());
    for spec in specs {
        let mount = spec
            .path
            .parent()
            .and_then(|wanted| {
                placed
                    .iter()
                    .find(|(path, _)| *path == wanted.as_str())
                    .map(|(_, id)| *id)
            })
            .unwrap_or(parent);
        let id = scene.add_child(mount, spec.node_kind())?;
        {
            let node = scene.node_mut(id)?;
            node.source = Some(UsdPrimRef::with_type(
                spec.path.clone(),
                spec.type_name.clone(),
            ));
        }
        placed.push((spec.path.as_str().to_string(), id));
        created.push(id);
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world;
    use geom23_contracts::base::Point3D;
    use geom23_math::mat::Mat4;

    fn scene_with_mesh() -> (Scene3d, NodeId) {
        let mut scene = Scene3d::new();
        let node = scene
            .add_child(scene.root, NodeKind::mesh(MeshBinding::new(Mesh::new())))
            .unwrap();
        (scene, node)
    }

    #[test]
    fn mesh_accessors_reach_the_binding() {
        let (mut scene, node) = scene_with_mesh();
        assert_eq!(mesh(&scene, node).unwrap().mesh, MeshRef::new(Mesh::new()));
        mesh_mut(&mut scene, node).unwrap().mesh.mesh.points = vec![[0.0; 3]];
        assert_eq!(mesh(&scene, node).unwrap().mesh.vertex_count(), 1);
    }

    #[test]
    fn wrong_kinds_are_reported() {
        let (scene, _) = scene_with_mesh();
        assert!(matches!(
            camera(&scene, scene.root),
            Err(SceneError::InvalidParam(_))
        ));
        assert!(matches!(
            light(&scene, scene.root),
            Err(SceneError::InvalidParam(_))
        ));
        assert!(matches!(
            mesh(&scene, scene.root),
            Err(SceneError::InvalidParam(_))
        ));
    }

    #[test]
    fn material_binding_is_settable() {
        let (mut scene, node) = scene_with_mesh();
        set_material(&mut scene, node, Some(MaterialRef::new("Red"))).unwrap();
        assert_eq!(
            mesh(&scene, node).unwrap().material.as_ref().unwrap().name,
            "Red".to_string()
        );
        set_material(&mut scene, node, None).unwrap();
        assert_eq!(mesh(&scene, node).unwrap().material, None);
    }

    #[test]
    fn write_flattens_the_subtree_in_preorder() {
        use crate::binding::MaterialRef;
        use crate::xform_op::{XformOp, XformOps};
        use geom23_contracts::base::Vector3;

        let mut scene = Scene3d::new();
        let holder = scene
            .add_child(
                scene.root,
                NodeKind::Xform(XformOps::with_ops(vec![XformOp::Translate(Vector3 {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                })])),
            )
            .unwrap();
        let cube = scene
            .add_child(holder, NodeKind::mesh(MeshBinding::new(Mesh::new())))
            .unwrap();
        set_material(&mut scene, cube, Some(MaterialRef::new("Red"))).unwrap();
        scene
            .add_child(
                holder,
                NodeKind::Camera(CameraParams {
                    projection: geom23_contracts::camera::Projection::Perspective,
                    horizontal_fov_deg: 45.0,
                    clipping_range: (0.1, 100.0),
                    focus_distance: 5.0,
                    f_stop: 0.0,
                }),
            )
            .unwrap();

        let specs =
            write_to_usd(&scene, holder, &SdfPath::parse("/World/Holder").unwrap()).unwrap();
        let paths: Vec<&str> = specs.iter().map(|spec| spec.path.as_str()).collect();
        assert_eq!(paths.len(), 3, "holder + 网格 + 相机");
        assert_eq!(paths[0], "/World/Holder");
        assert_eq!(paths[1], format!("/World/Holder/Mesh{}", cube.index()));
        assert!(paths[2].starts_with("/World/Holder/Camera"));
        assert!(specs[0].xform.is_some());
        assert!(specs[1].mesh.is_some());
        assert_eq!(
            specs[1].material.as_ref().map(|m| m.name.as_str()),
            Some("Red")
        );
        assert!(!specs.iter().any(|spec| spec.unsupported));
    }

    #[test]
    fn round_trip_keeps_types_paths_and_transforms() {
        use crate::xform_op::{XformOp, XformOps};
        use geom23_contracts::base::Vector3;

        let mut scene = Scene3d::new();
        let holder = scene
            .add_child(
                scene.root,
                NodeKind::Xform(XformOps::with_ops(vec![XformOp::Translate(Vector3 {
                    x: 0.0,
                    y: 4.0,
                    z: 0.0,
                })])),
            )
            .unwrap();
        let cube = scene
            .add_child(
                holder,
                NodeKind::mesh(MeshBinding::new(Mesh {
                    points: vec![[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
                    ..Mesh::new()
                })),
            )
            .unwrap();

        let specs =
            write_to_usd(&scene, holder, &SdfPath::parse("/World/Holder").unwrap()).unwrap();
        let mut rebuilt = Scene3d::new();
        let root_node = rebuilt.add_child(rebuilt.root, NodeKind::Group).unwrap();
        let ids = read_from_usd(&mut rebuilt, root_node, &specs).unwrap();
        assert_eq!(ids.len(), 2);

        let new_holder = ids[0];
        let new_cube = ids[1];
        assert_eq!(
            rebuilt.node(new_holder).unwrap().type_name(),
            scene.node(holder).unwrap().type_name()
        );
        assert_eq!(
            rebuilt.node(new_cube).unwrap().type_name(),
            scene.node(cube).unwrap().type_name()
        );
        assert_eq!(
            rebuilt
                .node(new_cube)
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .path,
            specs[1].path,
            "往返后 prim 路径保持不变"
        );
        // 世界变换在往返后保持一致（平移 4 落在子网格的世界盒上）
        let world = world::world_transform(&rebuilt, new_cube).unwrap();
        let moved = Mat4::from_rows(world.rows()).mul_point(Point3D {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        });
        assert!((moved.y - 4.0).abs() < 1e-12, "y = {}", moved.y);
    }

    #[test]
    fn unknown_types_survive_as_empty_nodes() {
        let mut scene = Scene3d::new();
        let root = SdfPath::parse("/World").unwrap();
        let odd = scene.add_child(scene.root, NodeKind::Group).unwrap();
        scene.node_mut(odd).unwrap().source = Some(UsdPrimRef::with_type(
            SdfPath::parse("/World/Skel").unwrap(),
            "Skeleton",
        ));

        let specs = write_to_usd(&scene, odd, &root).unwrap();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].type_name, "Skeleton");
        assert!(specs[0].unsupported, "不认识的类型要留标记");

        let mut rebuilt = Scene3d::new();
        let rebuilt_root = rebuilt.root;
        let ids = read_from_usd(&mut rebuilt, rebuilt_root, &specs).unwrap();
        assert_eq!(rebuilt.node(ids[0]).unwrap().type_name(), "Scope");
        assert_eq!(
            rebuilt
                .node(ids[0])
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .type_name
                .as_deref(),
            Some("Skeleton"),
            "原类型名必须原样留在来源里"
        );
    }
}
