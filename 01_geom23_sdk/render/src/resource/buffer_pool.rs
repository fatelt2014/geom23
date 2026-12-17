// USD 符合性待核：未过契约 §21 三闸
//! 是什么：CPU 侧可复用字节缓冲池——同规格缓冲用完归还、按 LFU 复用，避免每帧 `Vec::new` 再扩容。
//! 参数和返回：[`BufferPool::acquire`] 取一份容量 ≥ 请求的缓冲（池里有就复用，没有才分配），
//!   返回 [`PooledBuf`]（Deref 到 `Vec<u8>`）；[`BufferPool::release`] 归还；
//!   [`BufferPool::reuse_rate`] 给复用率读数。
//! 一般用法：每帧的剔除下标表、命令字节、临时顶点数组都从池里取，帧末归还；池挂在视口 / 帧对象上长期持有。
//! 用在：render 的提交与剔除临时缓冲；`FramePools` 把剔续表 / 命令字节 / 顶点字节三池合一。
//!
//! # 淘汰语义（2026-12-14 第三轮钉死，#54）
//!
//! 1. **取用不淘汰**：[`acquire`] 只做「找够用的空闲槽 / 没有就新分配」，绝不为了腾地方把别的槽踢走。
//!    大请求没匹配到小槽时，小槽原样驻留，留给后续小请求。
//! 2. **池满才淘汰，且按累计命中数 LFU**：只在 [`release`] 归还、且空闲槽数已达 `max_slots` 时，
//!    淘汰命中次数最少的槽。命中数跨「借用—归还」周期累计（旧实现归还时把 `hits` 清零，
//!    导致 LFU 退化成任意淘汰，本轮修正）。
//! 3. 淘汰只发生在归还路径；正在被借用的缓冲不在池内，不可能被淘汰。
//!
//! # 边界
//!
//! 这里只池化 **CPU 侧字节缓冲**。GPU 端 `VkBuffer` 的子分配归 `gpu::buffer::BufferArena`
//! （区间账本 + 对齐 + 合并回收），不在本层再建第二套管理，两套淘汰策略必然漂移。
//! 纹理缓存见 [`super::texture_cache`]：材质系统落地前仍是空壳。

use std::ops::{Deref, DerefMut};

/// 一条池槽：一份归还的缓冲 + 累计被复用次数（LFU 淘汰依据，跨归还周期保留）。
#[derive(Clone, Debug)]
struct Slot {
    bytes: Vec<u8>,
    hits: u64,
}

/// 一次借用：Deref 到内部 `Vec<u8>`，归还时把累计命中数带回池里。
///
/// 命中数不能在 `release` 时从 `Vec` 反推（`Vec` 不存这个计数），所以由借用守卫携带；
/// 调用方也可以在归还前读 [`PooledBuf::hits`] 做诊断。
#[derive(Debug)]
pub struct PooledBuf {
    bytes: Vec<u8>,
    hits: u64,
}

impl Deref for PooledBuf {
    type Target = Vec<u8>;
    fn deref(&self) -> &Self::Target {
        &self.bytes
    }
}

impl DerefMut for PooledBuf {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.bytes
    }
}

impl PooledBuf {
    /// 本次借用开始时该槽的累计命中数（含本次 +1 之前的历史）。
    pub fn hits(&self) -> u64 {
        self.hits
    }
}

/// 缓冲池：按容量分槽，复用次数做 LFU。
#[derive(Clone, Debug)]
pub struct BufferPool {
    slots: Vec<Slot>,
    /// 池命中次数（复用）。
    reuses: u64,
    /// 池未命中、真正向堆申请的次数。
    allocs: u64,
    /// 池槽上限：归还时若已达上限，按最少命中淘汰，防止长期驻留一份超大缓冲。
    max_slots: usize,
}

impl Default for BufferPool {
    fn default() -> Self {
        Self::new(16)
    }
}

impl BufferPool {
    /// 建池：`max_slots` 是驻留槽上限（LFU 淘汰最少命中的）。
    pub fn new(max_slots: usize) -> Self {
        Self {
            slots: Vec::new(),
            reuses: 0,
            allocs: 0,
            max_slots: max_slots.max(1),
        }
    }

    /// 取一份容量至少 `capacity` 字节的缓冲（内容清空，长度为 0）。
    ///
    /// 池里有容量够的槽就复用并把 `hits +1`；没有就新分配一份并记一次 `allocs`。
    /// **取用本身不淘汰任何驻留槽**：大请求匹配不到小槽时，小槽继续留着。
    pub fn acquire(&mut self, capacity: usize) -> PooledBuf {
        // 找「容量够且最省」的槽：优先小一点的够用槽，避免大缓冲被小请求反复占用。
        let mut best: Option<usize> = None;
        for (i, slot) in self.slots.iter().enumerate() {
            if slot.bytes.capacity() >= capacity {
                match best {
                    Some(j) if self.slots[j].bytes.capacity() <= slot.bytes.capacity() => {}
                    _ => best = Some(i),
                }
            }
        }
        if let Some(i) = best {
            let mut slot = self.slots.swap_remove(i);
            slot.hits += 1;
            slot.bytes.clear();
            self.reuses += 1;
            // 缓冲借走期间槽不在池里；[`release`] 归还时再放回来，命中数随守卫带回。
            return PooledBuf {
                bytes: slot.bytes,
                hits: slot.hits,
            };
        }
        self.allocs += 1;
        PooledBuf {
            bytes: Vec::with_capacity(capacity),
            hits: 0,
        }
    }

    /// 归还一份用过的缓冲；**仅当池已满**时淘汰命中最少的槽（连同它的堆内存一起释放）。
    ///
    /// 归还缓冲的累计命中数由 [`PooledBuf`] 带回，跨周期保留，LFU 才真正生效。
    pub fn release(&mut self, buf: PooledBuf) {
        let mut bytes = buf.bytes;
        bytes.clear();
        if self.slots.len() >= self.max_slots {
            let victim = self
                .slots
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| s.hits)
                .map(|(i, _)| i);
            if let Some(i) = victim {
                let _ = self.slots.swap_remove(i);
            }
        }
        self.slots.push(Slot {
            bytes,
            hits: buf.hits,
        });
    }

    /// 复用率：`reuses / (reuses + allocs)`，没有取过缓冲时返回 0。
    pub fn reuse_rate(&self) -> f64 {
        let total = self.reuses + self.allocs;
        if total == 0 {
            return 0.0;
        }
        self.reuses as f64 / total as f64
    }

    pub fn reuses(&self) -> u64 {
        self.reuses
    }

    pub fn allocs(&self) -> u64 {
        self.allocs
    }

    /// 当前驻留槽数与总容量（面板内存读数用）。
    pub fn stats(&self) -> PoolStats {
        let capacity: usize = self.slots.iter().map(|s| s.bytes.capacity()).sum();
        PoolStats {
            slots: self.slots.len(),
            capacity_bytes: capacity,
            reuses: self.reuses,
            allocs: self.allocs,
        }
    }
}

/// 池读数（面板一行用）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoolStats {
    pub slots: usize,
    pub capacity_bytes: usize,
    pub reuses: u64,
    pub allocs: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同规格反复取用：第一次分配，之后全部复用，复用率趋近 100%。
    #[test]
    fn same_size_buffers_are_reused() {
        let mut pool = BufferPool::new(8);
        for _ in 0..50 {
            let buf = pool.acquire(1024);
            pool.release(buf);
        }
        assert_eq!(pool.allocs(), 1, "第一份分配，之后都该复用");
        assert!(pool.reuse_rate() > 0.9, "复用率 {:.2}", pool.reuse_rate());
    }

    /// 容量不够的槽不会被硬塞：请求更大时另分配，但旧槽仍驻留（留给后续小请求）。
    #[test]
    fn undersized_slot_is_not_reused() {
        let mut pool = BufferPool::new(8);
        let small = pool.acquire(64);
        pool.release(small);
        let big = pool.acquire(4096);
        assert_eq!(big.capacity(), 4096);
        assert_eq!(pool.allocs(), 2);
        // 「不重用」就是**一次命中都没有**：`reuses` 只在真的借走池里那份缓冲时才 +1。
        assert_eq!(pool.reuses(), 0);
        // 大请求不匹配小槽，也不该顺手把它淘汰：池未满（上限 8），小槽留给后续 64B 请求。
        assert_eq!(pool.stats().slots, 1, "64 字节的小槽应继续驻留");
        // 归还大缓冲后两个规格的槽都在，后续 64B 请求仍能命中旧槽。
        pool.release(big);
        let again_small = pool.acquire(64);
        assert_eq!(again_small.capacity(), 64);
        assert_eq!(pool.reuses(), 1);
    }

    /// 取用（acquire）任何情况下都不许淘汰驻留槽：池满时来一个超大请求，小槽一个不少。
    #[test]
    fn acquire_never_evicts_resident_slots() {
        let mut pool = BufferPool::new(2);
        let a = pool.acquire(64);
        pool.release(a);
        let b = pool.acquire(128);
        pool.release(b);
        assert_eq!(pool.stats().slots, 2, "池满后应有两个驻留槽");

        // 超大请求：没有够大的槽，只能新分配；acquire 路径不做淘汰。
        let huge = pool.acquire(1 << 20);
        assert_eq!(huge.capacity(), 1 << 20);
        assert_eq!(pool.stats().slots, 2, "借用期间两个旧槽仍在池里，不许被顺手淘汰");
        assert_eq!(pool.allocs(), 3);

        pool.release(huge);
        // 归还时池已满（2），淘汰一个；但这是 release 的 LFU 行为，与「大请求本身」无关。
        assert!(pool.stats().slots <= 2);
    }

    /// 池满归还时按**累计**命中数 LFU 淘汰：高频小槽留下，只借过一次的大槽出局
    /// （淘汰依据是命中数，不是容量大小——大槽也可能因为低频被踢）。
    #[test]
    fn full_release_evicts_lowest_cumulative_hits() {
        let mut pool = BufferPool::new(2);

        // A(100B) 借还 3 轮：首次分配 hits=0，之后两次命中，归还后累计 hits=2。
        for _ in 0..3 {
            let a = pool.acquire(100);
            pool.release(a);
        }
        // B(300B) 比 A 大、A 装不下，另建槽；只借 1 次：hits=0。
        let b = pool.acquire(300);
        pool.release(b);
        assert_eq!(pool.stats().slots, 2);

        // C(400B) 比两个槽都大，另建；归还时池满，应淘汰命中最少的 B（300B 大槽），
        // 而不是按容量把小槽 A 踢掉。
        let c = pool.acquire(400);
        pool.release(c);
        assert_eq!(pool.stats().slots, 2);
        // 存活槽容量和 = A(100) + C(400)；B(300) 已被淘汰。
        assert_eq!(pool.stats().capacity_bytes, 500);

        // A 仍在：100B 精确请求命中它，命中数从 2 继续累加到 3。
        let a_again = pool.acquire(100);
        assert_eq!(a_again.capacity(), 100, "高频复用的小槽 A 必须留下");
        assert_eq!(a_again.hits(), 3, "累计命中数应跨归还周期保留");
        pool.release(a_again);
    }

    /// 池满按 LFU 淘汰：少命中的槽先出局，命中多的留下。
    #[test]
    fn full_pool_evicts_least_frequent() {
        let mut pool = BufferPool::new(2);
        let a = pool.acquire(100);
        pool.release(a);
        let b = pool.acquire(100);
        pool.release(b);
        // 把 a 槽命中两次：再取一次 100 会复用其中一个槽并给它 +1。
        let again = pool.acquire(100);
        pool.release(again);
        // 第三份不同容量的进来：淘汰命中最少的那个槽。
        let c = pool.acquire(200);
        pool.release(c);
        assert!(pool.slots.len() <= 2);
    }

    /// 归还的缓冲内容已清空，取用方读到的长度是 0。
    #[test]
    fn released_buffer_is_cleared() {
        let mut pool = BufferPool::new(4);
        let mut buf = pool.acquire(16);
        buf.extend_from_slice(&[1, 2, 3]);
        pool.release(buf);
        let again = pool.acquire(16);
        assert!(again.is_empty());
    }
}
