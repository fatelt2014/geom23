//! 场景（`3d场景.md` §5 `Scene3d`）：节点树本体、增删改查、层级遍历。
//!
//! 只维护树结构与可见性；变换求值、包围盒、拾取、渲染数据都在各自模块，
//! 需要时再从这棵树读（`3d场景.md` §4）。

use crate::error::{Result, SceneError};
use crate::node::{Node, NodeId, NodeKind};
use crate::store::NodeStore;

/// 一个 3D 场景。
#[derive(Clone, Debug)]
pub struct Scene3d {
    /// 根节点（恒为 `Group`，恒存在）。
    pub root: NodeId,
    nodes: NodeStore,
    revision: u64,
}

impl Scene3d {
    /// 新场景：只有根节点。
    #[must_use]
    pub fn new() -> Self {
        let mut nodes = NodeStore::new();
        let root = nodes.insert(Node::new(NodeKind::Group));
        Self {
            root,
            nodes,
            revision: 0,
        }
    }

    /// 结构修订号：任何增删改都加一（`3d场景.md` §7 的脏标记依据）。
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 取节点。
    pub fn node(&self, id: NodeId) -> Result<&Node> {
        self.nodes.get(id).ok_or(SceneError::NotFound(id))
    }

    /// 改节点。
    pub fn node_mut(&mut self, id: NodeId) -> Result<&mut Node> {
        self.touch();
        self.nodes.get_mut(id).ok_or(SceneError::NotFound(id))
    }

    /// 节点种类。
    pub fn kind(&self, id: NodeId) -> Result<&NodeKind> {
        Ok(&self.node(id)?.kind)
    }

    /// 加一个子节点，返回新编号。
    pub fn add_child(&mut self, parent: NodeId, kind: NodeKind) -> Result<NodeId> {
        if !self.nodes.contains(parent) {
            return Err(SceneError::NotFound(parent));
        }
        let mut node = Node::new(kind);
        node.parent = Some(parent);
        let id = self.nodes.insert(node);
        let slot = self
            .nodes
            .get_mut(parent)
            .ok_or(SceneError::NotFound(parent))?;
        slot.children.push(id);
        self.touch();
        Ok(id)
    }

    /// 删除一个节点及其整棵子树；根不能删。
    pub fn remove(&mut self, id: NodeId) -> Result<()> {
        if id == self.root {
            return Err(SceneError::InvalidParam("cannot remove the scene root"));
        }
        let parent = self.node(id)?.parent.ok_or(SceneError::InvalidParam(
            "node has no parent and is not the root",
        ))?;
        if let Some(holder) = self.nodes.get_mut(parent) {
            holder.children.retain(|child| *child != id);
        }
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            if let Some(node) = self.nodes.take(current) {
                stack.extend(node.children);
            }
        }
        self.touch();
        Ok(())
    }

    /// 换父节点；会成环时拒绝。
    pub fn reparent(&mut self, id: NodeId, new_parent: NodeId) -> Result<()> {
        if id == self.root {
            return Err(SceneError::InvalidParam("cannot reparent the scene root"));
        }
        if !self.nodes.contains(new_parent) {
            return Err(SceneError::NotFound(new_parent));
        }
        if id == new_parent || self.is_ancestor(id, new_parent) {
            return Err(SceneError::InvalidParam("reparent would create a cycle"));
        }
        let old_parent = self.node(id)?.parent.ok_or(SceneError::InvalidParam(
            "node has no parent and is not the root",
        ))?;
        if old_parent == new_parent {
            return Ok(());
        }
        if let Some(holder) = self.nodes.get_mut(old_parent) {
            holder.children.retain(|child| *child != id);
        }
        if let Some(holder) = self.nodes.get_mut(new_parent) {
            holder.children.push(id);
        }
        if let Some(node) = self.nodes.get_mut(id) {
            node.parent = Some(new_parent);
        }
        self.touch();
        Ok(())
    }

    /// 直接子节点。
    pub fn children(&self, id: NodeId) -> Result<&[NodeId]> {
        Ok(&self.node(id)?.children)
    }

    /// 整棵子树（先序、不含自己）。
    pub fn descendants(&self, id: NodeId) -> Result<Vec<NodeId>> {
        let mut out = Vec::new();
        let mut stack: Vec<NodeId> = self.node(id)?.children.iter().rev().copied().collect();
        while let Some(current) = stack.pop() {
            out.push(current);
            if let Some(node) = self.nodes.get(current) {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        Ok(out)
    }

    /// `ancestor` 是否 `node` 的严格祖先。
    #[must_use]
    pub fn is_ancestor(&self, ancestor: NodeId, node: NodeId) -> bool {
        let mut cursor = self.nodes.get(node).and_then(|node| node.parent);
        while let Some(current) = cursor {
            if current == ancestor {
                return true;
            }
            cursor = self.nodes.get(current).and_then(|node| node.parent);
        }
        false
    }

    /// 自身与所有祖先都可见。
    #[must_use]
    pub fn is_visible_in_hierarchy(&self, id: NodeId) -> bool {
        let mut cursor = Some(id);
        while let Some(current) = cursor {
            match self.nodes.get(current) {
                Some(node) if node.visible => cursor = node.parent,
                _ => return false,
            }
        }
        true
    }

    /// 设可见性。
    pub fn set_visible(&mut self, id: NodeId, visible: bool) -> Result<()> {
        self.node_mut(id)?.visible = visible;
        Ok(())
    }

    /// 按编号升序遍历全部节点（含根）。
    pub fn iter(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        self.nodes.iter()
    }

    /// 第一台可见的相机节点（先序遍历，跳过不可见子树）。
    ///
    /// `view` 与 `pick` 只有相机参数（内参），外参得从场景里的相机节点取（`3d场景.md` §6 §10）。
    #[must_use]
    pub fn first_camera(&self) -> Option<NodeId> {
        let mut stack = vec![self.root];
        while let Some(current) = stack.pop() {
            let node = self.nodes.get(current)?;
            if !node.visible {
                continue;
            }
            if matches!(node.kind, NodeKind::Camera(_)) {
                return Some(current);
            }
            stack.extend(node.children.iter().rev().copied());
        }
        None
    }

    /// 活着的节点数（含根）。
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// 结构变了：修订号加一。
    pub fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}

impl Default for Scene3d {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Scene3d, NodeId, NodeId, NodeId) {
        let mut scene = Scene3d::new();
        let world = scene.add_child(scene.root, NodeKind::Group).unwrap();
        let cube = scene.add_child(world, NodeKind::Group).unwrap();
        let camera = scene.add_child(world, NodeKind::Group).unwrap();
        (scene, world, cube, camera)
    }

    #[test]
    fn new_scene_has_only_a_root() {
        let scene = Scene3d::new();
        assert_eq!(scene.node_count(), 1);
        assert_eq!(scene.root, NodeId::from_index(0));
        assert_eq!(scene.revision(), 0);
        assert!(scene.children(scene.root).unwrap().is_empty());
    }

    #[test]
    fn add_child_links_both_directions() {
        let (scene, world, cube, _) = sample();
        assert_eq!(scene.node(world).unwrap().parent, Some(scene.root));
        assert_eq!(scene.node(cube).unwrap().parent, Some(world));
        assert_eq!(scene.children(world).unwrap().len(), 2);
        assert_eq!(scene.descendants(scene.root).unwrap().len(), 3);
        assert!(scene.revision() > 0);
    }

    #[test]
    fn descendants_are_preorder() {
        let (mut scene, world, cube, camera) = sample();
        let child = scene.add_child(cube, NodeKind::Group).unwrap();
        let order = scene.descendants(world).unwrap();
        assert_eq!(order, vec![cube, child, camera]);
    }

    #[test]
    fn removing_a_node_takes_its_subtree() {
        let (mut scene, world, cube, camera) = sample();
        scene.add_child(cube, NodeKind::Group).unwrap();
        scene.remove(cube).unwrap();
        assert!(!scene.children(world).unwrap().contains(&cube));
        assert_eq!(scene.node_count(), 3, "world + camera + root");
        assert_eq!(scene.children(world).unwrap(), &[camera]);
    }

    #[test]
    fn root_cannot_be_removed_or_reparented() {
        let (mut scene, world, _, _) = sample();
        assert!(matches!(
            scene.remove(scene.root),
            Err(SceneError::InvalidParam(_))
        ));
        assert!(matches!(
            scene.reparent(scene.root, world),
            Err(SceneError::InvalidParam(_))
        ));
    }

    #[test]
    fn reparent_moves_and_rejects_cycles() {
        let (mut scene, world, cube, _) = sample();
        let other = scene.add_child(scene.root, NodeKind::Group).unwrap();
        scene.reparent(cube, other).unwrap();
        assert_eq!(scene.node(cube).unwrap().parent, Some(other));
        assert!(!scene.children(world).unwrap().contains(&cube));

        let grand = scene.add_child(cube, NodeKind::Group).unwrap();
        assert!(matches!(
            scene.reparent(cube, grand),
            Err(SceneError::InvalidParam(_))
        ));
        // cube 已挂到 other 下：other 是 grand 的祖先，world 不再是
        assert!(scene.is_ancestor(other, grand));
        assert!(!scene.is_ancestor(world, grand));
        assert!(!scene.is_ancestor(grand, world));
    }

    #[test]
    fn missing_nodes_are_reported_not_skipped() {
        let (mut scene, _, _, _) = sample();
        let ghost = NodeId::from_index(99);
        assert!(matches!(scene.node(ghost), Err(SceneError::NotFound(_))));
        assert!(matches!(
            scene.add_child(ghost, NodeKind::Group),
            Err(SceneError::NotFound(_))
        ));
    }

    #[test]
    fn visibility_walks_up_the_hierarchy() {
        let (mut scene, world, cube, _) = sample();
        scene.set_visible(world, false).unwrap();
        assert!(!scene.is_visible_in_hierarchy(cube));
        assert!(scene.is_visible_in_hierarchy(scene.root));
        scene.set_visible(world, true).unwrap();
        assert!(scene.is_visible_in_hierarchy(cube));
    }
}
