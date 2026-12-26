// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：显存子分配。
//! 参数和返回：AllocDesc{size, alignment, usage, memory_type}；MemoryUsage 三态。
//! 一般用法：按用途选择显存类型，频繁分配的小对象走子分配。
//! 用在案例：暂无

use core::fmt;

// sdk · geom23::core::mem::align::align_up_u64(value: u64, align: u64) -> u64
//   任意 align（不要求 2 的幂），align <= 1 直通；本模块不再自带一份
//   来源 01_geom23_sdk/core/src/mem/align.rs
use crate::mem::alignUpU64;

// sdk · geom23_gpu::buffer::MemoryUsage
//   驻留方式只有一份定义（含 `cpu_writable` / `needs_flush`）；本模块只再导出一次，
//   这样 `AllocDesc::usage` 与 `BufferDesc::memory` 是同一个类型，能直接互相赋值，
//   不必在两种同名枚举之间手写 match
//   来源 01_geom23_sdk/gpu/src/buffer.rs
pub use crate::buffer::MemoryUsage;

/// 分配请求。
#[derive(Clone, Copy, Debug)]
pub struct AllocDesc {
  pub size: u64,
  /// 必须是 2 的幂，且通常不小于 4。
  pub alignment: u64,
  pub usage: MemoryUsage,
}

impl AllocDesc {
  // - 作用：new
  // - 参数：（u64，size：整数）；（u64，alignment：整数）；（MemoryUsage，usage：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`allocator::new(size, alignment, usage)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(size: u64, alignment: u64, usage: MemoryUsage) -> Self {
    Self { size, alignment, usage }
  }
}

// deepseek发现问题-20161215：问题 23（Allocation 增加单调代际，让句柄唯一定位本次分配）
// 理由：旧结构只有 block/offset/size，同一段释放后再分配会得到完全相同的三元组，
// 二次 free 无法识别；generation 由分配器单调发放，释放/复用后旧句柄代际必然不匹配。
/// 一次分配的结果。`block` 是内部大块的下标，`offset` 是块内偏移，`generation` 是本次分配的代际。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allocation {
  pub block: u32,
  pub offset: u64,
  pub size: u64,
  /// 本次分配的单调代际；`free` 时必须与块内当前存活记录完全一致。
  pub generation: u64,
}

impl Allocation {
  // - 作用：range
  // - 参数：（&self，self：借用）
  // - 返回：（core::ops::Range<u64>，值结果）
  // - 常见使用方法：`allocator::range(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn range(&self) -> core::ops::Range<u64> {
    self.offset..self.offset + self.size
  }
}

/// 分配失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocError {
  /// 请求大小或对齐非法。
  BadRequest,
  /// 所有大块都放不下（需要新建大块，但已到达块数上限）。
  OutOfMemory { requested: u64 },
  /// 到达块数上限（很多驱动限制在 4096 个 `vkAllocateMemory`）。
  TooManyBlocks { limit: u32 },
  /// 句柄不属于本分配器（或已被释放）。
  InvalidAllocation,
}

impl fmt::Display for AllocError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::BadRequest => f.write_str("分配请求非法（大小或对齐为 0 / 非 2 的幂）"),
      Self::OutOfMemory { requested } => {
        write!(f, "显存不足：需要 {requested} 字节")
      }
      Self::TooManyBlocks { limit } => {
        write!(f, "分配块数已达上限 {limit}")
      }
      Self::InvalidAllocation => f.write_str("分配句柄无效或已释放"),
    }
  }
}

impl std::error::Error for AllocError {}

// deepseek发现问题-20161215：问题 23（AllocStats 拆成 reserved/live/pending 三个设备级量）
// 理由：旧 `total` 是各块 size 之和（即 reserved），`allocated` 在 free 请求时立即扣减（即 live），
// 但延迟队列里的字节没有独立口径；且块全部归还后不会从 `blocks` 摘除，reserved 只增不减。
// 现统一为：reserved=各块 size 之和（真正从设备占下）；live=已交出未归还；
// pending=已请求释放、仍在延迟队列等帧的字节。旧 total/allocated 一次性改名，不留两套口径。
/// 统计信息，用于定位「显存持续增长」。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AllocStats {
  pub blocks: u32,
  pub blockSize: u64,
  /// 真正从设备占下的字节：当前各块 `size` 之和。块全部归还并摘除后回落。
  pub reserved: u64,
  /// 已交出、尚未请求释放的字节（仍在块内 live 记录中）。
  pub live: u64,
  /// 已请求释放、仍在延迟队列里等帧的字节。
  pub pending: u64,
  pub dedicated: u32,
}

impl AllocStats {
  // deepseek发现问题-20161215：问题 23（空闲字节改为 reserved-live-pending）
  // 理由：pending 区间已从 live 摘除、但还没插回空闲表，尚不可被新分配复用；
  // 旧算法用 total-allocated 把这部分算成空闲，会高估可分配空间。
  // - 作用：当前可被新分配立即复
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`allocator::free(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn free(&self) -> u64 {
    self.reserved.saturating_sub(self.live).saturating_sub(self.pending)
  }

  pub fn freeRatio(&self) -> f32 {
    if self.reserved == 0 {
      0.0
    } else {
      self.free() as f32 / self.reserved as f32
    }
  }
}

/// 显存占用判据结论（碎片与泄漏分开判）。
///
/// 本枚举只给**诊断方向**，不做自动搬迁 / 自动扩容。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AllocDiagnosis {
  /// 占用平稳，或样本不足尚不足以判断（样本不足不猜，返回 Healthy）。
  #[default]
  Healthy,
  /// 空闲占比高但分配仍失败：碎片，不是泄漏。
  Fragmented,
  /// `live` 连续 N 帧单调不降且有净增：疑似泄漏。
  SuspectedLeak,
}

impl fmt::Display for AllocDiagnosis {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Healthy => f.write_str("healthy"),
      Self::Fragmented => f.write_str("fragmented: 空闲占比高但分配失败，疑似碎片"),
      Self::SuspectedLeak => f.write_str("suspected leak: live 连续多帧单调上涨"),
    }
  }
}

/// 碎片 / 泄漏判据的观察窗口。
///
/// 纯数据工具：每帧把 [`Allocator::stats`] 取到的 [`AllocStats`] 喂进来，`diagnosis()`
/// 给出结论。**不改既有 `alloc` / `free` / `flush_pending` / `stats` 的语义与签名**
/// 判据是 1 Hz 节流的诊断冷路径，不在帧热循环里分配。
///
/// 规则：
///
/// - **Fragmented**：当前空闲占比 ≥ `fragmented_free_ratio`，且本帧内有过分配失败
///   （`note_alloc_failure`）。空闲很多却要不到块，是碎片不是泄漏。
/// - **SuspectedLeak**：最近 `leak_window` 帧 `live` 单调不降，且末帧相对首帧
///   有净增。
/// - 样本不足（历史帧数 < `leak_window`）一律返回 [`AllocDiagnosis::Healthy`]，不靠猜。
pub struct AllocTracker {
  /// 泄漏判定窗口（帧数）。
  leakWindow: u32,
  /// 判为碎片所需的最低空闲占比（0..1）。
  fragmentedFreeRatio: f32,
  history: Vec<AllocStats>,
  /// 自上一次 `observe` 以来是否出现过分配失败。
  allocFailed: bool,
}

// deepseek发现问题-20161215：问题 23（校正泄漏窗口注释里过期的「默认 3 帧」）
// 理由：延迟释放帧数已单源派生自 `gpu::sync::MAX_FRAMES_IN_FLIGHT`（=2），
// 旧注释仍写 3 帧，与代码和 `sync.rs` 不一致；5 = 2 帧延迟窗口 + 3 帧余量。
/// 默认泄漏窗口：5 帧。
///
/// 理由：延迟释放默认 2 帧（`DEFAULT_RETIRE_FRAMES`，等于 `MAX_FRAMES_IN_FLIGHT`），
/// 单帧回落与释放队列必须被窗口覆盖；5 = 2 帧延迟窗口 + 3 帧余量，既不会把队列里的正常释放误判成泄漏，也不会让持续上涨的占用要等很久才报警。
pub const DEFAULT_LEAK_WINDOW: u32 = 5;

/// 默认碎片阈值：空闲占比 ≥ 0.5 且分配失败，判为碎片。
pub const DEFAULT_FRAGMENTED_FREE_RATIO: f32 = 0.5;

impl Default for AllocTracker {
  fn default() -> Self {
    Self::new(DEFAULT_LEAK_WINDOW, DEFAULT_FRAGMENTED_FREE_RATIO)
  }
}

impl AllocTracker {
  // - 作用：按判定窗口与碎片阈值
  // - 参数：（u32，leakWindow：整数）；（f32，fragmentedFreeRatio：数值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`allocator::new(leakWindow, fragmentedFreeRatio)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(leakWindow: u32, fragmentedFreeRatio: f32) -> Self {
    Self {
      leakWindow: leakWindow.max(2),
      fragmentedFreeRatio: fragmentedFreeRatio.clamp(0.0, 1.0),
      history: Vec::new(),
      allocFailed: false,
    }
  }

  // - 作用：记录一帧的统计快照
  // - 参数：（&mut self，self：借用）；（AllocStats，stats：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`allocator::observe(self, stats)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn observe(&mut self, stats: AllocStats) {
    self.history.push(stats);
    // 新帧开始：上一帧的失败标记清零，本帧失败重新记。
    self.allocFailed = false;
  }

  pub fn noteAllocFailure(&mut self) {
    self.allocFailed = true;
  }

  // deepseek发现问题-20161215：问题 23（泄漏判据改读 live 口径）
  // 理由：旧 `stats.allocated` 已改名为 `stats.live`（请求释放即扣减），判据语义不变，
  // 只是字段改名；pending 是「已请求释放、等帧归还」，不应算作仍被占用的泄漏。
  // - 作用：给出当前判据结论
  // - 参数：（&self，self：借用）
  // - 返回：（AllocDiagnosis，值结果）
  // - 常见使用方法：`allocator::diagnosis(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn diagnosis(&self) -> AllocDiagnosis {
    if self.history.len() < self.leakWindow as usize {
      return AllocDiagnosis::Healthy;
    }

    let last = self.history[self.history.len() - 1];
    if self.allocFailed && last.freeRatio() >= self.fragmentedFreeRatio {
      return AllocDiagnosis::Fragmented;
    }

    let start = self.history.len() - self.leakWindow as usize;
    let window = &self.history[start..];
    let first = window[0].live;
    let lastAlloc = window[window.len() - 1].live;
    let monotonic = window.windows(2).all(|pair| pair[1].live >= pair[0].live);
    if monotonic && lastAlloc > first {
      return AllocDiagnosis::SuspectedLeak;
    }

    AllocDiagnosis::Healthy
  }
}

// deepseek发现问题-20161215：问题 23（Block 增加 live 分配记录，供 free 做代际与区间校验）
// 理由：旧 Block 只有 free 区间和 used 字节，无法判断一段区间当前是否真的处于「已用」，
// 也无法区分同一偏移的新旧两次分配；free 只做越界检查，重复释放会把同一区间插两次。
/// 一条当前已交出、尚未请求释放的分配记录。
struct LiveRange {
  offset: u64,
  size: u64,
  generation: u64,
}

struct Block {
  size: u64,
  /// 空闲区间，按 offset 升序且互不相邻（插入时合并）。
  free: Vec<(u64, u64)>,
  /// 当前已交出、尚未请求释放的分配（按 offset 升序）。
  live: Vec<LiveRange>,
  /// live 字节缓存（= `live` 各段 size 之和），避免每次统计遍历。
  used: u64,
}

// deepseek发现问题-20161215：问题 23（PendingFree 携带 generation，到期归还时能还原具体句柄）
// 理由：engine 侧 token 要与「这一次分配」绑定；延迟队列只存 block/offset/size 无法区分代际，
// 到期批量归还后也无法把「哪一条到期」精确对应回 token（旧实现只能按条数前后差猜）。
struct PendingFree {
  /// 到这一帧之后才真正归还（GPU 可能还在用）。
  frame: u64,
  block: u32,
  offset: u64,
  size: u64,
  generation: u64,
}

/// 显存子分配器。
///
/// 一资源一分配是不行的：`vkAllocateMemory` 单次成本高，很多驱动限制在
/// 4096 个分配。所以按大块（默认 64MiB）切，块内做首次适配 + 相邻合并。
// deepseek发现问题-20161215：问题 23（Allocator 增加代际计数与到期句柄缓冲）
// 理由：next_generation 为每次 alloc 发单调代际；released 缓冲改为由调用方出参复用，
// 结构体本身不再持有返回切片。
// deepseek发现问题-20161215：问题 23（块号稳定：blocks 改 Option 槽位，回收只置空不位移）
// 理由：Allocation.block 与 PendingFree.block 是块在 blocks 里的下标，调用方（engine 的
// token↔Allocation 绑定、将来 GPU 缓冲）长期持有；旧实现回收时 Vec::remove 会让高位块前移，
// 仍存活的句柄因此指向错误块（free 被拒或误释放到别的块）。改为 Option 槽位后，回收只把该槽
// 置 None 并降 reserved，块号永不位移；新块优先填回空槽，旧句柄因 generation 单调而不会误匹配。
pub struct Allocator {
  blockSize: u64,
  maxBlocks: u32,
  blocks: Vec<Option<Block>>,
  /// 超过块大小的大请求走「独占块」（不满一块也单独开一块）。
  pending: Vec<PendingFree>,
  /// 延迟释放的帧数。
  retireFrames: u64,
  frame: u64,
  stats: AllocStats,
  /// 下一次分配使用的单调代际（从 1 开始；0 保留给「从未分配」的伪造句柄）。
  nextGeneration: u64,
  /// `advance_frame` 的到期批缓冲：**复用**，不每帧新建。
  dueBuf: Vec<PendingFree>,
}

const DEFAULT_BLOCK_SIZE: u64 = 64 * 1024 * 1024;
const DEFAULT_MAX_BLOCKS: u32 = 4096;
/// 默认延迟回收帧数：**从 `gpu::sync::MAX_FRAMES_IN_FLIGHT` 派生**。
/// 全 crate 只有那一个数字，这里不再自带一份。
const DEFAULT_RETIRE_FRAMES: u64 = crate::sync::MAX_FRAMES_IN_FLIGHT as u64;

impl Default for Allocator {
  fn default() -> Self {
    Self::new()
  }
}

impl Allocator {
  // - 作用：new
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`allocator::new()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new() -> Self {
    Self::withConfig(DEFAULT_BLOCK_SIZE, DEFAULT_MAX_BLOCKS)
  }

  // - 作用：withConfig
  // - 参数：（u64，blockSize：整数）；（u32，maxBlocks：整数）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`allocator::withConfig(blockSize, maxBlocks)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn withConfig(blockSize: u64, maxBlocks: u32) -> Self {
    Self {
      blockSize: blockSize.max(1),
      maxBlocks,
      blocks: Vec::new(),
      pending: Vec::new(),
      retireFrames: DEFAULT_RETIRE_FRAMES,
      frame: 0,
      stats: AllocStats {
        blockSize: blockSize.max(1),
        ..Default::default()
      },
      // deepseek发现问题-20161215：问题 23（代际从 1 起；0 保留给未分配的伪造句柄）
      nextGeneration: 1,
      dueBuf: Vec::new(),
    }
  }

  pub fn setRetireFrames(&mut self, frames: u64) {
    self.retireFrames = frames;
  }

  // deepseek发现问题-20161215：问题 23（暴露 retire_frames，供 sink 判断 free 是立即归还还是进延迟队列）
  // 理由：engine 的 AllocatorSink 要区分「本帧立即到期的 token」与「等帧推进的 token」，
  // 不能再用 pending_count 前后差猜；分配器是帧数口径的唯一来源。
  pub fn retireFrames(&self) -> u64 {
    self.retireFrames
  }

  // deepseek发现问题-20161215：问题 23（advance_frame 把到期 Allocation 写入出参，供 sink 精确弹 token）
  // 理由：旧实现只在内部归还，engine 侧只能拿 pending_count 前后差当到期条数，再按 FIFO 弹 token；
  // 现在把本帧真正到期的分配（含代际）追加进调用方复用的 `released`，调用方按句柄身份匹配，
  // 顺序错乱也不会误弹。用出参而不是返回 Vec，是为了让每帧复用同一块缓冲。
  pub fn advanceFrame(&mut self, released: &mut Vec<Allocation>) {
    self.frame += 1;
    let frame = self.frame;
    let retire = self.retireFrames;

    let mut due = core::mem::take(&mut self.dueBuf);
    due.clear();
    let mut pending = core::mem::take(&mut self.pending);
    let mut index = 0;
    while index < pending.len() {
      if pending[index].frame + retire <= frame {
        due.push(pending.swap_remove(index));
      } else {
        index += 1;
      }
    }
    self.pending = pending;

    released.clear();
    for p in &due {
      self.releaseRange(p.block, p.offset, p.size);
      self.stats.pending = self.stats.pending.saturating_sub(p.size);
      released.push(Allocation {
        block: p.block,
        offset: p.offset,
        size: p.size,
        generation: p.generation,
      });
    }
    // 到期归还后，若某块已无 live 且无剩余延迟项，整块还给设备（摘除并降 reserved）。
    self.reclaimEmptyBlocks();
    // 容量留给下一帧。
    self.dueBuf = due;
  }

  // - 作用：分配
  // - 参数：（&mut self，self：借用）；（AllocDesc，desc：值）
  // - 返回：（Result<Allocation, AllocError>，结果结果）
  // - 常见使用方法：`allocator::alloc(self, desc)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn alloc(&mut self, desc: AllocDesc) -> Result<Allocation, AllocError> {
    if desc.size == 0 || desc.alignment == 0 || !desc.alignment.is_power_of_two() {
      return Err(AllocError::BadRequest);
    }

    // deepseek发现问题-20161215：问题 23（每次分配发单调代际并登记 live 记录）
    // 理由：代际是 free 校验「这一次分配」的依据；live 记录让 free 能确认区间当前确实已用，
    // 且同偏移复用后旧句柄代际不匹配。
    let generation = self.nextGeneration;
    self.nextGeneration = self.nextGeneration.wrapping_add(1);

    // 1. 现有块首次适配。空槽（已回收）跳过，块号保持稳定。
    for (index, slot) in self.blocks.iter_mut().enumerate() {
      let Some(block) = slot else {
        continue;
      };
      if let Some(offset) = takeFirstFit(block, desc.size, desc.alignment) {
        insertLiveRecord(block, offset, desc.size, generation);
        self.stats.live += desc.size;
        return Ok(Allocation {
          block: index as u32,
          offset,
          size: desc.size,
          generation,
        });
      }
    }

    // 2. 开新块。大请求独占一块（不做跨块切分，避免碎片无法合并）。
    //    块数按仍存活的 Some 槽计；已回收的空槽可被优先填回，不新增下标。
    if self.liveBlockCount() as u32 >= self.maxBlocks {
      return Err(AllocError::TooManyBlocks { limit: self.maxBlocks });
    }
    let size = alignUpU64(desc.size, self.blockSize.max(desc.alignment));
    let size = size.max(self.blockSize);
    let mut block = Block {
      size,
      free: vec![(0, size)],
      live: Vec::new(),
      used: 0,
    };
    let offset =
      takeFirstFit(&mut block, desc.size, desc.alignment).ok_or(AllocError::OutOfMemory { requested: desc.size })?;
    insertLiveRecord(&mut block, offset, desc.size, generation);
    // 优先复用第一个空槽；没有空槽才在末尾追加，块号单调且不位移。
    let slot_index = self.blocks.iter().position(|slot| slot.is_none()).unwrap_or_else(|| {
      self.blocks.push(None);
      self.blocks.len() - 1
    });
    self.blocks[slot_index] = Some(block);
    self.stats.blocks = self.liveBlockCount() as u32;
    self.stats.reserved += size;
    self.stats.live += desc.size;
    Ok(Allocation {
      block: slot_index as u32,
      offset,
      size: desc.size,
      generation,
    })
  }

  /// 当前仍存活（Some）的块数；已回收置空的槽不计入。
  fn liveBlockCount(&self) -> usize {
    self.blocks.iter().filter(|slot| slot.is_some()).count()
  }

  // deepseek发现问题-20161215：问题 23（free 校验代际/越界/是否 live，请求时 live→pending）
  // 理由：旧 free 只查块存在与区间越界，不查代际、不查区间是否仍处于已用状态，
  // 二次释放同一段会把同一区间再插进空闲表，制造重叠空闲段；现在必须命中一条
  // 代际、偏移、长度完全一致的 live 记录，否则一律 InvalidAllocation 且不动空闲表。
  // - 作用：释放
  // - 参数：（&mut self，self：借用）；（Allocation，alloc：值）
  // - 返回：（Result<(), AllocError>，结果结果）
  // - 常见使用方法：`allocator::free(self, alloc)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn free(&mut self, alloc: Allocation) -> Result<(), AllocError> {
    let blockIndex = alloc.block as usize;

    // 先做只读的块存在性与越界校验。空槽（块已回收）与越界同样视为无效句柄。
    let inBounds = self.blocks.get(blockIndex).is_some_and(|slot| {
      slot
        .as_ref()
        .is_some_and(|b| alloc.size != 0 && alloc.offset.checked_add(alloc.size).is_some_and(|end| end <= b.size))
    });
    if !inBounds {
      return Err(AllocError::InvalidAllocation);
    }

    // 精确命中一条当前 live 的分配（代际 + 偏移 + 长度）。
    let block = self
      .blocks
      .get_mut(blockIndex)
      .and_then(|slot| slot.as_mut())
      .ok_or(AllocError::InvalidAllocation)?;
    let pos = block
      .live
      .iter()
      .position(|r| r.generation == alloc.generation && r.offset == alloc.offset && r.size == alloc.size)
      .ok_or(AllocError::InvalidAllocation)?;
    let record = block.live.remove(pos);
    block.used = block.used.saturating_sub(record.size);
    self.stats.live = self.stats.live.saturating_sub(record.size);

    if self.retireFrames == 0 {
      // 立即归还：区间插回空闲表；若整块已空且无延迟项，摘块并回落 reserved。
      insertAndCoalesce(&mut block.free, record.offset, record.size);
      // `block` 的最后一次使用到此结束，可变借用随 NLL 释放，下面可再调 self 方法。
      self.reclaimBlockIfEmpty(blockIndex);
    } else {
      // 延迟归还：字节从 live 移到 pending；区间在到期前不进空闲表、不可复用。
      self.stats.pending = self.stats.pending.saturating_add(record.size);
      self.pending.push(PendingFree {
        frame: self.frame,
        block: alloc.block,
        offset: record.offset,
        size: record.size,
        generation: record.generation,
      });
    }
    Ok(())
  }

  // deepseek发现问题-20161215：问题 23（release_range 只插空闲区间，不再重复减 used）
  // 理由：live 字节与 block.used 在 free 请求时已扣减；延迟到期时区间从 pending 回到
  // 空闲表，若这里再减一次 used 会让 used 与 live 记录不一致。
  fn releaseRange(&mut self, block: u32, offset: u64, size: u64) {
    // 槽已回收（None）时没有可合并的空闲区间；正常情况下到期条目对应的块仍存活。
    let Some(Some(b)) = self.blocks.get_mut(block as usize) else {
      return;
    };
    insertAndCoalesce(&mut b.free, offset, size);
  }

  // deepseek发现问题-20161215：问题 23（块全部归还且延迟队列清空后只置空槽，reserved 回落）
  // 理由：旧实现用 Vec::remove 摘块，会让其后所有块的下标前移，而 Allocation.block /
  // PendingFree.block 是调用方长期持有的块号，位移后合法存活句柄会指向错误块。现在回收只把
  // 该槽置 None 并减 reserved，块号永不位移；空槽可被后续新块优先填回，旧句柄靠 generation
  // 单调校验不会误匹配。一个块 live 为空、且没有任何 pending 条目指向它时，其区间已合并为
  // 整段空闲，可把整块还给设备。
  fn reclaimBlockIfEmpty(&mut self, blockIndex: usize) {
    let Some(slot) = self.blocks.get(blockIndex) else {
      return;
    };
    // 已经是 None（此前已回收）：幂等返回，不重复减 reserved。
    let Some(block) = slot else {
      return;
    };
    if !block.live.is_empty() {
      return;
    }
    if self.pending.iter().any(|p| p.block as usize == blockIndex) {
      return;
    }
    let size = block.size;
    self.blocks[blockIndex] = None;
    self.stats.blocks = self.liveBlockCount() as u32;
    self.stats.reserved = self.stats.reserved.saturating_sub(size);
  }

  // deepseek发现问题-20161215：问题 23（帧推进/全量归还后扫描所有空块并置空）
  // 理由：与单块回收同一判据，批量路径也要让 reserved 随块回收回落。旧代码倒序 Vec::remove
  // 是为了避免删除高位块改变低位下标；改成 Option 槽位后回收不改变任何下标，正序遍历即可，
  // 已置空的槽由 reclaim_block_if_empty 幂等跳过，不再需要倒序。
  /// 帧推进 / 全量归还后正序扫描，把所有已无 live 且无剩余延迟项的块置空。
  fn reclaimEmptyBlocks(&mut self) {
    let len = self.blocks.len();
    for i in 0..len {
      self.reclaimBlockIfEmpty(i);
    }
  }

  // deepseek发现问题-20161215：问题 23（flush_pending 归还全部延迟项并回收空块，到期句柄写出参）
  // 理由：关卡切换/设备重建需要立即清空延迟队列；到期的 Allocation 写入 `released`，
  // 供 engine sink 精确弹出对应 token，而不是按条数猜。用出参保持与 advance_frame 一致。
  pub fn flushPending(&mut self, released: &mut Vec<Allocation>) {
    released.clear();
    for p in core::mem::take(&mut self.pending) {
      self.releaseRange(p.block, p.offset, p.size);
      self.stats.pending = self.stats.pending.saturating_sub(p.size);
      released.push(Allocation {
        block: p.block,
        offset: p.offset,
        size: p.size,
        generation: p.generation,
      });
    }
    self.reclaimEmptyBlocks();
  }

  // deepseek发现问题-20161215：问题 23（账本自洽检查从测试辅助升级为 debug 常驻断言）
  // 理由：旧 assert_ledger_matches_slots 只在两个测试里被调用，等于「知道怎么验但基本不验」，
  // 账本漂移时绝大多数路径不会红。现在逐项核对三量与槽位，返回第一处不一致的静态说明；
  // 仅在 debug_assertions 下编译，release 不跑、也不保留常驻分支。
  #[cfg(debug_assertions)]
  fn ledgerError(&self) -> Option<&'static str> {
    let mut reserved = 0u64;
    let mut live = 0u64;
    let mut regions = 0usize;
    let mut blockCount = 0u32;
    for slot in &self.blocks {
      let Some(b) = slot else {
        continue;
      };
      blockCount += 1;
      reserved += b.size;
      live += b.live.iter().map(|r| r.size).sum::<u64>();
      regions += b.free.len();
    }
    let pendingBytes: u64 = self.pending.iter().map(|p| p.size).sum();

    if reserved != self.stats.reserved {
      return Some("reserved 与存活块大小之和不一致");
    }
    if live != self.stats.live {
      return Some("live 与各块 live 记录之和不一致");
    }
    if pendingBytes != self.stats.pending {
      return Some("pending 字节与延迟条目之和不一致");
    }
    if blockCount != self.stats.blocks {
      return Some("blocks 应只计 Some 槽");
    }
    if regions != self.freeRegionCount() {
      return Some("free_region_count 与空闲段之和不一致");
    }
    // live 与 pending 都是从 reserved 里切出去的口径，二者之和不得超过真正占下的字节。
    if self.stats.live.saturating_add(self.stats.pending) > self.stats.reserved {
      return Some("live + pending 超过 reserved");
    }
    None
  }

  // deepseek发现问题-20161215：问题 23（stats 出口在 debug 下断言三量账本与槽位一致）
  // 理由：把校验挂在每次 stats() 上，任何测试走到统计都会立刻暴露账本漂移；
  // 测试模块的 assert_ledger_matches_slots 只是本函数的薄封装，不再保留第二份遍历实现。
  // - 作用：是什么
  // - 参数：（&self，入参）
  // - 返回：（AllocStats，值结果）
  // - 常见使用方法：`Allocator::stats()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn stats(&self) -> AllocStats {
    // ledger_error 仅在 debug_assertions 下存在；debug_assert! 的参数在 release 下
    // 仍会被类型检查，所以整条语句用 cfg 门控，release 构建里完全不编译、无运行时分支。
    #[cfg(debug_assertions)]
    debug_assert!(
      self.ledgerError().is_none(),
      "三量账本与槽位不一致: {}",
      self.ledgerError().unwrap_or("")
    );
    self.stats
  }

  // - 作用：当前帧号
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`allocator::frame(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn frame(&self) -> u64 {
    self.frame
  }

  pub fn pendingCount(&self) -> usize {
    self.pending.len()
  }

  pub fn freeRegionCount(&self) -> usize {
    self
      .blocks
      .iter()
      .filter_map(|slot| slot.as_ref())
      .map(|b| b.free.len())
      .sum()
  }

  // deepseek发现问题-20161215：问题 23（allocated() 改名 live()，与 AllocStats.live 同口径）
  // 理由：旧 allocated() 返回 stats.allocated（free 请求即扣减），新口径下就是 live；
  // 保留旧方法名会与 reserved/pending 并存成两套口径。`buffer::BufferArena::used` 同步改调 live()。
  // - 作用：已交出
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`allocator::live(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn live(&self) -> u64 {
    self.stats.live
  }
}

// deepseek发现问题-20161215：问题 23（live 记录按 offset 有序插入）
// 理由：free 用线性 position 精确匹配代际/区间，有序只是为了让块内 live 列表可诊断、
// 也便于将来改二分查找；插入位置与空闲表的切分位置一致。
fn insertLiveRecord(block: &mut Block, offset: u64, size: u64, generation: u64) {
  let pos = block.live.partition_point(|r| r.offset < offset);
  block.live.insert(
    pos,
    LiveRange {
      offset,
      size,
      generation,
    },
  );
}

/// 在块的空闲区间里做首次适配，切出一段并返回块内偏移。
fn takeFirstFit(block: &mut Block, size: u64, align: u64) -> Option<u64> {
  for i in 0..block.free.len() {
    let (start, len) = block.free[i];
    let offset = alignUpU64(start, align);
    let end = offset.checked_add(size)?;
    if end <= start + len {
      // 切走 [offset, end)。
      let tailStart = end;
      let tailLen = start + len - end;
      block.free.remove(i);
      let mut pieces = Vec::with_capacity(2);
      if offset > start {
        pieces.push((start, offset - start));
      }
      if tailLen > 0 {
        pieces.push((tailStart, tailLen));
      }
      for (index, piece) in pieces.into_iter().enumerate() {
        block.free.insert(i + index, piece);
      }
      block.used += size;
      return Some(offset);
    }
  }
  None
}

/// 把一段空闲区间插回有序列表并合并相邻区间。
fn insertAndCoalesce(free: &mut Vec<(u64, u64)>, offset: u64, size: u64) {
  let pos = free.partition_point(|(start, _)| *start < offset);
  free.insert(pos, (offset, size));

  // 向右合并。
  if pos + 1 < free.len() {
    let (start, len) = free[pos];
    let (next_start, next_len) = free[pos + 1];
    if start + len == next_start {
      free[pos] = (start, len + next_len);
      free.remove(pos + 1);
    }
  }
  // 向左合并。
  if pos > 0 {
    let (prev_start, prev_len) = free[pos - 1];
    let (start, len) = free[pos];
    if prev_start + prev_len == start {
      free[pos - 1] = (prev_start, prev_len + len);
      free.remove(pos);
    }
  }
}

#[cfg(test)]
#[path = "../tests_src/allocator__tests.rs"]
mod tests;
