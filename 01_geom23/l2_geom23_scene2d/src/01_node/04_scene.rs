//! 场景与显示树（`2d场景.md` §5 `Scene` / §6 变换传播）。
//!
//! 只回答「2D 画面由哪些内容组成、按什么顺序叠加」，不回答文档结构、撤销、像素怎么算。
//! 节点存在 `BTreeMap` 里（按节点号升序迭代，遍历结果稳定、便于测试与 diff）。

use std::collections::BTreeMap;

use geom23_contracts::space::AffineTransform;

use crate::error::{Result, SceneError};
use crate::id::NodeId;
use crate::node::Node;
use crate::transform;

/// 一棵 2D 场景：一个根节点 + 节点表 + 修订号 + 每节点版本（`2d场景.md` §9「依赖版本」）。
#[derive(Clone, Debug)]
pub struct Scene {
    root: NodeId,
    nodes: BTreeMap<NodeId, Node>,
    /// 每节点版本：本节点或其任一后代被改动都会变（编组结果依赖整棵子树）。
    versions: BTreeMap<NodeId, u64>,
    next: u32,
    version_seq: u64,
    revision: u64,
}

impl Scene {
    /// 建一棵只有根编组的空场景。
    pub fn new() -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert(NodeId::ROOT, Node::group(false));
        let mut versions = BTreeMap::new();
        versions.insert(NodeId::ROOT, 1);
        Self {
            root: NodeId::ROOT,
            nodes,
            versions,
            next: 1,
            version_seq: 1,
            revision: 0,
        }
    }

    /// 根节点号。
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// 节点数（含根）。
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// 修订号：任何结构 / 内容 / 参数变化都会 +1，缓存按它对版本。
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 手动推进修订号（内容句柄内部变化时由调用方声明）。
    ///
    /// 会同时把所有节点的版本推进——「内容换了像素」这种事本层看不见，
    /// 只能由调用方声明「这棵树变了」，宁可多失效不要给错图。
    pub fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        let ids: Vec<NodeId> = self.versions.keys().copied().collect();
        for id in ids {
            self.bump_version(id);
        }
    }

    /// 节点的依赖版本（`2d场景.md` §9）：本节点或其后代改动都会让它变，缓存按它对版本。
    pub fn version(&self, id: NodeId) -> u64 {
        self.versions.get(&id).copied().unwrap_or(0)
    }

    /// 结构性改动只推进修订号——节点版本由调用点按「哪些节点被影响」精确推进，
    /// 否则每改一层都会把整棵树的缓存打掉（§15 第 3 条要求其余层复用）。
    fn note_change(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// 推进一个节点及其所有祖先的版本（子改动要让父的编组结果失效）。
    fn bump_version(&mut self, id: NodeId) {
        self.version_seq = self.version_seq.wrapping_add(1);
        let seq = self.version_seq;
        let mut cursor = Some(id);
        while let Some(current) = cursor {
            self.versions.insert(current, seq);
            cursor = self.nodes.get(&current).and_then(|node| node.parent);
        }
    }

    /// 推进一个节点及其整棵子树的版本（换父、换变换会改所有后代的世界变换）。
    fn bump_subtree(&mut self, id: NodeId) {
        let victims = self.walk_preorder(id).unwrap_or_else(|_| vec![id]);
        for victim in victims {
            self.bump_version(victim);
        }
    }

    /// 读节点。
    pub fn node(&self, id: NodeId) -> Result<&Node> {
        self.nodes.get(&id).ok_or(SceneError::MissingNode(id))
    }

    /// 改节点（改完修订号 +1，本节点与祖先版本一起推进）。
    pub fn node_mut(&mut self, id: NodeId) -> Result<&mut Node> {
        if !self.nodes.contains_key(&id) {
            return Err(SceneError::MissingNode(id));
        }
        self.revision = self.revision.wrapping_add(1);
        self.bump_version(id);
        match self.nodes.get_mut(&id) {
            Some(node) => Ok(node),
            None => Err(SceneError::MissingNode(id)),
        }
    }

    /// 读子节点（顺序即叠加顺序）。
    pub fn children(&self, id: NodeId) -> Result<&[NodeId]> {
        Ok(&self.node(id)?.children)
    }

    /// 往编组里挂一个节点，返回新节点号。
    pub fn insert(&mut self, parent: NodeId, mut node: Node) -> Result<NodeId> {
        if !self.node(parent)?.is_group() {
            return Err(SceneError::Invalid("只有编组（或场景根）能挂子节点"));
        }
        node.validate()?;
        let id = NodeId(self.next);
        self.next = self.next.wrapping_add(1);
        node.parent = Some(parent);
        let is_group = node.is_group();
        let children = core::mem::take(&mut node.children);
        self.nodes.insert(id, node);
        if let Some(parent_node) = self.nodes.get_mut(&parent) {
            parent_node.children.push(id);
        }
        self.bump_version(id);
        // 预置子节点：只允许编组带进来，且父指针指向新节点（批量装配用）。
        if is_group {
            for child in children {
                let mut child_node = self
                    .nodes
                    .remove(&child)
                    .ok_or(SceneError::MissingNode(child))?;
                child_node.parent = Some(id);
                if let Some(owner) = self.nodes.get_mut(&id) {
                    owner.children.push(child);
                }
                self.nodes.insert(child, child_node);
            }
        }
        self.note_change();
        Ok(id)
    }

    /// 删除节点及其整棵子树；根节点不能删。
    pub fn remove(&mut self, id: NodeId) -> Result<()> {
        if id == self.root {
            return Err(SceneError::RootOperation("不能删除场景根节点"));
        }
        let victims = self.walk_preorder(id)?;
        let parent = self.node(id)?.parent;
        if let Some(parent) = parent {
            if let Some(parent_node) = self.nodes.get_mut(&parent) {
                parent_node.children.retain(|child| *child != id);
            }
        }
        for victim in victims {
            self.nodes.remove(&victim);
            self.versions.remove(&victim);
        }
        if let Some(parent) = parent {
            self.bump_version(parent);
        }
        self.note_change();
        Ok(())
    }

    /// 换父节点（保持整棵子树）。不允许挂进自己的后代，也不允许移动根。
    pub fn reparent(&mut self, id: NodeId, new_parent: NodeId) -> Result<()> {
        if id == self.root {
            return Err(SceneError::RootOperation("根节点没有父可换"));
        }
        if !self.node(new_parent)?.is_group() {
            return Err(SceneError::Invalid("新父节点必须是编组"));
        }
        if new_parent == id || self.descendants(id)?.contains(&new_parent) {
            return Err(SceneError::Invalid("不能把节点挂进自己的子树（成环）"));
        }
        if let Some(old_parent) = self.node(id)?.parent {
            if let Some(parent_node) = self.nodes.get_mut(&old_parent) {
                parent_node.children.retain(|child| *child != id);
            }
        }
        if let Some(node) = self.nodes.get_mut(&id) {
            node.parent = Some(new_parent);
        }
        if let Some(parent_node) = self.nodes.get_mut(&new_parent) {
            parent_node.children.push(id);
        }
        self.bump_subtree(id);
        self.note_change();
        Ok(())
    }

    /// 世界变换：本节点 → 根逐级相乘（§6，行向量口径 `p · M_本节点 · M_父 · … · M_根`）。
    ///
    /// 点先过自己的局部变换、再逐级过父变换（与 3D `world_transform` 同口径：
    /// `multiply(子, 父)` 即「先子后父」）。父在前会把子节点的旋转 / 缩放放到父空间里做，
    /// 只有纯平移时才看不出来。
    ///
    /// 变化只应影响本节点与后代（调用方按 [`Self::descendants`] 失效缓存）。
    pub fn world_transform(&self, id: NodeId) -> Result<AffineTransform> {
        let mut cursor = Some(id);
        let mut product = AffineTransform::IDENTITY;
        while let Some(current) = cursor {
            let node = self.node(current)?;
            product = transform::multiply(&product, &node.transform);
            cursor = node.parent;
        }
        Ok(product)
    }

    /// 先序遍历（自己在前，子按叠加顺序）。
    pub fn walk_preorder(&self, from: NodeId) -> Result<Vec<NodeId>> {
        let mut order = Vec::new();
        let mut stack = vec![from];
        while let Some(current) = stack.pop() {
            order.push(current);
            let node = self.node(current)?;
            for child in node.children.iter().rev() {
                stack.push(*child);
            }
        }
        Ok(order)
    }

    /// 所有后代（不含自己）。
    pub fn descendants(&self, id: NodeId) -> Result<Vec<NodeId>> {
        let mut order = self.walk_preorder(id)?;
        order.remove(0);
        Ok(order)
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{AdjustmentKind, Content};
    use crate::node::Node;
    use crate::transform::{multiply, translation};
    use geom23_contracts::base::Point2D;

    fn leaf() -> Node {
        Node::new(Content::Adjustment {
            kind: AdjustmentKind::Curves,
        })
    }

    #[test]
    fn new_scene_has_only_root_group() {
        let scene = Scene::new();
        assert_eq!(scene.node_count(), 1);
        assert_eq!(scene.root(), NodeId::ROOT);
        assert!(scene.node(NodeId::ROOT).expect("根存在").is_group());
        assert_eq!(scene.revision(), 0);
    }

    #[test]
    fn insert_and_remove_track_structure() {
        let mut scene = Scene::new();
        let group = scene
            .insert(scene.root(), Node::group(false))
            .expect("挂组");
        let child = scene.insert(group, leaf()).expect("挂叶");
        assert_eq!(scene.children(group).expect("有子"), &[child]);
        assert_eq!(scene.node_count(), 3);
        assert!(scene.revision() >= 2);

        scene.remove(group).expect("删组");
        assert_eq!(scene.node_count(), 1, "整棵子树一起删掉");
        assert!(matches!(
            scene.node(child),
            Err(SceneError::MissingNode(id)) if id == child
        ));
    }

    #[test]
    fn leaf_cannot_own_children_and_root_cannot_be_removed() {
        let mut scene = Scene::new();
        let leaf_id = scene.insert(scene.root(), leaf()).expect("挂叶");
        let result = scene.insert(leaf_id, leaf());
        assert!(matches!(result, Err(SceneError::Invalid(_))));

        let result = scene.remove(scene.root());
        assert!(matches!(result, Err(SceneError::RootOperation(_))));
    }

    #[test]
    fn world_transform_stacks_child_before_parent() {
        let mut scene = Scene::new();
        let outer = scene
            .insert(
                scene.root(),
                Node::group(false).with_transform(translation(10.0, 0.0)),
            )
            .expect("外组");
        let inner = scene
            .insert(
                outer,
                Node::group(false).with_transform(crate::transform::scaling(2.0, 2.0)),
            )
            .expect("内组：放大 2 倍");
        let leaf_id = scene
            .insert(inner, leaf().with_transform(translation(1.0, 1.0)))
            .expect("叶");

        // 点先过叶的平移、再过内组放大、最后过外组平移：p=(0,0) → (1,1) → (2,2) → (12,2)。
        // 若父在前（错口径）：(0,0) → (10,0) → (20,0) → (21,1)，一眼分得开（缩放与平移不可交换）。
        let world = scene.world_transform(leaf_id).expect("世界变换");
        let moved = crate::transform::apply(&world, Point2D { x: 0.0, y: 0.0 });
        assert!((moved.x - 12.0).abs() < 1e-12, "x = {}", moved.x);
        assert!((moved.y - 2.0).abs() < 1e-12, "y = {}", moved.y);

        // 与逐级手乘一致：p · M_叶 · M_内 · M_外。
        let hand = multiply(
            &multiply(&translation(1.0, 1.0), &crate::transform::scaling(2.0, 2.0)),
            &translation(10.0, 0.0),
        );
        assert_eq!(world.rows(), hand.rows());
    }

    #[test]
    fn reparent_moves_subtree_and_rejects_cycles() {
        let mut scene = Scene::new();
        let a = scene
            .insert(scene.root(), Node::group(false))
            .expect("组 A");
        let b = scene
            .insert(scene.root(), Node::group(false))
            .expect("组 B");
        let leaf_id = scene.insert(a, leaf()).expect("叶");

        scene.reparent(leaf_id, b).expect("换父");
        assert!(scene.children(a).expect("A 子").is_empty());
        assert_eq!(scene.children(b).expect("B 子"), &[leaf_id]);

        let result = scene.reparent(a, leaf_id);
        assert!(matches!(result, Err(SceneError::Invalid(_))), "叶不能当父");
    }

    #[test]
    fn preorder_and_descendants_are_stable() {
        let mut scene = Scene::new();
        let a = scene.insert(scene.root(), Node::group(false)).expect("A");
        let a1 = scene.insert(a, leaf()).expect("A1");
        let b = scene.insert(scene.root(), Node::group(false)).expect("B");

        let order = scene.walk_preorder(scene.root()).expect("遍历");
        assert_eq!(order, vec![scene.root(), a, a1, b]);
        assert_eq!(
            scene.descendants(scene.root()).expect("后代"),
            vec![a, a1, b]
        );
    }

    #[test]
    fn mutation_bumps_revision() {
        let mut scene = Scene::new();
        let before = scene.revision();
        scene.node_mut(scene.root()).expect("根可改").opacity = 0.5;
        assert_eq!(scene.revision(), before + 1);
        assert_eq!(scene.node(scene.root()).expect("根").opacity, 0.5);
    }
}
