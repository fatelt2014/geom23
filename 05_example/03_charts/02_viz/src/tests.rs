// 代码风格鸿蒙化
// USD 未涉及：本文件是案例的测试，只检查声明 / 数据 / 主题的纯数值与结构，不碰 USD 场景。
//! 是什么：**最复杂 viz 案例**的测试（`cargo test -p geom23-example-viz`）：
//!   - 视图：综合案例 4 个视图（`overview` / `row1` / `row2` / `large`），导出文件名互不重复；
//!   - 综合图：2 行 3 列共 6 个坐标区；row1 / row2 各 1 行 3 列；
//!   - 第 5 个坐标区：横轴对数、左纵轴线性、右纵轴对数（两个纵轴）；
//!   - 第 6 个坐标区：三维曲线（三个线性轴，200 个点的螺旋线）；
//!   - 大数据量视图：2×3 综合图，含 20 条曲线、每条 10000 个点；
//!   - 主题：七色调色板、线宽普通 1.5 / 突出 2.5、字号 18 / 14 / 12 / 12、浅灰网格、白底细边框；
//!   - 数据：`data.rs` 表中每个函数的点数 / 条数。

use std::collections::HashSet;

use geom23_studio::charts::{
    srgb_hex, AxisSide, Chart, ChartViewContent, Color4, CompositeFigure, CompositePanel, Marker,
    ScaleKind, SeriesKind, Theme,
};

use crate::cases;
use crate::composite;
use crate::data;

/// 取综合案例声明（`composite::declaration`）。
fn decl() -> geom23_studio::charts::ChartCase {
    composite::declaration()
}

/// 取某视图（按名字）的综合图。
fn view_figure(name: &str) -> CompositeFigure {
    let case = decl();
    let view = case
        .views
        .iter()
        .find(|view| view.name == name)
        .unwrap_or_else(|| panic!("缺少视图 {name}"));
    match &view.content {
        ChartViewContent::Composite(figure) => figure.clone(),
        ChartViewContent::Chart(_) => panic!("视图 {name} 应是综合图"),
    }
}

/// 取综合图里第 `index` 个二维面板的图表。
fn panel_chart(figure: &CompositeFigure, index: usize) -> &Chart {
    match &figure.panels[index] {
        CompositePanel::Chart { chart, .. } => chart,
        CompositePanel::Curve3d(_) => panic!("面板 {index} 应是二维图表"),
    }
}

#[test]
fn declaration_has_four_views_with_unique_export_files() {
    let case = decl();
    let names: Vec<&str> = case.views.iter().map(|view| view.name.as_str()).collect();
    assert_eq!(names, ["overview", "row1", "row2", "large"]);
    let files: Vec<Option<&str>> = case.views.iter().map(|view| view.file.as_deref()).collect();
    assert_eq!(
        files,
        [
            Some("composite_overview"),
            Some("composite_row1"),
            Some("composite_row2"),
            Some("composite_large"),
        ]
    );
    let unique: HashSet<&str> = files.iter().flatten().copied().collect();
    assert_eq!(unique.len(), case.views.len(), "4 个视图的导出文件名必须互不重复");
    assert_eq!(unique.len(), 4);
}

#[test]
fn overview_is_two_by_three_with_six_panels() {
    let figure = view_figure("overview");
    assert_eq!((figure.rows, figure.columns), (2, 3));
    assert_eq!(figure.panels.len(), 6);
    assert_eq!(figure.name, composite::composite().name);
    assert_eq!(composite::composite().panels.len(), 6);
    // 前 5 个是二维图表，第 6 个是三维曲线。
    for index in 0..5 {
        assert!(matches!(figure.panels[index], CompositePanel::Chart { .. }));
    }
    assert!(matches!(figure.panels[5], CompositePanel::Curve3d(_)));
}

#[test]
fn row_views_show_their_own_row() {
    let row1 = view_figure("row1");
    assert_eq!((row1.rows, row1.columns), (1, 3));
    assert_eq!(row1.panels.len(), 3);
    assert!(row1.panels.iter().all(|panel| matches!(panel, CompositePanel::Chart { .. })));

    let row2 = view_figure("row2");
    assert_eq!((row2.rows, row2.columns), (1, 3));
    assert_eq!(row2.panels.len(), 3);
    assert!(matches!(row2.panels[0], CompositePanel::Chart { .. }));
    assert!(matches!(row2.panels[1], CompositePanel::Chart { .. }));
    assert!(matches!(row2.panels[2], CompositePanel::Curve3d(_)));
}

#[test]
fn fifth_panel_is_log_x_with_dual_log_y_axes() {
    let figure = view_figure("overview");
    let chart = panel_chart(&figure, 4);
    assert_eq!(chart.x_spec().kind, ScaleKind::Log, "第 5 个坐标区横轴应为对数轴");
    assert_eq!(chart.y_spec().kind, ScaleKind::Linear, "第 5 个坐标区左纵轴应为线性轴");
    let right = chart.y_right_spec().expect("第 5 个坐标区应有右纵轴");
    assert_eq!(right.kind, ScaleKind::Log, "第 5 个坐标区右纵轴应为对数轴");
    assert_eq!(chart.series().len(), 2);
    assert!(
        chart
            .series()
            .iter()
            .any(|binding| binding.spec.axis == AxisSide::Right),
        "应有一条系列挂在右纵轴上"
    );
    assert!(
        chart
            .series()
            .iter()
            .any(|binding| binding.spec.axis == AxisSide::Left),
        "应有一条系列挂在左纵轴上"
    );
    // 对数轴要求数据全为正。
    for binding in chart.series() {
        assert!(binding.data.points().iter().all(|point| point.x > 0.0 && point.y > 0.0));
    }
}

#[test]
fn sixth_panel_is_3d_helix_with_three_axes_and_200_points() {
    let figure = view_figure("overview");
    let CompositePanel::Curve3d(curve) = &figure.panels[5] else {
        panic!("第 6 个坐标区应是三维曲线");
    };
    assert_eq!(curve.points.len(), data::HELIX_POINTS);
    assert_eq!(curve.points.len(), 200);
    assert_eq!(curve.axis_labels, composite::axes3d());
    assert_eq!(curve.axis_labels, ["x", "y", "z"]);
    assert!(curve.points.iter().all(|point| point.iter().all(|v| v.is_finite())));
    // 螺旋 z ∈ [0, 3]、半径 1。
    let last = curve.points[curve.points.len() - 1];
    assert!((last[2] - 3.0).abs() < 1.0e-9);
    for point in &curve.points {
        let radius = (point[0] * point[0] + point[1] * point[1]).sqrt();
        assert!((radius - 1.0).abs() < 1.0e-9);
    }
}

#[test]
fn large_view_has_20_curves_of_10_000_points() {
    let figure = view_figure("large");
    assert_eq!((figure.rows, figure.columns), (2, 3));
    assert_eq!(figure.panels.len(), 6);
    let big = (0..figure.panels.len())
        .filter_map(|index| match &figure.panels[index] {
            CompositePanel::Chart { chart, .. } if chart.series().len() == data::LARGE_CURVE_COUNT => {
                Some(chart)
            }
            _ => None,
        })
        .next()
        .expect("大数据量视图应含 20 条曲线的坐标区");
    assert_eq!(big.series().len(), 20);
    for binding in big.series() {
        assert_eq!(binding.spec.kind, SeriesKind::Line);
        assert_eq!(binding.data.len(), data::LARGE_POINTS_PER_CURVE);
        assert_eq!(binding.data.len(), 10_000);
        assert!(binding.data.points().iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }
}

#[test]
fn theme_matches_spec() {
    let theme = composite::theme();
    let matlab = Theme::matlab();
    assert_eq!(theme.palette.len(), composite::PALETTE_COLORS);
    assert_eq!(theme.palette.len(), 7);
    assert_eq!(theme.palette, matlab.palette, "七种曲线颜色应为 MATLAB 七色依次循环");
    // 七色互不相同。
    for i in 0..theme.palette.len() {
        for j in (i + 1)..theme.palette.len() {
            assert_ne!(theme.palette[i], theme.palette[j], "调色板颜色应互不相同");
        }
    }
    assert_eq!(composite::LINE_WIDTH_NORMAL, 1.5);
    assert_eq!(composite::LINE_WIDTH_EMPHASIS, 2.5);
    assert_eq!(theme.title_size, 18.0);
    assert_eq!(theme.axis_title_size, 14.0);
    assert_eq!(theme.tick_label_size, 12.0);
    assert_eq!(theme.legend_size, 12.0);
    assert_eq!(theme.background, Color4::WHITE);
    assert_eq!(theme.grid_color, srgb_hex(composite::GRID_HEX));
    assert_eq!(theme.border_color, Some(srgb_hex(composite::BORDER_HEX)));
    assert_eq!(composite::TITLE_SIZE, 18.0);
    assert_eq!(composite::AXIS_TITLE_SIZE, 14.0);
    assert_eq!(composite::TICK_LABEL_SIZE, 12.0);
    assert_eq!(composite::LEGEND_SIZE, 12.0);
}

#[test]
fn line_widths_and_markers_follow_spec() {
    // 标记循环顺序：圆 → 方 → 三角 → 菱形 → 圆。
    assert_eq!(Marker::cycle(0), Marker::Circle);
    assert_eq!(Marker::cycle(1), Marker::Square);
    assert_eq!(Marker::cycle(2), Marker::Triangle);
    assert_eq!(Marker::cycle(3), Marker::Diamond);
    assert_eq!(Marker::cycle(4), Marker::Circle);

    let figure = composite::composite();
    // 第 1 个坐标区：sin 突出 2.5，cos / 0.5 sin 普通 1.5，标记依次圆 / 方 / 三角。
    let curves = panel_chart(&figure, 0);
    let widths: Vec<f64> = curves.series().iter().map(|b| b.spec.line_width).collect();
    assert_eq!(widths, [2.5, 1.5, 1.5]);
    let markers: Vec<Option<Marker>> = curves.series().iter().map(|b| b.spec.marker).collect();
    assert_eq!(markers, [Some(Marker::Circle), Some(Marker::Square), Some(Marker::Triangle)]);
    // 颜色按七色循环取用。
    for (index, binding) in curves.series().iter().enumerate() {
        assert_eq!(binding.spec.color, Some(composite::theme().series_color(index)));
    }
    // 第 2 个坐标区：散点圆标记，拟合线突出 2.5。
    let scatter = panel_chart(&figure, 1);
    assert_eq!(scatter.series()[0].spec.kind, SeriesKind::Scatter);
    assert_eq!(scatter.series()[0].spec.marker, Some(Marker::Circle));
    assert_eq!(scatter.series()[1].spec.kind, SeriesKind::Line);
    assert_eq!(scatter.series()[1].spec.line_width, 2.5);
    // 第 4 个坐标区：阶梯线 2.5 + 圆标记，面积 1.5。
    let step_area = panel_chart(&figure, 3);
    assert_eq!(step_area.series()[0].spec.kind, SeriesKind::Step);
    assert_eq!(step_area.series()[0].spec.line_width, 2.5);
    assert_eq!(step_area.series()[0].spec.marker, Some(Marker::Circle));
    assert_eq!(step_area.series()[1].spec.kind, SeriesKind::Area);
    assert_eq!(step_area.series()[1].spec.line_width, 1.5);
    // 第 5 个坐标区：左轴 2^x 突出 2.5，右轴 ln x 普通 1.5。
    let log = panel_chart(&figure, 4);
    assert_eq!(log.series()[0].spec.line_width, 2.5);
    assert_eq!(log.series()[1].spec.line_width, 1.5);
    assert_eq!(log.series()[1].spec.axis, AxisSide::Right);
}

#[test]
fn bars_and_log_panels_match_spec() {
    let figure = composite::composite();
    let bars = panel_chart(&figure, 2);
    assert_eq!(bars.x_spec().kind, ScaleKind::Band);
    assert_eq!(bars.x_spec().categories.as_ref().map(Vec::len), Some(8));
    assert_eq!(bars.series().len(), 2);
    assert!(bars.series().iter().all(|b| b.spec.kind == SeriesKind::Bar && b.data.len() == 8));

    let log = panel_chart(&figure, 4);
    assert_eq!(log.x_spec().kind, ScaleKind::Log);
    assert_eq!(log.y_spec().kind, ScaleKind::Linear);
    assert_eq!(log.y_right_spec().map(|axis| axis.kind), Some(ScaleKind::Log));
    assert_eq!(log.series().len(), 2);
    assert!(log.series().iter().all(|b| b.data.len() == 60));
}

#[test]
fn data_points_match_spec() {
    let (xs, ys) = data::sine();
    assert_eq!((xs.len(), ys.len()), (100, 100));
    assert!((ys[25] - 1.0).abs() < 1.0e-3, "sin 在第 25 个采样点（x ≈ π/2）取峰值 ≈ 1");
    let (xs, ys) = data::cosine();
    assert_eq!((xs.len(), ys.len()), (100, 100));
    assert!((ys[0] - 1.0).abs() < 1.0e-9);
    let (xs, ys) = data::half_sine();
    assert_eq!((xs.len(), ys.len()), (100, 100));
    assert!(ys.iter().all(|y| y.abs() <= 0.5 + 1.0e-12));

    let (xs, ys) = data::scatter_points();
    assert_eq!((xs.len(), ys.len()), (50, 50));
    assert!(xs.iter().all(|x| x.is_finite()) && ys.iter().all(|y| y.is_finite()));
    let (fit_xs, fit_ys) = data::fit_line();
    assert_eq!(fit_xs.len(), 2);
    assert_eq!(fit_ys.len(), 2);
    for (x, y) in fit_xs.iter().zip(&fit_ys) {
        assert!((y - (data::FIT_SLOPE * x + data::FIT_INTERCEPT)).abs() < 1.0e-12);
    }

    let groups = data::bars();
    assert_eq!(groups.len(), 2);
    assert!(groups.iter().all(|group| group.len() == 8));
    assert_eq!(data::BAR_LABELS.len(), 8);
    assert_eq!(data::bar_x().len(), 8);

    let (step_xs, step_ys) = data::step();
    assert_eq!(step_xs.len(), 8);
    assert_eq!(step_ys.len(), 8);
    let (area_xs, area_ys) = data::area();
    assert_eq!(area_xs.len(), 40);
    assert_eq!(area_ys.len(), 40);
    assert!(area_ys.iter().all(|y| *y > 0.0), "面积数据应恒为正");

    let (exp_xs, exp_ys) = data::exponential();
    let (log_xs, log_ys) = data::log_curve();
    assert_eq!(exp_xs.len(), 60);
    assert_eq!(exp_ys.len(), 60);
    assert_eq!(log_xs.len(), 60);
    assert_eq!(log_ys.len(), 60);
    assert!(exp_xs.iter().all(|x| *x > 1.0) && log_xs.iter().all(|x| *x > 1.0));
    assert!(exp_ys.iter().all(|y| *y > 0.0) && log_ys.iter().all(|y| *y > 0.0));

    let helix = data::helix();
    assert_eq!(helix.len(), 200);
    assert!(helix.iter().all(|point| point.len() == 3 && point.iter().all(|v| v.is_finite())));

    let large = data::large_curves();
    assert_eq!(large.len(), 20);
    for (xs, ys) in &large {
        assert_eq!((xs.len(), ys.len()), (10_000, 10_000));
    }
}

#[test]
fn case_list_has_six_single_cases_plus_composite() {
    let show = cases::declaration();
    assert_eq!(show.cases.len(), 7);
    assert_eq!(show.cases[6].views.len(), 4);
    // 每个案例 1 个视图、每个视图都有导出文件名且全局唯一。
    let mut files: HashSet<String> = HashSet::new();
    for case in &show.cases {
        assert!(!case.views.is_empty());
        for view in &case.views {
            let file = view.file.clone().expect("每个视图都应指定导出文件名");
            assert!(files.insert(file.clone()), "导出文件名重复：{file}");
        }
    }
    // 6 个单案例各 1 个视图 + 综合案例 4 个视图 = 10 个导出文件。
    assert_eq!(files.len(), 10);
}
