// 代码风格鸿蒙化
// USD 未涉及：只认「名字 + 毫秒 + 成败」，不认识渲染器、场景与 USD
//! 步骤耗时账本：[`StepLog`] —— 同一帧里按阶段名累加耗时（`timed / add_stage`），
//! 或按步骤表逐条记（`push / measure / measure_ok`），并打印终端表格。
//!
//! 与契约对齐：`StepLog` 实现了 [`geom23_contracts::diagnostics::Diagnostics`]，
//! `sample` 累加进阶段表、`span / outcome` 记进步骤表——读数上报口全仓只有这一份，
//! 工具不再另立 `Perf` / `Metric` 一类名词（沿用 V2 `geom23_perf_step_log` 的用法口径）。

use std::time::Instant;

use geom23_contracts::diagnostics::Diagnostics;

use crate::table::print_rows;

/// 一步的耗时读数（毫秒）：阶段名 + 本帧该步墙钟耗时。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stage {
    /// 步骤名（含序号，如 `05 合成`）。
    pub name: &'static str,
    /// 本帧该步墙钟耗时（毫秒）。
    pub ms: f32,
}

/// 一条步骤记录（步骤表：带名字 / 耗时 / 成功与否 / 备注）。
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// 步骤名。
    pub name: String,
    /// 耗时（毫秒）。
    pub ms: f32,
    /// 是否成功。
    pub ok: bool,
    /// 备注（失败原因等；空串视同没有）。
    pub note: Option<String>,
}

/// 一条执行链的步骤日志。
pub struct StepLog {
    label: String,
    steps: Vec<Step>,
    stages: Vec<Stage>,
    counters: Vec<(&'static str, f64)>,
    memory_bytes: u64,
}

impl Default for StepLog {
    fn default() -> Self {
        Self::new("步骤")
    }
}

impl StepLog {
    /// 起一本账：`label` 是打印在表头的链路名（如 `"10_graphic_2d 帧循环"`）。
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            steps: Vec::new(),
            stages: Vec::new(),
            counters: Vec::new(),
            memory_bytes: 0,
        }
    }

    /// 账本名（表头用）。
    pub fn label(&self) -> &str {
        &self.label
    }

    /// 清空本帧的阶段与步骤（跨帧复用时先调它）；`counters` / `memory` 一并清。
    pub fn reset(&mut self) {
        self.stages.clear();
        self.steps.clear();
        self.counters.clear();
        self.memory_bytes = 0;
    }

    /// 累加一段阶段耗时：同名阶段直接相加，不新起一行。
    pub fn add_stage(&mut self, name: &'static str, ms: f32) {
        if let Some(stage) = self.stages.iter_mut().find(|stage| stage.name == name) {
            stage.ms += ms;
        } else {
            self.stages.push(Stage { name, ms });
        }
    }

    /// 包一段逻辑并把它记进阶段耗时（**只累加阶段，不进步骤表**，适合每帧都跑的流水线）。
    pub fn timed<T>(&mut self, name: &'static str, f: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let out = f();
        let ms = started.elapsed().as_secs_f64() as f32 * 1e3;
        self.add_stage(name, ms);
        out
    }

    /// 本帧的阶段耗时（按首次出现顺序）。
    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }

    /// 契约 `counter` 上报过的瞬时量（同名覆盖，按首次出现顺序）。
    pub fn counters(&self) -> &[(&'static str, f64)] {
        &self.counters
    }

    /// 最近一次 `memory` 上报的字节数（没报过为 0）。
    pub fn memory_bytes(&self) -> u64 {
        self.memory_bytes
    }

    /// 记一步（步骤表：带成功与否与备注，打表时逐行印）。
    pub fn push(&mut self, name: impl Into<String>, ms: f32, ok: bool, note: Option<String>) {
        self.steps.push(Step {
            name: name.into(),
            ms,
            ok,
            note,
        });
    }

    /// 包一段**可能失败**的逻辑，成功与否连同耗时一起记进步骤表。
    ///
    /// # Errors
    ///
    /// 原样返回 `f` 的错误文本（同时记 `ok = false` 与备注）。
    pub fn measure<T, E: ToString>(
        &mut self,
        name: impl Into<String>,
        f: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let started = Instant::now();
        let out = f();
        let ms = started.elapsed().as_secs_f64() as f32 * 1e3;
        match &out {
            Ok(_) => self.push(name, ms, true, None),
            Err(why) => self.push(name, ms, false, Some(why.to_string())),
        }
        out
    }

    /// 包一段**不会失败**的逻辑，耗时记进步骤表。
    pub fn measure_ok<T>(&mut self, name: impl Into<String>, f: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let out = f();
        let ms = started.elapsed().as_secs_f64() as f32 * 1e3;
        self.push(name, ms, true, None);
        out
    }

    /// 步骤表（带名字 / 耗时 / 成败 / 备注）。
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// **取数就传一个名字**：按阶段 / 步骤名取本帧毫秒数，没测到给 `None`。
    ///
    /// 面板侧只写 `log.ms("05 合成")`，不用认识记录结构；`None` 展示成 `--`（未测 ≠ 0）。
    pub fn ms(&self, name: &str) -> Option<f32> {
        if let Some(stage) = self.stages.iter().find(|stage| stage.name == name) {
            return Some(stage.ms);
        }
        self.steps
            .iter()
            .find(|step| step.name == name)
            .map(|step| step.ms)
    }

    /// 一行可直接上屏的文字：`"05 合成：12.3 ms"`；没测到就是 `"05 合成：--"`。
    pub fn line(&self, name: &str) -> String {
        line_of(&self.stages, name)
    }

    /// 把当前记录打到终端（先阶段表，再步骤表）。
    pub fn print(&self) {
        if !self.stages.is_empty() {
            print_stages(&self.label, &self.stages, true);
        }
        if !self.steps.is_empty() {
            print_rows(&self.label, &self.steps);
        }
    }
}

impl Diagnostics for StepLog {
    fn counter(&mut self, name: &'static str, value: f64) {
        if let Some(entry) = self.counters.iter_mut().find(|entry| entry.0 == name) {
            entry.1 = value;
        } else {
            self.counters.push((name, value));
        }
    }

    fn sample(&mut self, name: &'static str, elapsed_ms: f64) {
        self.add_stage(name, elapsed_ms as f32);
    }

    fn outcome(&mut self, name: &'static str, ok: bool) {
        self.push(name, 0.0, ok, None);
    }

    fn memory(&mut self, bytes: u64) {
        self.memory_bytes = bytes;
    }

    /// 耗时 + 成败一次记进步骤表（覆盖默认实现，避免走 `sample` + `outcome` 两处）。
    fn span(&mut self, name: &'static str, elapsed_ms: f64, ok: bool) {
        self.push(name, elapsed_ms as f32, ok, None);
    }
}

/// 阶段列表里按名字取毫秒。
pub fn ms_of(stages: &[Stage], name: &str) -> Option<f32> {
    stages
        .iter()
        .find(|stage| stage.name == name)
        .map(|stage| stage.ms)
}

/// 阶段列表里按名字取一行上屏文字：`"05 合成：12.3 ms"`，没测到就是 `"05 合成：--"`。
pub fn line_of(stages: &[Stage], name: &str) -> String {
    match ms_of(stages, name) {
        Some(ms) => format!("{name}：{ms:.1} ms"),
        None => format!("{name}：--"),
    }
}

/// 由已有阶段列表打印（`ok` = 这一帧整体算不算过）。
pub fn print_stages(label: &str, stages: &[Stage], ok: bool) {
    let rows: Vec<Step> = stages
        .iter()
        .map(|stage| Step {
            name: stage.name.to_owned(),
            ms: stage.ms,
            ok,
            note: None,
        })
        .collect();
    print_rows(label, &rows);
}

/// 环境变量 `GEOM23_STEP_LOG` 打开时才打印（默认不吵终端）。
pub fn print_stages_if_env(label: &str, stages: &[Stage], ok: bool) {
    if std::env::var_os("GEOM23_STEP_LOG").is_some() {
        print_stages(label, stages, ok);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_stage_accumulates_instead_of_adding_rows() {
        let mut log = StepLog::new("帧循环");
        log.add_stage("03 适配", 1.0);
        log.add_stage("03 适配", 2.5);
        log.add_stage("04 采样", 0.5);
        assert_eq!(log.stages().len(), 2, "同名阶段要合并成一行");
        assert!((log.stages()[0].ms - 3.5).abs() < 1e-4, "同名阶段耗时相加");
        assert_eq!(log.stages()[0].name, "03 适配");
    }

    #[test]
    fn timed_and_measure_land_in_different_tables() {
        let mut log = StepLog::new("冒烟");
        let value = log.timed("01 准备", || 7);
        assert_eq!(value, 7);
        assert_eq!(log.stages().len(), 1);
        assert!(log.steps().is_empty(), "timed 只进阶段表");
        let good: Result<u8, String> = log.measure("02 出图", || Ok(1));
        assert!(good.is_ok());
        assert_eq!(log.steps().len(), 1);
        let bad: Result<u8, String> = log.measure("03 收尾", || Err("失败".to_owned()));
        assert!(bad.is_err());
        assert!(!log.steps()[1].ok, "失败步骤要记 ok = false");
        assert_eq!(log.steps()[1].note.as_deref(), Some("失败"));
        log.reset();
        assert!(log.stages().is_empty() && log.steps().is_empty());
    }

    #[test]
    fn one_name_is_enough_to_read_a_panel_row() {
        let mut log = StepLog::new("10_graphic_2d 帧循环");
        log.add_stage("05 合成", 12.34);
        assert_eq!(log.ms("05 合成"), Some(12.34));
        assert_eq!(log.ms("06 编码"), None);
        assert_eq!(log.line("05 合成"), "05 合成：12.3 ms");
        assert_eq!(log.line("06 编码"), "06 编码：--");
        assert_eq!(ms_of(log.stages(), "05 合成"), Some(12.34));
        assert_eq!(line_of(log.stages(), "06 编码"), "06 编码：--");
    }

    #[test]
    fn diagnostics_port_lands_on_the_same_ledger() {
        let mut log = StepLog::new("契约口径");
        log.counter("缓存命中", 6.0);
        log.counter("缓存命中", 5.0);
        log.sample("05 合成", 2.0);
        log.sample("05 合成", 3.0);
        log.span("06 编码", 1.5, true);
        log.outcome("07 上屏", false);
        log.memory(64 << 20);

        assert_eq!(log.counters(), &[("缓存命中", 5.0)], "counter 同名覆盖");
        assert_eq!(log.memory_bytes(), 64 << 20);
        let stage = log
            .stages()
            .iter()
            .find(|stage| stage.name == "05 合成")
            .expect("阶段");
        assert!((stage.ms - 5.0).abs() < 1e-4, "sample 按名累加");
        let span = log
            .steps()
            .iter()
            .find(|step| step.name == "06 编码")
            .expect("span 一条");
        assert!(span.ok && (span.ms - 1.5).abs() < 1e-4);
        let outcome = log
            .steps()
            .iter()
            .find(|step| step.name == "07 上屏")
            .expect("outcome 一条");
        assert!(!outcome.ok && outcome.ms == 0.0);
        // span 覆盖默认实现：一条记录，不会既进阶段表又进步骤表。
        assert_eq!(log.steps().len(), 2);
    }
}
