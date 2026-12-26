// 代码风格鸿蒙化
// USD 未涉及：综合案例声明只有 6 个面板的图表 / 三维曲线配置，不碰 USD 场景。
//! 是什么：**综合案例**的声明（对应 `综合案例.md`）—— 2 行 3 列六个区域（行优先），数据全部来自 [`crate::data`]：
//!
//! | 位置 | 面板 | 声明 |
//! | --- | --- | --- |
//! | 第 1 行第 1 列 | 多条折线图 | 正弦 / 余弦 / 半幅正弦三条曲线 + 图例 + 「峰值」文字箭头标注 |
//! | 第 1 行第 2 列 | 散点图 | 50 个带固定种子噪声的点 + 拟合直线 `y = x/2` |
//! | 第 1 行第 3 列 | 对数坐标图 | 纵轴对数坐标，`y = 2^x`（`x = 1..10`） |
//! | 第 2 行第 1 列 | 柱状图 | 两组各 5 根柱子并排（A / B）+ 图例 |
//! | 第 2 行第 2 列 | 双纵轴图 | 左轴 `x²`、右轴 `√x`（`Chart::build_dual` + `on_right_axis`） |
//! | 第 2 行第 3 列 | 三维曲线 | 螺旋线 `[cos t, sin t, t/(3π)]`（`Curve3d`，窗口里可拖动旋转） |
//!
//! 窗口里（`2` / `[` `]` 切到本案例）：鼠标悬停任意面板数据点显示读数；在三维面板按住拖动旋转；
//! `E` 把整张图导出成 `composite.svg` + `composite.png`（按 `1500 × 900` 设计画幅）。
//! 没有窗口 / 光栅化 / 导出实现（实现全在引擎 `geom23_studio::charts`）。

use geom23_studio::charts::{
    Annotation, AxisSpec, Chart, ChartCase, ChartOptions, ChartView, Color4, CompositeFigure,
    CompositePanel, Curve3d, Point2D, SeriesBinding, SeriesData, SeriesKind, SeriesSpec, Theme,
};

use crate::data;

/// 综合图导出用设计画幅宽（像素），与 MATLAB 参考脚本 `Position [100 100 1500 900]` 同比例。
pub const DESIGN_WIDTH: f64 = 1500.0;
/// 综合图导出用设计画幅高（像素）。
pub const DESIGN_HEIGHT: f64 = 900.0;
/// 面板间距（像素）。
pub const PANEL_GAP: f64 = 12.0;

/// 综合图各面板的 MATLAB 风格图表选项（500 × 450，带标题）。
fn matlab_options(title: &str) -> ChartOptions {
    ChartOptions::new(500.0, 450.0)
        .theme(Theme::matlab())
        .title(title)
}

/// 把 `(x, y)` 两列数值配成一个折线 / 散点系列绑定（列 0 为横轴、列 1 为纵轴）。
fn series(name: &str, kind: SeriesKind, xs: &[f64], ys: &[f64]) -> SeriesBinding {
    let spec = SeriesSpec::new(name, kind, 0, 1).expect("声明里的系列名非空、两列不同");
    let points = SeriesData::from_xy(xs, ys).expect("综合案例数据必须合法（等长且为有限值）");
    SeriesBinding::new(spec, points)
}

/// 装配单纵轴图表（轴 / 系列 / 选项不合法时直接报错，声明是静态的、不应失败）。
fn chart(options: ChartOptions, x: AxisSpec, y: AxisSpec, series: Vec<SeriesBinding>) -> Chart {
    Chart::build(options, x, y, series).expect("声明里的图表配置（轴 / 系列 / 选项）必须合法")
}

/// 第 1 行第 1 列：多条折线图（`sin` / `cos` / `sin/2`，带图例），并在正弦峰值处标注「峰值」+ 箭头。
#[must_use]
pub fn multi_line_chart() -> Chart {
    let xs = data::line_x();
    // 标注目标取正弦峰值点（x ≈ 1.587, y = 1.0），文字放在 (1.6, 0.5) 处、箭头从文字指向峰值。
    let peak_x = xs[25];
    chart(
        matlab_options("正弦与余弦").legend(true),
        AxisSpec::linear().title("x"),
        AxisSpec::linear().title("y"),
        vec![
            series("sin", SeriesKind::Line, &xs, &data::sine()),
            series("cos", SeriesKind::Line, &xs, &data::cosine()),
            series("sin/2", SeriesKind::Line, &xs, &data::half_sine()),
        ],
    )
    .annotate(Annotation::new(
        Point2D { x: peak_x, y: 1.0 },
        Point2D { x: 1.6, y: 0.5 },
        "峰值",
    ))
}

/// 第 1 行第 2 列：散点图（50 个带噪声的点）+ 拟合直线 `y = x/2`。
#[must_use]
pub fn scatter_fit_chart() -> Chart {
    let xs = data::scatter_x();
    chart(
        matlab_options("散点与拟合直线").legend(false),
        AxisSpec::linear().title("x"),
        AxisSpec::linear().title("y"),
        vec![
            series("数据点", SeriesKind::Scatter, &xs, &data::scatter_y()),
            series("拟合直线 y = x/2", SeriesKind::Line, &xs, &data::fit_y()),
        ],
    )
}

/// 第 1 行第 3 列：对数坐标图（纵轴为对数坐标，`y = 2^x`，`x = 1..10`）。
#[must_use]
pub fn log_chart() -> Chart {
    chart(
        matlab_options("对数坐标 y = 2^x").legend(false),
        AxisSpec::linear().title("x"),
        AxisSpec::log().title("y（对数）"),
        vec![series(
            "2^x",
            SeriesKind::Line,
            &data::log_x(),
            &data::log_y(),
        )],
    )
}

/// 第 2 行第 1 列：柱状图（两组各 5 根柱子并排，A / B，带图例）。
#[must_use]
pub fn bar_chart() -> Chart {
    let categories = data::BAR_LABELS
        .iter()
        .map(|label| (*label).to_string())
        .collect();
    let xs = data::bar_x();
    chart(
        matlab_options("分组柱状").legend(true),
        AxisSpec::band().categories(categories).title("组"),
        AxisSpec::linear(),
        vec![
            series("A", SeriesKind::Bar, &xs, &data::bar_a()),
            series("B", SeriesKind::Bar, &xs, &data::bar_b()),
        ],
    )
}

/// 第 2 行第 2 列：双纵轴图（左轴 `x²`、右轴 `√x`，各自刻度独立）。
#[must_use]
pub fn dual_axis_chart() -> Chart {
    let xs = data::dual_x();
    let left = series("x²（左轴）", SeriesKind::Line, &xs, &data::dual_left());
    let right_spec = SeriesSpec::new("√x（右轴）", SeriesKind::Line, 0, 1)
        .expect("声明里的系列名非空、两列不同")
        .on_right_axis();
    let right_points = SeriesData::from_xy(&xs, &data::dual_right())
        .expect("综合案例数据必须合法（等长且为有限值）");
    let right = SeriesBinding::new(right_spec, right_points);
    Chart::build_dual(
        matlab_options("双纵轴").legend(true),
        AxisSpec::linear().title("x"),
        AxisSpec::linear().title("左轴 x²"),
        AxisSpec::linear().title("右轴 √x"),
        vec![left, right],
    )
    .expect("双纵轴声明必须合法（左右轴各至少一条系列）")
}

/// 第 2 行第 3 列：三维曲线（螺旋线，200 点；窗口里按住拖动旋转）。
#[must_use]
pub fn spiral_curve() -> Curve3d {
    Curve3d::new(
        data::spiral_points(),
        Theme::matlab().palette[0],
        "三维曲线",
    )
    .axis_labels("x", "y", "z")
}

/// 综合图声明：2 行 3 列六个区域（行优先），导出设计画幅 `1500 × 900`。
#[must_use]
pub fn figure_decl() -> CompositeFigure {
    CompositeFigure::new("综合图", DESIGN_WIDTH, DESIGN_HEIGHT, 2, 3)
        .gap(PANEL_GAP)
        .background(Color4::WHITE)
        .panel(CompositePanel::chart(multi_line_chart()))
        .panel(CompositePanel::chart(scatter_fit_chart()))
        .panel(CompositePanel::chart(log_chart()))
        .panel(CompositePanel::chart(bar_chart()))
        .panel(CompositePanel::chart(dual_axis_chart()))
        .panel(CompositePanel::curve3d(spiral_curve()))
}

/// 综合案例：**1 个案例 / 1 个视图**（2×3 六面板综合图），导出 `composite.svg` + `composite.png`。
#[must_use]
pub fn composite_case() -> ChartCase {
    ChartCase::new("综合案例")
        .view(ChartView::composite("2×3 综合图", figure_decl()).file("composite"))
}
