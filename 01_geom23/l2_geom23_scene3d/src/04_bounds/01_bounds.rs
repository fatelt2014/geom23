//! 包围盒（`3d场景.md` §8）：局部盒由点集算，世界盒由局部盒经世界变换后合并。
//!
//! - 网格的局部包围盒由网格点集算（数值核走 `geom23_math::bbox`）；
//! - 分组 / 变换节点 = 子节点包围盒的并集（子节点的盒已含各自的世界变换）；
//! - 世界盒 = 局部盒 8 角点经世界变换后重取轴对齐盒（[`geom23_math::bbox::transformed`]）；
//! - 相机与灯光不参与（[`NodeKind::affects_bounds`]）。

use std::collections::BTreeMap;

use geom23_contracts::base::{BBox3D, Point3D};
use geom23_contracts::mesh::Mesh;
use geom23_math::bbox;
use geom23_math::mat::Mat4;

use crate::error::Result;
use crate::node::{NodeId, NodeKind};
use crate::scene::Scene3d;
use crate::world;

/// 一份网格点集的包围盒；没有点返回 `None`。
#[must_use]
pub fn mesh_bounds(mesh: &Mesh) -> Option<BBox3D> {
    let points: Vec<Point3D> = mesh
        .points
        .iter()
        .map(|point| Point3D {
            x: point[0],
            y: point[1],
            z: point[2],
        })
        .collect();
    bbox::from_points(&points)
}

/// 节点的局部包围盒（`3d场景.md` §8）。
///
/// 相机 / 灯光返回 `Ok(None)`；空分组也返回 `Ok(None)`（没有可包含的几何）。
pub fn local_bounds(scene: &Scene3d, node: NodeId) -> Result<Option<BBox3D>> {
    match scene.kind(node)? {
        NodeKind::Mesh(binding) => Ok(mesh_bounds(&binding.mesh.mesh)),
        NodeKind::Group | NodeKind::Xform(_) => {
            let mut total: Option<BBox3D> = None;
            for child in scene.children(node)? {
                if let Some(child_bounds) = local_bounds(scene, *child)? {
                    total = Some(match total {
                        Some(current) => bbox::union(&current, &child_bounds),
                        None => child_bounds,
                    });
                }
            }
            Ok(total)
        }
        NodeKind::Camera(_) | NodeKind::Light(_) => Ok(None),
    }
}

/// 节点的世界包围盒（`3d场景.md` §8）。
///
/// 网格节点的局部盒经世界变换后重取轴对齐盒；分组 / 变换节点递归合并子节点的世界盒。
/// 相机 / 灯光返回 `Ok(None)`；没有几何的子树也返回 `Ok(None)`。
pub fn world_bounds(scene: &Scene3d, node: NodeId) -> Result<Option<BBox3D>> {
    let kind = scene.kind(node)?;
    if !kind.affects_bounds() {
        return Ok(None);
    }

    let mut total: Option<BBox3D> = None;
    if let NodeKind::Mesh(binding) = kind {
        if let Some(local) = mesh_bounds(&binding.mesh.mesh) {
            let world = world::world_transform(scene, node)?;
            total = Some(bbox::transformed(&local, &Mat4::from_rows(world.rows())));
        }
    }
    for child in scene.children(node)? {
        if let Some(child_bounds) = world_bounds(scene, *child)? {
            total = Some(match total {
                Some(current) => bbox::union(&current, &child_bounds),
                None => child_bounds,
            });
        }
    }
    Ok(total)
}

/// 包围盒缓存：按节点编号存局部 / 世界盒，供 `update` 增量刷新（`3d场景.md` §7）。
#[derive(Clone, Debug, Default)]
pub struct BoundsCache {
    local: BTreeMap<u32, BBox3D>,
    world: BTreeMap<u32, BBox3D>,
}

impl BoundsCache {
    /// 空缓存。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 取局部盒。
    #[must_use]
    pub fn local(&self, node: NodeId) -> Option<BBox3D> {
        self.local.get(&node.index()).copied()
    }

    /// 存局部盒。
    pub fn set_local(&mut self, node: NodeId, bounds: BBox3D) {
        self.local.insert(node.index(), bounds);
    }

    /// 取世界盒。
    #[must_use]
    pub fn world(&self, node: NodeId) -> Option<BBox3D> {
        self.world.get(&node.index()).copied()
    }

    /// 存世界盒。
    pub fn set_world(&mut self, node: NodeId, bounds: BBox3D) {
        self.world.insert(node.index(), bounds);
    }

    /// 丢掉一个节点的两档盒（节点被删时用）。
    pub fn remove(&mut self, node: NodeId) {
        self.local.remove(&node.index());
        self.world.remove(&node.index());
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.local.clear();
        self.world.clear();
    }

    /// 缓存了多少个节点（两档合并计数）。
    #[must_use]
    pub fn len(&self) -> usize {
        self.local.len().max(self.world.len())
    }

    /// 一个都没有。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.local.is_empty() && self.world.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::MeshBinding;
    use crate::error::SceneError;

    fn mesh_with(points: Vec<[f64; 3]>) -> Mesh {
        Mesh {
            points,
            ..Mesh::new()
        }
    }

    #[test]
    fn mesh_bounds_wrap_the_point_set() {
        let mesh = mesh_with(vec![[0.0, 0.0, 0.0], [2.0, 1.0, -1.0]]);
        let bounds = mesh_bounds(&mesh).unwrap();
        assert_eq!(
            bounds.min,
            Point3D {
                x: 0.0,
                y: 0.0,
                z: -1.0
            }
        );
        assert_eq!(
            bounds.max,
            Point3D {
                x: 2.0,
                y: 1.0,
                z: 0.0
            }
        );
        assert!(mesh_bounds(&Mesh::new()).is_none());
    }

    #[test]
    fn group_bounds_union_children_and_skip_cameras() {
        let mut scene = Scene3d::new();
        let mesh_a = scene
            .add_child(
                scene.root,
                NodeKind::mesh(MeshBinding::new(mesh_with(vec![[0.0; 3], [1.0, 1.0, 1.0]]))),
            )
            .unwrap();
        let _mesh_b = scene
            .add_child(
                scene.root,
                NodeKind::mesh(MeshBinding::new(mesh_with(vec![
                    [2.0, 0.0, 0.0],
                    [3.0, 1.0, 1.0],
                ]))),
            )
            .unwrap();
        let _camera = scene
            .add_child(
                scene.root,
                NodeKind::Camera(geom23_contracts::camera::CameraParams {
                    projection: geom23_contracts::camera::Projection::Perspective,
                    horizontal_fov_deg: 50.0,
                    clipping_range: (0.1, 1000.0),
                    focus_distance: 10.0,
                    f_stop: 0.0,
                }),
            )
            .unwrap();

        let bounds = local_bounds(&scene, scene.root).unwrap().unwrap();
        assert_eq!(
            bounds.min,
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0
            }
        );
        assert_eq!(
            bounds.max,
            Point3D {
                x: 3.0,
                y: 1.0,
                z: 1.0
            }
        );
        assert!(local_bounds(&scene, mesh_a).unwrap().is_some());
        assert!(local_bounds(&scene, scene.root).unwrap().is_some());
        assert!(world_bounds(&scene, mesh_a).unwrap().is_some());
        assert!(world_bounds(&scene, scene.root).unwrap().is_some());
    }

    #[test]
    fn world_bounds_follow_the_world_transform() {
        use crate::xform_op::{XformOp, XformOps};
        use geom23_contracts::base::Vector3;

        let mut scene = Scene3d::new();
        let mover = scene
            .add_child(
                scene.root,
                NodeKind::Xform(XformOps::with_ops(vec![XformOp::Translate(Vector3 {
                    x: 0.0,
                    y: 10.0,
                    z: 0.0,
                })])),
            )
            .unwrap();
        let mesh = scene
            .add_child(
                mover,
                NodeKind::mesh(MeshBinding::new(mesh_with(vec![[0.0; 3], [1.0, 1.0, 1.0]]))),
            )
            .unwrap();

        let local = local_bounds(&scene, mesh).unwrap().unwrap();
        assert_eq!(local.max.y, 1.0);
        let world = world_bounds(&scene, mesh).unwrap().unwrap();
        assert!(
            (world.min.y - 10.0).abs() < 1e-12,
            "min.y = {}",
            world.min.y
        );
        assert!(
            (world.max.y - 11.0).abs() < 1e-12,
            "max.y = {}",
            world.max.y
        );
        assert_eq!(
            world_bounds(&scene, mover).unwrap().unwrap(),
            world,
            "变换节点的世界盒就是子节点的世界盒并集"
        );
    }

    #[test]
    fn cameras_and_lights_have_no_bounds() {
        let mut scene = Scene3d::new();
        let camera = scene
            .add_child(
                scene.root,
                NodeKind::Camera(geom23_contracts::camera::CameraParams {
                    projection: geom23_contracts::camera::Projection::Perspective,
                    horizontal_fov_deg: 50.0,
                    clipping_range: (0.1, 1000.0),
                    focus_distance: 10.0,
                    f_stop: 0.0,
                }),
            )
            .unwrap();
        let light = scene
            .add_child(scene.root, NodeKind::Light(Default::default()))
            .unwrap();
        assert_eq!(world_bounds(&scene, camera).unwrap(), None);
        assert_eq!(world_bounds(&scene, light).unwrap(), None);
        assert!(matches!(
            world_bounds(&scene, NodeId::from_index(77)),
            Err(SceneError::NotFound(_))
        ));
    }

    #[test]
    fn cache_tracks_both_levels() {
        let mut cache = BoundsCache::new();
        assert!(cache.is_empty());
        let node = NodeId::from_index(4);
        let bounds = BBox3D {
            min: Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            max: Point3D {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            },
        };
        cache.set_local(node, bounds);
        cache.set_world(node, bounds);
        assert_eq!(cache.local(node), Some(bounds));
        assert_eq!(cache.world(node), Some(bounds));
        assert_eq!(cache.len(), 1);
        cache.remove(node);
        assert!(cache.is_empty());
        cache.set_local(node, bounds);
        cache.clear();
        assert!(cache.is_empty());
    }
}
