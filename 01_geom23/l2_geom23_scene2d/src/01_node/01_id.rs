//! 节点号（`2d场景.md` §5 `Scene` / `Node` 的引用口径）。
//!
//! 节点号由 [`crate::scene::Scene`] 发放，单调递增、删除后不复用；
//! 引用以值传递，跨场景的节点号没有意义（层内不做全局池）。

use core::fmt;

/// 显示树里的一个节点号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

impl NodeId {
    /// 场景根节点号；`Scene::new` 建出来的第一号恒为它。
    pub const ROOT: Self = Self(0);
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_is_zero_and_orders_by_id() {
        assert_eq!(NodeId::ROOT.0, 0);
        assert!(NodeId(1) > NodeId::ROOT);
        assert_eq!(NodeId(3).to_string(), "#3");
    }
}
