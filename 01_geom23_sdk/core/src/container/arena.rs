// USD 符合性待核：未过契约 §21 三闸
//! 是什么：线性分配器 Arena：一次要大块，往里切分，整体回收。
//! 参数和返回：Arena::new(bytes) -> Arena；alloc(size, align) -> &mut [u8]；reset() 清空但保留容量；used() -> usize。
//! 一般用法：每帧开头 reset，帧内临时数据切着用，帧末整体复用，不做逐块释放。
//! 用在案例：暂无

use core::ops::Range;

use crate::mem::align::{align_up, is_aligned};

/// 缓冲基址的对齐保证。GPU 的 constant buffer 与压缩贴图上传要求 64 字节对齐，
/// 这里统一按 64 起，`alloc_bytes` 里更大的对齐请求由调用方自行承担风险
/// （超过 64 的对齐在 `core` 里无法保证，因为 `Vec<u8>` 的分配对齐由分配器决定）。
pub const BASE_ALIGNMENT: usize = 64;

/// 线性（bump）分配器。
pub struct Arena {
    /// 原始存储，比 `size` 多 `BASE_ALIGNMENT - 1` 字节，用来把基址顶到对齐位置。
    storage: Vec<u8>,
    /// 基址在 `storage` 中的偏移（使 `storage[pad]` 的地址满足 [`BASE_ALIGNMENT`]）。
    pad: usize,
    /// 可用容量。
    size: usize,
    cursor: usize,
}

impl Arena {
    /// 指定容量创建一个 Arena。容量是硬上限。
    pub fn new(capacity: usize) -> Self {
        let mut storage = vec![0u8; capacity + BASE_ALIGNMENT - 1];
        let pad = {
            let addr = storage.as_ptr() as usize;
            align_up(addr, BASE_ALIGNMENT) - addr
        };
        // 保证 `pad + capacity` 不越界；`storage` 的长度恰好是产能上限。
        storage.truncate(pad + capacity);
        Self {
            storage,
            pad,
            size: capacity,
            cursor: 0,
        }
    }

    /// 与 [`Arena::new`] 相同，名字用于强调「预分配」。
    pub fn with_capacity(capacity: usize) -> Self {
        Self::new(capacity)
    }

    /// 对齐后的基址偏移。`alloc_bytes` 返回的偏移都相对于这里。
    pub fn base_offset(&self) -> usize {
        self.pad
    }

    /// 分配 `len` 字节，起始地址按 `align` 对齐。返回在内部缓冲中的偏移区间。
    pub fn alloc_bytes(&mut self, len: usize, align: usize) -> Option<Range<usize>> {
        if !align.is_power_of_two() {
            return None;
        }
        let start = align_up(self.cursor, align);
        let end = start.checked_add(len)?;
        if end > self.size {
            return None;
        }
        self.cursor = end;
        Some(start..end)
    }

    /// 分配并清零。用于「这块内存必须初值为 0」的场合（UBO 模板、索引重排缓冲）。
    pub fn alloc_zeros(&mut self, len: usize, align: usize) -> Option<Range<usize>> {
        let range = self.alloc_bytes(len, align)?;
        self.storage[self.pad + range.start..self.pad + range.end].fill(0);
        Some(range)
    }

    /// 回卷到起点，保留容量。之前发出的偏移区间全部失效。
    pub fn reset(&mut self) {
        self.cursor = 0;
    }

    /// 已分配字节数（含对齐产生的空洞）。
    pub fn used(&self) -> usize {
        self.cursor
    }

    pub fn capacity(&self) -> usize {
        self.size
    }

    /// 剩余可分配字节数（不含后续对齐需要的 padding）。
    pub fn remaining(&self) -> usize {
        self.size.saturating_sub(self.cursor)
    }

    pub fn is_empty(&self) -> bool {
        self.cursor == 0
    }

    /// 已分配部分（`0..used`）。
    pub fn as_slice(&self) -> &[u8] {
        &self.storage[self.pad..self.pad + self.cursor]
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        let cursor = self.cursor;
        &mut self.storage[self.pad..self.pad + cursor]
    }

    /// 按偏移区间写数据。区间必须来自本 Arena 且尚未被 `reset` 作废。
    pub fn write(&mut self, range: Range<usize>, data: &[u8]) -> bool {
        if range.end > self.cursor || range.len() != data.len() {
            return false;
        }
        self.storage[self.pad + range.start..self.pad + range.end].copy_from_slice(data);
        true
    }

    /// 检查某个偏移是否满足对齐（供调用方在 `unsafe` 类型化视图前断言）。
    ///
    /// 基址已由 [`BASE_ALIGNMENT`] 保证，所以这里只需检查偏移。
    pub fn is_aligned_offset(&self, offset: usize, align: usize) -> bool {
        let base = self.storage.as_ptr() as usize + self.pad;
        is_aligned(offset, align) && is_aligned(base, align)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bump_allocation_advances_cursor() {
        let mut arena = Arena::new(256);
        let a = arena.alloc_bytes(10, 4).unwrap();
        assert_eq!(a, 0..10);
        let b = arena.alloc_bytes(10, 4).unwrap();
        assert_eq!(b, 12..22); // 对齐到 12
        assert_eq!(arena.used(), 22);
        assert_eq!(arena.remaining(), 234);
    }

    #[test]
    fn alignment_is_respected() {
        let mut arena = Arena::new(128);
        let a = arena.alloc_bytes(1, 1).unwrap();
        assert_eq!(a.start, 0);
        let b = arena.alloc_bytes(1, 16).unwrap();
        assert_eq!(b.start, 16);
        let c = arena.alloc_bytes(1, 64).unwrap();
        assert_eq!(c.start, 64);
        assert!(arena.is_aligned_offset(c.start, 64));
    }

    #[test]
    fn out_of_capacity_returns_none() {
        let mut arena = Arena::new(16);
        assert!(arena.alloc_bytes(32, 1).is_none());
        assert!(arena.alloc_bytes(16, 1).is_some());
        assert!(arena.alloc_bytes(1, 1).is_none());
        // 分配失败不能破坏已有状态。
        assert_eq!(arena.used(), 16);
    }

    #[test]
    fn non_power_of_two_align_is_rejected() {
        let mut arena = Arena::new(64);
        assert!(arena.alloc_bytes(4, 3).is_none());
    }

    #[test]
    fn alloc_zeros_zeroes_region() {
        let mut arena = Arena::new(64);
        let r = arena.alloc_bytes(8, 1).unwrap();
        arena.write(r.clone(), &[0xFF; 8]);
        assert_eq!(&arena.as_slice()[r.clone()], &[0xFF; 8]);

        let r2 = arena.alloc_zeros(8, 1).unwrap();
        assert_eq!(&arena.as_slice()[r2], &[0u8; 8]);
    }

    #[test]
    fn reset_rewinds_without_freeing() {
        let mut arena = Arena::new(64);
        arena.alloc_bytes(32, 1).unwrap();
        assert!(!arena.is_empty());
        arena.reset();
        assert!(arena.is_empty());
        assert_eq!(arena.capacity(), 64);
        // 重置后可再次分配到相同偏移。
        assert_eq!(arena.alloc_bytes(32, 1).unwrap(), 0..32);
    }

    #[test]
    fn write_rejects_stale_region() {
        let mut arena = Arena::new(32);
        let r = arena.alloc_bytes(4, 1).unwrap();
        arena.reset();
        // reset 之后旧区间作废，写入必须失败。
        assert!(!arena.write(r, &[1, 2, 3, 4]));
    }
}