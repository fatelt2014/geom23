// 代码风格鸿蒙化
// USD 未涉及：综合图声明只有 2×3 六个坐标区的图表 / 三维曲线配置，不碰 USD 场景。
//! 是什么：**最复杂 viz 案例**（`viz最复杂案例.md`）的综合图声明 —— 2 行 3 列六个坐标区（行优先），
//! 数据全部来自 [`crate::data`]：
//!
//! | 位置 | 面板 | 声明 |
//! | --- | --- | --- |
//! | 1 行 1 列 | 多条曲线（[`panel_curves`]） | `sin` / `cos` / `0.5 sin`，线宽突出 2.5，圆 / 方 / 三角标记 |
//! | 1 行 2 列 | 散点与拟合线（[`panel_scatter`]） | 50 个带噪声的点（圆标记）+ 拟合直线 `y = 0.5x + 2`（线宽 2.5） |
//! | 1 行 3 列 | 柱状（[`panel_bars`]） | 8 个类别（分带横轴）、两组各 8 根柱（A / B） |
//! | 2 行 1 列 | 阶梯与面积（[`panel_step_area`]） | 阶梯线（线宽 2.5，圆标记）+ 填充区域 |
//! | 2 行 2 列 | 对数与双纵轴（[`panel_log`]） | 横轴对数、左纵轴线性 `2^x`、右纵轴对数 `ln x`（`Chart::build_dual`） |
//! | 2 行 3 列 | 三维曲线（[`panel_curve3d`]） | 200 点螺旋线（[`axes3d`] 三个线性轴，窗口里可拖动旋转） |
//!
//! 主题 [`theme`]：七种 MATLAB 曲线色依次循环、线宽普通 1.5 / 突出 2.5、标记圆→方→三角→菱形循环、
//! 字号标题 18 / 轴名 14 / 刻度 12 / 图例 12、横纵浅灰网格、白底 + 坐标区细边框。
//!
//! 视图（[`declaration`]）：`overview`（六区全显）/ `row1`（第 1 行三区）/ `row2`（第 2 行三区）/
//! `large`（[`composite_large`]：第一条曲线区放 20 条曲线 × 10000 个点），导出文件名分别是
//! `composite_overview` / `composite_row1` / `composite_row2` / `composite_large`。
//!
//! 窗口 / 缩放 / 平移 / 图例显隐 / 读数 / 光栅化 / 导出全在引擎 `geom23_studio::charts`。

use geom23_studio::charts::{
    AxisSpec, Chart, ChartCase, ChartOptions, ChartView, Color4, CompositeFigure, CompositePanel,
    Curve3d, Marker, SeriesBinding, SeriesData, SeriesKind, SeriesSpec, Theme,
};

use crate::data;

/// 导出大图（overview / large）的设计画幅宽（像素，3 列 × 500）。
pub const DESIGN_WIDTH: f64 = 1500.0;
/// 导出大图（overview / large）的设计画幅高（像素，2 行 × 450）。
pub const DESIGN_HEIGHT: f64 = 900.0;
/// 单行视图（row1 / row2）与单面板图表的设计画幅高（像素，1 行 × 450）。
pub const ROW_HEIGHT: f64 = 450.0;
/// 单个坐标区的设计宽（像素）。
pub const PANEL_WIDTH: f64 = 500.0;
/// 单个坐标区的设计高（像素）。
pub const PANEL_HEIGHT: f64 = 450.0;
/// 面板间距（像素）。
pub const PANEL_GAP: f64 = 12.0;

/// 主题：普通曲线线宽 1.5（规格「普通 1.5」）。
pub const LINE_WIDTH_NORMAL: f64 = 1.5;
/// 主题：突出曲线线宽 2.5（规格「突出 2.5」）。
pub const LINE_WIDTH_EMPHASIS: f64 = 2.5;
/// 主题：图表标题字号 18。
pub const TITLE_SIZE: f64 = 18.0;
/// 主题：坐标轴名字号 14。
pub const AXIS_TITLE_SIZE: f64 = 14.0;
/// 主题：刻度标签字号 12。
pub const TICK_LABEL_SIZE: f64 = 12.0;
/// 主题：图例字号 12。
pub const LEGEND_SIZE: f64 = 12.0;
/// 主题：曲线调色板颜色数（七色依次循环）。
pub const PALETTE_COLORS: usize = 7;
/// 主题：浅灰网格线颜色（`#D9D9D9`）。
pub const GRID_HEX: u32 = 0xD9_D9_D9;
/// 主题：坐标区细边框颜色（`#B0B0B0`）。
pub const BORDER_HEX: u32 = 0xB0_B0_B0;

/// 主题：MATLAB 七色 + 规格字号 / 浅灰网格 / 白底 + 坐标区细边框。
///
/// 七色调色板沿用 [`Theme::matlab`]：`#0072BD #D95319 #EDB120 #7E2F8E #77AC30 #4DBEEE #A2142F`。
#[must_use]
pub fn theme() -> Theme {
    Theme {
        title_size: TITLE_SIZE,
        axis_title_size: AXIS_TITLE_SIZE,
        tick_label_size: TICK_LABEL_SIZE,
        legend_size: LEGEND_SIZE,
        grid_color: geom23_studio::charts::srgb_hex(GRID_HEX),
        border_color: Some(geom23_studio::charts::srgb_hex(BORDER_HEX)),
        ..Theme::matlab()
    }
}

/// 一对线性坐标轴（横轴 `x`、纵轴 `y`），各面板自动求数据域。
#[must_use]
pub fn axes() -> (AxisSpec, AxisSpec) {
    (
        AxisSpec::linear().title("x"),
        AxisSpec::linear().title("y"),
    )
}

/// 对数与双纵轴面板的三根轴：横轴对数、左纵轴线性、右纵轴对数。
#[must_use]
pub fn log_axes() -> (AxisSpec, AxisSpec, AxisSpec) {
    (
        AxisSpec::log().title("x（对数）"),
        AxisSpec::linear().title("左轴 2^x"),
        AxisSpec::log().title("右轴 ln x（对数）"),
    )
}

/// 三维曲线面板的三个线性轴名 `[x, y, z]`（`Curve3d::axis_labels` 用）。
#[must_use]
pub fn axes3d() -> [String; 3] {
    [
        String::from("x"),
        String::from("y"),
        String::from("z"),
    ]
}

/// 面板图表选项：设计尺寸 500 × 450 + [`theme`] + 标题 + 图例开关。
fn options(title: &str, legend: bool) -> ChartOptions {
    ChartOptions::new(PANEL_WIDTH, PANEL_HEIGHT)
        .theme(theme())
        .title(title)
        .legend(legend)
}

/// 两列 `(x, y)` 数据配成系列绑定；系列非法时声明阶段直接报错（静态声明不应失败）。
fn binding(spec: SeriesSpec, xs: &[f64], ys: &[f64]) -> SeriesBinding {
    let points = SeriesData::from_xy(xs, ys).expect("最复杂 viz 案例数据必须合法（等长且有限）");
    SeriesBinding::new(spec, points)
}

/// 单轴图表装配（轴 / 系列 / 选项不合法时直接报错，静态声明不应失败）。
fn chart(options: ChartOptions, x: AxisSpec, y: AxisSpec, series: Vec<SeriesBinding>) -> Chart {
    Chart::build(options, x, y, series).expect("最复杂 viz 案例图表配置必须合法")
}

/// 起一条连续系列（按原始序号 `color_index` 从七色调色板取色，线宽 `width`）。
fn line_spec(
    name: &str,
    kind: SeriesKind,
    color_index: usize,
    width: f64,
    marker: Option<Marker>,
) -> SeriesSpec {
    let mut spec = SeriesSpec::new(name, kind, 0, 1)
        .expect("系列名非空且 x / y 列不同")
        .with_color(theme().series_color(color_index))
        .with_line_width(width);
    if let Some(marker) = marker {
        spec = spec.with_marker(marker);
    }
    spec
}

/// 第 1 行第 1 列：多条曲线（`sin`、`cos`、`0.5 sin`）。
///
/// `sin` 线宽突出 2.5，三条曲线依次用圆 / 方 / 三角标记（原始系列序号 0 / 1 / 2）。
#[must_use]
pub fn panel_curves() -> CompositePanel {
    let (xs, sin) = data::sine();
    let (_, cos) = data::cosine();
    let (_, half) = data::half_sine();
    let (x_axis, y_axis) = axes();
    let chart = chart(
        options("多条曲线", true),
        x_axis,
        y_axis,
        vec![
            binding(
                line_spec("sin", SeriesKind::Line, 0, LINE_WIDTH_EMPHASIS, Some(Marker::cycle(0))),
                &xs,
                &sin,
            ),
            binding(
                line_spec("cos", SeriesKind::Line, 1, LINE_WIDTH_NORMAL, Some(Marker::cycle(1))),
                &xs,
                &cos,
            ),
            binding(
                line_spec("0.5 sin", SeriesKind::Line, 2, LINE_WIDTH_NORMAL, Some(Marker::cycle(2))),
                &xs,
                &half,
            ),
        ],
    );
    CompositePanel::chart(chart)
}

/// 第 1 行第 2 列：散点与拟合线（50 个带噪声的点 + 直线 `y = 0.5x + 2`）。
///
/// 散点用圆标记（序号 0），拟合线用序号 1 的颜色、线宽突出 2.5。
#[must_use]
pub fn panel_scatter() -> CompositePanel {
    let (xs, ys) = data::scatter_points();
    let (fit_xs, fit_ys) = data::fit_line();
    let (x_axis, y_axis) = axes();
    let chart = chart(
        options("散点与拟合线", true),
        x_axis,
        y_axis,
        vec![
            binding(
                line_spec(
                    "带噪声的点",
                    SeriesKind::Scatter,
                    0,
                    LINE_WIDTH_NORMAL,
                    Some(Marker::cycle(0)),
                ),
                &xs,
                &ys,
            ),
            binding(
                line_spec(
                    "拟合线 y = 0.5x + 2",
                    SeriesKind::Line,
                    1,
                    LINE_WIDTH_EMPHASIS,
                    None,
                ),
                &fit_xs,
                &fit_ys,
            ),
        ],
    );
    CompositePanel::chart(chart)
}

/// 第 1 行第 3 列：柱状图（8 个类别、两组各 8 根柱：A / B）。
#[must_use]
pub fn panel_bars() -> CompositePanel {
    let categories: Vec<String> = data::BAR_LABELS
        .iter()
        .map(|label| (*label).to_string())
        .collect();
    let xs = data::bar_x();
    let groups = data::bars();
    let y_axis = AxisSpec::linear().title("值");
    let chart = chart(
        options("柱状图（两组各 8 根）", true),
        AxisSpec::band().categories(categories).title("月份"),
        y_axis,
        vec![
            binding(
                line_spec("A 组", SeriesKind::Bar, 0, LINE_WIDTH_NORMAL, None),
                &xs,
                &groups[0],
            ),
            binding(
                line_spec("B 组", SeriesKind::Bar, 1, LINE_WIDTH_NORMAL, None),
                &xs,
                &groups[1],
            ),
        ],
    );
    CompositePanel::chart(chart)
}

/// 第 2 行第 1 列：阶梯与面积（阶梯线 `SeriesKind::Step` + 填充区域 `SeriesKind::Area`）。
///
/// 阶梯线线宽突出 2.5 并带圆标记（序号 0），面积区域线宽普通 1.5（序号 1）。
#[must_use]
pub fn panel_step_area() -> CompositePanel {
    let (step_xs, step_ys) = data::step();
    let (area_xs, area_ys) = data::area();
    let (x_axis, y_axis) = axes();
    let chart = chart(
        options("阶梯与面积", true),
        x_axis,
        y_axis,
        vec![
            binding(
                line_spec(
                    "阶梯线",
                    SeriesKind::Step,
                    0,
                    LINE_WIDTH_EMPHASIS,
                    Some(Marker::cycle(0)),
                ),
                &step_xs,
                &step_ys,
            ),
            binding(
                line_spec(
                    "面积区域",
                    SeriesKind::Area,
                    1,
                    LINE_WIDTH_NORMAL,
                    None,
                ),
                &area_xs,
                &area_ys,
            ),
        ],
    );
    CompositePanel::chart(chart)
}

/// 第 2 行第 2 列：对数与双纵轴（横轴对数、左纵轴线性 `2^x`、右纵轴对数 `ln x`）。
#[must_use]
pub fn panel_log() -> CompositePanel {
    let (xs, exp_ys) = data::exponential();
    let (_, log_ys) = data::log_curve();
    let (x_axis, left_axis, right_axis) = log_axes();
    let left = binding(
        line_spec(
            "2^x（左轴）",
            SeriesKind::Line,
            0,
            LINE_WIDTH_EMPHASIS,
            Some(Marker::cycle(0)),
        ),
        &xs,
        &exp_ys,
    );
    let right_spec = line_spec(
        "ln x（右轴）",
        SeriesKind::Line,
        1,
        LINE_WIDTH_NORMAL,
        Some(Marker::cycle(1)),
    )
    .on_right_axis();
    let right = binding(right_spec, &xs, &log_ys);
    let chart = Chart::build_dual(
        options("对数与双纵轴", true),
        x_axis,
        left_axis,
        right_axis,
        vec![left, right],
    )
    .expect("对数与双纵轴面板配置必须合法（左右轴各一条系列，值全为正）");
    CompositePanel::chart(chart)
}

/// 第 2 行第 3 列：三维曲线（200 点螺旋线，三个线性轴 `x / y / z`）。
#[must_use]
pub fn panel_curve3d() -> CompositePanel {
    let [label_x, label_y, label_z] = axes3d();
    // 第 6 个面板（序号 5）用七色调色板的第 6 色，与二维面板的色彩循环保持一致。
    let curve = Curve3d::new(data::helix(), theme().series_color(5), "三维曲线")
        .axis_labels(label_x, label_y, label_z);
    CompositePanel::curve3d(curve)
}

/// 综合图：2 行 3 列六个坐标区（行优先），导出设计画幅 `1500 × 900`。
#[must_use]
pub fn composite() -> CompositeFigure {
    CompositeFigure::new("最复杂综合图", DESIGN_WIDTH, DESIGN_HEIGHT, 2, 3)
        .gap(PANEL_GAP)
        .background(Color4::WHITE)
        .panel(panel_curves())
        .panel(panel_scatter())
        .panel(panel_bars())
        .panel(panel_step_area())
        .panel(panel_log())
        .panel(panel_curve3d())
}

/// 单行综合图：1 行 3 列，导出设计画幅 `1500 × 450`。
fn row_figure(name: &str, panels: [CompositePanel; 3]) -> CompositeFigure {
    let mut figure = CompositeFigure::new(name, DESIGN_WIDTH, ROW_HEIGHT, 1, 3)
        .gap(PANEL_GAP)
        .background(Color4::WHITE);
    for panel in panels {
        figure = figure.panel(panel);
    }
    figure
}

/// 大数据量面板：20 条曲线，每条 10000 个点（七色循环，不画标记，避免 20 万点额外生成标记图元）。
fn large_chart() -> Chart {
    let curves = data::large_curves();
    let palette = theme();
    let series: Vec<SeriesBinding> = curves
        .iter()
        .enumerate()
        .map(|(index, (xs, ys))| {
            let spec = SeriesSpec::new(format!("曲线 {}", index + 1), SeriesKind::Line, 0, 1)
                .expect("大数据量系列名非空且 x / y 列不同")
                .with_color(palette.series_color(index))
                .with_line_width(LINE_WIDTH_NORMAL)
                .without_legend();
            binding(spec, xs, ys)
        })
        .collect();
    let (x_axis, y_axis) = axes();
    chart(options("大数据量：20 条曲线 × 10000 点", false), x_axis, y_axis, series)
}

/// 大数据量视图：2 行 3 列综合图，第一条曲线区换成 20 条曲线 × 10000 个点，其余五区同 [`composite`]。
#[must_use]
pub fn composite_large() -> CompositeFigure {
    CompositeFigure::new("大数据量视图", DESIGN_WIDTH, DESIGN_HEIGHT, 2, 3)
        .gap(PANEL_GAP)
        .background(Color4::WHITE)
        .panel(CompositePanel::chart(large_chart()))
        .panel(panel_scatter())
        .panel(panel_bars())
        .panel(panel_step_area())
        .panel(panel_log())
        .panel(panel_curve3d())
}

/// 综合案例声明：**4 个视图**与导出文件名（`空格` / `←` `→` 轮换）：
///
/// | 视图 | 内容 | 导出文件 |
/// | --- | --- | --- |
/// | `overview` | 六区全显（[`composite`]） | `composite_overview.svg` |
/// | `row1` | 第 1 行三区（多条曲线 / 散点与拟合线 / 柱状） | `composite_row1.svg` |
/// | `row2` | 第 2 行三区（阶梯与面积 / 对数与双纵轴 / 三维曲线） | `composite_row2.svg` |
/// | `large` | 大数据量（[`composite_large`]：20 条曲线 × 10000 点） | `composite_large.svg` |
#[must_use]
pub fn declaration() -> ChartCase {
    ChartCase::new("最复杂综合图（2×3 六坐标区）")
        .view(ChartView::composite("overview", composite()).file("composite_overview"))
        .view(
            ChartView::composite(
                "row1",
                row_figure("第 1 行", [panel_curves(), panel_scatter(), panel_bars()]),
            )
            .file("composite_row1"),
        )
        .view(
            ChartView::composite(
                "row2",
                row_figure("第 2 行", [panel_step_area(), panel_log(), panel_curve3d()]),
            )
            .file("composite_row2"),
        )
        .view(ChartView::composite("large", composite_large()).file("composite_large"))
}
