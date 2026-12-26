//! 组件节点号（`ui.md` §5 `component` 的标识部分）。
//!
//! 节点号在树内唯一、删除后不复用：绘制列表、刷新位图、命中结果都用它对齐身份，
//! 复用会让「上一帧的待刷新集合」误伤新节点。

/// 组件节点号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u64);

impl NodeId {
    /// 由裸值构造。只在存档回放与测试里直接用，树内一律由 [`IdGen`] 分配。
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// 裸值，用于位图下标（[`crate::dirty::RefreshSet`]）。
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// 节点号分配器：单调递增，不回收。
#[derive(Clone, Debug, Default)]
pub struct IdGen {
    next: u64,
}

impl IdGen {
    /// 空分配器。
    pub fn new() -> Self {
        Self { next: 0 }
    }

    /// 取下一个号。
    pub fn next_id(&mut self) -> NodeId {
        let id = NodeId(self.next);
        self.next += 1;
        id
    }

    /// 已分配的个数。
    pub fn allocated(&self) -> u64 {
        self.next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_monotonic_and_unique() {
        let mut ids = IdGen::new();
        let a = ids.next_id();
        let b = ids.next_id();
        assert_ne!(a, b);
        assert_eq!(a.raw(), 0);
        assert_eq!(b.raw(), 1);
        assert_eq!(ids.allocated(), 2);
        assert_eq!(NodeId::new(9).raw(), 9);
    }
}
