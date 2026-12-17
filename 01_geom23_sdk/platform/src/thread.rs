// USD 符合性待核：未过契约 §21 三闸
//! 是什么：线程、主线程任务投递与并行任务原语。
//! 参数和返回：spawn(f) -> JoinHandle；available_parallelism()；主线程队列的 push 与 run_on_main；
//!   并行原语 `parallel_for` / `parallel_for_mut` / `blocks` / `workers`（见本节末「并行原语」）。
//! 一般用法：后台加载完成后用主线程队列回投，不直接碰 UI 状态；帧内阶段（求值、包围体、
//!   剔除）用 `parallel_for_mut` 按块切开。
//! 用在案例：暂无

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};

/// 投递到主线程的任务。`Send` 是硬要求，`'static` 是因为它可能活过调用者的栈帧。
pub type Job = Box<dyn FnOnce() + Send + 'static>;

/// 生产者/消费者队列：任意线程 `push`，主线程在每帧固定位置 `run_pending` 消费。
///
/// 队列本身可重入：任务里再 `push` 不会死锁（消费时已经把锁放下）。
/// 锁中毒一律当「上一个任务 panic 了」处理并继续——渲染循环不该因为一个
/// 回调崩过就再也拿不到自己的队列。
pub struct TaskQueue {
    jobs: Mutex<VecDeque<Job>>,
    /// 供阻塞式等待用（例如主线程空转时的 `wait_until_work`）。
    signal: Condvar,
}

impl Default for TaskQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskQueue {
    pub fn new() -> Self {
        Self {
            jobs: Mutex::new(VecDeque::new()),
            signal: Condvar::new(),
        }
    }

    /// 进程级主线程队列。所有 crate 共享这一份，不要各自 `new`。
    pub fn main() -> &'static Arc<TaskQueue> {
        static MAIN: OnceLock<Arc<TaskQueue>> = OnceLock::new();
        MAIN.get_or_init(|| Arc::new(TaskQueue::new()))
    }

    /// 投递一个任务。可从任意线程调用。
    pub fn push<F>(&self, job: F)
    where
        F: FnOnce() + Send + 'static,
    {
        self.push_boxed(Box::new(job));
    }

    /// 同上，但接受已经装箱的任务（需要动态构造时用）。
    pub fn push_boxed(&self, job: Job) {
        let mut jobs = self.lock();
        jobs.push_back(job);
        drop(jobs);
        self.signal.notify_one();
    }

    /// 在主线程执行最多 `max` 个任务，返回实际执行数。
    ///
    /// 一定要带上限：把一帧里攒下的几千个任务一次跑完，会直接把帧时间打爆。
    /// 剩下的留到下一帧，调用方看返回值就知道还有没有积压。
    pub fn run_pending(&self, max: usize) -> usize {
        let mut ran = 0;
        while ran < max {
            // 锁只包住「取一个任务」，任务本身在锁外跑：任务可以再 push，也可以很慢。
            let job = {
                let mut jobs = self.lock();
                match jobs.pop_front() {
                    Some(job) => job,
                    None => break,
                }
            };
            job();
            ran += 1;
        }
        ran
    }

    /// 当前积压数。
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 阻塞到队列里至少有一个任务。给「主线程没事干、睡到有活再醒」的场景用；
    /// 有帧循环的应用不要用它——那会卡住绘制。
    pub fn wait_until_work(&self) {
        let mut jobs = self.lock();
        while jobs.is_empty() {
            jobs = self
                .signal
                .wait(jobs)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// 取锁，中毒时沿用内部数据继续。
    fn lock(&self) -> MutexGuard<'_, VecDeque<Job>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// 起一个工作线程并给它起名，名字会出现在调试器与系统工具里。
///
/// # Panics
///
/// 系统起不了线程时 `std::thread::Builder::spawn` 会 `Err`，这里 `expect`——
/// 起不了线程意味着进程已经到了无法继续的地步。
pub fn spawn<F>(name: &str, f: F) -> JoinHandle<()>
where
    F: FnOnce() + Send + 'static,
{
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(f)
        .expect("创建线程失败")
}

/// 可用并行度（至少 1）。
pub fn available_parallelism() -> usize {
    thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn queue() -> TaskQueue {
        // 每个测试用独立队列，避免并行跑时互相消费任务。
        TaskQueue::new()
    }

    #[test]
    fn jobs_run_in_push_order() {
        let q = queue();
        let seen = Arc::new(Mutex::new(Vec::new()));
        for i in 0..5 {
            let seen = seen.clone();
            q.push(move || seen.lock().unwrap().push(i));
        }

        assert_eq!(q.run_pending(10), 5);
        assert_eq!(*seen.lock().unwrap(), [0, 1, 2, 3, 4]);
        assert!(q.is_empty());
    }

    #[test]
    fn run_pending_respects_the_budget_and_keeps_the_rest() {
        let q = queue();
        let ran = Arc::new(AtomicUsize::new(0));
        for _ in 0..5 {
            let ran = ran.clone();
            q.push(move || {
                ran.fetch_add(1, Ordering::Relaxed);
            });
        }

        assert_eq!(q.run_pending(2), 2);
        assert_eq!(q.len(), 3, "没跑完的必须留着，不能被丢弃");
        assert_eq!(ran.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn jobs_can_push_more_jobs_without_deadlock() {
        let q = Arc::new(TaskQueue::new());
        let ran = Arc::new(AtomicUsize::new(0));

        // 自投递：任务里再投一个，第二轮才跑到。锁没在任务执行期间持有，所以不会死锁。
        let qc = q.clone();
        let ran_c = ran.clone();
        q.push(move || {
            ran_c.fetch_add(1, Ordering::Relaxed);
            qc.push(|| {});
        });

        assert_eq!(q.run_pending(1), 1);
        assert_eq!(ran.load(Ordering::Relaxed), 1);
        assert_eq!(q.len(), 1);
        assert_eq!(q.run_pending(1), 1);
    }

    #[test]
    fn push_from_another_thread_is_visible() {
        let q = Arc::new(TaskQueue::new());
        let qc = q.clone();
        let worker = spawn("test-producer", move || {
            qc.push(|| {});
        });
        worker.join().expect("join");
        assert_eq!(q.len(), 1);
    }

    #[test]
    fn parallelism_is_at_least_one() {
        assert!(available_parallelism() >= 1);
    }
}

// ==================== 并行原语 ====================
//
// 这一节是 `04_架构与依赖规则.md` §12.6 的落地：求值图 S1–S6 每段都要能按块切开并行，
// 段与段之间靠 `parallel_*` 返回（即 `thread::scope` 退出）天然形成屏障，不需要额外的
// 显式 Barrier 类型。
//
// 三条刻意的取舍：
//
// 1. **用 `std::thread::scope`，不用 `'static` 任务**。阶段内的并行要借用栈上的数组
//    （求值缓冲、世界矩阵、包围体），`scope` 允许借用，因此零 `unsafe`、零 `Arc`。
// 2. **不做线程池**。阶段级并行的任务数等于块数（个位数到几十），起线程的成本淹没在
//    阶段本身的工作量里；线程池留到「每对象细粒度任务」那一层再上（§12.6 明说第一版
//    只做阶段全量屏障）。
// 3. **不提供 `reduce` / 求和**。§12.7 要求并行归约必须定序，浮点累加不许依赖线程完成
//    顺序；一旦这里给出 `reduce`，迟早有人拿它做不定序求和。归约由调用方按块收集后自己
//    定序合并。

/// 一块任务：`index` 是块序号（从 0 起），`start` / `len` 是 half-open 区间。
///
/// 块之间**互不重叠且并集等于全部下标**，`parallel_*` 的调用方可以据此直接切片。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// 块序号，0 起，按 `start` 升序。
    pub index: usize,
    /// 起始下标（含）。
    pub start: usize,
    /// 元素个数；为 0 时表示空块（只有 `total == 0` 时才会出现）。
    pub len: usize,
}

impl Block {
    /// 本块覆盖的下标区间。
    pub fn range(&self) -> core::ops::Range<usize> {
        self.start..self.start + self.len
    }

    /// 结束下标（不含）。
    pub fn end(&self) -> usize {
        self.start + self.len
    }

    /// 是否空块。
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// 把 `total` 个元素切成最多 `wanted` 块，块大小尽量相等（前 `total % n` 块各多一个）。
///
/// `total == 0` 或 `wanted == 0` 返回空表——调用方据此走「无事可做」的早退，而不是
/// 拿一个空块去 spawn 线程。块数不会超过元素数。
pub fn blocks(total: usize, wanted: usize) -> Vec<Block> {
    if total == 0 || wanted == 0 {
        return Vec::new();
    }
    let n = wanted.min(total);
    let base = total / n;
    let extra = total % n;
    let mut out = Vec::with_capacity(n);
    let mut start = 0usize;
    for index in 0..n {
        // `usize::from(bool)`：多出来的那几个元素分给最前面的块。
        let len = base + usize::from(index < extra);
        out.push(Block { index, start, len });
        start += len;
    }
    out
}

/// 实际使用的线程数：`wanted == 0` 表示「按硬件并行度」，结果永远落在 `1..=hw`。
///
/// 刻意不超过硬件并行度：阶段级并行再往上超订只会互相抢缓存，§12.6 的分界点策略也不
/// 依赖超订。
pub fn workers(wanted: usize) -> usize {
    let hw = available_parallelism().max(1);
    let w = if wanted == 0 { hw } else { wanted };
    w.clamp(1, hw)
}

/// 只读分块并行：`total` 个下标切成块，每块调一次 `f(block)`。
///
/// 闭包可以借用栈上的只读数据（`&`），`scope` 退出即全部完成——**这就是阶段屏障**。
/// 单块时在当前线程直接跑，不 spawn。
///
/// 一般用法：S4 世界包围体（每块读世界矩阵、写自己的包围体）与 S6 视锥剔除（每块读
/// 包围体、写自己的可见位）。
pub fn parallel_for<F>(total: usize, wanted: usize, f: F)
where
    F: Fn(Block) + Sync,
{
    let all = blocks(total, workers(wanted));
    if all.is_empty() {
        return;
    }
    if all.len() == 1 {
        f(all[0]);
        return;
    }
    thread::scope(|scope| {
        for block in all {
            let f = &f;
            scope.spawn(move || f(block));
        }
    });
}

/// 可变分块并行：把 `items` 切成块，每块拿到自己的 `&mut [T]`，调一次 `f(block, slice)`。
///
/// 切片是**按块顺序 `split_at_mut`** 切出来的，所以 `slice` 与 `block.range()` 一一对应，
/// 调用方不需要再算偏移。借用安全由 `scope` 保证，全程无 `unsafe`。
///
/// 一般用法：S1 属性求值（每块写自己的 TRS 区间）、S3 世界合成（按深度分层后，每层一次
/// 调用，层与层之间靠两次调用的先后形成屏障）。
pub fn parallel_for_mut<T, F>(items: &mut [T], wanted: usize, f: F)
where
    T: Send,
    F: Fn(Block, &mut [T]) + Sync,
{
    let all = blocks(items.len(), workers(wanted));
    if all.is_empty() {
        return;
    }
    if all.len() == 1 {
        f(all[0], items);
        return;
    }
    thread::scope(|scope| {
        let mut rest: &mut [T] = items;
        for block in all {
            let (head, tail) = rest.split_at_mut(block.len);
            rest = tail;
            let f = &f;
            scope.spawn(move || f(block, head));
        }
    });
}

/// 带独立输出的分块并行：`input` 只读、`output` 可写，两块切片按块序号一一对应。
///
/// 这是 S1 最常见的形状——通道数组只读、求值结果写进扁平缓冲。两个切片长度必须相等，
/// 不等时按较短的那个切（调用方应当保证相等；这里不 panic，避免一个尺寸错误打爆渲染循环）。
pub fn parallel_zip_mut<I, O, F>(input: &[I], output: &mut [O], wanted: usize, f: F)
where
    I: Sync,
    O: Send,
    F: Fn(Block, &[I], &mut [O]) + Sync,
{
    let total = input.len().min(output.len());
    let all = blocks(total, workers(wanted));
    if all.is_empty() {
        return;
    }
    if all.len() == 1 {
        f(all[0], &input[..total], output);
        return;
    }
    thread::scope(|scope| {
        let mut written: &mut [O] = &mut output[..total];
        for block in all {
            let (out_head, out_tail) = written.split_at_mut(block.len);
            written = out_tail;
            let inp = &input[block.range()];
            let f = &f;
            scope.spawn(move || f(block, inp, out_head));
        }
    });
}

#[cfg(test)]
mod parallel_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    /// 切分必须覆盖全部下标、互不重叠、块数不超上限——后续所有并行都靠这条不变式。
    #[test]
    fn blocks_cover_every_index_exactly_once() {
        for total in [0usize, 1, 2, 7, 100, 1001] {
            for wanted in [0usize, 1, 2, 3, 8, 64] {
                let all = blocks(total, wanted);
                if total == 0 || wanted == 0 {
                    assert!(all.is_empty(), "total={total} wanted={wanted}");
                    continue;
                }
                assert!(all.len() <= total.min(wanted), "块数不能超过元素数与上限");
                let mut next = 0usize;
                for (i, b) in all.iter().enumerate() {
                    assert_eq!(b.index, i);
                    assert_eq!(b.start, next, "块之间不能有空隙也不能重叠");
                    assert!(b.len >= 1);
                    next = b.end();
                }
                assert_eq!(next, total, "最后一块必须收在下标末尾");
            }
        }
    }

    /// 块大小最多差 1，否则负载严重不均（大块拖慢整个阶段）。
    #[test]
    fn blocks_are_balanced_within_one() {
        let all = blocks(1001, 8);
        let min = all.iter().map(|b| b.len).min().unwrap();
        let max = all.iter().map(|b| b.len).max().unwrap();
        assert!(max - min <= 1, "min={min} max={max}");
    }

    /// 并行改写：每块把自己的块序号写满，验证切片与块严格对齐。
    #[test]
    fn parallel_for_mut_writes_the_right_blocks() {
        let mut data = vec![usize::MAX; 1000];
        parallel_for_mut(&mut data, 4, |block, slice| {
            for v in slice {
                *v = block.index;
            }
        });
        for (i, v) in data.iter().enumerate() {
            let expected = blocks(1000, workers(4))
                .into_iter()
                .find(|b| b.range().contains(&i))
                .map(|b| b.index)
                .unwrap();
            assert_eq!(*v, expected, "下标 {i}");
        }
    }

    /// 借用栈上数据（非 `'static`）必须能编过——这是不用线程池、不用 `Arc` 的理由。
    #[test]
    fn parallel_for_mut_can_borrow_local_data() {
        let scale = 3usize; // 局部变量，闭包按 `&` 借用
        let mut data = vec![1usize; 100];
        parallel_for_mut(&mut data, 4, |_, slice| {
            for v in slice {
                *v *= scale;
            }
        });
        assert!(data.iter().all(|v| *v == 3));
    }

    /// 每块只调一次，块数等于实际线程数（不重复、不漏）。
    #[test]
    fn parallel_for_calls_each_block_once() {
        let got = AtomicUsize::new(0);
        let blocks_seen = Mutex::new(Vec::new());
        parallel_for(100, 4, |block| {
            got.fetch_add(1, Ordering::Relaxed);
            blocks_seen.lock().unwrap().push(block.index);
        });
        assert_eq!(got.load(Ordering::Relaxed), blocks(100, workers(4)).len());
        let mut seen = blocks_seen.into_inner().unwrap();
        seen.sort_unstable();
        assert_eq!(seen, (0..seen.len()).collect::<Vec<_>>());
    }

    /// 单块与空输入都不该 spawn：空输入直接返回，单块在当前线程跑。
    #[test]
    fn degenerate_inputs_do_not_spawn() {
        parallel_for(0, 4, |_| panic!("空输入不该回调"));
        let mut empty: [u8; 0] = [];
        parallel_for_mut(&mut empty, 4, |_, _| panic!("空切片不该回调"));

        let here = std::thread::current().id();
        // 只有 1 个元素：块数必然是 1，必须走不 spawn 的那条路。
        let mut one = [0u8; 1];
        parallel_for_mut(&mut one, 4, |_, _| {
            assert_eq!(std::thread::current().id(), here, "单块必须留在当前线程");
        });
    }

    /// 并行度不超过硬件并行度，且至少为 1。
    #[test]
    fn workers_is_clamped() {
        let hw = available_parallelism();
        assert!(workers(0) <= hw);
        assert_eq!(workers(1), 1);
        assert!(workers(usize::MAX) <= hw);
    }

    /// 输入只读 + 输出可写，切片必须按块对齐。
    #[test]
    fn parallel_zip_mut_aligns_input_and_output() {
        let input: Vec<usize> = (0..500).collect();
        let mut output = vec![0usize; 500];
        parallel_zip_mut(&input, &mut output, 4, |_, inp, out| {
            for (o, i) in out.iter_mut().zip(inp) {
                *o = *i * 2;
            }
        });
        assert_eq!(output, (0..500).map(|i| i * 2).collect::<Vec<_>>());
    }
}

// ==================== 持久 worker 池 ====================
//
// [`parallel_for`] 一族走 `std::thread::scope`：每帧每个阶段都新建一批线程，本机实测起一条
// 线程约 0.1 ms（Defender 挂钩子），一帧三四个阶段叠加就是 1 ms 量级的固定开销。持久池把
// 线程留在后台，任务按原子队列取，`join` 屏障退出时全部任务已完成——借用的数据不会越界。
//
// 取舍：
// 1. 池只解决「阶段级并行的线程启动开销」，不做任务窃取调度；块数仍由 [`blocks`] 切。
// 2. 池任务要求闭包 `'static`：跨线程共享的数据走 `Arc`；要借栈上切片的旧路径仍走
//    [`parallel_for_mut`] 的 `thread::scope`。

/// 一条池内任务：块序号 + 闭包。
struct PoolJob {
    block: Block,
    run: Box<dyn FnOnce(Block) + Send + 'static>,
}

struct PoolInner {
    jobs: VecDeque<PoolJob>,
    shutdown: bool,
    /// 等待中的 worker 数（诊断用）。
    waiting: usize,
}

struct Shared {
    inner: Mutex<PoolInner>,
    wake: Condvar,
    /// 未完成任务数：主线程 `join` 据此等屏障。
    pending: AtomicUsize,
}

impl Shared {
    /// 一个任务执行完：递减 `pending` 与唤醒等待者必须在同一把锁内。
    ///
    /// 旧实现先在锁外 `fetch_sub`、再 `notify_one`，主线程可能在「持锁检查
    /// pending>0」与 `Condvar::wait` 之间被最后一个 worker 的递减+notify 穿过：
    /// notify 时主线程尚未 park，信号丢失，主线程永久睡在条件变量上（实测并行编译
    /// 抢 CPU 时 `pool_vs_scope_barrier_overhead` 挂死 27 分钟、累计 CPU 仅 0.1s）。
    /// 把递减与 notify 放进同一临界区、并用 `notify_all` 覆盖主线程与空闲 worker，
    /// 关闭这个丢失唤醒窗口。
    fn complete_one(&self) {
        let _guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        self.pending.fetch_sub(1, Ordering::Relaxed);
        self.wake.notify_all();
    }
}

/// 持久 worker 池：进程级懒启动一次，线程常驻，按块取任务。
pub struct WorkerPool {
    shared: Arc<Shared>,
    handles: Vec<JoinHandle<()>>,
    size: usize,
}

impl WorkerPool {
    /// 进程级池。第一次调用按硬件并行度起线程；之后复用同一批。
    pub fn global() -> &'static WorkerPool {
        static POOL: OnceLock<WorkerPool> = OnceLock::new();
        POOL.get_or_init(|| WorkerPool::new(workers(0)))
    }

    /// 显式建池（测试用；生产路径走 [`WorkerPool::global`]）。
    pub fn new(size: usize) -> Self {
        let size = size.clamp(1, available_parallelism().max(1));
        let shared = Arc::new(Shared {
            inner: Mutex::new(PoolInner {
                jobs: VecDeque::new(),
                shutdown: false,
                waiting: 0,
            }),
            wake: Condvar::new(),
            pending: AtomicUsize::new(0),
        });
        let mut handles = Vec::with_capacity(size);
        for id in 0..size {
            let p = shared.clone();
            handles.push(
                thread::Builder::new()
                    .name(format!("geom23-pool-{id}"))
                    .spawn(move || worker_loop(&p))
                    .expect("创建池线程失败"),
            );
        }
        Self {
            shared,
            handles,
            size,
        }
    }

    /// 池里常驻线程数。
    pub fn size(&self) -> usize {
        self.size
    }

    /// 分块并行屏障：`total` 个下标切成 `wanted` 块，每块调一次 `f(block)`，全部完成才返回。
    ///
    /// 闭包必须 `'static` 且 `Sync`：跨线程共享的数据走 `Arc`（互不重叠的可变切片由调用方
    /// 在闭包内按块切分）。单块 / 空输入在当前线程直接跑，不进队列。
    pub fn scoped<F>(&self, total: usize, wanted: usize, f: F)
    where
        F: Fn(Block) + Sync + Send + 'static,
    {
        let all = blocks(total, workers(wanted));
        if all.is_empty() {
            return;
        }
        if all.len() == 1 {
            f(all[0]);
            return;
        }
        let f = Arc::new(f);
        self.shared.pending.store(all.len(), Ordering::Relaxed);
        {
            let mut guard = self.shared.inner.lock().unwrap_or_else(PoisonError::into_inner);
            for block in all {
                let f = f.clone();
                let run: Box<dyn FnOnce(Block) + Send + 'static> = Box::new(move |b| f(b));
                guard.jobs.push_back(PoolJob { block, run });
            }
            guard.waiting = 0;
            self.shared.wake.notify_all();
        }
        self.drain_main();
    }

    /// 主线程也参与抢任务，抢不到就等 worker 完成；屏障：`pending == 0` 才返回。
    fn drain_main(&self) {
        while self.shared.pending.load(Ordering::Relaxed) > 0 {
            let job = {
                let mut guard = self.shared.inner.lock().unwrap_or_else(PoisonError::into_inner);
                match guard.jobs.pop_front() {
                    Some(job) => Some(job),
                    None => {
                        if self.shared.pending.load(Ordering::Relaxed) == 0 {
                            None
                        } else {
                            // 任务都在 worker 手上：等一声完成通知再看。
                            let mut g = self.shared.wake.wait(guard).unwrap_or_else(PoisonError::into_inner);
                            if g.jobs.is_empty() { None } else { g.jobs.pop_front() }
                        }
                    }
                }
            };
            match job {
                Some(job) => {
                    (job.run)(job.block);
                    self.shared.complete_one();
                }
                None => {
                    // 被叫醒但没拿到任务：可能只是 worker 还在跑，让出一拍再看。
                    thread::yield_now();
                }
            }
        }
    }
}

/// worker 主循环：取任务 → 执行 → 计完成 → 通知主线程。
fn worker_loop(shared: &Arc<Shared>) {
    loop {
        let job = {
            let mut guard = shared.inner.lock().unwrap_or_else(PoisonError::into_inner);
            while guard.jobs.is_empty() && !guard.shutdown {
                guard.waiting += 1;
                guard = shared.wake.wait(guard).unwrap_or_else(PoisonError::into_inner);
                guard.waiting -= 1;
            }
            if guard.shutdown {
                return;
            }
            guard.jobs.pop_front()
        };
        match job {
            Some(job) => {
                (job.run)(job.block);
                shared.complete_one();
            }
            None => thread::yield_now(),
        }
    }
}

impl Drop for WorkerPool {
    fn drop(&mut self) {
        {
            let mut guard = self.shared.inner.lock().unwrap_or_else(PoisonError::into_inner);
            guard.shutdown = true;
        }
        self.shared.wake.notify_all();
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod pool_tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;

    /// 块覆盖与单线程一致：每块写自己的序号，回收后逐下标核对。
    #[test]
    fn pool_writes_the_same_blocks_as_scope() {
        let pool = WorkerPool::new(4);
        let data: Arc<Vec<AtomicUsize>> = Arc::new((0..1000).map(|_| AtomicUsize::new(usize::MAX)).collect());
        let data_c = data.clone();
        pool.scoped(1000, 4, move |block| {
            for i in block.range() {
                data_c[i].store(block.index, Ordering::Relaxed);
            }
        });
        for (i, v) in data.iter().enumerate() {
            let expected = blocks(1000, workers(4))
                .into_iter()
                .find(|b| b.range().contains(&i))
                .map(|b| b.index)
                .unwrap();
            assert_eq!(v.load(Ordering::Relaxed), expected, "下标 {i}");
        }
    }

    /// 每块恰好一次，块数等于切分数。
    #[test]
    fn pool_calls_each_block_once() {
        let pool = WorkerPool::new(4);
        let got = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let got_c = got.clone();
        let seen_c = seen.clone();
        pool.scoped(100, 4, move |block| {
            got_c.fetch_add(1, Ordering::Relaxed);
            seen_c.lock().unwrap().push(block.index);
        });
        assert_eq!(got.load(Ordering::Relaxed), blocks(100, workers(4)).len());
        let mut seen = seen.lock().unwrap().clone();
        seen.sort_unstable();
        assert_eq!(seen, (0..seen.len()).collect::<Vec<_>>());
    }

    /// 空输入与单块不起池队列。
    #[test]
    fn pool_degenerate_inputs_do_not_enqueue() {
        let pool = WorkerPool::new(4);
        pool.scoped(0, 4, |_| panic!("空输入不该回调"));
        let here = std::thread::current().id();
        pool.scoped(1, 4, move |_| assert_eq!(std::thread::current().id(), here, "单块留在当前线程"));
    }

    /// 池 vs `thread::scope` 的屏障开销对比：跑若干轮，打印每轮耗时供台账取数。
    ///
    /// 负载刻意压到很轻（只累加一个数组元素），测的就是线程启动 / 唤醒的固定开销。
    #[test]
    fn pool_vs_scope_barrier_overhead() {
        const ROUNDS: usize = 60;
        const N: usize = 4096;
        let data: Arc<Vec<AtomicUsize>> = Arc::new((0..N).map(|_| AtomicUsize::new(0)).collect());

        // 对照组：每轮 `thread::scope` 新建线程。
        let start = std::time::Instant::now();
        for _ in 0..ROUNDS {
            let d = data.clone();
            parallel_for(N, 8, move |block| {
                for i in block.range() {
                    d[i].fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        let scope_ms = start.elapsed().as_secs_f64() * 1000.0 / ROUNDS as f64;

        let pool = WorkerPool::new(8);
        let start = std::time::Instant::now();
        for _ in 0..ROUNDS {
            let d = data.clone();
            pool.scoped(N, 8, move |block| {
                for i in block.range() {
                    d[i].fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        let pool_ms = start.elapsed().as_secs_f64() * 1000.0 / ROUNDS as f64;

        let diff = scope_ms - pool_ms;
        eprintln!(
            "屏障开销：scope {scope_ms:.3} ms/轮，pool {pool_ms:.3} ms/轮，差 {diff:.3} ms/轮"
        );
        assert_eq!(data[0].load(Ordering::Relaxed), ROUNDS * 2);
    }
}
