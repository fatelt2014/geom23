// USD 符合性待核：未过契约 §21 三闸
//! 是什么：系统与进程内存。
//! 参数和返回：system_memory() -> MemoryInfo（总量/可用/已用/提交）；process_memory() -> ProcessMemory（rss/虚拟/峰值）。
//! 一般用法：面板显示「进程占用 / 系统总量」两个数，不要只给百分比。
//! 用在案例：3D 案例 性能面板的内存读数

use std::time::Duration;

use crate::time;

/// 最短采样间隔：500ms。内存系统调用便宜，但数字跳太快没法看，节奏与 CPU 一致。
///
/// 数字本身在 [`crate::info::MEMORY_SAMPLE_INTERVAL`]，这里只是本模块的别名
/// （节奏表是唯一来源）。
pub const SAMPLE_INTERVAL: Duration = crate::info::MEMORY_SAMPLE_INTERVAL;

/// 进程内存快照（工作集口径）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessMemory {
    /// 工作集（Working Set）字节数。含共享 DLL 页，与任务管理器「私有工作集」差 20%～40%。
    /// 取不到为 `0`。
    pub rss: u64,
    /// 虚拟提交量（Windows `PagefileUsage`）字节数。取不到为 `0`。
    pub virtual_size: u64,
    /// 峰值工作集（`PeakWorkingSetSize`）字节数。取不到为 `0`。
    pub peak_rss: u64,
}

/// 一次内存采样：系统总量/可用/提交 + 本进程工作集三项。
///
/// 全部字节、`u64`；采集失败的字段保持 `0`（上层解读为「取不到」，不许显示成 0 MB）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryInfo {
    /// 物理内存总量，字节。`0` = 取不到。
    pub total_bytes: u64,
    /// 系统可用物理内存，字节。`0` = 取不到。
    pub available_bytes: u64,
    /// 已用物理内存 = `total - available`（含可回收缓存，口径见模块文档第 3 条）。
    pub used_bytes: u64,
    /// 提交上限（Windows 提交内存上限，含页面文件），字节。其他平台为 `0`。
    pub commit_total: u64,
    /// 已提交内存，字节。
    pub commit_used: u64,
    /// 本进程工作集（`ProcessMemory::rss`），字节。
    pub process_rss: u64,
    /// 本进程虚拟提交量（`ProcessMemory::virtual_size`），字节。
    pub process_virtual: u64,
    /// 本进程峰值工作集（`ProcessMemory::peak_rss`），字节。
    pub process_peak_rss: u64,
}

/// 取一次系统内存快照（不含进程分项）。采集失败返回全 0 的结构，不报错。
pub fn system_memory() -> MemoryInfo {
    backend::system_memory()
}

/// 取一次本进程内存快照。采集失败返回全 0 的结构，不报错。
pub fn process_memory() -> ProcessMemory {
    backend::process_memory()
}

/// 内存采样器：持有一份缓存，按 500ms 节流。
///
/// 模式照抄同目录 `cpu.rs` 的 `CpuSampler`：`new()` 先采一次基线（首帧就有数），
/// `sample()` 内部节流，`seq()` 是数据版本号——真的换了一份读数才 +1，
/// 被节流挡住不推进；后端采集失败返回全 0 结构，仍推进一次 seq（上层把 0 归一成 `None`）。
#[derive(Debug)]
pub struct MemorySampler {
    info: MemoryInfo,
    last_sampled_ns: Option<u64>,
    /// 数据版本号：每采到一次新读数 +1，被节流挡住时不变。
    seq: u64,
}

impl MemorySampler {
    /// 构造时就采一次基线，首帧显示的是真数字而不是 0。
    pub fn new() -> Self {
        // sdk · memory::system_memory() -> MemoryInfo（系统总量/可用/提交）
        //   采集失败字段为 0，不返回错误｜来源 01_geom23_sdk/platform/src/info/memory.rs
        let system = system_memory();
        // sdk · memory::process_memory() -> ProcessMemory（工作集/虚拟/峰值）
        //   采集失败字段为 0，不返回错误｜来源 01_geom23_sdk/platform/src/info/memory.rs
        let process = process_memory();
        Self {
            info: merge(system, process),
            // sdk · crate::time::now_ns() -> u64（节流判据）｜来源 01_geom23_sdk/platform/src/time.rs
            last_sampled_ns: Some(time::now_ns()),
            seq: 0,
        }
    }

    /// 取一次内存读数。内部节流，调用方每帧调都安全。
    pub fn sample(&mut self) -> &MemoryInfo {
        // sdk · crate::time::now_ns() -> u64（单调时钟；节流判据）
        //   来源 01_geom23_sdk/platform/src/time.rs
        let now_ns = time::now_ns();
        let due = match self.last_sampled_ns {
            Some(last) => now_ns.saturating_sub(last) >= SAMPLE_INTERVAL.as_nanos() as u64,
            None => true,
        };
        if !due {
            // 节流挡住：不推进时间戳、不推进 seq，上层拿到的还是上次那份缓存。
            return &self.info;
        }
        self.last_sampled_ns = Some(now_ns);

        let system = backend::system_memory();
        let process = backend::process_memory();
        self.info = merge(system, process);
        // 真的换了一份读数才推进版本号：节流挡住走不到这里；后端失败给全 0，
        // 仍推进一次 seq，由上层把 0 归一成 `None`。
        self.seq = self.seq.wrapping_add(1);
        &self.info
    }

    /// 最近一次采样结果（不触发采集）。
    pub fn info(&self) -> &MemoryInfo {
        &self.info
    }

    /// 数据版本号。每采到一次新读数 +1，节流时不变。
    pub fn seq(&self) -> u64 {
        self.seq
    }
}

impl Default for MemorySampler {
    fn default() -> Self {
        Self::new()
    }
}

/// 把系统快照与进程快照合成一份 [`MemoryInfo`]。
fn merge(system: MemoryInfo, process: ProcessMemory) -> MemoryInfo {
    MemoryInfo {
        process_rss: process.rss,
        process_virtual: process.virtual_size,
        process_peak_rss: process.peak_rss,
        ..system
    }
}

#[cfg(target_os = "windows")]
use crate::win::info as backend;

#[cfg(not(target_os = "windows"))]
mod backend {
    use super::{MemoryInfo, ProcessMemory};

    /// 非 Windows 平台暂未接入：字段全 0，由上层解读为「取不到」，不报错。
    pub(super) fn system_memory() -> MemoryInfo {
        MemoryInfo::default()
    }

    pub(super) fn process_memory() -> ProcessMemory {
        ProcessMemory::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampler_seq_advances_only_on_fresh_read() {
        let mut sampler = MemorySampler::new();
        let first_seq = sampler.seq();

        // 同一毫秒内连续调：被 500ms 节流挡住，seq 不推进。
        sampler.sample();
        assert_eq!(sampler.seq(), first_seq, "节流挡住不该推进 seq");
        sampler.sample();
        assert_eq!(sampler.seq(), first_seq);

        // 人为把时间戳拨到节流窗口之外，下一次 sample 才推进版本号。
        sampler.last_sampled_ns = None;
        let _ = sampler.sample();
        assert_eq!(sampler.seq(), first_seq.wrapping_add(1));
    }

    #[test]
    fn merge_attaches_process_fields() {
        let system = MemoryInfo {
            total_bytes: 8 << 30,
            available_bytes: 4 << 30,
            used_bytes: 4 << 30,
            commit_total: 16 << 30,
            commit_used: 2 << 30,
            ..MemoryInfo::default()
        };
        let process = ProcessMemory {
            rss: 128 << 20,
            virtual_size: 256 << 20,
            peak_rss: 192 << 20,
        };
        let merged = merge(system, process);
        assert_eq!(merged.total_bytes, 8 << 30);
        assert_eq!(merged.process_rss, 128 << 20);
        assert_eq!(merged.process_virtual, 256 << 20);
        assert_eq!(merged.process_peak_rss, 192 << 20);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn non_windows_backend_is_empty_not_error() {
        // 非 Windows 取不到就全 0：上层写 N/A，不允许编一个默认值。
        assert_eq!(system_memory(), MemoryInfo::default());
        assert_eq!(process_memory(), ProcessMemory::default());
    }
}
