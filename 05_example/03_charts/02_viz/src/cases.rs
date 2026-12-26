// 代码风格鸿蒙化
// USD 未涉及：案例清单只把六个单图案例与综合案例的声明汇总成一份展示声明，不碰 USD 场景。
//! 是什么：**最复杂 viz 案例**的案例清单 —— 案例 1 到 6（六个单坐标区，各自用 [`crate::composite`]
//! 的小图声明包成 1×1 图）与案例 7（[`crate::composite::declaration`] 的 2×3 综合图，4 个视图）。
//!
//! 窗口里用 `1..=7` 直达、`[` `]` 前后切换；每个案例的导出文件名互不重复：
//!
//! | 案例 | 内容 | 面板来源 | 导出文件 |
//! | --- | --- | --- | --- |
//! | 1 | 多条曲线 | [`composite::panel_curves`] | `case1_curves.svg` |
//! | 2 | 散点与拟合线 | [`composite::panel_scatter`] | `case2_scatter.svg` |
//! | 3 | 柱状图 | [`composite::panel_bars`] | `case3_bars.svg` |
//! | 4 | 阶梯与面积 | [`composite::panel_step_area`] | `case4_step_area.svg` |
//! | 5 | 对数与双纵轴 | [`composite::panel_log`] | `case5_log.svg` |
//! | 6 | 三维曲线 | [`composite::panel_curve3d`] | `case6_curve3d.svg` |
//! | 7 | 最复杂综合图（overview / row1 / row2 / large） | [`composite::declaration`] | `composite_overview.svg` 等 4 个 |

use geom23_studio::charts::{
    ChartCase, ChartShow, ChartView, Color4, CompositeFigure, CompositePanel,
};

use crate::composite;
use crate::composite::{
    panel_bars, panel_curve3d, panel_curves, panel_log, panel_scatter, panel_step_area,
};

/// 把单个坐标区面板包成 1×1 综合图视图的案例（设计画幅 500 × 450，窗口里自适应铺满）。
fn single_case(name: &str, file: &str, panel: CompositePanel) -> ChartCase {
    let figure = CompositeFigure::new(name, composite::PANEL_WIDTH, composite::PANEL_HEIGHT, 1, 1)
        .gap(composite::PANEL_GAP)
        .background(Color4::WHITE)
        .panel(panel);
    ChartCase::new(name).view(ChartView::composite(name, figure).file(file))
}

/// 案例 1：多条曲线（`sin` / `cos` / `0.5 sin`）。
#[must_use]
pub fn case_curves() -> ChartCase {
    single_case("多条曲线", "case1_curves", panel_curves())
}

/// 案例 2：散点与拟合线。
#[must_use]
pub fn case_scatter() -> ChartCase {
    single_case("散点与拟合线", "case2_scatter", panel_scatter())
}

/// 案例 3：柱状图（8 个类别、两组各 8 根柱）。
#[must_use]
pub fn case_bars() -> ChartCase {
    single_case("柱状图", "case3_bars", panel_bars())
}

/// 案例 4：阶梯与面积。
#[must_use]
pub fn case_step_area() -> ChartCase {
    single_case("阶梯与面积", "case4_step_area", panel_step_area())
}

/// 案例 5：对数与双纵轴。
#[must_use]
pub fn case_log() -> ChartCase {
    single_case("对数与双纵轴", "case5_log", panel_log())
}

/// 案例 6：三维曲线（螺旋线）。
#[must_use]
pub fn case_curve3d() -> ChartCase {
    single_case("三维曲线", "case6_curve3d", panel_curve3d())
}

/// 全部案例声明：案例 1~6（单坐标区）+ 案例 7（最复杂综合图，4 个视图）。
#[must_use]
pub fn declaration() -> ChartShow {
    ChartShow::new()
        .case(case_curves())
        .case(case_scatter())
        .case(case_bars())
        .case(case_step_area())
        .case(case_log())
        .case(case_curve3d())
        .case(composite::declaration())
}
