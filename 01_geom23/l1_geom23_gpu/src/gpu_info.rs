// 代码风格鸿蒙化
// USD 未涉及：GPU 适配器静态信息与利用率采样（迁自 V2 `geom23_platform::info::gpu` 的口径）。
//! 是什么：性能面板读 GPU 信息时用的值与采样器。
//! 口径：从 v3 平台契约拿不到 GPU 忙闲计数器时，**所有读数字段保持 `None`**，
//! 不使用 CPU 数据顶替；等 V2 的 PDH / 注册表采样器迁入后再回填真值。

use std::time::Duration;

/// 最短采样间隔：1 秒（与 V2 PDH 节流一致）。
pub const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

/// 适配器静态信息。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuAdapter {
    pub name: String,
    pub vendorId: u32,
    pub deviceId: u32,
    pub driverVersion: u32,
    pub driverVersionText: String,
    pub isDiscrete: Option<bool>,
}

/// 一次 GPU 采样的原始数字。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuUsage {
    /// GPU 利用率，`0.0..=1.0`；没有可用计数器就是 `None`。
    pub utilization: Option<f32>,
    pub dedicatedUsedBytes: Option<u64>,
    pub dedicatedTotalBytes: Option<u64>,
}

/// GPU 采样器（当前为「取不到」的诚实空实现，接口与 V2 一致）。
#[derive(Clone, Debug, Default)]
pub struct GpuSampler {
    adapter: GpuAdapter,
    usage: GpuUsage,
}

impl GpuSampler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sample(&mut self) -> &GpuUsage {
        &self.usage
    }

    #[must_use]
    pub const fn usage(&self) -> &GpuUsage {
        &self.usage
    }

    #[must_use]
    pub const fn adapter(&self) -> &GpuAdapter {
        &self.adapter
    }
}
