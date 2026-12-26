//! 节点存储（`3d场景.md` §5 `NodeStore`）：槽位表 + 稳定编号。
//!
//! 删除只把槽位置空，下标不复用 —— 这样旧的 [`NodeId`] 不会突然指向别的节点，
//! 脏标记与缓存里的编号也就不会串。

use crate::node::{Node, NodeId};

/// 节点槽位表。
#[derive(Clone, Debug, Default)]
pub struct NodeStore {
    slots: Vec<Option<Node>>,
}

impl NodeStore {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 放一个节点，返回新编号。
    pub fn insert(&mut self, node: Node) -> NodeId {
        let index = u32::try_from(self.slots.len()).unwrap_or(u32::MAX);
        self.slots.push(Some(node));
        NodeId::from_index(index)
    }

    /// 取节点。
    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.slots.get(id.index() as usize)?.as_ref()
    }

    /// 改节点。
    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.slots.get_mut(id.index() as usize)?.as_mut()
    }

    /// 拿走一个节点（槽位置空，编号不复用）。
    pub fn take(&mut self, id: NodeId) -> Option<Node> {
        self.slots.get_mut(id.index() as usize)?.take()
    }

    /// 是否存在。
    #[must_use]
    pub fn contains(&self, id: NodeId) -> bool {
        self.get(id).is_some()
    }

    /// 活着的节点数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// 一个节点都没有（只剩空槽）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 按编号升序遍历活着的节点。
    pub fn iter(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            slot.as_ref()
                .map(|node| (NodeId::from_index(index as u32), node))
        })
    }

    /// 按编号升序改活着的节点。
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (NodeId, &mut Node)> {
        self.slots
            .iter_mut()
            .enumerate()
            .filter_map(|(index, slot)| {
                slot.as_mut()
                    .map(|node| (NodeId::from_index(index as u32), node))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::NodeKind;

    #[test]
    fn insert_and_read_back() {
        let mut store = NodeStore::new();
        let first = store.insert(Node::new(NodeKind::Group));
        let second = store.insert(Node::new(NodeKind::Group));
        assert_ne!(first, second);
        assert!(store.contains(first));
        assert_eq!(store.len(), 2);
        assert!(!store.is_empty());
        assert_eq!(store.iter().count(), 2);
    }

    #[test]
    fn take_leaves_a_hole_that_is_not_reused() {
        let mut store = NodeStore::new();
        let first = store.insert(Node::new(NodeKind::Group));
        let second = store.insert(Node::new(NodeKind::Group));
        assert!(store.take(first).is_some());
        assert!(!store.contains(first));
        assert!(store.take(first).is_none());
        let third = store.insert(Node::new(NodeKind::Group));
        assert_ne!(third, first, "编号不复用");
        assert_eq!(third, NodeId::from_index(2));
        assert_eq!(store.len(), 2);
        assert!(store.get(second).is_some());
    }

    #[test]
    fn mutation_reaches_the_node() {
        let mut store = NodeStore::new();
        let id = store.insert(Node::new(NodeKind::Group));
        store.get_mut(id).unwrap().visible = false;
        assert!(!store.get(id).unwrap().is_visible());
        assert!(store.iter_mut().count() == 1);
    }
}
