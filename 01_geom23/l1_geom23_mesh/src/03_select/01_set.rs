//! 点线面选择集（`网格.md` §6.1）。
//!
//! 选择集用升序去重的 `u32` 编号：顶点 / 面是 USD 数组下标，边是
//! [`crate::topology::HalfedgeMesh`] 的边号。编辑后编号仍指向原元素，
//! 被删除的元素由编辑方从集合里移除（`网格.md` §6.1 第二条）。

use crate::error::{MeshError, Result};

/// 元素选择模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectMode {
    /// 点选。
    #[default]
    Vertex,
    /// 边选。
    Edge,
    /// 面选。
    Face,
}

/// 选择集的一次修改动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectOp {
    /// 用新集合替换（清空后写入）。
    Set,
    /// 加选。
    Add,
    /// 减选。
    Remove,
    /// 反选（在集合里则移出，否则写入）。
    Toggle,
}

/// 一组元素编号：升序、去重、可二分查找。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdSet {
    ids: Vec<u32>,
}

impl IdSet {
    /// 空集合。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 由任意顺序的编号构造（自动去重排序）。
    #[must_use]
    pub fn from_slice(ids: &[u32]) -> Self {
        let mut set = Self { ids: ids.to_vec() };
        set.ids.sort_unstable();
        set.ids.dedup();
        set
    }

    /// 元素个数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// 空集合。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// 是否包含某个编号。
    #[must_use]
    pub fn contains(&self, id: u32) -> bool {
        self.ids.binary_search(&id).is_ok()
    }

    /// 写入一个编号，返回是否新增。
    pub fn insert(&mut self, id: u32) -> bool {
        match self.ids.binary_search(&id) {
            Ok(_) => false,
            Err(index) => {
                self.ids.insert(index, id);
                true
            }
        }
    }

    /// 移出一个编号，返回是否存在。
    pub fn remove(&mut self, id: u32) -> bool {
        match self.ids.binary_search(&id) {
            Ok(index) => {
                self.ids.remove(index);
                true
            }
            Err(_) => false,
        }
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.ids.clear();
    }

    /// 按升序迭代编号。
    pub fn iter(&self) -> core::slice::Iter<'_, u32> {
        self.ids.iter()
    }

    /// 升序编号切片。
    #[must_use]
    pub fn as_slice(&self) -> &[u32] {
        &self.ids
    }
}

/// 点、边、面三个选择集（`网格.md` §6.1）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// 选中的顶点。
    pub vertices: IdSet,
    /// 选中的边。
    pub edges: IdSet,
    /// 选中的面。
    pub faces: IdSet,
}

impl Selection {
    /// 空选择。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 三个集合都空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty() && self.edges.is_empty() && self.faces.is_empty()
    }

    /// 按模式取集合。
    #[must_use]
    pub fn ids(&self, mode: SelectMode) -> &IdSet {
        match mode {
            SelectMode::Vertex => &self.vertices,
            SelectMode::Edge => &self.edges,
            SelectMode::Face => &self.faces,
        }
    }

    /// 按模式取集合（可写）。
    pub fn ids_mut(&mut self, mode: SelectMode) -> &mut IdSet {
        match mode {
            SelectMode::Vertex => &mut self.vertices,
            SelectMode::Edge => &mut self.edges,
            SelectMode::Face => &mut self.faces,
        }
    }

    /// 清空三个集合。
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.edges.clear();
        self.faces.clear();
    }

    /// 按 [`SelectOp`] 改一个模式的集合。
    pub fn apply(&mut self, mode: SelectMode, op: SelectOp, ids: &[u32]) {
        let set = self.ids_mut(mode);
        match op {
            SelectOp::Set => {
                set.clear();
                for id in ids {
                    set.insert(*id);
                }
            }
            SelectOp::Add => {
                for id in ids {
                    set.insert(*id);
                }
            }
            SelectOp::Remove => {
                for id in ids {
                    set.remove(*id);
                }
            }
            SelectOp::Toggle => {
                for id in ids {
                    if !set.remove(*id) {
                        set.insert(*id);
                    }
                }
            }
        }
    }

    /// 元素总数（三个集合之和）。
    #[must_use]
    pub fn total(&self) -> usize {
        self.vertices.len() + self.edges.len() + self.faces.len()
    }

    /// 某个模式是否为空，空集合上的编辑操作应返回 [`MeshError::EmptySelection`]。
    pub fn require(&self, mode: SelectMode) -> Result<()> {
        if self.ids(mode).is_empty() {
            return Err(MeshError::EmptySelection);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_set_keeps_sorted_unique_ids() {
        let set = IdSet::from_slice(&[5, 1, 5, 3]);
        assert_eq!(set.as_slice(), &[1, 3, 5]);
        assert!(set.contains(3));
        assert!(!set.contains(4));
        assert_eq!(set.len(), 3);
        assert!(!set.is_empty());
    }

    #[test]
    fn insert_and_remove_report_novelty() {
        let mut set = IdSet::new();
        assert!(set.insert(2));
        assert!(!set.insert(2));
        assert!(set.insert(1));
        assert_eq!(set.as_slice(), &[1, 2]);
        assert!(set.remove(1));
        assert!(!set.remove(1));
        assert_eq!(set.as_slice(), &[2]);
        set.clear();
        assert!(set.is_empty());
    }

    #[test]
    fn apply_supports_all_four_operations() {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, SelectOp::Set, &[1, 2, 3]);
        assert_eq!(selection.vertices.as_slice(), &[1, 2, 3]);
        assert_eq!(selection.total(), 3);

        selection.apply(SelectMode::Vertex, SelectOp::Add, &[3, 4]);
        assert_eq!(selection.vertices.as_slice(), &[1, 2, 3, 4]);

        selection.apply(SelectMode::Vertex, SelectOp::Remove, &[2]);
        assert_eq!(selection.vertices.as_slice(), &[1, 3, 4]);

        selection.apply(SelectMode::Vertex, SelectOp::Toggle, &[3, 5]);
        assert_eq!(selection.vertices.as_slice(), &[1, 4, 5]);

        selection.apply(SelectMode::Vertex, SelectOp::Set, &[7]);
        assert_eq!(selection.vertices.as_slice(), &[7]);
        assert!(selection.edges.is_empty());
    }

    #[test]
    fn modes_are_independent() {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, SelectOp::Add, &[0]);
        selection.apply(SelectMode::Edge, SelectOp::Add, &[9]);
        assert_eq!(selection.ids(SelectMode::Face).as_slice(), &[0]);
        assert_eq!(selection.ids(SelectMode::Edge).as_slice(), &[9]);
        assert!(selection.ids(SelectMode::Vertex).is_empty());

        selection.ids_mut(SelectMode::Vertex).insert(4);
        assert_eq!(selection.vertices.as_slice(), &[4]);
        assert_eq!(selection.total(), 3);

        selection.clear();
        assert!(selection.is_empty());
    }

    #[test]
    fn empty_mode_is_reported() {
        let selection = Selection::new();
        assert_eq!(
            selection.require(SelectMode::Vertex),
            Err(MeshError::EmptySelection)
        );
    }

    #[test]
    fn default_mode_is_vertex() {
        assert_eq!(SelectMode::default(), SelectMode::Vertex);
    }
}
