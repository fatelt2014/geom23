// USD 符合性待核：未过契约 §21 三闸
//! 是什么：定长环形缓冲 RingBuffer：写满覆盖最旧元素。
//! 参数和返回：with_capacity(cap) -> Self；push(v)；len() -> usize；iter() 由旧到新。
//! 一般用法：帧耗时窗口、最近若干条日志这类「只要最近 N 条」的采集。
//! 用在案例：暂无

/// 固定容量、写满覆盖最老的环形缓冲。
///
/// 只在构造函数里分配一次，`push` / `iter` 都是零分配。
#[derive(Debug)]
pub struct RingBuffer<T> {
    buf: Box<[T]>,
    /// 下一个写入位置。缓冲未满时它等于 `len`。
    head: usize,
    len: usize,
}

impl<T: Copy + Default> RingBuffer<T> {
    /// 建一个容量为 `cap` 的缓冲。`cap == 0` 合法，此时所有写入被丢弃。
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: vec![T::default(); cap].into_boxed_slice(),
            head: 0,
            len: 0,
        }
    }

    /// 写入一个值。满了就覆盖最老的那个。
    pub fn push(&mut self, value: T) {
        let cap = self.buf.len();
        if cap == 0 {
            return;
        }
        self.buf[self.head] = value;
        self.head = (self.head + 1) % cap;
        if self.len < cap {
            self.len += 1;
        }
    }

    /// 已写入的有效元素个数（≤ 容量）。
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_full(&self) -> bool {
        self.len == self.buf.len()
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    /// 最新写入的值。
    pub fn last(&self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let cap = self.buf.len();
        let idx = (self.head + cap - 1) % cap;
        Some(self.buf[idx])
    }

    /// 从最老到最新遍历。
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        let cap = self.buf.len();
        let start = if self.len == cap { self.head } else { 0 };
        (0..self.len).map(move |i| &self.buf[(start + i) % cap])
    }

    /// 清空但保留容量。
    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::RingBuffer;

    #[test]
    fn push_and_iter_in_order_when_not_full() {
        let mut ring: RingBuffer<u32> = RingBuffer::with_capacity(4);
        ring.push(1);
        ring.push(2);
        assert_eq!(ring.len(), 2);
        assert!(!ring.is_full());
        assert_eq!(ring.iter().copied().collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(ring.last(), Some(2));
    }

    #[test]
    fn overwrites_oldest_and_keeps_oldest_first() {
        let mut ring: RingBuffer<u32> = RingBuffer::with_capacity(3);
        for v in [1, 2, 3, 4, 5] {
            ring.push(v);
        }
        assert!(ring.is_full());
        // 写满两轮后剩下的应当是最近三个，且顺序是「最老 → 最新」。
        assert_eq!(ring.iter().copied().collect::<Vec<_>>(), vec![3, 4, 5]);
        assert_eq!(ring.last(), Some(5));
    }

    #[test]
    fn zero_capacity_degrades_without_panic() {
        let mut ring: RingBuffer<f32> = RingBuffer::with_capacity(0);
        ring.push(1.0);
        assert_eq!(ring.len(), 0);
        assert_eq!(ring.capacity(), 0);
        assert_eq!(ring.last(), None);
        assert_eq!(ring.iter().count(), 0);
    }

    #[test]
    fn clear_resets_order() {
        let mut ring: RingBuffer<u32> = RingBuffer::with_capacity(2);
        ring.push(1);
        ring.push(2);
        ring.push(3);
        ring.clear();
        assert_eq!(ring.len(), 0);
        ring.push(7);
        assert_eq!(ring.iter().copied().collect::<Vec<_>>(), vec![7]);
    }
}