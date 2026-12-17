// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**位图脏标记**——一 bit 一个对象，供求值图各段（S1 属性、S3 世界、S4 包围体、
//!   S5 加速结构、S6 可见性）共用的一种「谁变了」的最小表示。
//!
//! 参数和返回：`DirtySet::new(n)` 建表；`mark(i)` / `mark_all()` 置脏；`get(i)` 查；
//!   `count()` / `is_empty()` / `is_all()` 读规模；`collect(&mut v)` 取升序下标；`clear()` 清零。
//! 一般用法：一次求值写满缓冲并把变动者标脏，下游只消费 `collect` 出来的那批下标。
//! 用在：`geom23-anim` 的扁平变换缓冲（谁要重合成）、`geom23-bvh` 的 refit 决策（谁动了）。
//!
//! ## 为什么上收到 core
//!
//! 它原来是 `anim::DirtySet` 的私有结构。但「谁变了」不是动画独有的概念：BVH 要问「哪些
//! 图元动了才值得 refit」，世界合成要问「哪些子树要重算」，可见性要问「哪些包围体过期」。
//! 三处各写一份 bitset，就会出现三种「全脏」的表示法（有的用哨兵、有的全置位），
//! 跨段交接时必然有一处判断错。所以位图归 core，语义只有一套。
//!
//! ## 两个设计点
//!
//! 1. **「整批脏」是一个独立快态**（`all`），不是「把每个 bit 都置 1」。真实资产里
//!    「全部对象都在动」很常见（相机飞过一片树、整场抖动），此时逐位 `mark` 是纯浪费：
//!    N 次读改写 + N 次计数。置一个标志是 O(1)，而下游「顺序走一遍」本来就比
//!    「取下标再逐个跳」快——两种形态各自最快，不该合并。
//! 2. **计数随写随维护**。`is_empty()` 是热路径上的第一道判断（全干净就整段跳过），
//!    让它去扫位图等于白付一遍访存。

#![forbid(unsafe_code)]

/// 位图脏标记：一 bit 一个对象，另带一个「整批脏」快态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirtySet {
    words: Vec<u64>,
    /// 当前置位个数（`all` 为真时等于 `nodes`）。
    count: usize,
    nodes: usize,
    /// 整批脏：全部对象都在动时用这个，而不是逐位置 1。
    all: bool,
}

impl DirtySet {
    /// 建 `nodes` 个对象的空脏表。
    pub fn new(nodes: usize) -> Self {
        Self {
            words: vec![0; nodes.div_ceil(64)],
            count: 0,
            nodes,
            all: false,
        }
    }

    pub fn nodes(&self) -> usize {
        self.nodes
    }

    /// 当前脏对象个数。
    pub fn count(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// 是否处于「整批脏」快态。
    pub fn is_all(&self) -> bool {
        self.all
    }

    /// 位图占的堆内存（按 8 字节字算），面板读数用。
    pub fn heap_bytes(&self) -> usize {
        self.words.len() * core::mem::size_of::<u64>()
    }

    /// 清空：`mark_all` 的快态也一并退掉。
    pub fn clear(&mut self) {
        self.words.fill(0);
        self.count = 0;
        self.all = false;
    }

    /// 整批置脏（O(1)）：全部对象都在动时用这个，不要逐位 `mark`。
    pub fn mark_all(&mut self) {
        self.words.fill(0);
        self.all = true;
        self.count = self.nodes;
    }

    /// 置脏一个对象。越界与重复置位都是无操作。
    pub fn mark(&mut self, node: usize) {
        if self.all || node >= self.nodes || self.get(node) {
            return;
        }
        self.words[node / 64] |= 1 << (node % 64);
        self.count += 1;
    }

    /// 清脏一个对象（「这一帧算过了」）。
    pub fn unmark(&mut self, node: usize) {
        if self.all {
            // 从「整批脏」退回逐位：先把全表铺满，再清掉这一个。
            self.words.fill(u64::MAX);
            self.all = false;
            self.count = self.nodes;
        }
        if node < self.nodes && self.get(node) {
            self.words[node / 64] &= !(1u64 << (node % 64));
            self.count -= 1;
        }
    }

    /// 按布尔置位。
    pub fn set(&mut self, node: usize, dirty: bool) {
        if dirty {
            self.mark(node);
        } else {
            self.unmark(node);
        }
    }

    pub fn get(&self, node: usize) -> bool {
        if node >= self.nodes {
            return false;
        }
        if self.all {
            return true;
        }
        (self.words[node / 64] >> (node % 64)) & 1 == 1
    }

    /// 并入另一张同规模的脏表（`other` 的整批脏等价于本表整批脏）。
    ///
    /// 规模不同时只并入前 `min(nodes)` 个——调用方本来就该按自己的对象数建表，
    /// 这里不做断言是为了让「子系统的脏表比总表小」这种常见情形能直接用。
    pub fn union(&mut self, other: &Self) {
        if other.all {
            self.mark_all();
            return;
        }
        if self.all {
            return;
        }
        let n = self.words.len().min(other.words.len());
        for i in 0..n {
            let add = other.words[i] & !self.words[i];
            self.count += add.count_ones() as usize;
            self.words[i] |= other.words[i];
        }
    }

    /// 把脏对象序号按升序倒进 `out`（复用缓冲，不分配）。
    pub fn collect(&self, out: &mut Vec<u32>) {
        out.clear();
        if self.count == 0 {
            return;
        }
        if self.all {
            out.extend(0..self.nodes as u32);
            return;
        }
        for (w, &word) in self.words.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                out.push((w * 64 + bit) as u32);
                bits &= bits - 1;
            }
        }
    }

    /// 第一个脏对象的下标（「有没有一个脏的、是谁」这类早退判断用）。
    pub fn first(&self) -> Option<usize> {
        if self.count == 0 {
            return None;
        }
        if self.all {
            return Some(0);
        }
        self.words.iter().enumerate().find_map(|(w, &word)| {
            (word != 0).then(|| w * 64 + word.trailing_zeros() as usize)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_get_and_count_stay_consistent() {
        let mut set = DirtySet::new(130);
        assert!(set.is_empty());
        assert_eq!(set.count(), 0);
        set.mark(0);
        set.mark(127);
        set.mark(129);
        set.mark(129); // 重复置位不算两次
        assert_eq!(set.count(), 3);
        assert!(set.get(0) && set.get(127) && set.get(129));
        assert!(!set.get(1) && !set.get(130), "越界查询必须返回 false");
        set.unmark(127);
        assert_eq!(set.count(), 2);
        let mut list = Vec::new();
        set.collect(&mut list);
        assert_eq!(list, vec![0, 129], "必须按升序给下标");
        set.clear();
        assert!(set.is_empty() && !set.is_all());
    }

    #[test]
    fn mark_all_is_a_flag_not_a_fill() {
        let mut set = DirtySet::new(1000);
        set.mark_all();
        assert!(set.is_all());
        assert_eq!(set.count(), 1000);
        // 整批脏时逐位置位是无操作，不许把计数改坏。
        set.mark(3);
        assert_eq!(set.count(), 1000);
        assert!(set.get(999));
        // 从整批脏退化为部分脏：其余全置位，再清掉一个。
        set.unmark(3);
        assert!(!set.is_all());
        assert_eq!(set.count(), 999);
        assert!(!set.get(3) && set.get(4));
    }

    #[test]
    fn collect_against_all_matches_the_full_range() {
        let mut set = DirtySet::new(70);
        set.mark_all();
        let mut list = Vec::new();
        set.collect(&mut list);
        assert_eq!(list.len(), 70);
        assert_eq!(list[0], 0);
        assert_eq!(list[69], 69);
    }

    #[test]
    fn union_takes_the_bigger_shape() {
        let mut a = DirtySet::new(100);
        a.mark(5);
        let mut b = DirtySet::new(100);
        b.mark(5);
        b.mark(95);
        a.union(&b);
        assert_eq!(a.count(), 2, "重叠的那一位只算一次");
        assert!(a.get(5) && a.get(95));

        b.mark_all();
        a.union(&b);
        assert!(a.is_all(), "对方整批脏 → 本表整批脏");

        let mut c = DirtySet::new(8);
        c.union(&b);
        assert!(c.is_all());
    }

    #[test]
    fn first_reports_the_lowest_dirty_index() {
        let mut set = DirtySet::new(200);
        assert_eq!(set.first(), None);
        set.mark(130);
        set.mark(66);
        assert_eq!(set.first(), Some(66));
        set.mark_all();
        assert_eq!(set.first(), Some(0));
    }

    #[test]
    fn zero_objects_is_legal() {
        let mut set = DirtySet::new(0);
        set.mark_all();
        assert!(set.is_empty(), "0 个对象的「整批脏」等于没东西可脏");
        assert_eq!(set.first(), None);
        let mut list = Vec::new();
        set.collect(&mut list);
        assert!(list.is_empty());
    }
}
