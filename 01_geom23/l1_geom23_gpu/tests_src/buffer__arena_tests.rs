//! 本文件是 `01_geom23_sdk/gpu/src/buffer.rs` 里 `mod arena_tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/buffer__arena_tests.rs"] mod arena_tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 段的对齐与偏移必须自洽：`offset % alignment == 0`，且不越界。
/// 这里用「假分配器」直接测 `Allocator` 的行为（不建真缓冲，无需 GPU）。
#[test]
fn slices_respect_alignment_and_bounds() {
  let mut allocator = crate::allocator::Allocator::withConfig(1024, 1);
  allocator.setRetireFrames(0);
  let a = allocator
    .alloc(crate::allocator::AllocDesc::new(100, 16, MemoryUsage::CpuToGpu))
    .expect("首段必成");
  assert_eq!(a.offset % 16, 0);
  assert_eq!(a.size, 100);
  let b = allocator
    .alloc(crate::allocator::AllocDesc::new(200, 64, MemoryUsage::CpuToGpu))
    .expect("第二段必成");
  assert_eq!(b.offset % 64, 0);
  assert!(b.offset + b.size <= 1024);
  // 两段不重叠。
  assert!(a.range().end <= b.range().start || b.range().end <= a.range().start);
  // 还回去之后总量回到 0。
  allocator.free(a).unwrap();
  allocator.free(b).unwrap();
  // deepseek发现问题-20161215：问题 23（allocated() 改名 live()，同步断言）
  assert_eq!(allocator.live(), 0);
}

/// 切超容量必须失败（单块上限 1，不开第二块）。
///
/// 注意分配器自己的上界是**块数**不是容量：首个请求会把块建成
/// `max(block_size, 对齐后的请求)`，所以「第一次就超容量」并不会失败。
/// 真正挡住越界的是 [`BufferArena::alloc`] 里那句 `size > self.remaining()`——
/// 这条测试盯的是分配器这一侧：块满了必须报错，而不是偷偷再开一块。
#[test]
fn over_capacity_request_fails() {
  let mut allocator = crate::allocator::Allocator::withConfig(256, 1);
  allocator.setRetireFrames(0);
  assert!(
    allocator
      .alloc(crate::allocator::AllocDesc::new(100, 4, MemoryUsage::CpuToGpu))
      .is_ok()
  );
  // 第二笔放不进 256 的块，且不允许开新块。
  assert!(
    allocator
      .alloc(crate::allocator::AllocDesc::new(300, 4, MemoryUsage::CpuToGpu))
      .is_err()
  );
}
