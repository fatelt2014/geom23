// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GPU 适配器信息与利用率采样。
//! 参数和返回：GpuAdapter（名字、厂商、驱动、独显判定）；GpuUsage；GpuSampler::new() 与采样方法。
//! 一般用法：取不到就返回 None，界面显示 N/A，不要用 CPU 数据顶替。
//! 用在案例：3D 案例 性能面板的 GPU 占用

use std::time::Duration;

use crate::time;

/// 最短采样间隔：1 秒。PDH 底层就是秒级统计，更快没有意义。
///
/// 数字本身在 [`crate::info::GPU_SAMPLE_INTERVAL`]，这里只是本模块的别名
/// （节奏表是唯一来源）。
pub const SAMPLE_INTERVAL: Duration = crate::info::GPU_SAMPLE_INTERVAL;

/// 适配器静态信息。
///
/// 平台开发工程师：四个身份字段都来自注册表（`DriverDesc` / `MatchingDeviceId` /
/// `DriverVersion` / 专用显存），**不依赖 Vulkan**；取不到就是 `0` / `None`，
/// 由 `geom23-gpu::info::GpuStatic` 原样搬运，不许在这层编默认值。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuAdapter {
    /// 适配器名，如 `NVIDIA GeForce RTX 4070`。取不到是空串。
    pub name: String,
    /// PCI 厂商号（`0x10DE` = NVIDIA、`0x1002` = AMD、`0x8086` = Intel）。`0` = 未知。
    pub vendor_id: u32,
    /// PCI 设备号。`0` = 未知。
    pub device_id: u32,
    /// 驱动版本，Vulkan 风格编码（`major << 22 | minor << 12 | patch`，10/10/12 位）。`0` = 未知
    /// （补丁段超出 10 位，或读不到 `DriverVersion`）。
    pub driver_version: u32,
    /// 注册表里的驱动版本原串，如 `32.0.13054.4002`。**面板显示用这个**——
    /// AMD 的第三段是 13054，塞不进 Vulkan 的 10 位补丁段。取不到是空串。
    pub driver_version_text: String,
    /// 是否独立显卡。`None` = 判不出（见 `win::info::infer_discrete` 的规则）。
    pub is_discrete: Option<bool>,
}

/// 一次 GPU 采样的原始数字。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuUsage {
    /// GPU 利用率，`0.0..=1.0`。`None` = 后端没有可用的计数器。
    pub utilization: Option<f32>,
    /// 专用显存占用（字节）。
    pub dedicated_used_bytes: Option<u64>,
    /// 专用显存上限（字节）。计数器不存在时为 `None`。
    pub dedicated_total_bytes: Option<u64>,
}

/// GPU 采样器。`new()` 失败（例如 PDH 不可用）不报错，所有字段退化为 `None`。
#[derive(Debug)]
pub struct GpuSampler {
    adapter: GpuAdapter,
    usage: GpuUsage,
    last_sampled_ns: Option<u64>,
    /// 注册表里的专用显存上限，PDH 的 `Dedicated Limit` 拿不到时用它兜底。
    dedicated_total_fallback: Option<u64>,
    #[cfg(target_os = "windows")]
    pdh: Option<crate::win::info::PdhGpu>,
}

impl GpuSampler {
    pub fn new() -> Self {
        #[cfg(target_os = "windows")]
        {
            // sdk · win::info::PdhGpu::open() -> Option<PdhGpu>（本 crate 内 FFI 原语；open 失败返回 None）
            //   来源 01_geom23_sdk/platform/src/win/info.rs
            let pdh = crate::win::info::PdhGpu::open();
            Self {
                // sdk · win::info::gpu_adapter() -> GpuAdapter（注册表 DriverDesc）｜来源 01_geom23_sdk/platform/src/win/info.rs
                adapter: crate::win::info::gpu_adapter(),
                usage: GpuUsage::default(),
                last_sampled_ns: None,
                // sdk · win::info::dedicated_memory_bytes() -> Option<u64>（注册表 qwMemorySize）
                //   来源 01_geom23_sdk/platform/src/win/info.rs
                dedicated_total_fallback: crate::win::info::dedicated_memory_bytes(),
                pdh,
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            // 其他平台没有公开的「GPU 忙闲」接口，字段保持 None，不自造数字。
            Self {
                adapter: GpuAdapter::default(),
                usage: GpuUsage::default(),
                last_sampled_ns: None,
                dedicated_total_fallback: None,
            }
        }
    }

    /// 取一次 GPU 数据。内部节流到 1 秒，调用方每帧调都安全。
    pub fn sample(&mut self) -> &GpuUsage {
        // sdk · crate::time::now_ns() -> u64（1s 节流判据）｜来源 01_geom23_sdk/platform/src/time.rs
        let now_ns = time::now_ns();
        let due = match self.last_sampled_ns {
            Some(last) => now_ns.saturating_sub(last) >= SAMPLE_INTERVAL.as_nanos() as u64,
            None => true,
        };
        if !due {
            return &self.usage;
        }
        self.last_sampled_ns = Some(now_ns);

        #[cfg(target_os = "windows")]
        if let Some(pdh) = self.pdh.as_mut() {
            // sdk · PdhGpu::collect(&mut self) -> (Option<f32>, Option<u64>, Option<u64>)
            //   利用率 0..100（%）、专用显存已用/上限（字节）；单项 None = 该项本次取不到
            //   来源 01_geom23_sdk/platform/src/win/info.rs
            let (utilization, used, total) = pdh.collect();
            // 单项失败时保留上次的值：PDH 偶发一次采不到不代表显卡数据不存在，
            // 把面板上的数字抖成 N/A 反而更像故障。
            if utilization.is_some() {
                self.usage.utilization = utilization;
            }
            if used.is_some() {
                self.usage.dedicated_used_bytes = used;
            }
            if total.is_some() {
                self.usage.dedicated_total_bytes = total;
            }
        }

        // PDH 没有 `Dedicated Limit` 实例时（核显常见），退到注册表读到的上限。
        if self.usage.dedicated_total_bytes.is_none() {
            self.usage.dedicated_total_bytes = self.dedicated_total_fallback;
        }
        &self.usage
    }

    /// 最近一次采样结果（不触发采集）。
    pub fn usage(&self) -> &GpuUsage {
        &self.usage
    }

    pub fn adapter(&self) -> &GpuAdapter {
        &self.adapter
    }
}

impl Default for GpuSampler {
    fn default() -> Self {
        Self::new()
    }
}
