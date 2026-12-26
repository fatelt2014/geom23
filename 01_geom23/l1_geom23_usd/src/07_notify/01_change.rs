//! 变更项与批次（`usd.md` §8）。
//!
//! 通知里只给节点路径和变化类型，不携带整份数据；同一批修改只通知一次。

use crate::path::SdfPath;

/// 订阅句柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChangeHandle(u64);

impl ChangeHandle {
    /// 句柄的内部编号。
    #[must_use]
    pub fn value(self) -> u64 {
        self.0
    }

    /// 由编号还原（只供本 crate 与测试使用）。
    #[must_use]
    pub fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// 一条变更。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    /// 新增节点。
    Added(SdfPath),
    /// 删除节点。
    Removed(SdfPath),
    /// 节点上的属性发生变化。
    AttrChanged {
        /// 节点路径。
        prim: SdfPath,
        /// 属性名。
        attr: String,
    },
}

impl Change {
    /// 受影响的节点路径。
    #[must_use]
    pub fn prim(&self) -> &SdfPath {
        match self {
            Self::Added(path) | Self::Removed(path) => path,
            Self::AttrChanged { prim, .. } => prim,
        }
    }
}

/// 一批变更：同一轮修改里的去重集合。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeBatch {
    changes: Vec<Change>,
}

impl ChangeBatch {
    /// 空批次。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 变更条数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    /// 没有变更。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// 追加一条；与已记录的内容重复时不重复入栈（§8 同一批修改只通知一次）。
    pub fn push(&mut self, change: Change) -> bool {
        if self.changes.contains(&change) {
            return false;
        }
        self.changes.push(change);
        true
    }

    /// 逐条迭代。
    pub fn iter(&self) -> core::slice::Iter<'_, Change> {
        self.changes.iter()
    }

    /// 取走内部内容。
    #[must_use]
    pub fn into_vec(self) -> Vec<Change> {
        self.changes
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.changes.clear();
    }
}

impl IntoIterator for ChangeBatch {
    type Item = Change;
    type IntoIter = std::vec::IntoIter<Change>;

    fn into_iter(self) -> Self::IntoIter {
        self.changes.into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::parse;

    fn path(text: &str) -> SdfPath {
        parse(text).unwrap()
    }

    #[test]
    fn batch_dedups_within_one_round() {
        let mut batch = ChangeBatch::new();
        assert!(batch.is_empty());
        assert!(batch.push(Change::Added(path("/World"))));
        assert!(!batch.push(Change::Added(path("/World"))));
        assert!(batch.push(Change::AttrChanged {
            prim: path("/World"),
            attr: "purpose".to_string(),
        }));
        assert_eq!(batch.len(), 2);

        let collected: Vec<Change> = batch.clone().into_iter().collect();
        assert_eq!(collected.len(), 2);
        batch.clear();
        assert!(batch.is_empty());
    }

    #[test]
    fn change_reports_its_prim() {
        assert_eq!(Change::Removed(path("/A")).prim(), &path("/A"));
        assert_eq!(
            Change::AttrChanged {
                prim: path("/A/B"),
                attr: "points".to_string(),
            }
            .prim(),
            &path("/A/B")
        );
    }

    #[test]
    fn handle_roundtrips_its_raw_value() {
        let handle = ChangeHandle::from_raw(7);
        assert_eq!(handle.value(), 7);
    }
}
