// 代码风格鸿蒙化
// USD 未涉及：案例清单与总声明函数只汇总两份声明，不碰 USD 场景。
//! 是什么：**案例清单与总声明**——两个案例，按窗口里 `1` / `2` 的顺序排列：
//!
//! | 序号 | 案例 | 视图 | 导出文件 | 声明函数 |
//! | --- | --- | --- | --- | --- |
//! | 1 | 最小案例 | `y = sin(x)`（一条正弦曲线） | `minimal.svg`（**只要这一张图**） | [`crate::minimal_cases::minimal_case`] |
//! | 2 | 综合案例 | `2×3 综合图`（六面板 + 三维螺旋线） | `composite.svg` + `composite.png` | [`crate::composite_cases::composite_case`] |
//!
//! 引用方向：`main.rs ── declaration ──▶ cases.rs ──▶ minimal_cases.rs / composite_cases.rs ──▶ data.rs`；
//! `main.rs` 只引用 [`declaration`]，不直接调用各个案例函数。

use geom23_studio::charts::ChartShow;

use crate::{composite_cases, minimal_cases};

/// 案例清单名称（按 `1` / `2` 的顺序，与 [`declaration`] 里的案例一一对应）。
pub const CASE_NAMES: [&str; 2] = ["最小案例", "综合案例"];

/// 总声明函数：交给 `main.rs` 的 `Studio::charts(declaration)`——
/// 最小案例（只导出一张图 `minimal.svg`）+ 综合案例（2×3 综合图 `composite.svg` + `composite.png`）。
#[must_use]
pub fn declaration() -> ChartShow {
    ChartShow::new()
        .case(minimal_cases::minimal_case())
        .case(composite_cases::composite_case())
}
