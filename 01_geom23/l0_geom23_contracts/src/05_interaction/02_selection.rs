//! 选择集契约（Provisional，`00_doc/00_契约.md` §6 交互与文档）。
//!
//! 要点：id 集合 + 选择区域；面板高亮与 gizmo 共读同一份集合。

use crate::base::{Point2D, Rect2D};
use crate::hit::{HitFilter, InstanceId};

/// 可选元素：实例 + 子元素号。
///
/// `sub == 0` 表示整个实例；点 / 边 / 面等细分元素用其它值，语义由实现方定义。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SelectId {
    /// 实例。
    pub instance: InstanceId,
    /// 子元素号。
    pub sub: u32,
}

impl SelectId {
    /// 整个实例。
    pub const fn whole(instance: InstanceId) -> Self {
        Self { instance, sub: 0 }
    }
}

/// 选择集：去重、保持加入顺序。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionSet {
    items: Vec<SelectId>,
}

impl SelectionSet {
    /// 空集合。
    pub const fn empty() -> Self {
        Self { items: Vec::new() }
    }

    /// 数量。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 是否包含。
    pub fn contains(&self, id: SelectId) -> bool {
        self.items.contains(&id)
    }

    /// 加入；已存在返回 `false`。
    pub fn insert(&mut self, id: SelectId) -> bool {
        if self.contains(id) {
            return false;
        }
        self.items.push(id);
        true
    }

    /// 移除；不存在返回 `false`。
    pub fn remove(&mut self, id: SelectId) -> bool {
        match self.items.iter().position(|x| *x == id) {
            Some(i) => {
                self.items.remove(i);
                true
            }
            None => false,
        }
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// 按加入顺序迭代。
    pub fn iter(&self) -> impl Iterator<Item = SelectId> + '_ {
        self.items.iter().copied()
    }
}

/// 区域选择的叠加方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionMode {
    /// 替换。
    Replace,
    /// 追加。
    Add,
    /// 减去。
    Remove,
    /// 反选。
    Toggle,
}

/// 选择区域：画布点或矩形框。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelectionRegion {
    /// 点选。
    Point(Point2D),
    /// 框选。
    Rect(Rect2D),
}

/// 选择宿主。
pub trait SelectionHost {
    /// 当前集合，只读；面板高亮与 gizmo 直接读它。
    fn set(&self) -> &SelectionSet;

    /// 按 `region` + `mode` 更新集合，命中判定复用 `HitTest`。
    fn apply(&mut self, region: SelectionRegion, mode: SelectionMode, filter: HitFilter);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_set_is_ordered_and_deduped() {
        let mut set = SelectionSet::empty();
        let whole = SelectId::whole(InstanceId(1));
        let sub_element = SelectId {
            instance: InstanceId(1),
            sub: 2,
        };

        assert!(set.insert(whole));
        assert!(!set.insert(whole), "同一元素重复加入返回 false");
        assert!(set.insert(sub_element));
        assert_eq!(set.len(), 2);
        // 保持加入顺序
        assert_eq!(set.iter().collect::<Vec<_>>(), vec![whole, sub_element]);

        assert!(set.remove(whole));
        assert!(!set.remove(whole));
        assert!(set.contains(sub_element));

        set.clear();
        assert!(set.is_empty());
    }

    #[test]
    fn whole_select_id_uses_sub_zero() {
        assert_eq!(SelectId::whole(InstanceId(9)).sub, 0);
    }
}
