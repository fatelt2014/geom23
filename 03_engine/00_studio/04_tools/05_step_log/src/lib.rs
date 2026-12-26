// 代码风格鸿蒙化
// USD 未涉及：只数毫秒、只印表格，不认场景
//! `step_log` 库：V2 `02_engine/perf/step_log` 迁入 V3 的步骤耗时小工具（零三方依赖）。
//!
//! 模块分工：
//! - [`log`]：[`StepLog`] 打点账本（`timed / add_stage / push / measure / measure_ok`），
//!   同时是契约 [`geom23_contracts::diagnostics::Diagnostics`] 的终端实现（`sample / outcome / span` 落到同一张表）。
//! - [`table`]：终端表格排版（中文按两列宽对齐）。
//! - [`samples`]：原始读数聚合（`step_log --stdin` 用：逐步骤取中位数 / 均值 / 最小 / 最大）。

#[path = "01_core/01_log.rs"]
pub mod log;
#[path = "01_core/03_samples.rs"]
pub mod samples;
#[path = "01_core/02_table.rs"]
pub mod table;

pub use log::{line_of, ms_of, print_stages, print_stages_if_env, Stage, Step, StepLog};
pub use samples::{parse_line, Aggregator, SampleSummary};
pub use table::display_width;
