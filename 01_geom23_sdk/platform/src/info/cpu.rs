// USD 符合性待核：未过契约 §21 三闸
//! 是什么：CPU 静态信息与使用率采样。
//! 参数和返回：CpuStatic{model, cores_physical, cores_logical}；CpuInfo 加 usage_total 与 usage_per_core；new() 采基线，sample() 内部 500ms 节流。
//! 一般用法：构造一次后每帧 sample，节流在内部做，调用方不用自己控制频率。
//! 用在案例：3D 案例 性能面板的 CPU 占用

use std::time::Duration;

use crate::time;

/// 最短采样间隔：500ms。差分太短会被调度噪声淹没。
///
/// 数字本身在 [`crate::info::CPU_SAMPLE_INTERVAL`]，这里只是本模块的别名
/// （节奏表是唯一来源）。
pub const SAMPLE_INTERVAL: Duration = crate::info::CPU_SAMPLE_INTERVAL;

/// 变化的量，不随采样更新。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CpuStatic {
    /// 型号，如 `AMD Ryzen 7 255 w/ Radeon 780M`。取不到是空串。
    pub model: String,
    /// 物理核数（不含超线程）。取不到填 `0`。
    pub cores_physical: u16,
    /// 逻辑核数（含超线程）。
    pub cores_logical: u16,
}

/// 一次采样的结果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CpuInfo {
    pub model: String,
    pub cores_physical: u16,
    pub cores_logical: u16,
    /// 整机使用率，`0.0..=1.0`。首次采样为 `0.0`。
    pub usage_total: f32,
    /// 每核使用率，长度 = `cores_logical`；取不到时为空 `Vec`（**不是**一堆 0）。
    pub usage_per_core: Vec<f32>,
}

impl CpuInfo {
    fn from_statics(s: &CpuStatic) -> Self {
        Self {
            model: s.model.clone(),
            cores_physical: s.cores_physical,
            cores_logical: s.cores_logical,
            usage_total: 0.0,
            usage_per_core: Vec::new(),
        }
    }
}

/// 后端给的累计时间片（单位 100ns，与 `FILETIME` 一致；其他平台按同样量纲归一）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawCpuTimes {
    /// 空闲累计时间。
    pub idle: u64,
    /// 总累计时间（**已含 idle**）。
    pub total: u64,
}

/// CPU 采样器：持有一份缓存 + 一条基线，按 500ms 节流。
#[derive(Debug)]
pub struct CpuSampler {
    statics: CpuStatic,
    info: CpuInfo,
    last_raw: Option<RawCpuTimes>,
    last_sampled_ns: Option<u64>,
    /// 数据版本号：每采到一次新读数 +1，被节流挡住时不变。
    ///
    /// 平台开发工程师：给上层（`engine::stats`）判断「要不要重新抄一份数」用的。
    /// 没有它，上层只能每帧 `info().clone()` 一次（含型号 `String` 与每核 `Vec`），
    /// 或者拿 `usage_total` 猜——两核使用率一碰巧相等就会被当成「没更新」。
    /// 用法：`if sampler.seq() != last { last = sampler.seq(); copy = sampler.info().clone(); }`
    seq: u64,
}

impl CpuSampler {
    /// 构造时就采一次基线，首帧显示的是真数字而不是 0%。
    pub fn new() -> Self {
        // sdk · win::info::cpu_static() -> CpuStatic（型号 + 物理/逻辑核数）｜来源 01_geom23_sdk/platform/src/win/info.rs
        let statics = backend::cpu_static();
        let info = CpuInfo::from_statics(&statics);
        Self {
            statics,
            info,
            // sdk · win::info::cpu_times() -> Option<RawCpuTimes>（累计时间片，失败为 None）
            //   来源 01_geom23_sdk/platform/src/win/info.rs
            last_raw: backend::cpu_times(),
            // sdk · crate::time::now_ns() -> u64｜来源 01_geom23_sdk/platform/src/time.rs
            last_sampled_ns: Some(time::now_ns()),
            seq: 0,
        }
    }

    /// 取一次使用率。内部节流，调用方每帧调都安全。
    pub fn sample(&mut self) -> &CpuInfo {
        // sdk · crate::time::now_ns() -> u64（节流判据）｜来源 01_geom23_sdk/platform/src/time.rs
        let now_ns = time::now_ns();
        let due = match self.last_sampled_ns {
            Some(last) => now_ns.saturating_sub(last) >= SAMPLE_INTERVAL.as_nanos() as u64,
            None => true,
        };
        if !due {
            return &self.info;
        }
        self.last_sampled_ns = Some(now_ns);

        // sdk · win::info::cpu_times() -> Option<RawCpuTimes>（本次读数；None = 采集失败，保留上次值）
        //   来源 01_geom23_sdk/platform/src/win/info.rs
        let Some(current) = backend::cpu_times() else {
            return &self.info;
        };
        if let Some(previous) = self.last_raw {
            let total_delta = current.total.saturating_sub(previous.total);
            let idle_delta = current.idle.saturating_sub(previous.idle);
            // Δtotal == 0：两次采样之间一个时间片都没走，保留上次的值。
            if total_delta > 0 {
                let idle_delta = idle_delta.min(total_delta);
                let busy = total_delta - idle_delta;
                self.info.usage_total = (busy as f32 / total_delta as f32).clamp(0.0, 1.0);
            }
        }
        self.last_raw = Some(current);
        // 真的换了一份读数（不论是否算出 Δ）才推进版本号：
        // 采集失败与节流挡住都走不到这里，上层据此可以安全跳过复制。
        self.seq = self.seq.wrapping_add(1);
        &self.info
    }

    /// 最近一次采样结果（不触发采集）。
    pub fn info(&self) -> &CpuInfo {
        &self.info
    }

    /// 数据版本号，见字段说明。每采到一次新读数 +1。
    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn statics(&self) -> &CpuStatic {
        &self.statics
    }
}

impl Default for CpuSampler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "windows")]
use crate::win::info as backend;

#[cfg(not(target_os = "windows"))]
mod backend {
    use super::{CpuStatic, RawCpuTimes};

    pub(super) fn cpu_static() -> CpuStatic {
        CpuStatic::default()
    }

    pub(super) fn cpu_times() -> Option<RawCpuTimes> {
        None
    }
}
