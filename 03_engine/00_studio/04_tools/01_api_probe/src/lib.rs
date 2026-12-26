//! `api_probe` 库：把「探针清单 + 量法 + 打表」暴露给同目录的另外两个工具。
//!
//! 为什么拆库：`02_api_bench` 要用同一份 `CASES` 采分布，`03_coverage` 要用同一份
//! `CASES` 做清单差集。清单只能有一份——两份就会漂，覆盖率立刻变谎话。
//!
//! 模块分工：
//! - [`args`]：解析参数，不认识业务。
//! - [`width`]：终端显示宽度（中文占两列）。
//! - [`probe`]：量法（批量 / 单次 / 兜 panic / 防折叠）。
//! - [`registry`]：清单（有哪些 API、各跑多少次、怎么调）。
//! - [`sink`]：契约 `Diagnostics` 的终端实现（读数上报口只有这一份）。
//! - [`table`]：排版，不做测量。

#[path = "00_cli/01_args.rs"]
pub mod args;
#[path = "01_core/01_probe.rs"]
pub mod probe;
#[path = "01_core/02_registry.rs"]
pub mod registry;
#[path = "01_core/03_sink.rs"]
pub mod sink;
#[path = "02_report/01_table.rs"]
pub mod table;
#[path = "01_core/00_width.rs"]
pub mod width;
