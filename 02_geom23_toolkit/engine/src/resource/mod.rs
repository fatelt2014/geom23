// USD 符合性待核：未过契约 §21 三闸
//! 是什么：资源表：句柄、四态、延迟回收的唯一落点；外加运行时的三层配套（表 / 账本 / 读数）。
//! 参数和返回：`Resources` 登记、取用、标记删除与帧末回收；
//!   `runtime::RuntimeTable` 带账本与从属级联；`ledger::Ledger` 四数对账；`readout::Readout` 一行读数。
//! 一般用法：有创建与销毁的对象都登记在这里；要「四数可对账 + 从属随 owner 一起退」就用 `RuntimeTable`。
//! 用在案例：全部案例（早期案例 的渲染目标与帧内临时对象、面板底部那行账本读数）
//! 核心思想：**三份实现合一**——表（谁还在）、账（进出多少）、读数（怎么写给人看）本来是一条链，
//!   以前分在案例里，换个案例就得整体复制一遍，于是「四个数对不上」永远只能在案例里查。

pub mod ledger;
pub mod readout;
pub mod runtime;

use geom23_core::id::generational::SlotMap;
use geom23_core::id::handle::Handle;

/// 生命周期四态。
///
/// `Freed` 不在这里：条目从表中移除即 Freed，旧句柄靠代际号失效。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleState {
    /// 已分配，尚未提交过绘制：可写数据、可丢弃。
    Created,
    /// 已提交过，CPU/GPU 可能在用：只读或按帧更新。
    Live,
    /// 已请求释放，可能还有 in-flight 帧在用：不可再提交绘制，可查询，等待回收。
    Retiring,
}

/// `remove` / `commit` 失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveError {
    /// 句柄无效：代际不匹配、槽位已 Freed，或句柄是 `INVALID`。
    InvalidHandle,
    /// 条目已处于 `Retiring`：第二次 `remove` 不二次归还；`Retiring` 也不能再提交绘制。
    AlreadyRetiring,
}

impl core::fmt::Display for RemoveError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidHandle => f.write_str("资源句柄无效（代际不匹配或已 Freed）"),
            Self::AlreadyRetiring => f.write_str("条目已 Retiring：不可二次归还，不可回退到 Live"),
        }
    }
}

/// 归还出口抽象：`Resources` 把「退场条目还给谁」委托给它，不直接认识分配器。
///
/// 实现侧约定：
///
/// - `retire` 只登记，不立即归还；`token` 由资源表分配（句柄的 `u64` 位模式），
///   flush 时原样带回，资源表据此回查槽位。
/// - `flush` 是**帧末**调用：只归还到期的一批，把 token 追加进调用方给的 `out`。
///   用出参而**不返回 `Vec`**，是为了让调用方复用同一块缓冲——`end_frame` 在每帧
///   都跑，返回新 `Vec` 就是每帧一次分配。
/// - `flush_all` 是显式淘汰（关卡切换 / 退出 / `trim_gpu`）：不等延迟帧，归还全部。
/// - `pending` 是当前待归还条目数，只用于诊断与测试，不参与生命周期判断。
pub trait RetireSink {
    /// 登记一条待归还条目。
    fn retire(&mut self, token: u64);
    /// 帧末归还到期条目，把 token 追加进 `out`（调用方复用缓冲，本方法不分配）。
    fn flush(&mut self, out: &mut Vec<u64>);
    /// 强制归还全部待归还条目，把 token 追加进 `out`。
    fn flush_all(&mut self, out: &mut Vec<u64>);
    /// 当前待归还条目数。
    fn pending(&self) -> usize;
}

/// 未开 `gpu` feature 时的默认出口：登记即记账，flush 全部立即归还。
#[derive(Debug, Default)]
pub struct ImmediateSink {
    pending: Vec<u64>,
}

impl RetireSink for ImmediateSink {
    fn retire(&mut self, token: u64) {
        self.pending.push(token);
    }

    fn flush(&mut self, out: &mut Vec<u64>) {
        // drain 不分配，`self.pending` 的容量保留给下一帧。
        out.extend(self.pending.drain(..));
    }

    fn flush_all(&mut self, out: &mut Vec<u64>) {
        out.extend(self.pending.drain(..));
    }

    fn pending(&self) -> usize {
        self.pending.len()
    }
}

// deepseek发现问题-20161215：问题 23（AllocatorSink 改为 token↔Allocation 绑定，按真实到期弹 token）
// 理由：旧实现用 advance_frame 前后 pending_count 的差值当「到期条数」，再从自己的 FIFO 队列
// 按条数弹 token；token 没有和具体这次分配绑定，帧序错乱或多条在不同帧到期时会弹错。
// 现在：资源创建拿到 Allocation 后用 bind 建立 token↔Allocation 的 1:1 绑定；retire 时
// 调 allocator.free 进延迟队列；flush 只弹出分配器本帧真正归还（代际匹配）的 token。
// 尚未绑定 Allocation 的 token（CPU 资源，或 gpu::device/buffer 未接线的过渡期）按
// 「无 GPU 延迟」处理，下一次 flush 即到期，不伪造延迟。
/// 一条已 retire、等待分配器到期的 token。
#[cfg(feature = "gpu")]
struct PendingToken {
    token: u64,
    /// 与本次释放绑定的分配句柄；`None` 表示没有 GPU 延迟队列要等
    /// （CPU 资源、分配器 `retire_frames=0` 已立即归还，或 free 被分配器拒绝）。
    alloc: Option<geom23_gpu::allocator::Allocation>,
}

/// `gpu` feature 开启时的出口：包装现成的 `gpu::allocator::Allocator`，
/// 帧推进与全量归还都转发给它，不在本模块另写延迟队列。
///
/// token 与 `Allocation` 的一一绑定通过 [`AllocatorSink::bind`] 在资源创建时建立；
/// `retire` 时据此调用分配器释放，`flush` 按分配器返回的到期句柄精确弹出 token。
///
/// 装配现状（问题 23 如实说明）：当前 `gpu::device` / `buffer` 尚未落地，资源表项目前不携带
/// `Allocation`，`Resources::remove` 只会走到无绑定的 `retire(token)` 分支；因此默认装配仍是
/// [`ImmediateSink`]（见 [`Resources::new`]），本 sink 暂无生产装配点。`bind` 与到期匹配的
/// 正确性由单测覆盖，待 GPU 缓冲层接线后即可在创建资源时调用 `bind`。
#[cfg(feature = "gpu")]
pub struct AllocatorSink<'a> {
    alloc: &'a mut geom23_gpu::allocator::Allocator,
    /// 已建立 token↔Allocation 绑定、尚未 retire 的条目（资源存活期）。
    bound: Vec<(u64, geom23_gpu::allocator::Allocation)>,
    /// 已 retire、等待分配器到期的 token。
    pending: Vec<PendingToken>,
    /// `advance_frame`/`flush_pending` 的到期句柄复用缓冲，避免每帧分配。
    released: Vec<geom23_gpu::allocator::Allocation>,
}

#[cfg(feature = "gpu")]
impl<'a> AllocatorSink<'a> {
    /// 包装一个已配置好的分配器。延迟帧数由装配点在 `Allocator::set_retire_frames`
    /// 上设定（口径见模块文档：默认取 `gpu::sync::MAX_FRAMES_IN_FLIGHT`）。
    pub fn new(alloc: &'a mut geom23_gpu::allocator::Allocator) -> Self {
        Self {
            alloc,
            bound: Vec::new(),
            pending: Vec::new(),
            released: Vec::new(),
        }
    }

    /// 访问底层分配器：缓冲层后续在这里 `alloc` / `free`。
    pub fn allocator(&mut self) -> &mut geom23_gpu::allocator::Allocator {
        self.alloc
    }

    // deepseek发现问题-20161215：问题 23（token 与 Allocation 1:1 绑定）
    // 理由：token 是资源表句柄的位模式，Allocation 是本次 GPU 分配的句柄（含代际）；
    // 二者在资源创建时绑定，retire 时才能把「这一条 token」交给正确的延迟释放，
    // 而不是按 FIFO 条数猜。同一 token 只应 bind 一次（对应一次资源创建）。
    /// 建立 `token` 与本次 GPU 分配 `alloc` 的 1:1 绑定。
    ///
    /// 应在资源创建、拿到 [`geom23_gpu::allocator::Allocation`] 后调用；`retire` 时据此
    /// 调用分配器释放。未绑定的 token 按无 GPU 延迟处理。
    pub fn bind(&mut self, token: u64, alloc: geom23_gpu::allocator::Allocation) {
        self.bound.push((token, alloc));
    }

    // deepseek发现问题-20161215：问题 23（只弹出本帧真正到期的 token）
    // 理由：旧实现按 pending_count 前后差弹 FIFO；这里用分配器返回的到期句柄集合做身份匹配，
    // 未到期（含不同帧释放、顺序错乱）的 token 保留在队列里。`alloc=None` 的条目没有
    // 延迟队列要等，直接到期。
    fn drain_due(&mut self, out: &mut Vec<u64>) {
        let entries = core::mem::take(&mut self.pending);
        let mut still_waiting = Vec::with_capacity(entries.len());
        for entry in entries {
            let due = match &entry.alloc {
                // 无 GPU 延迟（CPU 资源 / 立即归还 / free 被拒）：下一次 flush 即到期。
                None => true,
                Some(alloc) => self.released.iter().any(|released| released == alloc),
            };
            if due {
                out.push(entry.token);
            } else {
                still_waiting.push(entry);
            }
        }
        self.pending = still_waiting;
    }
}

#[cfg(feature = "gpu")]
impl RetireSink for AllocatorSink<'_> {
    // deepseek发现问题-20161215：问题 23（retire 消费绑定并调用 allocator.free）
    // 理由：旧 retire 只把 token 入队、从不调用 free，延迟队列与资源表是两套互不相干的计数；
    // 现在 retire 时取出绑定的 Allocation 并请求释放，按分配器结果决定是否进入延迟等待。
    fn retire(&mut self, token: u64) {
        // 取出该 token 的绑定（1:1，retire 一次后即移除）。
        let bound_alloc = self
            .bound
            .iter()
            .position(|(t, _)| *t == token)
            .map(|pos| self.bound.remove(pos).1);

        let entry = match bound_alloc {
            Some(alloc) => {
                // 延迟帧数为 0（立即归还）或 free 被分配器拒绝时，都没有「等帧到期」的句柄，
                // 用 None 标记，避免 token 永远等不到一个不会到来的到期事件。
                let deferred =
                    self.alloc.retire_frames() > 0 && self.alloc.free(alloc).is_ok();
                PendingToken {
                    token,
                    alloc: if deferred { Some(alloc) } else { None },
                }
            }
            // 未绑定 Allocation：CPU 资源或 GPU 缓冲层尚未接线，无延迟可等。
            None => PendingToken {
                token,
                alloc: None,
            },
        };
        self.pending.push(entry);
    }

    fn flush(&mut self, out: &mut Vec<u64>) {
        // deepseek发现问题-20161215：问题 23（按到期句柄匹配 token，不再按条数弹 FIFO）
        // 层：sdk
        // 函数：geom23_gpu::allocator::Allocator::advance_frame(&mut self, &mut Vec<Allocation>)
        // 参数：到期句柄写入调用方复用的 `released`；内部按帧号与 retire_frames 判断到期批。
        // 返回：无；到期区间在分配器账本内归还，`released` 列出本次真正归还的句柄。
        // 用法：每帧末调用一次（`Resources::end_frame` 路径），不在绘制中途调。
        // 来源：01_geom23_sdk/gpu/src/allocator.rs
        self.alloc.advance_frame(&mut self.released);

        // 按到期句柄身份匹配 token；未到期的保留，不按条数/FIFO 弹。
        self.drain_due(out);
    }

    fn flush_all(&mut self, out: &mut Vec<u64>) {
        // deepseek发现问题-20161215：问题 23（强制归还后按句柄匹配弹出，保留未到期语义一致）
        // 层：sdk
        // 函数：geom23_gpu::allocator::Allocator::flush_pending(&mut self, &mut Vec<Allocation>)
        // 参数：不等延迟帧，把所有延迟释放区间立即归还，到期句柄写入 `released`。
        // 返回：无；`pending_count()` 归零。
        // 用法：关卡切换 / 设备重建 / 退出 / 显式淘汰（`trim_gpu`）路径。
        // 来源：01_geom23_sdk/gpu/src/allocator.rs
        self.alloc.flush_pending(&mut self.released);
        self.drain_due(out);
    }

    fn pending(&self) -> usize {
        self.pending.len()
    }
}

struct Entry<T> {
    value: T,
    state: LifecycleState,
}

/// 资源表：单类型、代际句柄、四态、帧末延迟回收。
///
/// 句柄不携带生命周期参数、不借用资源表；`Handle` 与本表成对出现，不跨表误用
/// （与 `core::id` 既有约定一致）。
pub struct Resources<T, S: RetireSink = ImmediateSink> {
    // 层：sdk
    // 函数：geom23_core::id::generational::SlotMap<Entry<T>>
    // 参数：槽位 = 条目值 + 生命周期态；空闲链复用时代际自增，旧句柄失效。
    // 返回：`insert -> Handle<T>` / `get -> Option<&T>` / `remove -> Option<T>`。
    // 用法：句柄分配与代际防 ABA 全部交给它；本表只在槽位外补一层状态机。
    // 来源：01_geom23_sdk/core/src/id/generational.rs
    slots: SlotMap<Entry<T>>,
    sink: S,
    /// 帧末 flush 的 token 缓冲：**复用**，不每帧新建。
    scratch: Vec<u64>,
}

impl<T> Default for Resources<T, ImmediateSink> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Resources<T, ImmediateSink> {
    /// 新建一张表，出口为 [`ImmediateSink`]（未开 `gpu` 的默认路径）。
    pub fn new() -> Self {
        Self {
            slots: SlotMap::new(),
            sink: ImmediateSink::default(),
            scratch: Vec::new(),
        }
    }
}

impl<T, S: RetireSink> Resources<T, S> {
    /// 用给定出口建表：测试注入记录型 sink，`gpu` 装配点注入 [`AllocatorSink`]。
    pub fn with_sink(sink: S) -> Self {
        Self {
            slots: SlotMap::new(),
            sink,
            scratch: Vec::new(),
        }
    }

    /// 登记一个新资源，句柄态为 [`LifecycleState::Created`]。
    pub fn insert(&mut self, value: T) -> Handle<T> {
        let inner = self.slots.insert(Entry {
            value,
            state: LifecycleState::Created,
        });
        Handle::new(inner.index(), inner.generation())
    }

    /// 把条目从 `Created` 推进到 `Live`（已提交过绘制）。
    ///
    /// `Live` 重复提交是幂等的；`Retiring` 不许回退到 `Live`，
    /// 返回 [`RemoveError::AlreadyRetiring`]。
    pub fn commit(&mut self, handle: Handle<T>) -> Result<(), RemoveError> {
        let inner = Self::to_inner(handle);
        let entry = self.slots.get_mut(inner).ok_or(RemoveError::InvalidHandle)?;
        match entry.state {
            LifecycleState::Created => {
                entry.state = LifecycleState::Live;
                Ok(())
            }
            LifecycleState::Live => Ok(()),
            LifecycleState::Retiring => Err(RemoveError::AlreadyRetiring),
        }
    }

    /// 只读查询：`Created` / `Live` / `Retiring` 都可取（`Retiring` 本帧仍可查）；
    /// Freed 或代际不匹配返回 `None`，不 panic。
    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        self.slots
            .get(Self::to_inner(handle))
            .map(|entry| &entry.value)
    }

    /// 可写查询：`Retiring` 一律返回 `None`（退场条目不可再改、不可再提交绘制）；
    /// Freed 或代际不匹配同样返回 `None`。
    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T> {
        match self.slots.get_mut(Self::to_inner(handle)) {
            Some(entry) if entry.state != LifecycleState::Retiring => Some(&mut entry.value),
            _ => None,
        }
    }

    /// 读取条目当前生命周期态；Freed / 失效句柄返回 `None`。
    pub fn state(&self, handle: Handle<T>) -> Option<LifecycleState> {
        self.slots
            .get(Self::to_inner(handle))
            .map(|entry| entry.state)
    }

    /// 请求退场：条目推进到 `Retiring`，登记到出口等待回收。
    ///
    /// 语义：
    ///
    /// 1. 删除只标记：本帧内句柄仍可 [`get`](Self::get)（只读），但不可再提交绘制；
    /// 2. 不立即归还：值留在表里直到帧末 flush，GPU 侧由出口按延迟帧数归还；
    /// 3. 同一句柄第二次 `remove` 返回 [`RemoveError::AlreadyRetiring`]，不二次归还；
    /// 4. 失效句柄返回 [`RemoveError::InvalidHandle`]，不误删别人的槽。
    pub fn remove(&mut self, handle: Handle<T>) -> Result<(), RemoveError> {
        let inner = Self::to_inner(handle);
        let entry = self.slots.get_mut(inner).ok_or(RemoveError::InvalidHandle)?;
        match entry.state {
            LifecycleState::Retiring => Err(RemoveError::AlreadyRetiring),
            LifecycleState::Created | LifecycleState::Live => {
                entry.state = LifecycleState::Retiring;
                self.sink.retire(handle.to_bits());
                Ok(())
            }
        }
    }

    /// 帧末一次 flush：归还出口判定为到期的一批条目，
    /// 槽位移除即 Freed，旧句柄代际失效。返回本帧 Freed 的条目数。
    ///
    /// 调用时机：提交之后、`end_frame` 附近；绘制中途不许调。
    pub fn end_frame(&mut self) -> usize {
        // 复用 scratch：take 只搬指针（不分配），用完放回。
        let mut scratch = core::mem::take(&mut self.scratch);
        scratch.clear();
        self.sink.flush(&mut scratch);
        let freed = self.free_tokens(&scratch);
        self.scratch = scratch;
        freed
    }

    /// 显式淘汰一批已 `Retiring` 的条目（不等延迟帧）。
    ///
    /// 对应骨架里的 `trim_gpu(target_bytes)`：现签名去掉了 `target_bytes` 预算——
    /// 条目占用字节数由分配器账本（`gpu::allocator::stats`）记账，本表不按字节预算
    /// 裁剪，只按「已 Retiring」整批归还。返回 Freed 的条目数。
    pub fn trim_gpu(&mut self) -> usize {
        let mut scratch = core::mem::take(&mut self.scratch);
        scratch.clear();
        self.sink.flush_all(&mut scratch);
        let freed = self.free_tokens(&scratch);
        self.scratch = scratch;
        freed
    }

    /// 帧末 flush 缓冲的当前容量。稳态下**不应随帧增长**（诊断口）。
    pub fn scratch_capacity(&self) -> usize {
        self.scratch.capacity()
    }

    /// 当前待归还（Retiring）条目数。
    pub fn pending(&self) -> usize {
        self.sink.pending()
    }

    /// 表内条目数（含 `Retiring`、尚未 Freed 的条目）。
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// 表是否为空。
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// 对外句柄 → 槽位内句柄：标记类型不同，index / generation 原样搬运。
    fn to_inner(handle: Handle<T>) -> Handle<Entry<T>> {
        Handle::new(handle.index(), handle.generation())
    }

    /// 取出到期 token 对应的槽位并 Freed；返回实际移除的条数。
    fn free_tokens(&mut self, tokens: &[u64]) -> usize {
        let mut freed = 0;
        for token in tokens {
            let handle = Handle::<Entry<T>>::from_bits(*token);
            if self.slots.remove(handle).is_some() {
                freed += 1;
            }
        }
        freed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// 测试用记录型出口：可配延迟帧数，记录 flush 次数与待归还条目。
    #[derive(Debug, Default)]
    struct RecordingSink {
        /// (token, 登记时帧号)
        queue: Vec<(u64, u64)>,
        frame: u64,
        delay: u64,
        flush_calls: usize,
    }

    impl RecordingSink {
        fn with_delay(delay: u64) -> Self {
            Self {
                delay,
                ..Default::default()
            }
        }

        fn advance(&mut self) {
            self.frame += 1;
        }

        fn drain(&mut self, all: bool) -> Vec<u64> {
            let mut due = Vec::new();
            let mut rest = Vec::new();
            for (token, registered) in self.queue.drain(..) {
                if all || self.frame.saturating_sub(registered) >= self.delay {
                    due.push(token);
                } else {
                    rest.push((token, registered));
                }
            }
            self.queue = rest;
            due
        }
    }

    impl RetireSink for RecordingSink {
        fn retire(&mut self, token: u64) {
            self.queue.push((token, self.frame));
        }

        fn flush(&mut self, out: &mut Vec<u64>) {
            self.flush_calls += 1;
            out.extend(self.drain(false));
        }

        fn flush_all(&mut self, out: &mut Vec<u64>) {
            out.extend(self.drain(true));
        }

        fn pending(&self) -> usize {
            self.queue.len()
        }
    }

    /// 带 Drop 计数的测试值：用来验证「remove 不立即 free」。
    struct DropCounter {
        drops: Rc<Cell<usize>>,
    }

    impl DropCounter {
        fn new(drops: &Rc<Cell<usize>>) -> Self {
            Self {
                drops: Rc::clone(drops),
            }
        }
    }

    impl Drop for DropCounter {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }

    // §3.1 状态前进：Created -> Live -> Retiring，且 Retiring 不能回退 Live。
    #[test]
    fn state_moves_forward_and_never_back_to_live() {
        let mut res: Resources<u32, RecordingSink> = Resources::with_sink(RecordingSink::default());
        let h = res.insert(1);

        assert_eq!(res.state(h), Some(LifecycleState::Created));
        res.commit(h).expect("Created -> Live");
        assert_eq!(res.state(h), Some(LifecycleState::Live));

        res.remove(h).expect("Live -> Retiring");
        assert_eq!(res.state(h), Some(LifecycleState::Retiring));

        // Retiring 不许回退到 Live。
        assert_eq!(res.commit(h), Err(RemoveError::AlreadyRetiring));
        assert_eq!(res.state(h), Some(LifecycleState::Retiring));
    }

    // §3.2 失效句柄两种访问都返回 None：get 与 get_mut 都不 panic、不读到复用块。
    #[test]
    fn invalid_handle_reads_return_none_on_both_accessors() {
        let mut res: Resources<u32, RecordingSink> = Resources::with_sink(RecordingSink::default());
        let h = res.insert(7);
        res.remove(h).unwrap();
        res.end_frame();

        // Freed：两种访问都 None。
        assert_eq!(res.get(h), None);
        assert_eq!(res.get_mut(h), None);

        // 伪造代际号：不能读到刚复用的槽。
        let other = res.insert(9);
        let forged = Handle::<u32>::new(other.index(), other.generation() + 1);
        assert_eq!(res.get(forged), None);
        assert_eq!(res.get_mut(forged), None);
        assert_eq!(res.get(other), Some(&9));

        // INVALID 句柄同样安全。
        let invalid: Handle<u32> = Handle::INVALID;
        assert_eq!(res.get(invalid), None);
        assert_eq!(res.get_mut(invalid), None);
    }

    // §3.3 remove 不立即 free：值本帧仍在，Drop 不发生；帧末 flush 才 Freed。
    #[test]
    fn remove_does_not_free_immediately() {
        let drops = Rc::new(Cell::new(0));
        let mut res: Resources<DropCounter, RecordingSink> =
            Resources::with_sink(RecordingSink::with_delay(2));
        let h = res.insert(DropCounter::new(&drops));

        res.remove(h).expect("mark retiring");
        // 本帧仍可只读查询，但不能再写。
        assert!(res.get(h).is_some());
        assert!(res.get_mut(h).is_none());
        assert_eq!(drops.get(), 0, "remove 不得立即 drop 值");
        assert_eq!(res.pending(), 1);

        // 延迟未到：flush 不 Freed。
        res.end_frame();
        assert_eq!(drops.get(), 0);
        assert!(res.get(h).is_some());

        // 延迟帧到期：帧末 flush Freed，值 drop。
        res.sink.advance();
        res.sink.advance();
        res.end_frame();
        assert_eq!(drops.get(), 1);
        assert!(res.get(h).is_none());
        assert_eq!(res.pending(), 0);
    }

    // §3.4.1 删除只标记：本帧句柄仍可查（只读），但不可再提交绘制。
    #[test]
    fn retired_entry_stays_readable_this_frame_but_not_committable() {
        let mut res: Resources<u32, RecordingSink> = Resources::with_sink(RecordingSink::default());
        let h = res.insert(3);
        res.commit(h).unwrap();
        res.remove(h).unwrap();

        assert_eq!(res.get(h), Some(&3));
        assert_eq!(res.get_mut(h), None);
        assert_eq!(res.commit(h), Err(RemoveError::AlreadyRetiring));
    }

    // §3.4.2 一帧只 flush 一次：end_frame 是唯一 flush 入口；连续调用不会重复归还。
    #[test]
    fn flush_happens_once_per_end_frame() {
        let mut res: Resources<u32, RecordingSink> = Resources::with_sink(RecordingSink::default());
        let h = res.insert(1);
        res.remove(h).unwrap();

        assert_eq!(res.sink.flush_calls, 0);
        let freed = res.end_frame();
        assert_eq!(freed, 1);
        assert_eq!(res.sink.flush_calls, 1);

        // 第二次 end_frame 没有到期条目，也不再产生二次归还。
        let freed2 = res.end_frame();
        assert_eq!(freed2, 0);
        assert_eq!(res.sink.flush_calls, 2);
        assert_eq!(res.pending(), 0);
    }

    // §3.4.3 同帧删了又建：新条目拿到新代际号，不复用同一块；旧句柄 flush 后失效。
    #[test]
    fn remove_then_insert_same_frame_gets_new_generation() {
        let mut res: Resources<u32, RecordingSink> = Resources::with_sink(RecordingSink::default());
        let old = res.insert(11);
        res.remove(old).unwrap();

        // 同帧新建：槽位还被 Retiring 占用，不会复用旧槽；句柄必然不同。
        let new = res.insert(22);
        assert_ne!(old, new);
        assert_eq!(res.get(old), Some(&11));
        assert_eq!(res.get(new), Some(&22));

        res.end_frame();
        // 旧句柄 Freed；新条目活着。
        assert_eq!(res.get(old), None);
        assert_eq!(res.get(new), Some(&22));
    }

    // §3.4.4 一帧内多次 remove 同一句柄：第二次返回已失效，不二次归还。
    #[test]
    fn double_remove_returns_already_retiring_and_retires_once() {
        let mut res: Resources<u32, RecordingSink> = Resources::with_sink(RecordingSink::default());
        let h = res.insert(5);

        assert_eq!(res.remove(h), Ok(()));
        assert_eq!(res.remove(h), Err(RemoveError::AlreadyRetiring));
        assert_eq!(res.remove(h), Err(RemoveError::AlreadyRetiring));
        assert_eq!(res.sink.queue.len(), 1, "只登记一次退场");

        res.end_frame();
        assert_eq!(res.get(h), None);
        assert_eq!(res.pending(), 0);
    }

    // trim_gpu：显式淘汰不等延迟帧，整批 Freed。
    #[test]
    fn trim_gpu_drains_all_retiring_entries() {
        let mut res: Resources<u32, RecordingSink> = Resources::with_sink(RecordingSink::with_delay(10));
        let a = res.insert(1);
        let b = res.insert(2);
        res.remove(a).unwrap();
        res.remove(b).unwrap();

        // 延迟远未到：end_frame 不 Freed。
        res.end_frame();
        assert_eq!(res.get(a), Some(&1));
        assert_eq!(res.get(b), Some(&2));

        let freed = res.trim_gpu();
        assert_eq!(freed, 2);
        assert_eq!(res.get(a), None);
        assert_eq!(res.get(b), None);
        assert_eq!(res.pending(), 0);
    }

    // 出口为 ImmediateSink 时：new() 可用，flush 立即归还。
    #[test]
    fn immediate_sink_returns_on_flush() {
        let mut res: Resources<u32> = Resources::new();
        let h = res.insert(42);
        res.remove(h).unwrap();
        assert_eq!(res.pending(), 1);
        assert_eq!(res.end_frame(), 1);
        assert_eq!(res.get(h), None);
        assert!(res.is_empty());
    }

    // 稳态帧末 flush 不得每帧重新分配——scratch 容量在帧间保持，
    // sink 侧同样是 drain（不分配）。
    #[test]
    fn end_frame_reuses_scratch_capacity() {
        let mut res: Resources<u32> = Resources::new();
        let mut stable: Option<usize> = None;
        for frame in 0..50u32 {
            let h = res.insert(frame);
            res.commit(h).unwrap();
            res.remove(h).unwrap();
            res.end_frame();

            let cap = res.scratch_capacity();
            match stable {
                None => stable = Some(cap),
                Some(prev) => assert_eq!(cap, prev, "稳态 flush 不应增长缓冲容量（frame {frame}）"),
            }
        }
        assert_eq!(res.pending(), 0);
        assert!(res.is_empty());
    }

    // deepseek发现问题-20161215：问题 23（token 与 Allocation 绑定：只弹真正到期的几条，顺序错乱不误弹）
    // 理由：旧实现按 pending_count 前后差 + FIFO 弹 token；当多条分配在不同帧到期、
    // 或到期批在分配器内被 swap_remove 打乱顺序时，会把未到期的 token 误弹、到期的漏掉。
    // 这里让 a1/a3 先释放、a2 晚一帧释放，断言第二帧只弹 101/103 而不是 FIFO 的 101/102。
    #[cfg(feature = "gpu")]
    #[test]
    fn allocator_sink_pops_only_matured_tokens_out_of_order() {
        use geom23_gpu::allocator::{AllocDesc, Allocator, MemoryUsage};

        let mut alloc = Allocator::with_config(1024, 8);
        alloc.set_retire_frames(2);
        let a1 = alloc
            .alloc(AllocDesc::new(64, 4, MemoryUsage::GpuOnly))
            .unwrap();
        let a2 = alloc
            .alloc(AllocDesc::new(64, 4, MemoryUsage::GpuOnly))
            .unwrap();
        let a3 = alloc
            .alloc(AllocDesc::new(64, 4, MemoryUsage::GpuOnly))
            .unwrap();
        let mut sink = AllocatorSink::new(&mut alloc);
        sink.bind(101, a1);
        sink.bind(102, a2);
        sink.bind(103, a3);

        // 第 0 帧：a1、a3 先请求释放；a2 下一帧才释放。
        sink.retire(101);
        sink.retire(103);

        let mut out = Vec::new();
        sink.flush(&mut out); // 推进到第 1 帧：2 帧延迟未到。
        assert!(out.is_empty(), "未到期不应弹 token");
        assert_eq!(sink.pending(), 2);

        sink.retire(102); // 第 1 帧释放 a2。

        sink.flush(&mut out); // 推进到第 2 帧：a1/a3 到期，a2 还差一帧。
        assert_eq!(out.len(), 2);
        assert!(out.contains(&101));
        assert!(out.contains(&103));
        assert!(!out.contains(&102), "晚释放的 a2 不能被提前弹出");
        assert_eq!(sink.pending(), 1);

        out.clear();
        sink.flush(&mut out); // 第 3 帧：a2 到期。
        assert_eq!(out, vec![102]);
        assert_eq!(sink.pending(), 0);
    }

    // deepseek发现问题-20161215：问题 23（未绑定 token 与立即归还 token 下一帧即弹）
    // 理由：CPU 资源没有 Allocation；retire_frames=0 时分配器立即归还。这两类都没有
    // 「等帧到期」的句柄，应在第一次 flush 弹出，不能因为没有延迟队列而永久挂起。
    #[cfg(feature = "gpu")]
    #[test]
    fn allocator_sink_unbound_and_immediate_tokens_flush_next_frame() {
        use geom23_gpu::allocator::{AllocDesc, Allocator, MemoryUsage};

        let mut alloc = Allocator::with_config(1024, 8);
        alloc.set_retire_frames(0);
        let a = alloc
            .alloc(AllocDesc::new(64, 4, MemoryUsage::GpuOnly))
            .unwrap();
        let mut sink = AllocatorSink::new(&mut alloc);

        // 未 bind 的 token（CPU 资源 / 缓冲层尚未接线）。
        sink.retire(201);

        // bind 后立即归还的 GPU 分配。
        sink.bind(202, a);
        sink.retire(202);

        let mut out = Vec::new();
        sink.flush(&mut out);
        assert_eq!(out.len(), 2);
        assert!(out.contains(&201));
        assert!(out.contains(&202));
        assert_eq!(sink.pending(), 0);
    }

    // deepseek发现问题-20161215：问题 23（flush_all 强制归还时弹出全部 token）
    #[cfg(feature = "gpu")]
    #[test]
    fn allocator_sink_flush_all_drains_every_token() {
        use geom23_gpu::allocator::{AllocDesc, Allocator, MemoryUsage};

        let mut alloc = Allocator::with_config(1024, 8);
        alloc.set_retire_frames(10);
        let a1 = alloc
            .alloc(AllocDesc::new(64, 4, MemoryUsage::GpuOnly))
            .unwrap();
        let a2 = alloc
            .alloc(AllocDesc::new(128, 4, MemoryUsage::GpuOnly))
            .unwrap();
        let mut sink = AllocatorSink::new(&mut alloc);

        sink.bind(301, a1);
        sink.retire(301);
        sink.bind(302, a2);
        sink.retire(302);
        assert_eq!(sink.pending(), 2);

        let mut out = Vec::new();
        sink.flush_all(&mut out);
        assert_eq!(out.len(), 2);
        assert!(out.contains(&301));
        assert!(out.contains(&302));
        assert_eq!(sink.pending(), 0);
    }

    // deepseek发现问题-20161215：问题 23（free 被拒的失效句柄不把 token 挂死）
    // 理由：二次释放/代际不匹配时 allocator.free 返回 Err，该分配不会进延迟队列；
    // sink 必须把对应 token 按「无延迟」处理，否则 flush 永远等不到它，资源表槽位泄漏。
    #[cfg(feature = "gpu")]
    #[test]
    fn allocator_sink_rejected_free_does_not_hang_token() {
        use geom23_gpu::allocator::{AllocDesc, Allocator, MemoryUsage};

        let mut alloc = Allocator::with_config(1024, 8);
        alloc.set_retire_frames(2);
        let a = alloc
            .alloc(AllocDesc::new(64, 4, MemoryUsage::GpuOnly))
            .unwrap();
        // 先正常释放一次（进入延迟队列），再把同一句柄交给 sink 释放，必然被拒。
        alloc.free(a).unwrap();
        let mut sink = AllocatorSink::new(&mut alloc);
        sink.bind(401, a);
        sink.retire(401);

        let mut out = Vec::new();
        sink.flush(&mut out);
        assert_eq!(out, vec![401], "free 被拒后 token 仍应能在 flush 弹出");
        assert_eq!(sink.pending(), 0);
    }
}