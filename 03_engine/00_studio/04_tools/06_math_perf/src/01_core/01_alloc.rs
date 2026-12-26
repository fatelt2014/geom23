// 代码风格鸿蒙化
// USD 未涉及：只数分配次数与字节数
//! 全局分配计数器：统计「分配次数/帧」，对应《数学库优化方案》基线指标里的「分配次数」。
//!
//! 只有本文件写 unsafe（`unsafe impl GlobalAlloc` 是统计分配的唯一安全做法，固定写法）：
//! Cargo.toml 把 `unsafe_code` 从 workspace 的 forbid 降到 deny，这里顶部局部 allow，范围只限本文件。
//!
//! 计数口径：`alloc` / `alloc_zeroed` / `realloc` 各记 1 次分配（realloc 同时记 1 次释放），
//! `dealloc` 记释放；字节数记每次分配请求的 `layout.size()`（realloc 记新尺寸）。
//! 计数用原子量，多线程用例里所有线程的分配都算进来。
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static DEALLOC_COUNT: AtomicU64 = AtomicU64::new(0);

/// 包一层系统分配器，只加计数、不改变分配行为。
pub struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

/// 某一时刻读到的累计计数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AllocSnapshot {
    /// 分配次数。
    pub allocs: u64,
    /// 分配的累计请求字节数。
    pub bytes: u64,
    /// 释放次数。
    pub deallocs: u64,
}

/// 把计数器清零（在要计量的那段代码之前调用）。
pub fn reset() {
    ALLOC_COUNT.store(0, Ordering::Relaxed);
    ALLOC_BYTES.store(0, Ordering::Relaxed);
    DEALLOC_COUNT.store(0, Ordering::Relaxed);
}

/// 读当前计数（在要计量的那段代码之后调用）。
pub fn snapshot() -> AllocSnapshot {
    AllocSnapshot {
        allocs: ALLOC_COUNT.load(Ordering::Relaxed),
        bytes: ALLOC_BYTES.load(Ordering::Relaxed),
        deallocs: DEALLOC_COUNT.load(Ordering::Relaxed),
    }
}
