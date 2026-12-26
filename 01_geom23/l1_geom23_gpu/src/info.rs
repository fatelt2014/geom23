// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：GPU 静态信息、显存用量与利用率。
//! 参数和返回：GpuStatic、HeapUsage、GpuSample；trait GpuInfoProvider。
//! 一般用法：与平台层采样对接，取不到就返回 None。
//! 用在案例：3D 案例 性能面板的显存与 GPU 读数

// deepseek发现问题-20161215：问题 23（引入原子量承载分配器 reserved 读数，零第三方依赖）
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::gpu_info::{GpuSampler, GpuUsage};

/// 不随帧变化的信息。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuStatic {
  /// 适配器名，如 `NVIDIA GeForce RTX 4070`。取不到是空串。
  pub deviceName: String,
  /// 驱动版本，Vulkan 格式（`major << 22 | minor << 12 | patch`，10/10/12 位）。
  /// 来源：注册表 `DriverVersion` 串的前三段。**0 = 未知**（AMD 的补丁段超出 10 位时也是 0）。
  pub driverVersion: u32,
  /// 驱动版本原串（`32.0.13054.4002`），面板显示用；取不到是空串。
  ///
  /// 和 `driver_version` 并存不是冗余：原串是给人看的（也塞不进 10 位补丁段），
  /// 编码值只用于和 Vulkan 的 `driverVersion` 同口径比较。
  pub driverVersionText: String,
  /// 支持的 Vulkan 版本，编码同 `driver_version`。0 = 未知（要等 `gpu::instance`）。
  pub apiVersion: u32,
  /// `VkPhysicalDeviceProperties::vendorID`；在 Vulkan 接入前取自注册表 `MatchingDeviceId`。
  /// `0` = 未知。
  pub vendorId: u32,
  /// `VkPhysicalDeviceProperties::deviceID`；来源同上。`0` = 未知。
  pub deviceId: u32,
  /// 是否独立显卡。
  ///
  /// 三态而非 `bool`：`None` = **判不出**。Windows 上除了 Vulkan / DXGI 的适配器枚举，
  /// 没有 API 直接回答这个问题，注册表里只有厂商号和显存大小。按厂商推断的规则见
  /// `platform::win::info::infer_discrete`：NVIDIA 恒独显、Intel 按 `Arc` 分流、
  /// 专用显存 ≥ 4 GiB 判独显，**AMD 核显（如 780M 的 512 MiB carve-out）给 `None`**。
  /// 标成 `false` 会被读成「确定是集显」，比「未知」错得更远。
  pub isDiscrete: Option<bool>,
}

/// 一个显存堆的用量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapUsage {
  pub index: u32,
  /// 堆总大小。
  pub sizeBytes: u64,
  /// 当前占用（含驱动与其他进程）。
  pub usageBytes: u64,
  /// 本进程可用预算（`VK_EXT_memory_budget`）。
  pub budgetBytes: u64,
  /// 是否 device-local（显存）。
  pub deviceLocal: bool,
}

impl HeapUsage {
  // - 作用：占用率 0.0..=1.0
  // - 参数：（&self，self：借用）
  // - 返回：（Option<f32>，可选值结果）
  // - 常见使用方法：`info::ratio(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn ratio(&self) -> Option<f32> {
    if self.budgetBytes == 0 {
      None
    } else {
      Some((self.usageBytes as f64 / self.budgetBytes as f64) as f32)
    }
  }

  // - 作用：是否已经吃紧
  // - 参数：（&self，self：借用）；（f32，threshold：数值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`info::isPressured(self, threshold)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn isPressured(&self, threshold: f32) -> bool {
    self.ratio().is_some_and(|r| r > threshold)
  }
}

/// 一次 GPU 采样。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuSample {
  /// 逐堆明细。Vulkan 未接入时只有一项（device-local，由专用显存合成），上限未知时为空。
  pub heaps: Vec<HeapUsage>,
  /// 专用显存上限，字节。**0 = 未知**。
  pub totalBytes: u64,
  /// 专用显存占用，字节。
  pub usedBytes: u64,
  /// 利用率，`0.0..=1.0`；`None` 表示取不到。
  pub utilization: Option<f32>,
  // deepseek发现问题-20161215：问题 23（allocated_by_us 改 Option，区分「账本未接」与「真的 0」）
  // 理由：旧字段是 u64 且 collect 硬编码 0，engine 只能用 non_zero 把 0 当未知，
  // 于是「没接分配器账本」和「接了但当前 reserved 为 0」无法区分。现在 None=账本未接
  // （未知），Some(bytes)=读到的 reserved 口径字节，Some(0) 是真的一块都没占。
  /// 本项目 allocator 自己统计的用量（`reserved` 口径：各块 size 之和）。
  /// `None` = 分配器账本未接（未知），不是 0；`Some(0)` = 已接且当前已全部归还。
  pub allocatedByUs: Option<u64>,
}

impl GpuSample {
  // - 作用：专用显存占用率 0.0..=1.
  // - 参数：（&self，self：借用）
  // - 返回：（Option<f32>，可选值结果）
  // - 常见使用方法：`info::usageRatio(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn usageRatio(&self) -> Option<f32> {
    if self.totalBytes == 0 {
      None
    } else {
      Some((self.usedBytes as f64 / self.totalBytes as f64) as f32)
    }
  }

  // - 作用：本项目自己分配的那部
  // - 参数：（&self，入参）
  // - 返回：（Option<f32>，可选值结果）
  // - 常见使用方法：`GpuSample::ourRatio()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn ourRatio(&self) -> Option<f32> {
    // deepseek发现问题-20161215：问题 23（未知直接传播，不再把 0 当占用率 0）
    let bytes = self.allocatedByUs?;
    if self.totalBytes == 0 {
      None
    } else {
      Some((bytes as f64 / self.totalBytes as f64) as f32)
    }
  }

  // - 作用：最吃紧的那个堆
  // - 参数：（&self，self：借用）
  // - 返回：（Option<&HeapUsage>，可选值结果）
  // - 常见使用方法：`info::tightestHeap(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn tightestHeap(&self) -> Option<&HeapUsage> {
    self
      .heaps
      .iter()
      .filter(|h| h.budgetBytes > 0)
      .max_by(|a, b| a.ratio().unwrap_or(0.0).total_cmp(&b.ratio().unwrap_or(0.0)))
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
  ourBytes: Option<Arc<AtomicU64>>,
  /// `poll()` 上次见到的序号。
  seen: u64,
}

impl SystemGpuProvider {
  // - 作用：new
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`info::new()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new() -> Self {
    Self::withInterval(WORKER_INTERVAL)
  }

  // - 作用：指定后台轮询间隔
  // - 参数：（Duration，interval：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`info::withInterval(interval)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn withInterval(interval: Duration) -> Self {
    Self::build(interval, None)
  }

  // deepseek发现问题-20161215：问题 23（提供分配器 reserved 账本源的装配入口）
  // 理由：allocated_by_us 不能硬编码 0，也不能在没有分配器时假装是 0；装配点把
  // `allocator.stats().reserved` 每帧写进这个原子量，采集线程即可读到真实账本。
  // 不传时账本未接，样本为 `None`（未知），与 `Some(0)` 严格区分。
  // - 作用：指定轮询间隔
  // - 参数：（Duration，interval：值）；（Arc<AtomicU64>，source：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`info::withOurBytesSource(interval, source)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn withOurBytesSource(interval: Duration, source: Arc<AtomicU64>) -> Self {
    Self::build(interval, Some(source))
  }

  // deepseek发现问题-20161215：问题 23（构造统一走 build，把账本源传给首采与采集线程）
  fn build(interval: Duration, ourBytes: Option<Arc<AtomicU64>>) -> Self {
    // sdk · GpuSampler::new() -> GpuSampler（打开 PDH 查询并读一次适配器名，失败不报错）
    //   来源 01_geom23_sdk/platform/src/info/gpu.rs
    let mut sampler = GpuSampler::new();
    // sdk · GpuSampler::adapter(&self) -> &GpuAdapter（注册表；取不到的字段是 0 / None）
    //   来源 01_geom23_sdk/platform/src/info/gpu.rs
    let adapter = sampler.adapter();
    let statics = GpuStatic {
      deviceName: adapter.name.clone(),
      driverVersion: adapter.driverVersion,
      driverVersionText: adapter.driverVersionText.clone(),
      // api_version 不在注册表里：只有 `VkPhysicalDeviceProperties` 有。
      apiVersion: 0,
      vendorId: adapter.vendorId,
      deviceId: adapter.deviceId,
      isDiscrete: adapter.isDiscrete,
    };
    // 首采放在构造里：面板第一帧就有数字，不用等后台线程跑第一轮。
    let first = collect(&mut sampler, readOurBytes(&ourBytes));
    let shared = Arc::new(Mutex::new(Snapshot { seq: 1, sample: first }));

    let (wake, rx) = mpsc::channel();
    let workerShared = Arc::clone(&shared);
    let workerBytes = ourBytes.clone();
    let worker = thread::Builder::new()
      .name("geom23-gpu-info".to_string())
      .spawn(move || runWorker(rx, workerShared, interval, workerBytes))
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
      ourBytes,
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
      let sample = collect(sampler, readOurBytes(&self.ourBytes));
      publish(&self.shared, sample.clone());
      return sample;
    }
    // sdk · Mutex::lock -> LockResult<MutexGuard<Snapshot>>（中毒时给默认值，不 panic）
    //   来源 std
    self.shared.lock().map(|guard| guard.sample.clone()).unwrap_or_default()
  }

  fn request(&mut self) -> bool {
    self.wake.as_ref().is_some_and(|tx| tx.send(Wake::Sample).is_ok())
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
fn runWorker(
  rx: mpsc::Receiver<Wake>,
  shared: Arc<Mutex<Snapshot>>,
  interval: Duration,
  ourBytes: Option<Arc<AtomicU64>>,
) {
  // PDH 查询句柄属于创建它的线程，必须在本线程 new。
  let mut sampler = GpuSampler::new();
  loop {
    let sample = collect(&mut sampler, readOurBytes(&ourBytes));
    publish(&shared, sample);
    match rx.recv_timeout(interval) {
      Ok(Wake::Sample) | Err(mpsc::RecvTimeoutError::Timeout) => {}
      Ok(Wake::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
    }
  }
}

// deepseek发现问题-20161215：问题 23（读分配器 reserved 账本源；未接返回 None）
// 理由：原子量只承载一个字节数，`None` 表示没有装配分配器账本，与读到 `0` 严格区分。
fn readOurBytes(source: &Option<Arc<AtomicU64>>) -> Option<u64> {
  source.as_ref().map(|bytes| bytes.load(Ordering::Relaxed))
}

// deepseek发现问题-20161215：问题 23（collect 增加 our_bytes 入参，去掉硬编码 0）
/// 把 `GpuUsage` 翻成 `GpuSample`。两处调用（构造首采、采集线程）共用一份映射，
/// 免得「补齐字段」时只顾一头。
///
/// `our_bytes` 是本项目分配器的 `reserved` 口径读数；`None` 表示账本未接（未知），
/// 调用方不得把它当成 0 写进样本。
fn collect(sampler: &mut GpuSampler, ourBytes: Option<u64>) -> GpuSample {
  // sdk · GpuSampler::sample(&mut self) -> &GpuUsage（内部 1s 节流，取不到就是 None 字段）
  //   来源 01_geom23_sdk/platform/src/info/gpu.rs
  let usage: GpuUsage = *sampler.sample();
  let totalBytes = usage.dedicatedTotalBytes.unwrap_or(0);
  let usedBytes = usage.dedicatedUsedBytes.unwrap_or(0);
  GpuSample {
    heaps: packHeaps(totalBytes, usedBytes),
    totalBytes,
    usedBytes,
    utilization: usage.utilization,
    allocatedByUs: ourBytes,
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
fn packHeaps(totalBytes: u64, usedBytes: u64) -> Vec<HeapUsage> {
  if totalBytes == 0 {
    return Vec::new();
  }
  vec![HeapUsage {
    index: 0,
    sizeBytes: totalBytes,
    usageBytes: usedBytes,
    budgetBytes: totalBytes,
    deviceLocal: true,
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
#[path = "../tests_src/info__tests.rs"]
mod tests;
