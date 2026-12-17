// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GPU 静态信息、显存用量与利用率。
//! 参数和返回：GpuStatic、HeapUsage、GpuSample；trait GpuInfoProvider。
//! 一般用法：与平台层采样对接，取不到就返回 None。
//! 用在案例：3D 案例 性能面板的显存与 GPU 读数

// deepseek发现问题-20161215：问题 23（引入原子量承载分配器 reserved 读数，零第三方依赖）
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use geom23_platform::info::gpu::{GpuSampler, GpuUsage};

/// 不随帧变化的信息。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuStatic {
    /// 适配器名，如 `NVIDIA GeForce RTX 4070`。取不到是空串。
    pub device_name: String,
    /// 驱动版本，Vulkan 格式（`major << 22 | minor << 12 | patch`，10/10/12 位）。
    /// 来源：注册表 `DriverVersion` 串的前三段。**0 = 未知**（AMD 的补丁段超出 10 位时也是 0）。
    pub driver_version: u32,
    /// 驱动版本原串（`32.0.13054.4002`），面板显示用；取不到是空串。
    ///
    /// 和 `driver_version` 并存不是冗余：原串是给人看的（也塞不进 10 位补丁段），
    /// 编码值只用于和 Vulkan 的 `driverVersion` 同口径比较。
    pub driver_version_text: String,
    /// 支持的 Vulkan 版本，编码同 `driver_version`。0 = 未知（要等 `gpu::instance`）。
    pub api_version: u32,
    /// `VkPhysicalDeviceProperties::vendorID`；在 Vulkan 接入前取自注册表 `MatchingDeviceId`。
    /// `0` = 未知。
    pub vendor_id: u32,
    /// `VkPhysicalDeviceProperties::deviceID`；来源同上。`0` = 未知。
    pub device_id: u32,
    /// 是否独立显卡。
    ///
    /// 三态而非 `bool`：`None` = **判不出**。Windows 上除了 Vulkan / DXGI 的适配器枚举，
    /// 没有 API 直接回答这个问题，注册表里只有厂商号和显存大小。按厂商推断的规则见
    /// `platform::win::info::infer_discrete`：NVIDIA 恒独显、Intel 按 `Arc` 分流、
    /// 专用显存 ≥ 4 GiB 判独显，**AMD 核显（如 780M 的 512 MiB carve-out）给 `None`**。
    /// 标成 `false` 会被读成「确定是集显」，比「未知」错得更远。
    pub is_discrete: Option<bool>,
}

/// 一个显存堆的用量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapUsage {
    pub index: u32,
    /// 堆总大小。
    pub size_bytes: u64,
    /// 当前占用（含驱动与其他进程）。
    pub usage_bytes: u64,
    /// 本进程可用预算（`VK_EXT_memory_budget`）。
    pub budget_bytes: u64,
    /// 是否 device-local（显存）。
    pub device_local: bool,
}

impl HeapUsage {
    /// 占用率 `0.0..=1.0`。预算未知（`budget_bytes == 0`）时返回 `None`。
    ///
    /// 优先按**预算**算而不是按堆大小：预算才是「我们还能用多少」，
    /// 堆大小包含其他进程。
    pub fn ratio(&self) -> Option<f32> {
        if self.budget_bytes == 0 {
            None
        } else {
            Some((self.usage_bytes as f64 / self.budget_bytes as f64) as f32)
        }
    }

    /// 是否已经吃紧：`ratio() > threshold`。预算未知一律 `false`（不知道 ≠ 紧张）。
    ///
    /// 判据见本文件文档第 3 条：看 `heapUsage / heapBudget` 超过阈值**持续若干帧**，
    /// 而不是单帧超限就降级——驱动会动态调整预算，单帧抖动很常见。
    pub fn is_pressured(&self, threshold: f32) -> bool {
        self.ratio().is_some_and(|r| r > threshold)
    }
}

/// 一次 GPU 采样。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuSample {
    /// 逐堆明细。Vulkan 未接入时只有一项（device-local，由专用显存合成），上限未知时为空。
    pub heaps: Vec<HeapUsage>,
    /// 专用显存上限，字节。**0 = 未知**。
    pub total_bytes: u64,
    /// 专用显存占用，字节。
    pub used_bytes: u64,
    /// 利用率，`0.0..=1.0`；`None` 表示取不到。
    pub utilization: Option<f32>,
    // deepseek发现问题-20161215：问题 23（allocated_by_us 改 Option，区分「账本未接」与「真的 0」）
    // 理由：旧字段是 u64 且 collect 硬编码 0，engine 只能用 non_zero 把 0 当未知，
    // 于是「没接分配器账本」和「接了但当前 reserved 为 0」无法区分。现在 None=账本未接
    // （未知），Some(bytes)=读到的 reserved 口径字节，Some(0) 是真的一块都没占。
    /// 本项目 allocator 自己统计的用量（`reserved` 口径：各块 size 之和）。
    /// `None` = 分配器账本未接（未知），不是 0；`Some(0)` = 已接且当前已全部归还。
    pub allocated_by_us: Option<u64>,
}

impl GpuSample {
    /// 专用显存占用率 `0.0..=1.0`。`total_bytes == 0`（上限未知）返回 `None`。
    ///
    /// **绝不返回 0 表示「不知道」**：0% 会被读成「显存空着」，与「取不到」是两件事。
    pub fn usage_ratio(&self) -> Option<f32> {
        if self.total_bytes == 0 {
            None
        } else {
            Some((self.used_bytes as f64 / self.total_bytes as f64) as f32)
        }
    }

    /// 本项目自己分配的那部分占上限的比例。上限未知或账本未接时返回 `None`。
    pub fn our_ratio(&self) -> Option<f32> {
        // deepseek发现问题-20161215：问题 23（未知直接传播，不再把 0 当占用率 0）
        let bytes = self.allocated_by_us?;
        if self.total_bytes == 0 {
            None
        } else {
            Some((bytes as f64 / self.total_bytes as f64) as f32)
        }
    }

    /// 最吃紧的那个堆（`None` = 所有堆预算都未知）。
    pub fn tightest_heap(&self) -> Option<&HeapUsage> {
        self.heaps
            .iter()
            .filter(|h| h.budget_bytes > 0)
            .max_by(|a, b| {
                a.ratio()
                    .unwrap_or(0.0)
                    .total_cmp(&b.ratio().unwrap_or(0.0))
            })
    }
}

/// GPU 信息提供者。可以有多个实现（系统计数器 / Vulkan / 测试桩）。
///
/// 三件事分开：`statics()` 取不随帧变化的描述、`sample()` 取**最近一次**快照（不等待、
/// 不触发采集）、`request()`/`poll()` 走异步刷新。同步实现直接 `sample()` 即可，
/// 异步实现（[`SystemGpuProvider`]）把采集放到后台线程。
///
/// 判据：**渲染线程只能调 `sample()`/`poll()`，永远不能在帧内等一次采集。**
pub trait GpuInfoProvider {
    fn statics(&self) -> &GpuStatic;

    /// 取最近一次快照。**必须立即返回**：宁可给上一帧的数字，也不许在这里阻塞。
    fn sample(&mut self) -> GpuSample;

    /// 请求后台立刻刷一次。`true` = 请求已派发（数据会在之后的 `poll()` 里出现）。
    ///
    /// 默认实现返回 `false`，表示「本实现没有后台采集，直接 `sample()` 就是最新的」。
    fn request(&mut self) -> bool {
        false
    }

    /// 取「自上次 `poll()` 之后」的新样本，没有新数据返回 `None`。
    ///
    /// 默认实现把每次 `sample()` 都当成新数据——同步实现本来就每次都是现采的。
    fn poll(&mut self) -> Option<GpuSample> {
        Some(self.sample())
    }
}

/// 后台线程轮询的间隔。真实刷新仍受 `GpuSampler` 的 1 秒节流限制，
/// 这个值只决定 `request()` 之后最快多久能被 `poll()` 看到。
const WORKER_INTERVAL: Duration = Duration::from_millis(200);

/// 后台线程收到的指令。
enum Wake {
    /// 立刻采一次（`request()` 派发的）。
    Sample,
    /// 退出。`SystemGpuProvider::drop` 发。
    Stop,
}

/// 主线程与采集线程共用的快照。`seq` 只增不减：`poll()` 用它判断「有没有新数据」。
#[derive(Debug)]
struct Snapshot {
    seq: u64,
    sample: GpuSample,
}

/// 走系统计数器（PDH / 注册表）的实现：不依赖 Vulkan，窗口一开就能显示数字。
///
/// 这是 `gpu::instance` 落地前的过渡数据源，也是它落地后的兜底：
/// Vulkan 拿不到利用率，系统计数器能。
///
/// 采集在后台线程，渲染线程只读快照。构造时会**同步采一次**，所以首帧就有数字。
#[derive(Debug)]
pub struct SystemGpuProvider {
    statics: GpuStatic,
    shared: Arc<Mutex<Snapshot>>,
    /// 给采集线程发指令。`None` = 线程没起来（退化成本线程同步采）。
    wake: Option<mpsc::Sender<Wake>>,
    worker: Option<JoinHandle<()>>,
    /// 采集线程起不来时的同步兜底：本线程自己持有的采样器。
    /// `GpuSampler` 里有 PDH 的裸句柄，不能跨线程移动，所以只能各线程各建一个。
    fallback: Option<GpuSampler>,
    /// 本项目分配器账本的共享读数（`reserved` 口径）。
    ///
    /// `None` = 账本未接，`collect` 产出 `allocated_by_us = None`（未知）；
    /// `Some(src)` 时由装配点每帧 `store(allocator.stats().reserved)`，采集线程读取。
    /// 用原子量而不是 `&Allocator`：分配器在渲染线程，采集在后台线程，且 `Allocator`
    /// 不是 `Sync`。当前引擎尚未装配分配器，默认是 `None`，不伪造 0。
    our_bytes: Option<Arc<AtomicU64>>,
    /// `poll()` 上次见到的序号。
    seen: u64,
}

impl SystemGpuProvider {
    pub fn new() -> Self {
        Self::with_interval(WORKER_INTERVAL)
    }

    /// 指定后台轮询间隔。测试用短间隔，业务代码用 [`Self::new`]。
    ///
    /// 间隔不是采样频率：`GpuSampler::sample` 内部还有 1 秒节流，这里调得再密也只是
    /// 一次时间戳比较。调密的唯一意义是让 `request()` 的响应更快。
    pub fn with_interval(interval: Duration) -> Self {
        Self::build(interval, None)
    }

    // deepseek发现问题-20161215：问题 23（提供分配器 reserved 账本源的装配入口）
    // 理由：allocated_by_us 不能硬编码 0，也不能在没有分配器时假装是 0；装配点把
    // `allocator.stats().reserved` 每帧写进这个原子量，采集线程即可读到真实账本。
    // 不传时账本未接，样本为 `None`（未知），与 `Some(0)` 严格区分。
    /// 指定轮询间隔，并接入本项目分配器的 `reserved` 读数源。
    ///
    /// `source` 由装配点持有并在每帧更新（`store` 最新 reserved 字节）；采集线程只读。
    pub fn with_our_bytes_source(interval: Duration, source: Arc<AtomicU64>) -> Self {
        Self::build(interval, Some(source))
    }

    // deepseek发现问题-20161215：问题 23（构造统一走 build，把账本源传给首采与采集线程）
    fn build(interval: Duration, our_bytes: Option<Arc<AtomicU64>>) -> Self {
        // sdk · GpuSampler::new() -> GpuSampler（打开 PDH 查询并读一次适配器名，失败不报错）
        //   来源 01_geom23_sdk/platform/src/info/gpu.rs
        let mut sampler = GpuSampler::new();
        // sdk · GpuSampler::adapter(&self) -> &GpuAdapter（注册表；取不到的字段是 0 / None）
        //   来源 01_geom23_sdk/platform/src/info/gpu.rs
        let adapter = sampler.adapter();
        let statics = GpuStatic {
            device_name: adapter.name.clone(),
            driver_version: adapter.driver_version,
            driver_version_text: adapter.driver_version_text.clone(),
            // api_version 不在注册表里：只有 `VkPhysicalDeviceProperties` 有。
            api_version: 0,
            vendor_id: adapter.vendor_id,
            device_id: adapter.device_id,
            is_discrete: adapter.is_discrete,
        };
        // 首采放在构造里：面板第一帧就有数字，不用等后台线程跑第一轮。
        let first = collect(&mut sampler, read_our_bytes(&our_bytes));
        let shared = Arc::new(Mutex::new(Snapshot {
            seq: 1,
            sample: first,
        }));

        let (wake, rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let worker_bytes = our_bytes.clone();
        let worker = thread::Builder::new()
            .name("geom23-gpu-info".to_string())
            .spawn(move || run_worker(rx, worker_shared, interval, worker_bytes))
            .ok();

        // 线程没起来就退化成本线程采：数字照旧能显示，只是回到「帧内做一次 PDH」。
        let (fallback, wake) = if worker.is_some() {
            (None, Some(wake))
        } else {
            (Some(sampler), None)
        };

        Self {
            statics,
            shared,
            wake,
            worker,
            fallback,
            our_bytes,
            seen: 0,
        }
    }
}

impl Default for SystemGpuProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuInfoProvider for SystemGpuProvider {
    fn statics(&self) -> &GpuStatic {
        &self.statics
    }

    fn sample(&mut self) -> GpuSample {
        if let Some(sampler) = self.fallback.as_mut() {
            // 兜底路径：线程没起来，只能在本线程采。这条分支不该出现在正常机器上。
            // deepseek发现问题-20161215：问题 23（兜底采集同样带账本源，避免漏接）
            let sample = collect(sampler, read_our_bytes(&self.our_bytes));
            publish(&self.shared, sample.clone());
            return sample;
        }
        // sdk · Mutex::lock -> LockResult<MutexGuard<Snapshot>>（中毒时给默认值，不 panic）
        //   来源 std
        self.shared
            .lock()
            .map(|guard| guard.sample.clone())
            .unwrap_or_default()
    }

    fn request(&mut self) -> bool {
        self.wake
            .as_ref()
            .is_some_and(|tx| tx.send(Wake::Sample).is_ok())
    }

    fn poll(&mut self) -> Option<GpuSample> {
        let guard = self.shared.lock().ok()?;
        if guard.seq == self.seen {
            return None;
        }
        let seq = guard.seq;
        let sample = guard.sample.clone();
        drop(guard);
        self.seen = seq;
        Some(sample)
    }
}

impl Drop for SystemGpuProvider {
    fn drop(&mut self) {
        // 先发停止再 join：`recv_timeout` 立刻返回，不用等一个轮询周期。
        if let Some(tx) = self.wake.take() {
            let _ = tx.send(Wake::Stop);
        }
        if let Some(worker) = self.worker.take() {
            // 采集线程 panic 过也不要在这里炸：Drop 里 panic 会把整个进程拖下去。
            let _ = worker.join();
        }
    }
}

// deepseek发现问题-20161215：问题 23（采集线程读取账本源，随每次采样写入 allocated_by_us）
/// 采集线程主体：采一次 → 发布 → 等指令或超时，循环到收到 `Stop`/通道断开。
fn run_worker(
    rx: mpsc::Receiver<Wake>,
    shared: Arc<Mutex<Snapshot>>,
    interval: Duration,
    our_bytes: Option<Arc<AtomicU64>>,
) {
    // PDH 查询句柄属于创建它的线程，必须在本线程 new。
    let mut sampler = GpuSampler::new();
    loop {
        let sample = collect(&mut sampler, read_our_bytes(&our_bytes));
        publish(&shared, sample);
        match rx.recv_timeout(interval) {
            Ok(Wake::Sample) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Ok(Wake::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

// deepseek发现问题-20161215：问题 23（读分配器 reserved 账本源；未接返回 None）
// 理由：原子量只承载一个字节数，`None` 表示没有装配分配器账本，与读到 `0` 严格区分。
fn read_our_bytes(source: &Option<Arc<AtomicU64>>) -> Option<u64> {
    source.as_ref().map(|bytes| bytes.load(Ordering::Relaxed))
}

// deepseek发现问题-20161215：问题 23（collect 增加 our_bytes 入参，去掉硬编码 0）
/// 把 `GpuUsage` 翻成 `GpuSample`。两处调用（构造首采、采集线程）共用一份映射，
/// 免得「补齐字段」时只顾一头。
///
/// `our_bytes` 是本项目分配器的 `reserved` 口径读数；`None` 表示账本未接（未知），
/// 调用方不得把它当成 0 写进样本。
fn collect(sampler: &mut GpuSampler, our_bytes: Option<u64>) -> GpuSample {
    // sdk · GpuSampler::sample(&mut self) -> &GpuUsage（内部 1s 节流，取不到就是 None 字段）
    //   来源 01_geom23_sdk/platform/src/info/gpu.rs
    let usage: GpuUsage = *sampler.sample();
    let total_bytes = usage.dedicated_total_bytes.unwrap_or(0);
    let used_bytes = usage.dedicated_used_bytes.unwrap_or(0);
    GpuSample {
        heaps: pack_heaps(total_bytes, used_bytes),
        total_bytes,
        used_bytes,
        utilization: usage.utilization,
        allocated_by_us: our_bytes,
    }
}

/// 把「专用显存已用 / 上限」合成堆明细。
///
/// 核心开发工程师：Vulkan 之前拿不到 `VkMemoryHeap` 列表，这里只造**一个** device-local 堆，
/// 让「最吃紧的堆」「超阈值告警」这类代码路径现在就能跑通；`VkPhysicalDeviceMemoryProperties`
/// 落地后换成真堆，调用点不用改（都是遍历 `GpuSample::heaps`）。
/// 用法：`pack_heaps(total, used)`；`total == 0`（上限未知）时返回空表，绝不造一个 0 字节的堆。
///
/// 口径：`size_bytes` 与 `budget_bytes` 都填上限——PDH 只给 `Dedicated Limit`，不给物理堆大小；
/// 两者在独显上本来就相等，在核显上都是 BIOS carve-out。Vulkan 接入后 `size_bytes` 才换成
/// `VkMemoryHeap::size`。
fn pack_heaps(total_bytes: u64, used_bytes: u64) -> Vec<HeapUsage> {
    if total_bytes == 0 {
        return Vec::new();
    }
    vec![HeapUsage {
        index: 0,
        size_bytes: total_bytes,
        usage_bytes: used_bytes,
        budget_bytes: total_bytes,
        device_local: true,
    }]
}

/// 发布一次快照。**数据没变就不动 `seq`**：否则 200ms 的轮询会让 `poll()` 以为
/// 「每秒 5 次新数据」，上层的新鲜度判断全部失效。
fn publish(shared: &Mutex<Snapshot>, sample: GpuSample) {
    if let Ok(mut guard) = shared.lock() {
        if guard.sample == sample && guard.seq != 0 {
            return;
        }
        guard.seq = guard.seq.wrapping_add(1);
        guard.sample = sample;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_provider_reports_without_panicking() {
        // 采集不到也要能构造、能采样：面板是辅助功能，不允许影响主流程。
        let mut provider = SystemGpuProvider::new();
        let sample = provider.sample();
        if let Some(utilization) = sample.utilization {
            assert!(
                (0.0..=1.0).contains(&utilization),
                "utilization = {utilization}"
            );
        }
        let _ = provider.statics().device_name.len();
    }

    #[test]
    fn heaps_are_packed_from_dedicated_numbers() {
        // 一个 device-local 堆：size 与 budget 都是上限，usage 是已用。
        let heaps = pack_heaps(512 << 20, 128 << 20);
        assert_eq!(heaps.len(), 1);
        assert_eq!(heaps[0].index, 0);
        assert_eq!(heaps[0].size_bytes, 512 << 20);
        assert_eq!(heaps[0].budget_bytes, 512 << 20);
        assert_eq!(heaps[0].usage_bytes, 128 << 20);
        assert!(heaps[0].device_local);
        assert_eq!(heaps[0].ratio(), Some(0.25));
        // 上限未知就不造堆：0 字节的堆会让「最吃紧的堆」永远选中它。
        assert!(pack_heaps(0, 0).is_empty());
    }

    #[test]
    fn statics_carry_registry_identity() {
        // 身份字段从注册表搬过来，取不到就是 0 / None——不是编出来的默认值。
        let provider = SystemGpuProvider::new();
        let statics = provider.statics();
        assert_eq!(statics.api_version, 0);
        if !statics.device_name.is_empty() {
            // 能读到名字的机器上，厂商号也应当是非 0 的 PCI 号。
            assert_ne!(statics.vendor_id, 0, "{}", statics.device_name);
        }
    }

    #[test]
    fn unknown_values_stay_zero_not_fake() {
        // 没有数据时 total_bytes / used_bytes 是 0（未知），不是随便编的数字。
        let sample = GpuSample::default();
        assert_eq!(sample.total_bytes, 0);
        assert_eq!(sample.utilization, None);
        // 未知上限必须是 None：返回 0.0 会被读成「显存空着」。
        assert_eq!(sample.usage_ratio(), None);
        // 账本未接时 allocated_by_us 是 None（未知），而不是硬编码的 0。
        assert_eq!(sample.allocated_by_us, None);
        assert_eq!(sample.our_ratio(), None);
    }

    // deepseek发现问题-20161215：问题 23（未知 None 与真的 0 字节可分，比值也不同）
    #[test]
    fn allocated_by_us_distinguishes_unknown_from_real_zero() {
        // 账本未接：None，our_ratio 也是 None，不能显示成 0%。
        let unknown = GpuSample::default();
        assert_eq!(unknown.allocated_by_us, None);
        assert_eq!(unknown.our_ratio(), None);

        // 已接账本且块全部回收：Some(0)，占比是真实的 0.0。
        let real_zero = GpuSample {
            total_bytes: 8 << 30,
            allocated_by_us: Some(0),
            ..GpuSample::default()
        };
        assert_eq!(real_zero.allocated_by_us, Some(0));
        assert_eq!(real_zero.our_ratio(), Some(0.0));
    }

    // deepseek发现问题-20161215：问题 23（账本源按 reserved 口径读取，未接为 None）
    #[test]
    fn our_bytes_source_is_read_as_reserved() {
        let source = Arc::new(AtomicU64::new(0));
        assert_eq!(read_our_bytes(&Some(Arc::clone(&source))), Some(0));
        source.store(4096, Ordering::Relaxed);
        assert_eq!(read_our_bytes(&Some(Arc::clone(&source))), Some(4096));
        assert_eq!(read_our_bytes(&None), None);
    }

    // deepseek发现问题-20161215：问题 23（测试夹具的 allocated_by_us 改为 Some）
    #[test]
    fn sample_ratio_is_computed_from_dedicated_bytes() {
        let sample = GpuSample {
            total_bytes: 8 << 30,
            used_bytes: 2 << 30,
            allocated_by_us: Some(1 << 30),
            ..GpuSample::default()
        };
        assert_eq!(sample.usage_ratio(), Some(0.25));
        assert_eq!(sample.our_ratio(), Some(0.125));
    }

    #[test]
    fn heap_ratio_prefers_budget_over_size() {
        let heap = HeapUsage {
            index: 0,
            size_bytes: 4 << 30,
            usage_bytes: 1 << 30,
            budget_bytes: 2 << 30,
            device_local: true,
        };
        // 按堆大小是 25%，按预算才是 50%——预算包含其他进程的压力，是正确口径。
        assert_eq!(heap.ratio(), Some(0.5));
        assert!(heap.is_pressured(0.4));
        assert!(!heap.is_pressured(0.5));
    }

    #[test]
    fn heap_without_budget_is_not_pressured() {
        let heap = HeapUsage {
            index: 1,
            size_bytes: 8 << 30,
            usage_bytes: 8 << 30,
            budget_bytes: 0,
            device_local: true,
        };
        assert_eq!(heap.ratio(), None);
        // 预算未知一律不判紧：猜错方向会误触发降级。
        assert!(!heap.is_pressured(0.1));
    }

    #[test]
    fn tightest_heap_skips_unknown_and_picks_max() {
        let sample = GpuSample {
            heaps: vec![
                HeapUsage {
                    index: 0,
                    budget_bytes: 0,
                    usage_bytes: 1 << 30,
                    ..HeapUsage::default()
                },
                HeapUsage {
                    index: 1,
                    budget_bytes: 1000,
                    usage_bytes: 300,
                    ..HeapUsage::default()
                },
                HeapUsage {
                    index: 2,
                    budget_bytes: 1000,
                    usage_bytes: 800,
                    ..HeapUsage::default()
                },
            ],
            ..GpuSample::default()
        };
        assert_eq!(sample.tightest_heap().map(|h| h.index), Some(2));
        assert!(GpuSample::default().tightest_heap().is_none());
    }

    #[test]
    fn provider_has_a_sample_before_any_poll() {
        // 构造里同步采过一次，首帧就有数字：面板不允许「前两秒一片空白」。
        let mut provider = SystemGpuProvider::new();
        let first = provider.sample();
        assert_eq!(first, provider.poll().expect("首采应当被 poll 看到"));
        let _ = provider.statics().device_name.len();
    }

    #[test]
    fn poll_without_new_data_returns_none() {
        // 数据没变时不发新序号：否则上层的新鲜度判断会被轮询频率带跑。
        let mut provider = SystemGpuProvider::new();
        assert!(provider.poll().is_some());
        assert!(provider.poll().is_none());
    }

    #[test]
    fn request_is_forwarded_to_the_worker() {
        let mut provider = SystemGpuProvider::new();
        // 线程起来时 request 一定成功（通道还活着）；退化路径明确返回 false。
        let worker_alive = provider.worker.is_some();
        assert_eq!(provider.request(), worker_alive);
    }

    #[test]
    fn reader_never_blocks_when_the_worker_is_busy() {
        // 渲染线程只读快照：连读两千次也只是加锁 + clone，不该出现毫秒级停顿。
        let mut provider = SystemGpuProvider::new();
        let start = std::time::Instant::now();
        for _ in 0..2000 {
            let _ = provider.sample();
        }
        // 阈值给得很宽（真实值在个位数毫秒级），只拦「读一次就等一次 PDH」这种退化。
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "2000 次 sample 用了 {:?}，说明读快照的路上有人在阻塞",
            start.elapsed()
        );
    }

    #[test]
    fn drop_stops_the_worker_promptly() {
        // Drop 里发 Stop 再 join：采集线程睡在 recv_timeout 上，会被立刻叫醒。
        let start = std::time::Instant::now();
        {
            let provider = SystemGpuProvider::new();
            drop(provider);
        }
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "销毁 provider 用了 {:?}",
            start.elapsed()
        );
    }

    /// 只实现必选方法的桩：验证 trait 默认 `request`/`poll` 的语义。
    struct Stub {
        statics: GpuStatic,
    }

    impl GpuInfoProvider for Stub {
        fn statics(&self) -> &GpuStatic {
            &self.statics
        }

        fn sample(&mut self) -> GpuSample {
            GpuSample {
                total_bytes: 100,
                used_bytes: 25,
                ..GpuSample::default()
            }
        }
    }

    #[test]
    fn default_request_and_poll_suit_synchronous_providers() {
        let mut stub = Stub {
            statics: GpuStatic::default(),
        };
        // 没有后台采集：request 明确说「我不支持」，poll 每次都给现采的值。
        assert!(!stub.request());
        assert_eq!(stub.poll().map(|s| s.used_bytes), Some(25));
        assert_eq!(stub.poll().map(|s| s.used_bytes), Some(25));
    }
}
