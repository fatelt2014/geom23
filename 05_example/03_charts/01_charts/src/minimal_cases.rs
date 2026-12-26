// 代码风格鸿蒙化
// USD 未涉及：数据绘图案例只声明图表（数据 + 轴 + 系列 + 主题），不碰 USD 场景。
//! 是什么：**最小案例**的声明（对应 `最小案例.md`）——只有一张图：
//!
//! - 一条正弦曲线 `y = sin(x)`（`x` 取 `0..=2π` 等距 100 点，来自 [`crate::data`]）；
//! - 折线图，坐标轴自动确定范围与刻度，带标题和坐标轴名称；
//! - **只导出一张图**：`minimal.svg`（视图 `file("minimal")`）。
//!
//! 没有窗口 / 输入 / 光栅化 / 导出实现（实现全在引擎 `geom23_studio::charts`，由
//! [`crate::cases::declaration`] 汇总交给 `Studio::charts`）。

use geom23_studio::charts::{
    AxisSpec, Chart, ChartCase, ChartOptions, ChartView, SeriesBinding, SeriesData, SeriesKind,
    SeriesSpec, Theme,
};

use crate::data;

/// 最小案例的图：一条正弦曲线（折线），轴范围与刻度自动，标题 + 轴名 `x` / `y`。
#[must_use]
pub fn minimal_chart() -> Chart {
    let points = SeriesData::from_xy(&data::line_x(), &data::sine())
        .expect("最小案例数据必须合法（等长且为有限值）");
    let spec =
        SeriesSpec::new("sin(x)", SeriesKind::Line, 0, 1).expect("声明里的系列名非空、两列不同");
    Chart::build(
        ChartOptions::new(900.0, 520.0)
            .theme(Theme::matlab())
            .title("最小案例：y = sin(x)")
            .legend(false),
        AxisSpec::linear().title("x"),
        AxisSpec::linear().title("y"),
        vec![SeriesBinding::new(spec, points)],
    )
    .expect("最小案例的图表配置（轴 / 系列 / 选项）必须合法")
}

/// 最小案例：**1 个案例 / 1 个视图**（`y = sin(x)`），开窗即导出唯一一张图 `minimal.svg`。
#[must_use]
pub fn minimal_case() -> ChartCase {
    ChartCase::new("最小案例").view(ChartView::new("y = sin(x)", minimal_chart()).file("minimal"))
}
