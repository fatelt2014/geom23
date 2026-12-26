//! 长列表（`ui.md` §11）：列表只创建屏幕内及附近一屏的列表项，滚出后回收；
//! 滚动位置变化时只更新可见项，数据总量不影响滚动帧率。
//!
//! 这里只算「该挂哪几项」这个区间，不建节点：建节点由列表组件（[`crate::list::List`]）
//! 按区间调 [`crate::tree::ComponentTree::insert_with`] 做。

use std::ops::Range;

/// 等高的懒加载列表参数。
///
/// 等高是骨架期的口径（ArkUI `List` 的最常见形态）；不等高要靠测量缓存逐项累加，
/// 二期随 `List` 一起做。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LazyList {
    /// 数据总条数。
    pub total: usize,
    /// 单项主轴尺寸，逻辑单位。
    pub item_extent: f32,
    /// 视口主轴尺寸，逻辑单位。
    pub viewport: f32,
    /// 视口上下（左右）各多留的预挂载长度，逻辑单位。
    pub overscan: f32,
    /// 滚动偏移，逻辑单位。
    pub scroll: f32,
}

impl LazyList {
    /// 构造：预挂载默认多留一屏。
    pub fn new(total: usize, item_extent: f32, viewport: f32) -> Self {
        Self {
            total,
            item_extent: item_extent.max(0.0),
            viewport: viewport.max(0.0),
            overscan: viewport.max(0.0),
            scroll: 0.0,
        }
    }

    /// 改滚动偏移。
    pub fn with_scroll(mut self, scroll: f32) -> Self {
        self.scroll = scroll.max(0.0);
        self
    }

    /// 内容总长度（滚动条量程）。
    pub fn content_extent(&self) -> f32 {
        self.item_extent * self.total as f32
    }

    /// 某项的主轴起点。
    pub fn offset_of(&self, index: usize) -> f32 {
        self.item_extent * index as f32
    }

    /// 应当挂载的区间：可见项加上下各一段预挂载。
    pub fn visible_range(&self, scroll: f32) -> Range<usize> {
        if self.total == 0 || self.item_extent <= 0.0 {
            return 0..0;
        }
        let scroll = scroll.max(0.0);
        let start_extent = (scroll - self.overscan).max(0.0);
        let end_extent = scroll + self.viewport + self.overscan;
        let first = ((start_extent / self.item_extent).floor() as usize).min(self.total);
        let last = ((end_extent / self.item_extent).ceil() as usize).min(self.total);
        first..last.max(first)
    }

    /// 当前挂载项数（验收口径：`ui.md` §15-4）。
    pub fn attached_count(&self, scroll: f32) -> usize {
        self.visible_range(scroll).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_list_attaches_nothing() {
        let list = LazyList::new(0, 20.0, 600.0);
        assert_eq!(list.visible_range(0.0), 0..0);
        assert_eq!(list.content_extent(), 0.0);
    }

    #[test]
    fn visible_range_covers_viewport_plus_one_screen() {
        let list = LazyList::new(100_000, 20.0, 600.0);
        // 视口 600 = 30 项，上下各留 600 = 30 项
        assert_eq!(list.attached_count(0.0), 60);
        assert_eq!(list.visible_range(0.0), 0..60);

        let scrolled = list.visible_range(1_000.0);
        assert_eq!(scrolled.start, 20);
        assert_eq!(scrolled.end, 110);
        assert_eq!(scrolled.len(), 90);
        assert_eq!(list.offset_of(50), 1_000.0);
    }

    #[test]
    fn range_is_clamped_at_the_tail() {
        let list = LazyList::new(100, 20.0, 600.0);
        let tail = list.visible_range(1_800.0);
        assert_eq!(tail.end, 100);
        assert!(tail.start < tail.end);
    }

    #[test]
    fn attached_count_does_not_grow_with_total() {
        let small = LazyList::new(1_000, 20.0, 600.0);
        let huge = LazyList::new(1_000_000, 20.0, 600.0);
        assert_eq!(small.attached_count(0.0), huge.attached_count(0.0));
    }
}
