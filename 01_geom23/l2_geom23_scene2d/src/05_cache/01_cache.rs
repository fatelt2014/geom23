//! 组合结果缓存（`2d场景.md` §9）。
//!
//! 每个节点存「组合结果 + 依赖版本」；依赖版本没变、相邻图层没变才复用。
//! 容量有上限，超出按最近最少使用（LRU）淘汰。
//!
//! 版本口径：本层用 [`Scene::revision`](crate::scene::Scene::revision) 或调用方自定的
//! 子版本号作 `generation`。命中判据只比 `generation`，不比内容——版本该什么时候涨由
//! 调用方负责（改节点参数、改内容句柄后调 `Scene::touch`）。

use std::sync::Arc;

use geom23_contracts::base::Extent2D;
use geom23_contracts::render::PixelRect;
use geom23_image::buffer::ImageBuffer;

use crate::id::NodeId;

/// 命中统计，供验收「只改一层其余缓存全复用」用（`2d场景.md` §15 第 3 条）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// 命中次数。
    pub hits: u64,
    /// 未命中次数（包含版本过旧）。
    pub misses: u64,
}

impl CacheStats {
    /// 命中率；没有查询时按 0。
    pub fn hit_rate(&self) -> f64 {
        let total = self.hits + self.misses;
        if total == 0 {
            0.0
        } else {
            self.hits as f64 / total as f64
        }
    }
}

#[derive(Debug)]
struct Entry {
    node: NodeId,
    generation: u64,
    /// 输出尺寸（区域合成与整幅合成的结果不能互相当命中）。
    size: Extent2D,
    buffer: Arc<ImageBuffer>,
    /// 缓冲里非透明像素的包围盒（`None` = 未登记，按整幅处理）。
    bounds: Option<PixelRect>,
    last_used: u64,
}

/// 按节点缓存组合结果。
#[derive(Debug)]
pub struct CompositionCache {
    capacity: usize,
    entries: Vec<Entry>,
    clock: u64,
    stats: CacheStats,
}

impl CompositionCache {
    /// 建缓存；`capacity` 为 0 表示不缓存（全部走重算）。
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Vec::new(),
            clock: 0,
            stats: CacheStats::default(),
        }
    }

    /// 容量。
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// 当前条目数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 命中统计。
    pub fn stats(&self) -> CacheStats {
        self.stats
    }

    /// 清统计（不动缓存内容，用于分段验收）。
    pub fn reset_stats(&mut self) {
        self.stats = CacheStats::default();
    }

    /// 取缓存：节点 + 版本 + 输出尺寸三者一致才命中；否则记一次未命中
    /// （旧条目留到下次写入时被替换，或由调用方 [`Self::invalidate`] 显式清掉）。
    pub fn get(
        &mut self,
        node: NodeId,
        generation: u64,
        size: Extent2D,
    ) -> Option<Arc<ImageBuffer>> {
        self.get_with_bounds(node, generation, size)
            .map(|(buffer, _bounds)| buffer)
    }

    /// 取缓存并带回登记的非透明包围盒（组合流程内部用：命中后只混这块区域）。
    pub(crate) fn get_with_bounds(
        &mut self,
        node: NodeId,
        generation: u64,
        size: Extent2D,
    ) -> Option<(Arc<ImageBuffer>, Option<PixelRect>)> {
        self.clock = self.clock.wrapping_add(1);
        let clock = self.clock;
        if let Some(index) = self.entries.iter().position(|entry| {
            entry.node == node && entry.generation == generation && entry.size == size
        }) {
            self.stats.hits += 1;
            let entry = &mut self.entries[index];
            entry.last_used = clock;
            return Some((Arc::clone(&entry.buffer), entry.bounds));
        }
        self.stats.misses += 1;
        None
    }

    /// 写入缓存；超过容量淘汰最久未用的条目。返回共享句柄，便于调用方直接用。
    pub fn insert(
        &mut self,
        node: NodeId,
        generation: u64,
        size: Extent2D,
        buffer: ImageBuffer,
    ) -> Arc<ImageBuffer> {
        self.insert_with_bounds(node, generation, size, buffer, None)
    }

    /// 写入缓存并登记非透明包围盒（组合流程内部用）。
    pub(crate) fn insert_with_bounds(
        &mut self,
        node: NodeId,
        generation: u64,
        size: Extent2D,
        buffer: ImageBuffer,
        bounds: Option<PixelRect>,
    ) -> Arc<ImageBuffer> {
        let shared = Arc::new(buffer);
        if self.capacity == 0 {
            return shared;
        }
        self.clock = self.clock.wrapping_add(1);
        let clock = self.clock;
        if let Some(index) = self.entries.iter().position(|entry| entry.node == node) {
            let entry = &mut self.entries[index];
            entry.generation = generation;
            entry.size = size;
            entry.buffer = Arc::clone(&shared);
            entry.bounds = bounds;
            entry.last_used = clock;
            return shared;
        }
        self.entries.push(Entry {
            node,
            generation,
            size,
            buffer: Arc::clone(&shared),
            bounds,
            last_used: clock,
        });
        while self.entries.len() > self.capacity {
            if let Some((victim, _)) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.last_used)
            {
                self.entries.remove(victim);
            } else {
                break;
            }
        }
        shared
    }

    /// 显式失效某个节点的所有版本（节点被删或内容整体换掉时用）。
    pub fn invalidate(&mut self, node: NodeId) {
        self.entries.retain(|entry| entry.node != node);
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_image::buffer::ImageDesc;
    use geom23_image::layout::ChannelLayout;
    use geom23_image::mode::BitDepth;

    fn buffer() -> ImageBuffer {
        ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ))
    }

    fn extent(width: u32, height: u32) -> Extent2D {
        Extent2D { width, height }
    }

    #[test]
    fn hit_requires_same_generation() {
        let mut cache = CompositionCache::new(4);
        let size = extent(1, 1);
        cache.insert(NodeId(1), 7, size, buffer());
        assert!(cache.get(NodeId(1), 7, size).is_some(), "同版本应命中");
        assert!(cache.get(NodeId(1), 8, size).is_none(), "版本变了必须重算");
        let stats = cache.stats();
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.misses, 1);
        assert!((stats.hit_rate() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn stale_entry_is_replaced_by_next_insert() {
        let mut cache = CompositionCache::new(4);
        let size = extent(1, 1);
        cache.insert(NodeId(2), 1, size, buffer());
        assert!(
            cache.get(NodeId(2), 2, size).is_none(),
            "版本不一致不算命中"
        );
        assert_eq!(cache.len(), 1, "旧条目保留，等新结果写入时替换");
        cache.insert(NodeId(2), 2, size, buffer());
        assert_eq!(cache.len(), 1, "同一节点只留一条");
        assert!(cache.get(NodeId(2), 2, size).is_some());
        assert!(cache.get(NodeId(2), 1, size).is_none(), "旧版本不再命中");
    }

    #[test]
    fn lru_evicts_least_recently_used() {
        let mut cache = CompositionCache::new(2);
        let size = extent(1, 1);
        cache.insert(NodeId(1), 1, size, buffer());
        cache.insert(NodeId(2), 1, size, buffer());
        // 用一下 1，让 2 变成最久未用。
        assert!(cache.get(NodeId(1), 1, size).is_some());
        cache.insert(NodeId(3), 1, size, buffer());
        assert_eq!(cache.len(), 2);
        assert!(cache.get(NodeId(2), 1, size).is_none(), "2 应被淘汰");
        assert!(cache.get(NodeId(1), 1, size).is_some());
        assert!(cache.get(NodeId(3), 1, size).is_some());
    }

    #[test]
    fn size_is_part_of_the_key() {
        let mut cache = CompositionCache::new(4);
        let whole = extent(4, 4);
        let region = extent(2, 2);
        cache.insert(NodeId(1), 1, whole, buffer());
        assert!(
            cache.get(NodeId(1), 1, region).is_none(),
            "整幅结果不能当区域结果的命中"
        );
        assert!(cache.get(NodeId(1), 1, whole).is_some());
    }

    #[test]
    fn capacity_zero_never_caches() {
        let mut cache = CompositionCache::new(0);
        let size = extent(1, 1);
        cache.insert(NodeId(1), 1, size, buffer());
        assert_eq!(cache.len(), 0);
        assert!(cache.get(NodeId(1), 1, size).is_none());
    }

    #[test]
    fn invalidate_and_clear() {
        let mut cache = CompositionCache::new(4);
        let size = extent(1, 1);
        cache.insert(NodeId(1), 1, size, buffer());
        cache.insert(NodeId(2), 1, size, buffer());
        cache.invalidate(NodeId(1));
        assert!(cache.get(NodeId(1), 1, size).is_none());
        assert!(cache.get(NodeId(2), 1, size).is_some());
        cache.clear();
        assert!(cache.is_empty());
    }

    #[test]
    fn reinsert_same_node_replaces_version() {
        let mut cache = CompositionCache::new(4);
        let size = extent(1, 1);
        cache.insert(NodeId(1), 1, size, buffer());
        cache.insert(NodeId(1), 2, size, buffer());
        assert_eq!(cache.len(), 1, "同一节点只留一条，版本取最新");
        assert!(cache.get(NodeId(1), 2, size).is_some());
        assert!(cache.get(NodeId(1), 1, size).is_none());
    }
}
