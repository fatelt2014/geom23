//! 本文件是 `01_geom23_sdk/gpu/src/info.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/info__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

#[test]
fn system_provider_reports_without_panicking() {
  // 采集不到也要能构造、能采样：面板是辅助功能，不允许影响主流程。
  let mut provider = SystemGpuProvider::new();
  let sample = provider.sample();
  if let Some(utilization) = sample.utilization {
    assert!((0.0..=1.0).contains(&utilization), "utilization = {utilization}");
  }
  let _ = provider.statics().deviceName.len();
}

#[test]
fn heaps_are_packed_from_dedicated_numbers() {
  // 一个 device-local 堆：size 与 budget 都是上限，usage 是已用。
  let heaps = packHeaps(512 << 20, 128 << 20);
  assert_eq!(heaps.len(), 1);
  assert_eq!(heaps[0].index, 0);
  assert_eq!(heaps[0].sizeBytes, 512 << 20);
  assert_eq!(heaps[0].budgetBytes, 512 << 20);
  assert_eq!(heaps[0].usageBytes, 128 << 20);
  assert!(heaps[0].deviceLocal);
  assert_eq!(heaps[0].ratio(), Some(0.25));
  // 上限未知就不造堆：0 字节的堆会让「最吃紧的堆」永远选中它。
  assert!(packHeaps(0, 0).is_empty());
}

#[test]
fn statics_carry_registry_identity() {
  // 身份字段从注册表搬过来，取不到就是 0 / None——不是编出来的默认值。
  let provider = SystemGpuProvider::new();
  let statics = provider.statics();
  assert_eq!(statics.apiVersion, 0);
  if !statics.deviceName.is_empty() {
    // 能读到名字的机器上，厂商号也应当是非 0 的 PCI 号。
    assert_ne!(statics.vendorId, 0, "{}", statics.deviceName);
  }
}

#[test]
fn unknown_values_stay_zero_not_fake() {
  // 没有数据时 totalBytes / usedBytes 是 0（未知），不是随便编的数字。
  let sample = GpuSample::default();
  assert_eq!(sample.totalBytes, 0);
  assert_eq!(sample.utilization, None);
  // 未知上限必须是 None：返回 0.0 会被读成「显存空着」。
  assert_eq!(sample.usageRatio(), None);
  // 账本未接时 allocatedByUs 是 None（未知），而不是硬编码的 0。
  assert_eq!(sample.allocatedByUs, None);
  assert_eq!(sample.ourRatio(), None);
}

// deepseek发现问题-20161215：问题 23（未知 None 与真的 0 字节可分，比值也不同）
#[test]
fn allocated_by_us_distinguishes_unknown_from_real_zero() {
  // 账本未接：None，ourRatio 也是 None，不能显示成 0%。
  let unknown = GpuSample::default();
  assert_eq!(unknown.allocatedByUs, None);
  assert_eq!(unknown.ourRatio(), None);

  // 已接账本且块全部回收：Some(0)，占比是真实的 0.0。
  let real_zero = GpuSample {
    totalBytes: 8 << 30,
    allocatedByUs: Some(0),
    ..GpuSample::default()
  };
  assert_eq!(real_zero.allocatedByUs, Some(0));
  assert_eq!(real_zero.ourRatio(), Some(0.0));
}

// deepseek发现问题-20161215：问题 23（账本源按 reserved 口径读取，未接为 None）
#[test]
fn our_bytes_source_is_read_as_reserved() {
  let source = Arc::new(AtomicU64::new(0));
  assert_eq!(readOurBytes(&Some(Arc::clone(&source))), Some(0));
  source.store(4096, Ordering::Relaxed);
  assert_eq!(readOurBytes(&Some(Arc::clone(&source))), Some(4096));
  assert_eq!(readOurBytes(&None), None);
}

// deepseek发现问题-20161215：问题 23（测试夹具的 allocatedByUs 改为 Some）
#[test]
fn sample_ratio_is_computed_from_dedicated_bytes() {
  let sample = GpuSample {
    totalBytes: 8 << 30,
    usedBytes: 2 << 30,
    allocatedByUs: Some(1 << 30),
    ..GpuSample::default()
  };
  assert_eq!(sample.usageRatio(), Some(0.25));
  assert_eq!(sample.ourRatio(), Some(0.125));
}

#[test]
fn heap_ratio_prefers_budget_over_size() {
  let heap = HeapUsage {
    index: 0,
    sizeBytes: 4 << 30,
    usageBytes: 1 << 30,
    budgetBytes: 2 << 30,
    deviceLocal: true,
  };
  // 按堆大小是 25%，按预算才是 50%——预算包含其他进程的压力，是正确口径。
  assert_eq!(heap.ratio(), Some(0.5));
  assert!(heap.isPressured(0.4));
  assert!(!heap.isPressured(0.5));
}

#[test]
fn heap_without_budget_is_not_pressured() {
  let heap = HeapUsage {
    index: 1,
    sizeBytes: 8 << 30,
    usageBytes: 8 << 30,
    budgetBytes: 0,
    deviceLocal: true,
  };
  assert_eq!(heap.ratio(), None);
  // 预算未知一律不判紧：猜错方向会误触发降级。
  assert!(!heap.isPressured(0.1));
}

#[test]
fn tightest_heap_skips_unknown_and_picks_max() {
  let sample = GpuSample {
    heaps: vec![
      HeapUsage {
        index: 0,
        budgetBytes: 0,
        usageBytes: 1 << 30,
        ..HeapUsage::default()
      },
      HeapUsage {
        index: 1,
        budgetBytes: 1000,
        usageBytes: 300,
        ..HeapUsage::default()
      },
      HeapUsage {
        index: 2,
        budgetBytes: 1000,
        usageBytes: 800,
        ..HeapUsage::default()
      },
    ],
    ..GpuSample::default()
  };
  assert_eq!(sample.tightestHeap().map(|h| h.index), Some(2));
  assert!(GpuSample::default().tightestHeap().is_none());
}

#[test]
fn provider_has_a_sample_before_any_poll() {
  // 构造里同步采过一次，首帧就有数字：面板不允许「前两秒一片空白」。
  let mut provider = SystemGpuProvider::new();
  let first = provider.sample();
  assert_eq!(first, provider.poll().expect("首采应当被 poll 看到"));
  let _ = provider.statics().deviceName.len();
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
      totalBytes: 100,
      usedBytes: 25,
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
  assert_eq!(stub.poll().map(|s| s.usedBytes), Some(25));
  assert_eq!(stub.poll().map(|s| s.usedBytes), Some(25));
}
