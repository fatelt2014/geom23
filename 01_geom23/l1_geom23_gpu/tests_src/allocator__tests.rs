//! 本文件是 `01_geom23_sdk/gpu/src/allocator.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/allocator__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

fn alloc(a: &mut Allocator, size: u64, align: u64) -> Allocation {
  a.alloc(AllocDesc::new(size, align, MemoryUsage::GpuOnly))
    .expect("alloc")
}

// deepseek发现问题-20161215：问题 23（断言改读 reserved/live 新口径）
#[test]
fn small_allocations_share_one_block() {
  let mut a = Allocator::withConfig(1024, 8);
  let x = alloc(&mut a, 100, 4);
  let y = alloc(&mut a, 100, 4);
  assert_eq!(x.block, y.block);
  assert_eq!(a.stats().blocks, 1);
  assert_eq!(a.stats().reserved, 1024);
  assert_eq!(a.live(), 200);
  // 第二次分配紧跟第一次（对齐到 4 后不产生空洞）。
  assert_eq!(y.offset, 100);
}

#[test]
fn alignment_is_respected() {
  let mut a = Allocator::withConfig(4096, 8);
  alloc(&mut a, 1, 1);
  let b = alloc(&mut a, 1, 256);
  assert_eq!(b.offset % 256, 0);
  assert_eq!(b.offset, 256);
  let c = alloc(&mut a, 64, 64);
  assert_eq!(c.offset % 64, 0);
}

// deepseek发现问题-20161215：问题 23（断言改读 live 口径；兄弟分配仍在，块不回收）
#[test]
fn freed_space_is_reused() {
  let mut a = Allocator::withConfig(1024, 8);
  a.setRetireFrames(0);
  let x = alloc(&mut a, 200, 4);
  alloc(&mut a, 200, 4);
  assert_eq!(a.stats().blocks, 1);
  a.free(x).unwrap();
  assert_eq!(a.live(), 200);
  // 释放出来的空间被复用，不新建块。
  let z = alloc(&mut a, 200, 4);
  assert_eq!(z.block, x.block);
  assert_eq!(z.offset, x.offset);
  assert_eq!(a.stats().blocks, 1);
}

// deepseek发现问题-20161215：问题 23（全释放后块被摘除，空闲表不再保留整段）
// 理由：旧测试断言「全部释放后合并成 1 段」，但新语义下块会在 live 清空且无延迟项时
// 整体归还设备（从 blocks 摘除），所以空闲区间数为 0、reserved 回落；合并行为在
// z 仍 live 时先断言。
#[test]
fn neighbouring_free_ranges_are_coalesced() {
  let mut a = Allocator::withConfig(1024, 8);
  a.setRetireFrames(0);
  let x = alloc(&mut a, 100, 4);
  let y = alloc(&mut a, 100, 4);
  let z = alloc(&mut a, 100, 4);
  let regions_before = a.freeRegionCount();
  a.free(y).unwrap();
  a.free(x).unwrap();
  // x 与 y 相邻，合并后空闲区间数应当不增加（或减少）。
  assert!(a.freeRegionCount() <= regions_before + 1);
  // z 仍占用，块不会被摘除：x/y 合并成一段，尾部空闲是另一段。
  assert_eq!(a.freeRegionCount(), 2);
  a.free(z).unwrap();
  // 全部释放且无延迟项：块整体归还，空闲表随块消失，reserved 回到 0。
  assert_eq!(a.freeRegionCount(), 0);
  assert_eq!(a.stats().reserved, 0);
}

// deepseek发现问题-20161215：问题 23（延迟到期归还后块回收，reserved 回落）
// 理由：旧断言到期后空闲表合并成 1 段；新语义下唯一分配到期、延迟队列清空后整块摘除，
// 空闲区间数与 reserved 都回到 0。
#[test]
fn deferred_free_waits_for_frames() {
  let mut a = Allocator::withConfig(1024, 8);
  a.setRetireFrames(3);
  let x = alloc(&mut a, 400, 4);
  a.free(x).unwrap();
  assert_eq!(a.pendingCount(), 1);
  let regions = a.freeRegionCount();
  let mut released = Vec::new();

  for _ in 0..2 {
    a.advanceFrame(&mut released);
  }
  // 还没到期：空闲区间没变，块也因 pending 未清空而保留。
  assert_eq!(a.pendingCount(), 1);
  assert_eq!(a.freeRegionCount(), regions);
  assert_eq!(a.stats().reserved, 1024);

  a.advanceFrame(&mut released);
  assert_eq!(a.pendingCount(), 0);
  assert_eq!(released.len(), 1);
  // 到期归还且无其他 live 分配：整块摘除，空闲表与 reserved 一起回落。
  assert_eq!(a.freeRegionCount(), 0);
  assert_eq!(a.stats().reserved, 0);
}

// 延迟回收帧数只有一个来源（`gpu::sync::MAX_FRAMES_IN_FLIGHT`），
// 且默认窗口正好等于在飞帧数——删掉资源后在 N 帧内必须归还。
#[test]
fn default_retire_window_derives_from_max_frames_in_flight() {
  assert_eq!(DEFAULT_RETIRE_FRAMES, u64::from(crate::sync::MAX_FRAMES_IN_FLIGHT));

  let mut a = Allocator::withConfig(1024, 8);
  let x = alloc(&mut a, 400, 4);
  a.free(x).unwrap();
  let mut released = Vec::new();
  for _ in 0..(DEFAULT_RETIRE_FRAMES - 1) {
    a.advanceFrame(&mut released);
    assert_eq!(a.pendingCount(), 1, "还没到期，不应提前归还");
  }
  a.advanceFrame(&mut released);
  assert_eq!(a.pendingCount(), 0, "到期后必须归还");
}

#[test]
fn large_request_gets_its_own_block() {
  let mut a = Allocator::withConfig(1024, 8);
  let big = alloc(&mut a, 4096, 256);
  assert_eq!(a.stats().blocks, 1);
  assert_eq!(a.stats().reserved % 1024, 0);
  assert!(a.stats().reserved >= 4096);
  let small = alloc(&mut a, 16, 4);
  // 小块不会塞进大块剩下的段（行为上允许，但默认会先试现有块）。
  assert!(big.offset + big.size <= a.stats().reserved);
  assert_eq!(a.stats().blocks, 2);
  assert_eq!(small.block, 1);
}

// deepseek发现问题-20161215：问题 23（块回收不得位移块号，存活句柄保持稳定）
// 理由：旧实现回收低号块时 Vec::remove 会把高号块下标前移，导致仍存活的 b1.block==1
// 指向错误块（free 被拒或误释放到别的块）。这里验证：低号块回收只置空槽、高号块记录
// 与块号原样保留；空槽可被新块优先填回；高号块存活句柄仍能正常释放且不串块。
#[test]
fn reclaiming_low_block_does_not_shift_high_block_handle() {
  let mut a = Allocator::withConfig(256, 8);
  a.setRetireFrames(0);

  // 两个超过块大小的请求各占一个独占块：a1=块0，b1=块1（每块 512 字节）。
  let a1 = alloc(&mut a, 400, 4);
  let b1 = alloc(&mut a, 400, 4);
  assert_eq!(a1.block, 0);
  assert_eq!(b1.block, 1);
  assert_ledger_matches_slots(&a);

  // 释放低号块 0 的最后一个分配：立即回收，槽 0 置空、reserved 回落；块 1 不动。
  a.free(a1).unwrap();
  assert!(a.blocks[0].is_none(), "块0应只置空、不位移");
  assert!(a.blocks[1].is_some());
  assert_eq!(a.stats().reserved, 512);
  assert_eq!(a.stats().blocks, 1);
  assert_eq!(a.live(), 400);
  assert_ledger_matches_slots(&a);

  // 高号块里的存活记录仍是 b1，块号仍是 1（没有前移成 0）。
  let high = a.blocks[1].as_ref().unwrap();
  assert_eq!(high.live.len(), 1);
  assert_eq!(high.live[0].generation, b1.generation);
  assert_eq!(high.live[0].offset, b1.offset);
  assert_eq!(high.live[0].size, b1.size);

  // 新请求 200 无法塞进块1尾部的 112 字节空闲，会开新块并优先填回空槽 0。
  let c = alloc(&mut a, 200, 4);
  assert_eq!(c.block, 0, "回收的空槽应被优先复用，而不是追加到末尾");
  assert_eq!(b1.block, 1, "b1 的块号不得因空槽复用而改变");
  assert_ledger_matches_slots(&a);

  // b1 是合法且仍在用的分配：必须能正常释放，不能因块号位移被拒或释放到块0。
  a.free(b1).unwrap();
  assert!(a.blocks[1].is_none());
  assert!(a.blocks[0].is_some());
  assert_eq!(a.live(), 200, "只剩 c 仍 live");
  // c=200 对齐到块大小 256，故块0为 256；块1(512)回收后 reserved 只剩它。
  assert_eq!(a.stats().reserved, 256, "块1回收，块0(c)仍在");
  assert_ledger_matches_slots(&a);

  a.free(c).unwrap();
  assert_eq!(a.stats().reserved, 0);
  assert_eq!(a.stats().blocks, 0);
  assert_ledger_matches_slots(&a);
  assert_free_regions_are_valid(&a);
}

// deepseek发现问题-20161215：问题 23（跨块延迟队列，低块回收不影响高块 pending）
// 理由：两块各有延迟归还条目且错峰到期；块0先到期回收（置空）后，块1的 pending 条目
// 必须仍按帧到期、块号不位移，pending 字节数随到期正确回落，最终 reserved 归零。
#[test]
fn pending_entry_of_high_block_survives_low_block_reclaim() {
  let mut a = Allocator::withConfig(256, 8);
  a.setRetireFrames(2);

  let a1 = alloc(&mut a, 400, 4); // 块0
  let b1 = alloc(&mut a, 400, 4); // 块1
  assert_eq!(a1.block, 0);
  assert_eq!(b1.block, 1);

  // 第 0 帧释放 a1；推进到第 1 帧（未到期）后再释放 b1，二者到期帧错开。
  a.free(a1).unwrap();
  assert_eq!(a.stats().pending, 400);
  let mut due = Vec::new();
  a.advanceFrame(&mut due); // frame=1，a1 的 0+2=2 尚未到期
  assert!(due.is_empty());
  assert_eq!(a.stats().pending, 400);

  a.free(b1).unwrap();
  assert_eq!(a.stats().pending, 800);
  assert_ledger_matches_slots(&a);

  // 第 2 帧：a1 到期，块0 因无 live 且无 pending 而回收；b1 仍在延迟队列。
  a.advanceFrame(&mut due); // frame=2
  assert_eq!(due.len(), 1);
  assert_eq!(due[0].block, 0);
  assert_eq!(due[0].generation, a1.generation);
  assert!(a.blocks[0].is_none(), "块0到期后应置空");
  assert!(a.blocks[1].is_some(), "块1仍有 pending，不能回收");
  assert_eq!(a.stats().pending, 400, "b1 的 pending 字节仍在");
  assert_eq!(a.stats().reserved, 512, "只剩块1");
  assert_ledger_matches_slots(&a);

  // 第 3 帧：b1 到期，块1 回收；返回句柄块号仍是 1（未被位移成 0）。
  a.advanceFrame(&mut due); // frame=3
  assert_eq!(due.len(), 1);
  assert_eq!(due[0].block, 1);
  assert_eq!(due[0].generation, b1.generation);
  assert!(a.blocks[1].is_none());
  assert_eq!(a.stats().pending, 0);
  assert_eq!(a.stats().reserved, 0);
  assert_eq!(a.stats().blocks, 0);
  assert_ledger_matches_slots(&a);
}

#[test]
fn block_limit_is_enforced() {
  let mut a = Allocator::withConfig(1024, 2);
  alloc(&mut a, 4096, 4);
  alloc(&mut a, 4096, 4);
  let err = a.alloc(AllocDesc::new(4096, 4, MemoryUsage::GpuOnly)).unwrap_err();
  assert_eq!(err, AllocError::TooManyBlocks { limit: 2 });
}

#[test]
fn bad_requests_are_rejected() {
  let mut a = Allocator::new();
  assert_eq!(
    a.alloc(AllocDesc::new(0, 4, MemoryUsage::GpuOnly)).unwrap_err(),
    AllocError::BadRequest
  );
  assert_eq!(
    a.alloc(AllocDesc::new(16, 3, MemoryUsage::GpuOnly)).unwrap_err(),
    AllocError::BadRequest
  );
  assert_eq!(
    a.alloc(AllocDesc::new(16, 0, MemoryUsage::GpuOnly)).unwrap_err(),
    AllocError::BadRequest
  );
}

// deepseek发现问题-20161215：问题 23（伪造句柄补 generation 字段）
#[test]
fn invalid_handles_are_rejected() {
  let mut a = Allocator::new();
  let bogus = Allocation {
    block: 99,
    offset: 0,
    size: 16,
    generation: 1,
  };
  assert_eq!(a.free(bogus).unwrap_err(), AllocError::InvalidAllocation);
}

// deepseek发现问题-20161215：问题 23（reserved/live/pending 三量与块回收）
// 理由：旧测试在唯一分配释放后仍断言 freeRatio=1.0；新语义下块会被摘除、reserved 回 0，
// 无块时 freeRatio 定义为 0。这里分别核对占用中与全部归还后的账本。
#[test]
fn stats_track_live_pending_and_reserved() {
  let mut a = Allocator::withConfig(1024, 4);
  a.setRetireFrames(0);
  let x = alloc(&mut a, 512, 4);
  let s = a.stats();
  assert_eq!(s.reserved, 1024);
  assert_eq!(s.live, 512);
  assert_eq!(s.pending, 0);
  assert_eq!(s.free(), 512);
  assert!((s.freeRatio() - 0.5).abs() < 1e-6);

  a.free(x).unwrap();
  // 立即归还且无其他分配：块摘除，reserved/live/pending 全部回 0。
  let after = a.stats();
  assert_eq!(after.reserved, 0);
  assert_eq!(after.live, 0);
  assert_eq!(after.pending, 0);
  assert_eq!(a.freeRegionCount(), 0);
}

// deepseek发现问题-20161215：问题 23（flushPending 强制归还后块回收，并返回句柄）
#[test]
fn flush_pending_returns_everything_immediately() {
  let mut a = Allocator::withConfig(1024, 4);
  a.setRetireFrames(10);
  let x = alloc(&mut a, 256, 4);
  a.free(x).unwrap();
  assert_eq!(a.pendingCount(), 1);
  let mut released = Vec::new();
  a.flushPending(&mut released);
  assert_eq!(a.pendingCount(), 0);
  assert_eq!(released.len(), 1);
  assert_eq!(released[0].generation, x.generation);
  // 无 live、无延迟项：块摘除，reserved 回落。
  assert_eq!(a.freeRegionCount(), 0);
  assert_eq!(a.stats().reserved, 0);
}

// deepseek发现问题-20161215：问题 23（删除后 reserved 回落：延迟队列清空才摘块）
// 理由：验收要求「全部释放 + 延迟队列清空」后 reserved 真的回到 0，不许只减 live；
// 队列未清时块必须保留（GPU 可能仍在用），reserved 不降。
#[test]
fn reserved_falls_back_only_after_all_freed_and_queue_drains() {
  let mut a = Allocator::withConfig(1024, 4);
  a.setRetireFrames(2);
  let x = alloc(&mut a, 400, 4);
  let y = alloc(&mut a, 200, 4);
  assert_eq!(a.stats().reserved, 1024);

  a.free(x).unwrap();
  a.free(y).unwrap();
  // 请求释放后：live 归零、pending 记 600，但块仍在，reserved 不降。
  assert_eq!(a.stats().live, 0);
  assert_eq!(a.stats().pending, 600);
  assert_eq!(a.stats().reserved, 1024);

  // 第一帧还没到期。
  let mut early = Vec::new();
  a.advanceFrame(&mut early);
  assert!(early.is_empty());
  assert_eq!(a.stats().pending, 600);
  assert_eq!(a.stats().reserved, 1024);

  // 第二帧到期：两条都归还，队列清空，块摘除。
  let mut due = Vec::new();
  a.advanceFrame(&mut due);
  assert_eq!(due.len(), 2);
  assert_eq!(a.stats().pending, 0);
  assert_eq!(a.stats().live, 0);
  assert_eq!(a.stats().reserved, 0);
  assert_eq!(a.stats().blocks, 0);
}

// deepseek发现问题-20161215：问题 23（double-free/越界/未分配区间被拒，且不产生重叠空闲段）
// 理由：旧 free 只查范围，二次释放会把同一区间插两次空闲表。这里保留一个 live 兄弟分配，
// 使块不被摘除，分别验证代际不匹配、区间不在 live、越界、块号不存在四类拒绝，
// 并在事后扫描空闲表确认区间有序、不重叠、不越界。
#[test]
fn double_free_and_invalid_ranges_are_rejected_without_overlap() {
  let mut a = Allocator::withConfig(1024, 4);
  a.setRetireFrames(0);
  let keep = alloc(&mut a, 64, 4);
  let x = alloc(&mut a, 200, 4);
  a.free(x).unwrap();

  let regions_after_one_free = a.freeRegionCount();

  // 1) 二次释放同一句柄（代际已失效，且该区间已不在 live）。
  assert_eq!(a.free(x).unwrap_err(), AllocError::InvalidAllocation);

  // 2) 区间在块内但当前不是 live（已归还的空闲段，用旧代际/任意代际都不行）。
  let never_live = Allocation {
    block: x.block,
    offset: x.offset,
    size: x.size,
    generation: x.generation + 1,
  };
  assert_eq!(a.free(never_live).unwrap_err(), AllocError::InvalidAllocation);

  // 3) 越界（offset+size 超过块大小）。
  let out_of_bounds = Allocation {
    block: x.block,
    offset: 900,
    size: 200,
    generation: 1,
  };
  assert_eq!(a.free(out_of_bounds).unwrap_err(), AllocError::InvalidAllocation);

  // 4) 块号不存在。
  let no_block = Allocation {
    block: 99,
    offset: 0,
    size: 16,
    generation: 1,
  };
  assert_eq!(a.free(no_block).unwrap_err(), AllocError::InvalidAllocation);

  // 拒绝后空闲区间数与只成功释放一次时完全一致，没有重复插入。
  assert_eq!(a.freeRegionCount(), regions_after_one_free);
  assert_free_regions_are_valid(&a);

  // 兄弟分配仍可正常释放，块最终回收。
  a.free(keep).unwrap();
  assert_eq!(a.stats().reserved, 0);
}

// deepseek发现问题-20161215：问题 23（free 对 size==0 的拒绝必须是纯只读）
// 理由：free 的五类拒绝里「size==0」此前没有专门用例；它在块存在性/越界检查处就被拦下，
// 不得移除 live 记录、不得移动空闲段、不得改动 live/pending 字节。这里造一个真实分配，
// 仅把 size 改成 0 再释放，断言 InvalidAllocation 且拒绝前后账本与空闲表完全不变。
#[test]
fn zero_size_free_is_rejected() {
  let mut a = Allocator::withConfig(1024, 4);
  let real = alloc(&mut a, 256, 4);

  let regions_before = a.freeRegionCount();
  let live_before = a.stats().live;
  let pending_before = a.stats().pending;
  let reserved_before = a.stats().reserved;

  let zero_size = Allocation { size: 0, ..real };
  assert_eq!(a.free(zero_size).unwrap_err(), AllocError::InvalidAllocation);

  // 拒绝是纯只读的：空闲段数、live/pending（以及 reserved）都不应变化。
  assert_eq!(a.freeRegionCount(), regions_before);
  assert_eq!(a.stats().live, live_before);
  assert_eq!(a.stats().pending, pending_before);
  assert_eq!(a.stats().reserved, reserved_before);
  assert_ledger_matches_slots(&a);
}

// deepseek发现问题-20161215：问题 23（free/live/pending 恒等式在一条时间线的多个状态都成立）
// 理由：旧实现只在单一状态被钉一次账本；这里沿「空 → 单块占用 → 两块占用 → 有 pending →
// 全部归还」走完整条时间线，每个状态都核对 ledgerError 为 None 且
// free()+live+pending==reserved，防止某条状态分支（尤其延迟队列与块回收）破坏口径。
#[test]
fn free_identity_holds_across_states() {
  let mut a = Allocator::withConfig(1024, 4);
  a.setRetireFrames(2);

  // 状态 1：空分配器。
  assert_ledger_and_free_identity(&a);

  // 状态 2：单块占用。
  let x = alloc(&mut a, 200, 4);
  assert_ledger_and_free_identity(&a);

  // 状态 3：两块占用（4096 超过块大小，独占第二块）。
  let y = alloc(&mut a, 4096, 4);
  assert_eq!(y.block, 1);
  assert_ledger_and_free_identity(&a);

  // 状态 4：x 已请求释放、进入延迟队列（有 pending），其区间尚未插回空闲表。
  a.free(x).unwrap();
  assert!(a.stats().pending > 0, "应存在延迟释放字节");
  assert_ledger_and_free_identity(&a);

  // 状态 5：y 也释放并推进帧，延迟项全部到期、块回收，回到全部归还。
  a.free(y).unwrap();
  let mut released = Vec::new();
  a.advanceFrame(&mut released);
  a.advanceFrame(&mut released);
  assert_eq!(a.stats().pending, 0);
  assert_eq!(a.stats().live, 0);
  assert_eq!(a.stats().reserved, 0);
  assert_eq!(a.freeRegionCount(), 0);
  assert_ledger_and_free_identity(&a);
}

/// 校验三量账本与 Option 槽位自洽：reserved=存活块大小之和、live=各块 live 记录之和、
/// pending=延迟条目字节之和、blocks=Some 槽数、freeRegionCount=各块空闲段之和，
/// 以及 live+pending<=reserved。唯一实现是 [`Allocator::ledgerError`]（debug 构建），
/// 这里只负责把第一处不一致转成 panic，不再保留第二份遍历。
fn assert_ledger_matches_slots(a: &Allocator) {
  #[cfg(debug_assertions)]
  if let Some(err) = a.ledgerError() {
    panic!("三量账本与槽位不一致: {err}");
  }
  // release 构建没有 `ledgerError`（只活在 debug），参数就没人用；
  // 显式取一次地址，release 下也不留「未使用参数」告警。
  #[cfg(not(debug_assertions))]
  let _ = a;
}

/// 遍历式状态用例的统一断言：debug 下账本逐项自洽，且
/// `free() + live + pending == reserved` 恒等式在任意状态都成立。
fn assert_ledger_and_free_identity(a: &Allocator) {
  #[cfg(debug_assertions)]
  {
    let err = a.ledgerError();
    assert!(err.is_none(), "三量账本与槽位不一致: {}", err.unwrap_or(""));
  }
  let s = a.stats();
  assert_eq!(
    s.free() + s.live + s.pending,
    s.reserved,
    "free()+live+pending 必须等于 reserved（pending 区间未插回空闲表，不能算进 free）"
  );
}

/// 扫描所有存活块的空闲表：按 offset 升序、互不重叠、不越界；已回收的空槽跳过。
fn assert_free_regions_are_valid(a: &Allocator) {
  for slot in &a.blocks {
    let Some(block) = slot else {
      continue;
    };
    let mut prev_end = 0u64;
    for (start, len) in &block.free {
      assert!(*start >= prev_end, "空闲区间乱序或重叠: {start}");
      assert!(
        start.checked_add(*len).is_some_and(|end| end <= block.size),
        "空闲区间越界"
      );
      prev_end = start + len;
    }
  }
}

fn diag_stats(live: u64, reserved: u64) -> AllocStats {
  AllocStats {
    blocks: 1,
    blockSize: reserved,
    reserved,
    live,
    pending: 0,
    dedicated: 0,
  }
}

#[test]
fn diagnosis_healthy_when_occupancy_fluctuates() {
  let mut t = AllocTracker::default();
  for s in [100u64, 80, 120, 90, 130] {
    t.observe(diag_stats(s, 1024));
  }
  assert_eq!(t.diagnosis(), AllocDiagnosis::Healthy);
}

#[test]
fn diagnosis_fragmented_when_free_but_alloc_failed() {
  let mut t = AllocTracker::default();
  for _ in 0..5 {
    t.observe(diag_stats(100, 1024));
    t.noteAllocFailure();
  }
  assert_eq!(t.diagnosis(), AllocDiagnosis::Fragmented);
}

#[test]
fn high_free_ratio_without_failure_is_not_fragmented() {
  let mut t = AllocTracker::default();
  for _ in 0..5 {
    t.observe(diag_stats(100, 1024));
  }
  assert_ne!(t.diagnosis(), AllocDiagnosis::Fragmented);
}

#[test]
fn diagnosis_suspects_leak_when_allocated_keeps_growing() {
  let mut t = AllocTracker::default();
  for s in [0u64, 100, 200, 300, 400] {
    t.observe(diag_stats(s, 1024));
  }
  assert_eq!(t.diagnosis(), AllocDiagnosis::SuspectedLeak);
}

#[test]
fn diagnosis_healthy_with_insufficient_samples_instead_of_guessing() {
  let mut t = AllocTracker::default();
  t.observe(diag_stats(100, 1024));
  t.observe(diag_stats(200, 1024));
  assert_eq!(t.diagnosis(), AllocDiagnosis::Healthy);
}
