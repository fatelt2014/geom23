//! 契约 `Diagnostics` 的终端实现：探针把每条读数从这里上报，不再自造一层读数结构。
//!
//! 为什么走契约：耗时与成败的上报口全家族只有一份（`00_doc/00_契约.md` §6，
//! `geom23_contracts::diagnostics::Diagnostics`），面板、`step_log`、本工具都是它的实现方。
//! 工具自己再立一套 `Perf` / `Metric` 名字，就会和第二处漂。
//!
//! 三条口径与契约一致：
//! - [`Diagnostics::sample`] 同名**累加**（一条探针跑 N 次，这里记总毫秒与次数）；
//! - [`Diagnostics::outcome`] 同名**计次**（成功、失败各一列）；
//! - [`Diagnostics::span`] 一次上报「耗时 + 成败」，探针走这条（契约默认实现会连调上面两口，
//!   本实现覆盖它，少走一趟）。
//!
//! 错误文本不进契约（契约只给布尔，见 `error` 模块），仍留在 [`crate::probe::Probe::note`]。

use geom23_contracts::diagnostics::Diagnostics;

/// 一行读数：一个 API 的累计采样与成败计数。
#[derive(Clone, Debug, PartialEq)]
pub struct SinkRow {
    /// API 名，与 `02_API` 清单逐字一致。
    pub name: &'static str,
    /// 上报过多少次。
    pub samples: u64,
    /// 累计毫秒。
    pub total_ms: f64,
    /// 成功次数。
    pub ok: u64,
    /// 失败次数。
    pub failed: u64,
}

impl SinkRow {
    /// 平均毫秒；没采样过给 `None`，不打 0（0 会被读成「很快」）。
    pub fn mean_ms(&self) -> Option<f64> {
        if self.samples == 0 {
            None
        } else {
            Some(self.total_ms / self.samples as f64)
        }
    }

    /// 这一行是否全成功。
    pub fn all_ok(&self) -> bool {
        self.failed == 0
    }
}

/// 终端 sink：一张按名字索引的表。
#[derive(Default)]
pub struct ProbeSink {
    rows: Vec<SinkRow>,
    counters: Vec<(&'static str, f64)>,
    memory_bytes: u64,
}

impl ProbeSink {
    /// 起一张空表。
    pub fn new() -> Self {
        Self::default()
    }

    fn row_mut(&mut self, name: &'static str) -> &mut SinkRow {
        let at = match self.rows.iter().position(|r| r.name == name) {
            Some(at) => at,
            None => {
                self.rows.push(SinkRow {
                    name,
                    samples: 0,
                    total_ms: 0.0,
                    ok: 0,
                    failed: 0,
                });
                self.rows.len() - 1
            }
        };
        &mut self.rows[at]
    }

    /// 读全部行（上报顺序）。
    pub fn rows(&self) -> &[SinkRow] {
        &self.rows
    }

    /// 读计数器（`counter` 口落的瞬时量）。
    pub fn counters(&self) -> &[(&'static str, f64)] {
        &self.counters
    }

    /// 最近一次上报的内存占用。
    pub fn memory_bytes(&self) -> u64 {
        self.memory_bytes
    }

    /// 失败总条数（同一 API 多次失败只算次数）。
    pub fn failed_total(&self) -> u64 {
        self.rows.iter().map(|r| r.failed).sum()
    }

    /// 有没有任何一行失败过。
    pub fn any_failed(&self) -> bool {
        self.rows.iter().any(|r| !r.all_ok())
    }
}

impl Diagnostics for ProbeSink {
    fn counter(&mut self, name: &'static str, value: f64) {
        // 同名覆盖，不累加（契约口径）。
        match self.counters.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.counters.push((name, value)),
        }
    }

    fn sample(&mut self, name: &'static str, elapsed_ms: f64) {
        let row = self.row_mut(name);
        row.samples += 1;
        row.total_ms += elapsed_ms;
    }

    fn outcome(&mut self, name: &'static str, ok: bool) {
        let row = self.row_mut(name);
        if ok {
            row.ok += 1;
        } else {
            row.failed += 1;
        }
    }

    fn memory(&mut self, bytes: u64) {
        self.memory_bytes = bytes;
    }

    /// 覆盖默认实现：一次落到同一行，避免两趟查表。
    fn span(&mut self, name: &'static str, elapsed_ms: f64, ok: bool) {
        let row = self.row_mut(name);
        row.samples += 1;
        row.total_ms += elapsed_ms;
        if ok {
            row.ok += 1;
        } else {
            row.failed += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_lands_one_row_with_time_and_outcome() {
        let mut sink = ProbeSink::new();
        sink.span("math::dot", 0.00265, true);

        let rows = sink.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "math::dot");
        assert_eq!(rows[0].samples, 1);
        assert_eq!(rows[0].ok, 1);
        assert_eq!(rows[0].failed, 0);
        assert!((rows[0].mean_ms().unwrap() - 0.00265).abs() < 1e-12);
        assert!(!sink.any_failed());
    }

    #[test]
    fn same_name_accumulates_and_keeps_failures() {
        let mut sink = ProbeSink::new();
        sink.span("arith::add", 1.0, true);
        sink.span("arith::add", 3.0, false);

        let row = &sink.rows()[0];
        assert_eq!(row.samples, 2);
        assert_eq!(row.ok, 1);
        assert_eq!(row.failed, 1);
        assert!((row.mean_ms().unwrap() - 2.0).abs() < 1e-12);
        assert_eq!(sink.failed_total(), 1);
        assert!(sink.any_failed());
    }

    #[test]
    fn sample_and_outcome_share_the_row_when_called_separately() {
        let mut sink = ProbeSink::new();
        // 契约默认 span 就是这两口，分开调也必须落同一行。
        sink.sample("layout::measure", 0.5);
        sink.outcome("layout::measure", true);

        assert_eq!(sink.rows().len(), 1, "同名不许拆成两行");
        let row = &sink.rows()[0];
        assert_eq!(row.samples, 1);
        assert_eq!(row.ok, 1);
    }

    #[test]
    fn counters_overwrite_and_memory_is_independent() {
        let mut sink = ProbeSink::new();
        sink.counter("mesh.live", 12.0);
        sink.counter("mesh.live", 15.0);
        sink.memory(4096);

        assert_eq!(sink.counters(), &[("mesh.live", 15.0)]);
        assert_eq!(sink.memory_bytes(), 4096);
        assert!(sink.rows().is_empty(), "计数器与内存不许伪造采样行");
        assert_eq!(sink.failed_total(), 0);
    }

    #[test]
    fn mean_is_none_before_any_sample() {
        let mut sink = ProbeSink::new();
        sink.outcome("only-outcome", true);
        let row = &sink.rows()[0];
        assert_eq!(row.samples, 0);
        assert!(row.mean_ms().is_none(), "没采样过不许给 0 ms");
    }
}
