//! 设备与图形能力信息 + 诊断表（公共层，`平台适配.md` §4 `diagnostics`）。
//!
//! 上报口只有契约一个（`00_契约.md` §10-12「一个名词一处定义」）：计数、耗时、成败、内存
//! 全部走 [`geom23_contracts::diagnostics::Diagnostics`]，本模块不再另立同名 trait——原先那份
//! `DiagnosticsChannel::counter(name, u64)` 与契约 `counter(name, f64)` 同名不同义，已按契约收敛。
//!
//! 本模块只做两件事：
//! 1. 收集「这个进程跑在什么上」：[`DeviceInfo`]（后端名、系统、架构、能力、显示器）；
//! 2. 给面板一个**真表**实现：[`DiagnosticsTable`]，同名指标落同一行（`counter` 覆盖、
//!    `sample` 累加、`outcome` 累计成败），面板直接按行读，不必自己拼两张表。

use geom23_contracts::diagnostics::Diagnostics;
use geom23_contracts::surface::SurfaceCaps;
use geom23_contracts::window::DisplayInfo;

use crate::backend::Backend;

/// 设备与能力快照，诊断面板与日志头都读它。
#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    /// 后端名。
    pub backend: &'static str,
    /// 系统名（`std::env::consts::OS`）。
    pub os: &'static str,
    /// CPU 架构（`std::env::consts::ARCH`）。
    pub arch: &'static str,
    /// Surface 能力快照。
    pub caps: SurfaceCaps,
    /// 显示器集合。
    pub displays: Vec<DisplayInfo>,
}

impl DeviceInfo {
    /// 从后端取基本信息；能力与显示器由调用方在 `Created` 之后补齐。
    pub fn describe(backend: &dyn Backend) -> Self {
        Self {
            backend: backend.name(),
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            ..Self::default()
        }
    }

    /// 补上能力快照。
    pub fn with_caps(mut self, caps: SurfaceCaps) -> Self {
        self.caps = caps;
        self
    }

    /// 补上显示器集合。
    pub fn with_displays(mut self, displays: Vec<DisplayInfo>) -> Self {
        self.displays = displays;
        self
    }
}

/// 一行指标：一个 `name` 一个格子，契约三个上报口都落在这同一行上。
///
/// `counter` 是瞬时量（同名覆盖），`sample_ms` / `samples` 是耗时（同名累加），
/// `calls` / `failures` 是成败计数。面板要「耗时 + 成败」两列对齐时，靠的就是同一行。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiagRow {
    /// 最近一次 `counter` 读数（覆盖，不累加）。
    pub counter: f64,
    /// 累计耗时，毫秒。
    pub sample_ms: f64,
    /// 累计采样次数。
    pub samples: u64,
    /// 累计调用次数（`outcome` / `span`）。
    pub calls: u64,
    /// 失败次数。
    pub failures: u64,
}

impl DiagRow {
    /// 平均耗时，毫秒；没采样过返回零。
    pub fn mean_ms(&self) -> f64 {
        if self.samples == 0 {
            0.0
        } else {
            self.sample_ms / self.samples as f64
        }
    }
}

/// 诊断表：契约 [`Diagnostics`] 的平台侧实现（Provisional，`平台适配.md` §13 四期四端对齐）。
///
/// 平台只负责把表交出去；谁来画面板、谁写 `step_log` 是上层的事。
#[derive(Clone, Debug, Default)]
pub struct DiagnosticsTable {
    info: DeviceInfo,
    rows: Vec<(&'static str, DiagRow)>,
    memory_bytes: u64,
}

impl DiagnosticsTable {
    /// 用设备快照建表。
    pub fn new(info: DeviceInfo) -> Self {
        Self {
            info,
            rows: Vec::new(),
            memory_bytes: 0,
        }
    }

    /// 设备快照。
    pub fn device(&self) -> &DeviceInfo {
        &self.info
    }

    /// 最近一次上报的内存占用，字节。
    pub fn memory_bytes(&self) -> u64 {
        self.memory_bytes
    }

    /// 按名字取一行（面板逐行取用）。
    pub fn row(&self, name: &'static str) -> Option<&DiagRow> {
        self.rows
            .iter()
            .find(|(row_name, _)| *row_name == name)
            .map(|(_, row)| row)
    }

    /// 全部行，按首次上报顺序（面板顺序稳定）。
    pub fn rows(&self) -> &[(&'static str, DiagRow)] {
        &self.rows
    }

    /// 取或建一行。
    fn row_mut(&mut self, name: &'static str) -> &mut DiagRow {
        if let Some(index) = self.rows.iter().position(|(row_name, _)| *row_name == name) {
            return &mut self.rows[index].1;
        }
        let index = self.rows.len();
        self.rows.push((name, DiagRow::default()));
        &mut self.rows[index].1
    }
}

impl Diagnostics for DiagnosticsTable {
    fn counter(&mut self, name: &'static str, value: f64) {
        self.row_mut(name).counter = value;
    }

    fn sample(&mut self, name: &'static str, elapsed_ms: f64) {
        let row = self.row_mut(name);
        row.sample_ms += elapsed_ms;
        row.samples += 1;
    }

    fn outcome(&mut self, name: &'static str, ok: bool) {
        let row = self.row_mut(name);
        row.calls += 1;
        if !ok {
            row.failures += 1;
        }
    }

    fn memory(&mut self, bytes: u64) {
        self.memory_bytes = bytes;
    }

    /// 本表本就是「一行一个名字」，覆盖默认实现只为少走一趟查找。
    fn span(&mut self, name: &'static str, elapsed_ms: f64, ok: bool) {
        let row = self.row_mut(name);
        row.sample_ms += elapsed_ms;
        row.samples += 1;
        row.calls += 1;
        if !ok {
            row.failures += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_fills_platform_fields() {
        let info = DeviceInfo::describe(&crate::backend::NullBackend::new());
        assert_eq!(info.backend, "null");
        assert_eq!(info.os, std::env::consts::OS);
        assert!(!info.arch.is_empty());
    }

    #[test]
    fn table_keeps_one_row_per_name() {
        let mut table = DiagnosticsTable::new(DeviceInfo::default());
        table.counter("resident_meshes", 12.0);
        table.sample("frame", 8.0);
        table.sample("frame", 10.0);
        table.outcome("frame", true);
        table.outcome("frame", false);
        table.memory(64 << 20);

        let frame = table.row("frame").expect("frame 一行");
        assert_eq!(frame.samples, 2);
        assert_eq!(frame.sample_ms, 18.0);
        assert_eq!(frame.mean_ms(), 9.0);
        assert_eq!(frame.calls, 2);
        assert_eq!(frame.failures, 1);
        assert_eq!(table.row("resident_meshes").unwrap().counter, 12.0);
        assert_eq!(table.memory_bytes(), 64 << 20);
        // 三个口落在同一行：不会长出第二行同名指标。
        assert_eq!(table.rows().len(), 2);
    }

    #[test]
    fn span_reports_time_and_outcome_on_the_same_row() {
        let mut table = DiagnosticsTable::new(DeviceInfo::default());
        table.span("12_gpu_submit", 1.5, true);
        table.span("12_gpu_submit", 0.5, false);

        let row = table.row("12_gpu_submit").expect("span 一行");
        assert_eq!(row.sample_ms, 2.0);
        assert_eq!(row.samples, 2);
        assert_eq!(row.calls, 2);
        assert_eq!(row.failures, 1);
    }

    #[test]
    fn counter_overwrites_instead_of_accumulating() {
        let mut table = DiagnosticsTable::new(DeviceInfo::default());
        table.counter("dropped_inputs", 3.0);
        table.counter("dropped_inputs", 1.0);
        assert_eq!(table.row("dropped_inputs").unwrap().counter, 1.0);
    }
}
