//! 变化收集（`3d场景.md` §7）：只打标记，不立即重算；每帧渲染前统一处理一次。
//!
//! 两步分工：
//! - 标记：[`DirtyQueue::mark`] / [`DirtyQueue::mark_subtree`]，同一节点只留一条；
//! - 重算：[`apply`]，把队列里的节点逐个算世界变换与世界包围盒，写进 [`UpdateCache`]，
//!   并把重算了哪些节点写进 [`UpdateReport`]（验收项 2 用 `recompute_count` 证明
//!   「改了谁只重算谁及其后代」）。

use std::collections::BTreeMap;

use geom23_contracts::base::BBox3D;
use geom23_contracts::space::AffineTransform;

use crate::bounds::{self, BoundsCache};
use crate::error::Result;
use crate::node::{NodeId, NodeKind};
use crate::scene::Scene3d;
use crate::world;

/// 待重算的节点清单（去重、保持首次标记顺序）。
#[derive(Clone, Debug, Default)]
pub struct DirtyQueue {
    nodes: Vec<NodeId>,
}

impl DirtyQueue {
    /// 空队列。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 标记一个节点；已在队列里就不重复加。
    pub fn mark(&mut self, node: NodeId) {
        if !self.nodes.contains(&node) {
            self.nodes.push(node);
        }
    }

    /// 标记一个节点及其整棵子树（变换改了要带上后代，`3d场景.md` §7）。
    pub fn mark_subtree(&mut self, scene: &Scene3d, node: NodeId) -> Result<()> {
        self.mark(node);
        for descendant in scene.descendants(node)? {
            self.mark(descendant);
        }
        Ok(())
    }

    /// 是否已标记。
    #[must_use]
    pub fn contains(&self, node: NodeId) -> bool {
        self.nodes.contains(&node)
    }

    /// 待处理个数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// 没有待处理项。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 取出全部待处理项（队列清空）。
    #[must_use]
    pub fn take(&mut self) -> Vec<NodeId> {
        core::mem::take(&mut self.nodes)
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.nodes.clear();
    }
}

/// 一次统一处理的结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateReport {
    /// 本帧重算了世界变换 / 包围盒的节点（按队列顺序）。
    pub recomputed: Vec<NodeId>,
    /// 重算次数（验收项 2 用它证明「只重算受影响的部分」）。
    pub recompute_count: usize,
}

/// 世界变换与世界包围盒的两档缓存（`3d场景.md` §7）。
///
/// 只存被 [`apply`] 算过的节点；渲染与拾取读不到时按需现算，不影响正确性。
#[derive(Clone, Debug, Default)]
pub struct UpdateCache {
    world: BTreeMap<u32, AffineTransform>,
    bounds: BoundsCache,
}

impl UpdateCache {
    /// 空缓存。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 取某节点的世界变换。
    #[must_use]
    pub fn world_of(&self, node: NodeId) -> Option<AffineTransform> {
        self.world.get(&node.index()).copied()
    }

    /// 取某节点的世界包围盒。
    #[must_use]
    pub fn bounds_of(&self, node: NodeId) -> Option<BBox3D> {
        self.bounds.world(node)
    }

    /// 丢掉一个节点的两档缓存（节点被删时用）。
    pub fn remove(&mut self, node: NodeId) {
        self.world.remove(&node.index());
        self.bounds.remove(node);
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.world.clear();
        self.bounds.clear();
    }

    /// 缓存了多少个节点（世界变换与世界盒合并计数）。
    #[must_use]
    pub fn len(&self) -> usize {
        self.world.len().max(self.bounds.len())
    }

    /// 一个都没有。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// 统一处理一次：更新队列里各节点的世界变换与世界包围盒（`3d场景.md` §7）。
///
/// 队列由 [`DirtyQueue::mark_subtree`] 展开过后代，所以这里只管逐条重算，不再扩散范围。
/// 队列里已删除的节点直接跳过（不进 `recomputed`，也不报错）：删节点后清缓存是编辑器的事，
/// 不该让一次帧前处理整体失败。
pub fn apply(
    scene: &Scene3d,
    queue: &mut DirtyQueue,
    cache: &mut UpdateCache,
) -> Result<UpdateReport> {
    let pending = queue.take();
    let mut recomputed = Vec::with_capacity(pending.len());
    for node in pending {
        if scene.node(node).is_err() {
            cache.remove(node);
            continue;
        }
        let world = world::world_transform(scene, node)?;
        cache.world.insert(node.index(), world);
        if matches!(scene.kind(node)?, NodeKind::Mesh(_)) {
            match bounds::world_bounds(scene, node)? {
                Some(bounds) => cache.bounds.set_world(node, bounds),
                None => cache.bounds.remove(node),
            }
        }
        recomputed.push(node);
    }
    Ok(UpdateReport {
        recompute_count: recomputed.len(),
        recomputed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::MeshBinding;
    use crate::xform_op::{XformOp, XformOps};
    use geom23_contracts::base::{Point3D, Vector3};
    use geom23_contracts::mesh::Mesh;

    fn translating(offset: f64) -> NodeKind {
        NodeKind::Xform(XformOps::with_ops(vec![XformOp::Translate(Vector3 {
            x: 0.0,
            y: offset,
            z: 0.0,
        })]))
    }

    fn cube() -> NodeKind {
        NodeKind::mesh(MeshBinding::new(Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
            ..Mesh::new()
        }))
    }

    #[test]
    fn marking_is_deduplicated_and_ordered() {
        let mut queue = DirtyQueue::new();
        assert!(queue.is_empty());
        let a = NodeId::from_index(1);
        let b = NodeId::from_index(2);
        queue.mark(a);
        queue.mark(b);
        queue.mark(a);
        assert_eq!(queue.len(), 2);
        assert!(queue.contains(a));
        assert_eq!(queue.take(), vec![a, b]);
        assert!(queue.is_empty());
        assert!(!queue.contains(a));
    }

    #[test]
    fn subtree_marking_covers_descendants() {
        let mut scene = Scene3d::new();
        let world = scene.add_child(scene.root, NodeKind::Group).unwrap();
        let cube = scene.add_child(world, NodeKind::Group).unwrap();
        let grand = scene.add_child(cube, NodeKind::Group).unwrap();
        let other = scene.add_child(scene.root, NodeKind::Group).unwrap();

        let mut queue = DirtyQueue::new();
        queue.mark_subtree(&scene, world).unwrap();
        assert_eq!(queue.len(), 3);
        assert!(queue.contains(cube));
        assert!(queue.contains(grand));
        assert!(!queue.contains(other));
        queue.clear();
        assert!(queue.is_empty());
    }

    #[test]
    fn apply_only_touches_the_marked_subtree() {
        let mut scene = Scene3d::new();
        let mover = scene.add_child(scene.root, translating(5.0)).unwrap();
        let cube = scene.add_child(mover, cube()).unwrap();
        let untouched = scene.add_child(scene.root, translating(100.0)).unwrap();

        let mut queue = DirtyQueue::new();
        let mut cache = UpdateCache::new();
        queue.mark_subtree(&scene, mover).unwrap();
        let report = apply(&scene, &mut queue, &mut cache).unwrap();

        assert_eq!(report.recompute_count, 2, "只算 mover 与它的后代");
        assert_eq!(report.recomputed, vec![mover, cube]);
        assert!(cache.world_of(untouched).is_none());
        assert_eq!(cache.len(), 2);
        assert_eq!(
            cache.bounds_of(cube),
            Some(geom23_contracts::base::BBox3D {
                min: Point3D {
                    x: 0.0,
                    y: 5.0,
                    z: 0.0
                },
                max: Point3D {
                    x: 1.0,
                    y: 6.0,
                    z: 1.0
                },
            })
        );
    }

    #[test]
    fn deleted_nodes_drop_out_of_the_cache() {
        let mut scene = Scene3d::new();
        let cube = scene.add_child(scene.root, cube()).unwrap();
        let mut queue = DirtyQueue::new();
        let mut cache = UpdateCache::new();

        queue.mark(cube);
        apply(&scene, &mut queue, &mut cache).unwrap();
        assert!(!cache.is_empty());

        scene.remove(cube).unwrap();
        queue.mark(cube);
        let report = apply(&scene, &mut queue, &mut cache).unwrap();
        assert_eq!(report.recompute_count, 0);
        assert!(cache.is_empty(), "已删节点必须连缓存一起丢掉");
    }

    #[test]
    fn cache_clear_and_remove_keep_both_levels_in_step() {
        let mut scene = Scene3d::new();
        let cube = scene.add_child(scene.root, cube()).unwrap();
        let mut cache = UpdateCache::new();
        let mut queue = DirtyQueue::new();
        queue.mark(cube);
        apply(&scene, &mut queue, &mut cache).unwrap();

        assert!(cache.world_of(cube).is_some());
        assert!(cache.bounds_of(cube).is_some());
        cache.remove(cube);
        assert!(cache.world_of(cube).is_none());
        assert!(cache.bounds_of(cube).is_none());
        assert!(cache.is_empty());

        queue.mark(cube);
        apply(&scene, &mut queue, &mut cache).unwrap();
        cache.clear();
        assert!(cache.is_empty());
    }

    #[test]
    fn report_counts_recomputation() {
        let report = UpdateReport {
            recomputed: vec![NodeId::from_index(1)],
            recompute_count: 1,
        };
        assert_eq!(report.recompute_count, 1);
        assert_eq!(report.recomputed.len(), 1);
    }
}
