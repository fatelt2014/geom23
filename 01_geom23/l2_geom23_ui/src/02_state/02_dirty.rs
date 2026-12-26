//! 刷新调度（`ui.md` §6.2 刷新规则）：状态改了就记一个待刷新组件，同一帧内多次改动合并，
//! 下一帧只刷新这些组件，父组件与兄弟组件不重算。
//!
//! 位图按节点号下标展开（`Vec<u64>`），节点号继续增长只追加一个字；帧边界上与契约
//! [`DirtySet`] 对齐——UI 只占其中一位「UI 有刷新」，具体是哪几个组件由本集合负责，
//! 契约位图不细化到节点（`00_doc/00_契约.md` §5 `frame`）。

use geom23_contracts::frame::DirtySet;

use crate::id::NodeId;

/// 待刷新组件集合。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefreshSet {
    words: Vec<u64>,
    marked: usize,
}

impl RefreshSet {
    /// 空集合。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记一个待刷新组件；本次新标脏返回 `true`（同帧重复标脏只算一次）。
    pub fn mark(&mut self, id: NodeId) -> bool {
        let raw = id.raw() as usize;
        let word = raw / 64;
        if self.words.len() <= word {
            self.words.resize(word + 1, 0);
        }
        let bit = 1u64 << (raw % 64);
        if self.words[word] & bit != 0 {
            return false;
        }
        self.words[word] |= bit;
        self.marked += 1;
        true
    }

    /// 是否在待刷新集合里。
    pub fn contains(&self, id: NodeId) -> bool {
        let raw = id.raw() as usize;
        match self.words.get(raw / 64) {
            Some(word) => word & (1u64 << (raw % 64)) != 0,
            None => false,
        }
    }

    /// 去重后的组件数。
    pub fn len(&self) -> usize {
        self.marked
    }

    /// 是否没有待刷新组件。
    pub fn is_empty(&self) -> bool {
        self.marked == 0
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.words.clear();
        self.marked = 0;
    }

    /// 取出并清空，按节点号升序（刷新顺序稳定，便于逐帧 diff 测试）。
    pub fn take(&mut self) -> Vec<NodeId> {
        let mut out = Vec::with_capacity(self.marked);
        for (word_index, word) in self.words.iter().enumerate() {
            let mut bits = *word;
            while bits != 0 {
                let offset = bits.trailing_zeros() as usize;
                out.push(NodeId::new((word_index * 64 + offset) as u64));
                bits &= bits - 1;
            }
        }
        self.clear();
        out
    }

    /// 把「UI 有刷新」记到帧脏集合的某一位上，交给 kernel 决定本帧要跑哪些阶段。
    pub fn mark_frame(&self, frame: &mut DirtySet, bit: u8) {
        if !self.is_empty() {
            frame.mark(bit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marking_is_idempotent_within_a_frame() {
        let mut set = RefreshSet::new();
        assert!(set.mark(NodeId::new(3)));
        assert!(!set.mark(NodeId::new(3)), "同帧重复标脏只算一次");
        assert_eq!(set.len(), 1);
        assert!(set.contains(NodeId::new(3)));
        assert!(!set.contains(NodeId::new(2)));
        assert!(!set.contains(NodeId::new(10_000)));
    }

    #[test]
    fn take_drains_in_ascending_order() {
        let mut set = RefreshSet::new();
        for raw in [130u64, 0, 64, 5] {
            set.mark(NodeId::new(raw));
        }
        let drained = set.take();
        assert_eq!(
            drained,
            vec![
                NodeId::new(0),
                NodeId::new(5),
                NodeId::new(64),
                NodeId::new(130)
            ]
        );
        assert!(set.is_empty(), "取完即清空，下一帧从零开始合并");
    }

    #[test]
    fn frame_bit_is_only_marked_when_dirty() {
        let mut set = RefreshSet::new();
        let mut frame = DirtySet::empty();
        set.mark_frame(&mut frame, 1);
        assert!(!frame.contains(1));

        set.mark(NodeId::new(7));
        set.mark_frame(&mut frame, 1);
        assert!(frame.contains(1));
    }
}
