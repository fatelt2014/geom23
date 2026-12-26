//! 场景装配：把角色放进 `geom23_scene3d` 的 3D 场景（`科学数据可视化.md` §4「scene」/ §10）。
//!
//! 口径：
//!
//! - 每个角色在场景里对应两个节点：一个 Xform 根节点（平移 + 缩放 + 可见性），
//!   下面挂一个网格子节点；
//! - 网格子节点保存契约 `Mesh`：点 + 按角色表示方式挑出的单元 + `primvars:displayColor`
//!   逐点颜色；实际绘制（光栅化 / 着色 / 上屏）归 `geom23_render`，本模块不画；
//! - 一个映射的显示网格可以喂给多个角色（各建各的节点，网格数据各存一份）；
//! - 节点的增删改只经 `geom23_scene3d` 的公开入口，场景错误折成 [`VizError`]。

use geom23_contracts::base::Vector3;
use geom23_scene3d::binding::MeshBinding;
use geom23_scene3d::node::{NodeId, NodeKind};
use geom23_scene3d::xform_op::{XformOp, XformOps};
use geom23_scene3d::{Scene3d, SceneError};

use crate::actor::Actor;
use crate::error::{Result, VizError};
use crate::mapper::DisplayMesh;

/// 一个角色在 3D 场景里的两个节点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorNodes {
    /// 角色根节点（Xform：位置 / 缩放 + 可见性）。
    pub root: NodeId,
    /// 网格子节点（保存显示网格与逐点颜色）。
    pub mesh: NodeId,
}

/// 把一个角色放进场景（挂到场景根节点下）：建 Xform 节点 + 网格子节点。
pub fn add_actor(scene: &mut Scene3d, mesh: &DisplayMesh, actor: &Actor) -> Result<ActorNodes> {
    actor.validate()?;
    let mesh_data = mesh.to_mesh(actor.representation);
    let mut ops = XformOps::new();
    if actor.position != [0.0; 3] {
        ops.push(XformOp::Translate(Vector3 {
            x: actor.position[0],
            y: actor.position[1],
            z: actor.position[2],
        }));
    }
    if actor.scale != [1.0; 3] {
        ops.push(XformOp::Scale(Vector3 {
            x: actor.scale[0],
            y: actor.scale[1],
            z: actor.scale[2],
        }));
    }
    let parent = scene.root;
    let root = scene
        .add_child(parent, NodeKind::Xform(ops))
        .map_err(map_scene_error)?;
    scene
        .set_visible(root, actor.visible)
        .map_err(map_scene_error)?;
    let mesh_node = scene
        .add_child(root, NodeKind::mesh(MeshBinding::new(mesh_data)))
        .map_err(map_scene_error)?;
    Ok(ActorNodes {
        root,
        mesh: mesh_node,
    })
}

/// 从场景移除一个角色（删根节点，连带网格子节点）。
pub fn remove_actor(scene: &mut Scene3d, nodes: ActorNodes) -> Result<()> {
    scene.remove(nodes.root).map_err(map_scene_error)
}

/// 场景错误折成本层错误：`Unsupported` 原样透传，其余归为参数类错误。
fn map_scene_error(error: SceneError) -> VizError {
    match error {
        SceneError::Unsupported(detail) => VizError::Unsupported(detail),
        _ => VizError::BadDomain("scene: scene3d rejected the actor node"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Representation;
    use crate::dataset::{Array, AttributeData, DataSet};
    use crate::mapper::PolyDataMapper;
    use geom23_contracts::mesh::PrimvarValues;

    fn quad_mesh() -> DisplayMesh {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ];
        let data = AttributeData {
            point: vec![Array::scalars("height", vec![0.0, 0.0, 1.0, 1.0])],
            cell: vec![],
        };
        let data_set = DataSet::poly_data(points, vec![vec![0, 1, 2, 3]], vec![], vec![], data);
        PolyDataMapper::with_scalar("height")
            .map(&data_set)
            .unwrap()
    }

    #[test]
    fn add_actor_creates_xform_and_mesh_nodes() {
        let mut scene = Scene3d::new();
        let mesh = quad_mesh();
        let actor = Actor::new()
            .with_position([1.0, 2.0, 3.0])
            .with_scale([2.0, 2.0, 2.0]);
        let nodes = add_actor(&mut scene, &mesh, &actor).unwrap();
        assert_eq!(scene.node_count(), 3);
        assert_eq!(scene.children(scene.root).unwrap(), &[nodes.root]);
        assert_eq!(scene.children(nodes.root).unwrap(), &[nodes.mesh]);

        let NodeKind::Xform(ops) = scene.kind(nodes.root).unwrap() else {
            panic!("actor root should be an xform node");
        };
        assert_eq!(ops.ops.len(), 2);
        assert!(matches!(ops.ops[0], XformOp::Translate(_)));
        assert!(matches!(ops.ops[1], XformOp::Scale(_)));
        assert!(scene.is_visible_in_hierarchy(nodes.root));

        let NodeKind::Mesh(binding) = scene.kind(nodes.mesh).unwrap() else {
            panic!("actor child should be a mesh node");
        };
        assert_eq!(binding.mesh.mesh.points.len(), 4);
        assert_eq!(binding.mesh.mesh.face_count(), 1);
        assert_eq!(binding.mesh.mesh.primvars.len(), 1);
        let PrimvarValues::Color(colors) = &binding.mesh.mesh.primvars[0].values else {
            panic!("displayColor should be stored as colour primvar");
        };
        assert_eq!(colors.len(), 4);
    }

    #[test]
    fn identity_actor_has_no_xform_ops_and_hidden_actor_is_invisible() {
        let mut scene = Scene3d::new();
        let mesh = quad_mesh();
        let plain = add_actor(&mut scene, &mesh, &Actor::new()).unwrap();
        let NodeKind::Xform(ops) = scene.kind(plain.root).unwrap() else {
            panic!("actor root should be an xform node");
        };
        assert!(ops.ops.is_empty());
        assert!(scene.is_visible_in_hierarchy(plain.root));

        let hidden = add_actor(&mut scene, &mesh, &Actor::new().hidden()).unwrap();
        assert!(!scene.is_visible_in_hierarchy(hidden.root));
    }

    #[test]
    fn representation_decides_what_the_mesh_node_holds() {
        let mut scene = Scene3d::new();
        let mesh = quad_mesh();
        let wire = add_actor(
            &mut scene,
            &mesh,
            &Actor::new().with_representation(Representation::Wireframe),
        )
        .unwrap();
        let NodeKind::Mesh(binding) = scene.kind(wire.mesh).unwrap() else {
            panic!("actor child should be a mesh node");
        };
        assert_eq!(binding.mesh.mesh.face_count(), 4);
        assert!(binding
            .mesh
            .mesh
            .face_vertex_counts
            .iter()
            .all(|count| *count == 2));
    }

    #[test]
    fn same_mesh_can_feed_several_actors_and_be_removed() {
        let mut scene = Scene3d::new();
        let mesh = quad_mesh();
        let first = add_actor(&mut scene, &mesh, &Actor::new()).unwrap();
        let second = add_actor(
            &mut scene,
            &mesh,
            &Actor::new().with_position([3.0, 0.0, 0.0]),
        )
        .unwrap();
        assert_eq!(scene.node_count(), 5);
        remove_actor(&mut scene, first).unwrap();
        assert_eq!(scene.node_count(), 3);
        assert!(scene.children(scene.root).unwrap().contains(&second.root));
    }

    #[test]
    fn invalid_actor_is_rejected_before_touching_the_scene() {
        let mut scene = Scene3d::new();
        let mesh = quad_mesh();
        let bad = Actor::new().with_position([f64::NAN, 0.0, 0.0]);
        assert!(matches!(
            add_actor(&mut scene, &mesh, &bad),
            Err(VizError::BadDomain(_))
        ));
        assert_eq!(scene.node_count(), 1);
        // 场景里不存在的节点：删除报参数类错误
        let mut empty = Scene3d::new();
        let orphan = ActorNodes {
            root: NodeId::from_index(99),
            mesh: NodeId::from_index(100),
        };
        assert!(matches!(
            remove_actor(&mut empty, orphan),
            Err(VizError::BadDomain(_))
        ));
    }
}
