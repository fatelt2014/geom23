// USD 符合性待核：未过契约 §21 三闸
//! 是什么：显存子分配。
//! 参数和返回：AllocDesc{size, alignment, usage, memory_type}；MemoryUsage 三态。
//! 一般用法：按用途选择显存类型，频繁分配的小对象走子分配。
//! 用在案例：暂无

use core::fmt;

// sdk · geom23_core::mem::align::align_up_u64(value: u64, align: u64) -> u64
//   任意 align（不要求 2 的幂），align <= 1 直通；本模块不再自带一份
//   来源 01_geom23_sdk/core/src/mem/align.rs
use geom23_core::mem::align::align_up_u64;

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
    pub fn new(size: u64, alignment: u64, usage: MemoryUsage) -> Self {
        Self {
            size,
            alignment,
            usage,
        }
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
    pub block_size: u64,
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
    /// 当前可被新分配立即复用的空闲字节（`reserved - live - pending`）。
    ///
    /// pending 区间尚未插回空闲表、不可被新分配复用，所以必须从空闲里扣掉；
    /// 旧实现 `total - allocated` 会把延迟释放中的字节也算成空闲，高估可分配空间。
    /// 后来若有人把这里改回 `reserved - live`（或 `total - allocated`），
    /// 请先确认 pending 区间已经插回空闲表，否则会虚增可分配空间。
    pub fn free(&self) -> u64 {
        self.reserved
            .saturating_sub(self.live)
            .saturating_sub(self.pending)
    }

    /// 空闲占比（0..1）。高但分配失败，说明碎片严重。
    pub fn free_ratio(&self) -> f32 {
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
    leak_window: u32,
    /// 判为碎片所需的最低空闲占比（0..1）。
    fragmented_free_ratio: f32,
    history: Vec<AllocStats>,
    /// 自上一次 `observe` 以来是否出现过分配失败。
    alloc_failed: bool,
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
    /// 按判定窗口与碎片阈值构造。`leak_window` 钳到 ≥ 2；阈值钳到 [0, 1]。
    pub fn new(leak_window: u32, fragmented_free_ratio: f32) -> Self {
        Self {
            leak_window: leak_window.max(2),
            fragmented_free_ratio: fragmented_free_ratio.clamp(0.0, 1.0),
            history: Vec::new(),
            alloc_failed: false,
        }
    }

    /// 记录一帧的统计快照。调用顺序：帧首 `observe`，帧内分配失败时
    /// [`note_alloc_failure`](Self::note_alloc_failure)，帧末 `diagnosis()`。
    pub fn observe(&mut self, stats: AllocStats) {
        self.history.push(stats);
        // 新帧开始：上一帧的失败标记清零，本帧失败重新记。
        self.alloc_failed = false;
    }

    /// 记录本帧出现过分配失败（`alloc` 返回 `Err` 时调）。
    pub fn note_alloc_failure(&mut self) {
        self.alloc_failed = true;
    }

    // deepseek发现问题-20161215：问题 23（泄漏判据改读 live 口径）
    // 理由：旧 `stats.allocated` 已改名为 `stats.live`（请求释放即扣减），判据语义不变，
    // 只是字段改名；pending 是「已请求释放、等帧归还」，不应算作仍被占用的泄漏。
    /// 给出当前判据结论。样本不足时返回 [`AllocDiagnosis::Healthy`]，不靠猜。
    pub fn diagnosis(&self) -> AllocDiagnosis {
        if self.history.len() < self.leak_window as usize {
            return AllocDiagnosis::Healthy;
        }

        let last = self.history[self.history.len() - 1];
        if self.alloc_failed && last.free_ratio() >= self.fragmented_free_ratio {
            return AllocDiagnosis::Fragmented;
        }

        let start = self.history.len() - self.leak_window as usize;
        let window = &self.history[start..];
        let first = window[0].live;
        let last_alloc = window[window.len() - 1].live;
        let monotonic = window.windows(2).all(|pair| pair[1].live >= pair[0].live);
        if monotonic && last_alloc > first {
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
    block_size: u64,
    max_blocks: u32,
    blocks: Vec<Option<Block>>,
    /// 超过块大小的大请求走「独占块」（不满一块也单独开一块）。
    pending: Vec<PendingFree>,
    /// 延迟释放的帧数。
    retire_frames: u64,
    frame: u64,
    stats: AllocStats,
    /// 下一次分配使用的单调代际（从 1 开始；0 保留给「从未分配」的伪造句柄）。
    next_generation: u64,
    /// `advance_frame` 的到期批缓冲：**复用**，不每帧新建。
    due_buf: Vec<PendingFree>,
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
    pub fn new() -> Self {
        Self::with_config(DEFAULT_BLOCK_SIZE, DEFAULT_MAX_BLOCKS)
    }

    pub fn with_config(block_size: u64, max_blocks: u32) -> Self {
        Self {
            block_size: block_size.max(1),
            max_blocks,
            blocks: Vec::new(),
            pending: Vec::new(),
            retire_frames: DEFAULT_RETIRE_FRAMES,
            frame: 0,
            stats: AllocStats {
                block_size: block_size.max(1),
                ..Default::default()
            },
            // deepseek发现问题-20161215：问题 23（代际从 1 起；0 保留给未分配的伪造句柄）
            next_generation: 1,
            due_buf: Vec::new(),
        }
    }

    /// 设置延迟释放的帧数（0 表示立即归还，测试用）。
    pub fn set_retire_frames(&mut self, frames: u64) {
        self.retire_frames = frames;
    }

    // deepseek发现问题-20161215：问题 23（暴露 retire_frames，供 sink 判断 free 是立即归还还是进延迟队列）
    // 理由：engine 的 AllocatorSink 要区分「本帧立即到期的 token」与「等帧推进的 token」，
    // 不能再用 pending_count 前后差猜；分配器是帧数口径的唯一来源。
    /// 当前延迟释放帧数（0 = `free` 立即归还）。
    pub fn retire_frames(&self) -> u64 {
        self.retire_frames
    }

    // deepseek发现问题-20161215：问题 23（advance_frame 把到期 Allocation 写入出参，供 sink 精确弹 token）
    // 理由：旧实现只在内部归还，engine 侧只能拿 pending_count 前后差当到期条数，再按 FIFO 弹 token；
    // 现在把本帧真正到期的分配（含代际）追加进调用方复用的 `released`，调用方按句柄身份匹配，
    // 顺序错乱也不会误弹。用出参而不是返回 Vec，是为了让每帧复用同一块缓冲。
    /// 推进帧号，归还到期的那批分配，并把本帧真正归还的分配句柄追加进 `released`。
    ///
    /// `released` 会先被清空；每帧都会调，所以到期批用内部 `due_buf` 复用、未到期的留在
    /// `pending` 里原地压缩，稳态不新建 `Vec`。
    pub fn advance_frame(&mut self, released: &mut Vec<Allocation>) {
        self.frame += 1;
        let frame = self.frame;
        let retire = self.retire_frames;

        let mut due = core::mem::take(&mut self.due_buf);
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
            self.release_range(p.block, p.offset, p.size);
            self.stats.pending = self.stats.pending.saturating_sub(p.size);
            released.push(Allocation {
                block: p.block,
                offset: p.offset,
                size: p.size,
                generation: p.generation,
            });
        }
        // 到期归还后，若某块已无 live 且无剩余延迟项，整块还给设备（摘除并降 reserved）。
        self.reclaim_empty_blocks();
        // 容量留给下一帧。
        self.due_buf = due;
    }

    /// 分配。先找现有块里的空位，找不到再开新块。
    pub fn alloc(&mut self, desc: AllocDesc) -> Result<Allocation, AllocError> {
        if desc.size == 0 || desc.alignment == 0 || !desc.alignment.is_power_of_two() {
            return Err(AllocError::BadRequest);
        }

        // deepseek发现问题-20161215：问题 23（每次分配发单调代际并登记 live 记录）
        // 理由：代际是 free 校验「这一次分配」的依据；live 记录让 free 能确认区间当前确实已用，
        // 且同偏移复用后旧句柄代际不匹配。
        let generation = self.next_generation;
        self.next_generation = self.next_generation.wrapping_add(1);

        // 1. 现有块首次适配。空槽（已回收）跳过，块号保持稳定。
        for (index, slot) in self.blocks.iter_mut().enumerate() {
            let Some(block) = slot else {
                continue;
            };
            if let Some(offset) = take_first_fit(block, desc.size, desc.alignment) {
                insert_live_record(block, offset, desc.size, generation);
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
        if self.live_block_count() as u32 >= self.max_blocks {
            return Err(AllocError::TooManyBlocks {
                limit: self.max_blocks,
            });
        }
        let size = align_up_u64(desc.size, self.block_size.max(desc.alignment));
        let size = size.max(self.block_size);
        let mut block = Block {
            size,
            free: vec![(0, size)],
            live: Vec::new(),
            used: 0,
        };
        let offset = take_first_fit(&mut block, desc.size, desc.alignment).ok_or(
            AllocError::OutOfMemory {
                requested: desc.size,
            },
        )?;
        insert_live_record(&mut block, offset, desc.size, generation);
        // 优先复用第一个空槽；没有空槽才在末尾追加，块号单调且不位移。
        let slot_index = self
            .blocks
            .iter()
            .position(|slot| slot.is_none())
            .unwrap_or_else(|| {
                self.blocks.push(None);
                self.blocks.len() - 1
            });
        self.blocks[slot_index] = Some(block);
        self.stats.blocks = self.live_block_count() as u32;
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
    fn live_block_count(&self) -> usize {
        self.blocks.iter().filter(|slot| slot.is_some()).count()
    }

    // deepseek发现问题-20161215：问题 23（free 校验代际/越界/是否 live，请求时 live→pending）
    // 理由：旧 free 只查块存在与区间越界，不查代际、不查区间是否仍处于已用状态，
    // 二次释放同一段会把同一区间再插进空闲表，制造重叠空闲段；现在必须命中一条
    // 代际、偏移、长度完全一致的 live 记录，否则一律 InvalidAllocation 且不动空闲表。
    /// 释放。**不立即归还**：放进延迟队列，等 GPU 用完之后才真正可用；`retire_frames == 0`
    /// 时立即插回空闲表。
    ///
    /// 以下情况返回 [`AllocError::InvalidAllocation`]，且不产生任何空闲区间变更：
    /// 块号不存在、区间越界或长度为 0、代际不匹配（含二次释放已归还的那段）、
    /// 该区间当前不在 live 记录中（已在延迟队列、已归还，或被另一次分配占用）。
    pub fn free(&mut self, alloc: Allocation) -> Result<(), AllocError> {
        let block_index = alloc.block as usize;

        // 先做只读的块存在性与越界校验。空槽（块已回收）与越界同样视为无效句柄。
        let in_bounds = self.blocks.get(block_index).is_some_and(|slot| {
            slot.as_ref().is_some_and(|b| {
                alloc.size != 0
                    && alloc
                        .offset
                        .checked_add(alloc.size)
                        .is_some_and(|end| end <= b.size)
            })
        });
        if !in_bounds {
            return Err(AllocError::InvalidAllocation);
        }

        // 精确命中一条当前 live 的分配（代际 + 偏移 + 长度）。
        let block = self
            .blocks
            .get_mut(block_index)
            .and_then(|slot| slot.as_mut())
            .ok_or(AllocError::InvalidAllocation)?;
        let pos = block
            .live
            .iter()
            .position(|r| {
                r.generation == alloc.generation
                    && r.offset == alloc.offset
                    && r.size == alloc.size
            })
            .ok_or(AllocError::InvalidAllocation)?;
        let record = block.live.remove(pos);
        block.used = block.used.saturating_sub(record.size);
        self.stats.live = self.stats.live.saturating_sub(record.size);

        if self.retire_frames == 0 {
            // 立即归还：区间插回空闲表；若整块已空且无延迟项，摘块并回落 reserved。
            insert_and_coalesce(&mut block.free, record.offset, record.size);
            // `block` 的最后一次使用到此结束，可变借用随 NLL 释放，下面可再调 self 方法。
            self.reclaim_block_if_empty(block_index);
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
    fn release_range(&mut self, block: u32, offset: u64, size: u64) {
        // 槽已回收（None）时没有可合并的空闲区间；正常情况下到期条目对应的块仍存活。
        let Some(Some(b)) = self.blocks.get_mut(block as usize) else {
            return;
        };
        insert_and_coalesce(&mut b.free, offset, size);
    }

    // deepseek发现问题-20161215：问题 23（块全部归还且延迟队列清空后只置空槽，reserved 回落）
    // 理由：旧实现用 Vec::remove 摘块，会让其后所有块的下标前移，而 Allocation.block /
    // PendingFree.block 是调用方长期持有的块号，位移后合法存活句柄会指向错误块。现在回收只把
    // 该槽置 None 并减 reserved，块号永不位移；空槽可被后续新块优先填回，旧句柄靠 generation
    // 单调校验不会误匹配。一个块 live 为空、且没有任何 pending 条目指向它时，其区间已合并为
    // 整段空闲，可把整块还给设备。
    fn reclaim_block_if_empty(&mut self, block_index: usize) {
        let Some(slot) = self.blocks.get(block_index) else {
            return;
        };
        // 已经是 None（此前已回收）：幂等返回，不重复减 reserved。
        let Some(block) = slot else {
            return;
        };
        if !block.live.is_empty() {
            return;
        }
        if self
            .pending
            .iter()
            .any(|p| p.block as usize == block_index)
        {
            return;
        }
        let size = block.size;
        self.blocks[block_index] = None;
        self.stats.blocks = self.live_block_count() as u32;
        self.stats.reserved = self.stats.reserved.saturating_sub(size);
    }

    // deepseek发现问题-20161215：问题 23（帧推进/全量归还后扫描所有空块并置空）
    // 理由：与单块回收同一判据，批量路径也要让 reserved 随块回收回落。旧代码倒序 Vec::remove
    // 是为了避免删除高位块改变低位下标；改成 Option 槽位后回收不改变任何下标，正序遍历即可，
    // 已置空的槽由 reclaim_block_if_empty 幂等跳过，不再需要倒序。
    /// 帧推进 / 全量归还后正序扫描，把所有已无 live 且无剩余延迟项的块置空。
    fn reclaim_empty_blocks(&mut self) {
        let len = self.blocks.len();
        for i in 0..len {
            self.reclaim_block_if_empty(i);
        }
    }

    // deepseek发现问题-20161215：问题 23（flush_pending 归还全部延迟项并回收空块，到期句柄写出参）
    // 理由：关卡切换/设备重建需要立即清空延迟队列；到期的 Allocation 写入 `released`，
    // 供 engine sink 精确弹出对应 token，而不是按条数猜。用出参保持与 advance_frame 一致。
    /// 直接把所有延迟释放的区间归还（不做帧推进），把本次强制归还的分配句柄追加进 `released`。
    pub fn flush_pending(&mut self, released: &mut Vec<Allocation>) {
        released.clear();
        for p in core::mem::take(&mut self.pending) {
            self.release_range(p.block, p.offset, p.size);
            self.stats.pending = self.stats.pending.saturating_sub(p.size);
            released.push(Allocation {
                block: p.block,
                offset: p.offset,
                size: p.size,
                generation: p.generation,
            });
        }
        self.reclaim_empty_blocks();
    }

    // deepseek发现问题-20161215：问题 23（账本自洽检查从测试辅助升级为 debug 常驻断言）
    // 理由：旧 assert_ledger_matches_slots 只在两个测试里被调用，等于「知道怎么验但基本不验」，
    // 账本漂移时绝大多数路径不会红。现在逐项核对三量与槽位，返回第一处不一致的静态说明；
    // 仅在 debug_assertions 下编译，release 不跑、也不保留常驻分支。
    #[cfg(debug_assertions)]
    fn ledger_error(&self) -> Option<&'static str> {
        let mut reserved = 0u64;
        let mut live = 0u64;
        let mut regions = 0usize;
        let mut block_count = 0u32;
        for slot in &self.blocks {
            let Some(b) = slot else {
                continue;
            };
            block_count += 1;
            reserved += b.size;
            live += b.live.iter().map(|r| r.size).sum::<u64>();
            regions += b.free.len();
        }
        let pending_bytes: u64 = self.pending.iter().map(|p| p.size).sum();

        if reserved != self.stats.reserved {
            return Some("reserved 与存活块大小之和不一致");
        }
        if live != self.stats.live {
            return Some("live 与各块 live 记录之和不一致");
        }
        if pending_bytes != self.stats.pending {
            return Some("pending 字节与延迟条目之和不一致");
        }
        if block_count != self.stats.blocks {
            return Some("blocks 应只计 Some 槽");
        }
        if regions != self.free_region_count() {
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
    pub fn stats(&self) -> AllocStats {
        // ledger_error 仅在 debug_assertions 下存在；debug_assert! 的参数在 release 下
        // 仍会被类型检查，所以整条语句用 cfg 门控，release 构建里完全不编译、无运行时分支。
        #[cfg(debug_assertions)]
        debug_assert!(
            self.ledger_error().is_none(),
            "三量账本与槽位不一致: {}",
            self.ledger_error().unwrap_or("")
        );
        self.stats
    }

    /// 当前帧号。
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// 待归还的延迟释放条目数。
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// 空闲区间数（不含延迟释放中的），用于观察碎片；已回收的空槽不计。
    pub fn free_region_count(&self) -> usize {
        self.blocks
            .iter()
            .filter_map(|slot| slot.as_ref())
            .map(|b| b.free.len())
            .sum()
    }

    // deepseek发现问题-20161215：问题 23（allocated() 改名 live()，与 AllocStats.live 同口径）
    // 理由：旧 allocated() 返回 stats.allocated（free 请求即扣减），新口径下就是 live；
    // 保留旧方法名会与 reserved/pending 并存成两套口径。`buffer::BufferArena::used` 同步改调 live()。
    /// 已交出、尚未请求释放的字节（live；延迟队列中的 pending 不计入）。
    pub fn live(&self) -> u64 {
        self.stats.live
    }
}

// deepseek发现问题-20161215：问题 23（live 记录按 offset 有序插入）
// 理由：free 用线性 position 精确匹配代际/区间，有序只是为了让块内 live 列表可诊断、
// 也便于将来改二分查找；插入位置与空闲表的切分位置一致。
fn insert_live_record(block: &mut Block, offset: u64, size: u64, generation: u64) {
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
fn take_first_fit(block: &mut Block, size: u64, align: u64) -> Option<u64> {
    for i in 0..block.free.len() {
        let (start, len) = block.free[i];
        let offset = align_up_u64(start, align);
        let end = offset.checked_add(size)?;
        if end <= start + len {
            // 切走 [offset, end)。
            let tail_start = end;
            let tail_len = start + len - end;
            block.free.remove(i);
            let mut pieces = Vec::with_capacity(2);
            if offset > start {
                pieces.push((start, offset - start));
            }
            if tail_len > 0 {
                pieces.push((tail_start, tail_len));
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
fn insert_and_coalesce(free: &mut Vec<(u64, u64)>, offset: u64, size: u64) {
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
mod tests {
    use super::*;

    fn alloc(a: &mut Allocator, size: u64, align: u64) -> Allocation {
        a.alloc(AllocDesc::new(size, align, MemoryUsage::GpuOnly))
            .expect("alloc")
    }

    // deepseek发现问题-20161215：问题 23（断言改读 reserved/live 新口径）
    #[test]
    fn small_allocations_share_one_block() {
        let mut a = Allocator::with_config(1024, 8);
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
        let mut a = Allocator::with_config(4096, 8);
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
        let mut a = Allocator::with_config(1024, 8);
        a.set_retire_frames(0);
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
        let mut a = Allocator::with_config(1024, 8);
        a.set_retire_frames(0);
        let x = alloc(&mut a, 100, 4);
        let y = alloc(&mut a, 100, 4);
        let z = alloc(&mut a, 100, 4);
        let regions_before = a.free_region_count();
        a.free(y).unwrap();
        a.free(x).unwrap();
        // x 与 y 相邻，合并后空闲区间数应当不增加（或减少）。
        assert!(a.free_region_count() <= regions_before + 1);
        // z 仍占用，块不会被摘除：x/y 合并成一段，尾部空闲是另一段。
        assert_eq!(a.free_region_count(), 2);
        a.free(z).unwrap();
        // 全部释放且无延迟项：块整体归还，空闲表随块消失，reserved 回到 0。
        assert_eq!(a.free_region_count(), 0);
        assert_eq!(a.stats().reserved, 0);
    }

    // deepseek发现问题-20161215：问题 23（延迟到期归还后块回收，reserved 回落）
    // 理由：旧断言到期后空闲表合并成 1 段；新语义下唯一分配到期、延迟队列清空后整块摘除，
    // 空闲区间数与 reserved 都回到 0。
    #[test]
    fn deferred_free_waits_for_frames() {
        let mut a = Allocator::with_config(1024, 8);
        a.set_retire_frames(3);
        let x = alloc(&mut a, 400, 4);
        a.free(x).unwrap();
        assert_eq!(a.pending_count(), 1);
        let regions = a.free_region_count();
        let mut released = Vec::new();

        for _ in 0..2 {
            a.advance_frame(&mut released);
        }
        // 还没到期：空闲区间没变，块也因 pending 未清空而保留。
        assert_eq!(a.pending_count(), 1);
        assert_eq!(a.free_region_count(), regions);
        assert_eq!(a.stats().reserved, 1024);

        a.advance_frame(&mut released);
        assert_eq!(a.pending_count(), 0);
        assert_eq!(released.len(), 1);
        // 到期归还且无其他 live 分配：整块摘除，空闲表与 reserved 一起回落。
        assert_eq!(a.free_region_count(), 0);
        assert_eq!(a.stats().reserved, 0);
    }

    // 延迟回收帧数只有一个来源（`gpu::sync::MAX_FRAMES_IN_FLIGHT`），
    // 且默认窗口正好等于在飞帧数——删掉资源后在 N 帧内必须归还。
    #[test]
    fn default_retire_window_derives_from_max_frames_in_flight() {
        assert_eq!(
            DEFAULT_RETIRE_FRAMES,
            u64::from(crate::sync::MAX_FRAMES_IN_FLIGHT)
        );

        let mut a = Allocator::with_config(1024, 8);
        let x = alloc(&mut a, 400, 4);
        a.free(x).unwrap();
        let mut released = Vec::new();
        for _ in 0..(DEFAULT_RETIRE_FRAMES - 1) {
            a.advance_frame(&mut released);
            assert_eq!(a.pending_count(), 1, "还没到期，不应提前归还");
        }
        a.advance_frame(&mut released);
        assert_eq!(a.pending_count(), 0, "到期后必须归还");
    }

    #[test]
    fn large_request_gets_its_own_block() {
        let mut a = Allocator::with_config(1024, 8);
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
        let mut a = Allocator::with_config(256, 8);
        a.set_retire_frames(0);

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
        let mut a = Allocator::with_config(256, 8);
        a.set_retire_frames(2);

        let a1 = alloc(&mut a, 400, 4); // 块0
        let b1 = alloc(&mut a, 400, 4); // 块1
        assert_eq!(a1.block, 0);
        assert_eq!(b1.block, 1);

        // 第 0 帧释放 a1；推进到第 1 帧（未到期）后再释放 b1，二者到期帧错开。
        a.free(a1).unwrap();
        assert_eq!(a.stats().pending, 400);
        let mut due = Vec::new();
        a.advance_frame(&mut due); // frame=1，a1 的 0+2=2 尚未到期
        assert!(due.is_empty());
        assert_eq!(a.stats().pending, 400);

        a.free(b1).unwrap();
        assert_eq!(a.stats().pending, 800);
        assert_ledger_matches_slots(&a);

        // 第 2 帧：a1 到期，块0 因无 live 且无 pending 而回收；b1 仍在延迟队列。
        a.advance_frame(&mut due); // frame=2
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].block, 0);
        assert_eq!(due[0].generation, a1.generation);
        assert!(a.blocks[0].is_none(), "块0到期后应置空");
        assert!(a.blocks[1].is_some(), "块1仍有 pending，不能回收");
        assert_eq!(a.stats().pending, 400, "b1 的 pending 字节仍在");
        assert_eq!(a.stats().reserved, 512, "只剩块1");
        assert_ledger_matches_slots(&a);

        // 第 3 帧：b1 到期，块1 回收；返回句柄块号仍是 1（未被位移成 0）。
        a.advance_frame(&mut due); // frame=3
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
        let mut a = Allocator::with_config(1024, 2);
        alloc(&mut a, 4096, 4);
        alloc(&mut a, 4096, 4);
        let err = a
            .alloc(AllocDesc::new(4096, 4, MemoryUsage::GpuOnly))
            .unwrap_err();
        assert_eq!(err, AllocError::TooManyBlocks { limit: 2 });
    }

    #[test]
    fn bad_requests_are_rejected() {
        let mut a = Allocator::new();
        assert_eq!(
            a.alloc(AllocDesc::new(0, 4, MemoryUsage::GpuOnly))
                .unwrap_err(),
            AllocError::BadRequest
        );
        assert_eq!(
            a.alloc(AllocDesc::new(16, 3, MemoryUsage::GpuOnly))
                .unwrap_err(),
            AllocError::BadRequest
        );
        assert_eq!(
            a.alloc(AllocDesc::new(16, 0, MemoryUsage::GpuOnly))
                .unwrap_err(),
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
    // 理由：旧测试在唯一分配释放后仍断言 free_ratio=1.0；新语义下块会被摘除、reserved 回 0，
    // 无块时 free_ratio 定义为 0。这里分别核对占用中与全部归还后的账本。
    #[test]
    fn stats_track_live_pending_and_reserved() {
        let mut a = Allocator::with_config(1024, 4);
        a.set_retire_frames(0);
        let x = alloc(&mut a, 512, 4);
        let s = a.stats();
        assert_eq!(s.reserved, 1024);
        assert_eq!(s.live, 512);
        assert_eq!(s.pending, 0);
        assert_eq!(s.free(), 512);
        assert!((s.free_ratio() - 0.5).abs() < 1e-6);

        a.free(x).unwrap();
        // 立即归还且无其他分配：块摘除，reserved/live/pending 全部回 0。
        let after = a.stats();
        assert_eq!(after.reserved, 0);
        assert_eq!(after.live, 0);
        assert_eq!(after.pending, 0);
        assert_eq!(a.free_region_count(), 0);
    }

    // deepseek发现问题-20161215：问题 23（flush_pending 强制归还后块回收，并返回句柄）
    #[test]
    fn flush_pending_returns_everything_immediately() {
        let mut a = Allocator::with_config(1024, 4);
        a.set_retire_frames(10);
        let x = alloc(&mut a, 256, 4);
        a.free(x).unwrap();
        assert_eq!(a.pending_count(), 1);
        let mut released = Vec::new();
        a.flush_pending(&mut released);
        assert_eq!(a.pending_count(), 0);
        assert_eq!(released.len(), 1);
        assert_eq!(released[0].generation, x.generation);
        // 无 live、无延迟项：块摘除，reserved 回落。
        assert_eq!(a.free_region_count(), 0);
        assert_eq!(a.stats().reserved, 0);
    }

    // deepseek发现问题-20161215：问题 23（删除后 reserved 回落：延迟队列清空才摘块）
    // 理由：验收要求「全部释放 + 延迟队列清空」后 reserved 真的回到 0，不许只减 live；
    // 队列未清时块必须保留（GPU 可能仍在用），reserved 不降。
    #[test]
    fn reserved_falls_back_only_after_all_freed_and_queue_drains() {
        let mut a = Allocator::with_config(1024, 4);
        a.set_retire_frames(2);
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
        a.advance_frame(&mut early);
        assert!(early.is_empty());
        assert_eq!(a.stats().pending, 600);
        assert_eq!(a.stats().reserved, 1024);

        // 第二帧到期：两条都归还，队列清空，块摘除。
        let mut due = Vec::new();
        a.advance_frame(&mut due);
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
        let mut a = Allocator::with_config(1024, 4);
        a.set_retire_frames(0);
        let keep = alloc(&mut a, 64, 4);
        let x = alloc(&mut a, 200, 4);
        a.free(x).unwrap();

        let regions_after_one_free = a.free_region_count();

        // 1) 二次释放同一句柄（代际已失效，且该区间已不在 live）。
        assert_eq!(a.free(x).unwrap_err(), AllocError::InvalidAllocation);

        // 2) 区间在块内但当前不是 live（已归还的空闲段，用旧代际/任意代际都不行）。
        let never_live = Allocation {
            block: x.block,
            offset: x.offset,
            size: x.size,
            generation: x.generation + 1,
        };
        assert_eq!(
            a.free(never_live).unwrap_err(),
            AllocError::InvalidAllocation
        );

        // 3) 越界（offset+size 超过块大小）。
        let out_of_bounds = Allocation {
            block: x.block,
            offset: 900,
            size: 200,
            generation: 1,
        };
        assert_eq!(
            a.free(out_of_bounds).unwrap_err(),
            AllocError::InvalidAllocation
        );

        // 4) 块号不存在。
        let no_block = Allocation {
            block: 99,
            offset: 0,
            size: 16,
            generation: 1,
        };
        assert_eq!(a.free(no_block).unwrap_err(), AllocError::InvalidAllocation);

        // 拒绝后空闲区间数与只成功释放一次时完全一致，没有重复插入。
        assert_eq!(a.free_region_count(), regions_after_one_free);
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
        let mut a = Allocator::with_config(1024, 4);
        let real = alloc(&mut a, 256, 4);

        let regions_before = a.free_region_count();
        let live_before = a.stats().live;
        let pending_before = a.stats().pending;
        let reserved_before = a.stats().reserved;

        let zero_size = Allocation {
            size: 0,
            ..real
        };
        assert_eq!(
            a.free(zero_size).unwrap_err(),
            AllocError::InvalidAllocation
        );

        // 拒绝是纯只读的：空闲段数、live/pending（以及 reserved）都不应变化。
        assert_eq!(a.free_region_count(), regions_before);
        assert_eq!(a.stats().live, live_before);
        assert_eq!(a.stats().pending, pending_before);
        assert_eq!(a.stats().reserved, reserved_before);
        assert_ledger_matches_slots(&a);
    }

    // deepseek发现问题-20161215：问题 23（free/live/pending 恒等式在一条时间线的多个状态都成立）
    // 理由：旧实现只在单一状态被钉一次账本；这里沿「空 → 单块占用 → 两块占用 → 有 pending →
    // 全部归还」走完整条时间线，每个状态都核对 ledger_error 为 None 且
    // free()+live+pending==reserved，防止某条状态分支（尤其延迟队列与块回收）破坏口径。
    #[test]
    fn free_identity_holds_across_states() {
        let mut a = Allocator::with_config(1024, 4);
        a.set_retire_frames(2);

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
        a.advance_frame(&mut released);
        a.advance_frame(&mut released);
        assert_eq!(a.stats().pending, 0);
        assert_eq!(a.stats().live, 0);
        assert_eq!(a.stats().reserved, 0);
        assert_eq!(a.free_region_count(), 0);
        assert_ledger_and_free_identity(&a);
    }

    /// 校验三量账本与 Option 槽位自洽：reserved=存活块大小之和、live=各块 live 记录之和、
    /// pending=延迟条目字节之和、blocks=Some 槽数、free_region_count=各块空闲段之和，
    /// 以及 live+pending<=reserved。唯一实现是 [`Allocator::ledger_error`]（debug 构建），
    /// 这里只负责把第一处不一致转成 panic，不再保留第二份遍历。
    fn assert_ledger_matches_slots(a: &Allocator) {
        #[cfg(debug_assertions)]
        if let Some(err) = a.ledger_error() {
            panic!("三量账本与槽位不一致: {err}");
        }
    }

    /// 遍历式状态用例的统一断言：debug 下账本逐项自洽，且
    /// `free() + live + pending == reserved` 恒等式在任意状态都成立。
    fn assert_ledger_and_free_identity(a: &Allocator) {
        #[cfg(debug_assertions)]
        {
            let err = a.ledger_error();
            assert!(
                err.is_none(),
                "三量账本与槽位不一致: {}",
                err.unwrap_or("")
            );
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
            block_size: reserved,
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
            t.note_alloc_failure();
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
}