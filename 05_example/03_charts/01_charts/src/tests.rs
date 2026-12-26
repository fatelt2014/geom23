// 代码风格鸿蒙化
// USD 未涉及：测试只检查数值、声明清单与图表渲染结果，不碰 USD 场景。
//! 是什么：**所有案例的测试**（从声明文件移出，集中放这里）——
//! - 数据公式与固定种子噪声（[`crate::data`]）；
//! - 案例清单：2 个案例（最小案例 / 综合案例），各 1 个视图，导出文件名各是什么；
//! - 最小案例：只有一条正弦曲线，自动范围与刻度、标题、轴名，`to_svg` 只输出一个 `<svg>` 根；
//! - 综合案例：2×3 六个面板、峰值标注、散点 50 圆 + 拟合直线、对数纵轴、分组柱（10 根）、
//!   双纵轴（左 `0..100`、右 `0..4`）、三维螺旋线 200 点。

use std::f64::consts::{PI, TAU};

use geom23_studio::charts::{
    ChartViewContent, Color4, CompositePanel, Point2D, Shape, TextAnchor, Theme,
};

use crate::{cases, composite_cases, data, minimal_cases};

fn palette() -> Vec<Color4> {
    Theme::matlab().palette
}

// ───────────────────────────── 声明清单 ─────────────────────────────

#[test]
fn declaration_has_two_cases_with_one_view_each() {
    let show = cases::declaration();
    assert_eq!(show.cases.len(), 2);
    let names: Vec<&str> = show.cases.iter().map(|case| case.name.as_str()).collect();
    assert_eq!(names, cases::CASE_NAMES.to_vec());
    assert_eq!(names, vec!["最小案例", "综合案例"]);
    for case in &show.cases {
        assert_eq!(case.views.len(), 1, "案例「{}」应只有一个视图", case.name);
    }
    // 最小案例：单图视图，导出文件 minimal；综合案例：综合图视图，导出文件 composite
    assert_eq!(show.cases[0].views[0].file.as_deref(), Some("minimal"));
    assert!(matches!(
        show.cases[0].views[0].content,
        ChartViewContent::Chart(_)
    ));
    assert_eq!(show.cases[1].views[0].file.as_deref(), Some("composite"));
    assert!(matches!(
        show.cases[1].views[0].content,
        ChartViewContent::Composite(_)
    ));
}

// ───────────────────────────── 数据 ─────────────────────────────

#[test]
fn line_data_matches_formulas() {
    let xs = data::line_x();
    assert_eq!(xs.len(), data::LINE_POINTS);
    assert_eq!(xs[0], 0.0);
    assert!((xs[data::LINE_POINTS - 1] - TAU).abs() < 1e-12);
    let sine = data::sine();
    let cosine = data::cosine();
    let half = data::half_sine();
    assert_eq!(sine.len(), data::LINE_POINTS);
    assert_eq!(cosine.len(), data::LINE_POINTS);
    assert_eq!(half.len(), data::LINE_POINTS);
    for (index, x) in xs.iter().enumerate() {
        assert!((sine[index] - x.sin()).abs() < 1e-12);
        assert!((cosine[index] - x.cos()).abs() < 1e-12);
        assert!((half[index] - 0.5 * x.sin()).abs() < 1e-12);
    }
    // 正弦峰值点（第 26 个点，index 25）：x ≈ 1.587、y = 1.0
    assert!((xs[25] - 0.5 * PI).abs() < 0.05);
    assert!((sine[25] - 1.0).abs() < 1e-3);
}

#[test]
fn scatter_uses_fixed_seed_noise() {
    let a = data::scatter_noise();
    let b = data::scatter_noise();
    assert_eq!(a, b, "固定种子：两次生成必须相同");
    assert_eq!(a.len(), data::SCATTER_POINTS);
    assert!(a.iter().all(|value| (-0.5..0.5).contains(value)));
    let min = a.iter().copied().fold(f64::INFINITY, f64::min);
    let max = a.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert!(max - min > 0.5, "噪声应有起伏：{min}..{max}");
    let xs = data::scatter_x();
    let ys = data::scatter_y();
    let fit = data::fit_y();
    assert_eq!(xs.len(), data::SCATTER_POINTS);
    assert_eq!(ys.len(), data::SCATTER_POINTS);
    assert_eq!(fit.len(), data::SCATTER_POINTS);
    for index in 0..data::SCATTER_POINTS {
        assert!((ys[index] - (xs[index] * 0.5 + a[index])).abs() < 1e-12);
        assert!((fit[index] - xs[index] * 0.5).abs() < 1e-12);
    }
}

#[test]
fn log_bars_dual_and_spiral_data() {
    let lx = data::log_x();
    let ly = data::log_y();
    assert_eq!(lx.len(), 10);
    assert_eq!((lx[0], ly[0]), (1.0, 2.0));
    assert_eq!((lx[9], ly[9]), (10.0, 1024.0));

    let bx = data::bar_x();
    assert_eq!(bx, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    assert_eq!(data::bar_a(), data::BAR_A.to_vec());
    assert_eq!(data::bar_b(), data::BAR_B.to_vec());

    let dx = data::dual_x();
    let left = data::dual_left();
    let right = data::dual_right();
    assert_eq!(dx.len(), 11);
    assert_eq!(left.len(), 11);
    assert_eq!(right.len(), 11);
    assert_eq!((dx[10], left[10]), (10.0, 100.0));
    assert!((right[10] - 10f64.sqrt()).abs() < 1e-12);
    assert_eq!(right[0], 0.0);

    let spiral = data::spiral_points();
    assert_eq!(spiral.len(), data::SPIRAL_POINTS);
    assert_eq!(spiral[0], [1.0, 0.0, 0.0]);
    let last = spiral[data::SPIRAL_POINTS - 1];
    assert!((last[0] - 1.0).abs() < 1e-9);
    assert!(last[1].abs() < 1e-9);
    assert!((last[2] - 2.0).abs() < 1e-12, "z 末值应为 2：{}", last[2]);
    assert!(spiral.iter().all(|p| p.iter().all(|v| v.is_finite())));
}

// ───────────────────────────── 最小案例 ─────────────────────────────

#[test]
fn minimal_case_is_one_sine_curve_exporting_one_svg() {
    let case = minimal_cases::minimal_case();
    assert_eq!(case.name, "最小案例");
    assert_eq!(case.views.len(), 1);
    assert_eq!(case.views[0].file.as_deref(), Some("minimal"));
    assert!(!case.views[0].readout, "最小案例不打开读数");

    let chart = minimal_cases::minimal_chart();
    let scene = chart.render().unwrap();
    // 自动域对齐刻度端点：x 0..8 步长 2；y -1..1 步长 0.5
    assert_eq!(scene.x_axis.domain, (0.0, 8.0));
    assert_eq!(scene.x_axis.ticks.values, vec![0.0, 2.0, 4.0, 6.0, 8.0]);
    assert_eq!(scene.y_axis.domain, (-1.0, 1.0));
    assert_eq!(scene.y_axis.ticks.values, vec![-1.0, -0.5, 0.0, 0.5, 1.0]);
    // 只有一条折线，100 个点
    let polylines: Vec<&Vec<Point2D>> = scene
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Polyline { points, .. } => Some(points),
            _ => None,
        })
        .collect();
    assert_eq!(polylines.len(), 1);
    assert_eq!(polylines[0].len(), data::LINE_POINTS);
    // 标题与坐标轴名称（文字图元）
    let texts: Vec<&str> = scene
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"最小案例：y = sin(x)"));
    assert!(texts.contains(&"x"));
    assert!(texts.contains(&"y"));
    // 不画图例
    assert!(scene.legend.is_empty());

    // 只导出一张图：to_svg 只有一个 <svg> 根
    let svg = chart.to_svg().unwrap();
    assert_eq!(svg.matches("<svg").count(), 1, "最小案例只导出一张 SVG");
    assert!(svg.trim_end().ends_with("</svg>"));
}

// ───────────────────────────── 综合案例 ─────────────────────────────

#[test]
fn composite_declaration_has_six_panels_in_two_rows_by_three_columns() {
    let figure = composite_cases::figure_decl();
    assert_eq!(figure.rows, 2);
    assert_eq!(figure.columns, 3);
    assert_eq!(figure.panels.len(), 6);
    assert_eq!(figure.width, 1500.0);
    assert_eq!(figure.height, 900.0);
    assert!(matches!(
        &figure.panels[0],
        CompositePanel::Chart { readout: true, .. }
    ));
    assert!(matches!(&figure.panels[5], CompositePanel::Curve3d(_)));
    // 面板顺序：折线 / 散点 / 对数 / 柱状 / 双纵轴 / 三维
    let names: Vec<&str> = figure
        .panels
        .iter()
        .map(|panel| match panel {
            CompositePanel::Chart { chart, .. } => chart.options().title.as_deref().unwrap_or(""),
            CompositePanel::Curve3d(curve) => curve.title.as_str(),
        })
        .collect();
    assert_eq!(
        names,
        vec![
            "正弦与余弦",
            "散点与拟合直线",
            "对数坐标 y = 2^x",
            "分组柱状",
            "双纵轴",
            "三维曲线"
        ]
    );

    let case = composite_cases::composite_case();
    assert_eq!(case.name, "综合案例");
    assert_eq!(case.views.len(), 1);
    assert_eq!(case.views[0].file.as_deref(), Some("composite"));
    assert!(matches!(
        case.views[0].content,
        ChartViewContent::Composite(_)
    ));
}

#[test]
fn multi_line_panel_has_legend_and_peak_annotation() {
    let scene = composite_cases::multi_line_chart().render().unwrap();
    assert_eq!(scene.legend.len(), 3);
    let palette = palette();
    assert_eq!(scene.legend[0].color, palette[0]);
    assert_eq!(scene.legend[1].color, palette[1]);
    assert_eq!(scene.legend[2].color, palette[2]);
    // 三条折线
    assert_eq!(
        scene
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Polyline { .. }))
            .count(),
        3
    );
    // 文字「峰值」+ 箭头三角（实心多边形，尖端 = 峰值点像素）
    assert!(scene
        .shapes
        .iter()
        .any(|shape| matches!(shape, Shape::Text { text, .. } if text == "峰值")));
    let peak_x = data::line_x()[25];
    let peak_px = Point2D {
        x: scene.x_axis.map(peak_x),
        y: scene.y_axis.map(1.0),
    };
    assert!(scene.shapes.iter().any(|shape| matches!(
        shape,
        Shape::Polygon { points, .. }
            if points.len() == 3
                && (points[0].x - peak_px.x).abs() < 1e-6
                && (points[0].y - peak_px.y).abs() < 1e-6
    )));
}

#[test]
fn scatter_log_bar_panels_have_expected_marks() {
    // 散点 50 个圆 + 拟合直线 1 条
    let scatter = composite_cases::scatter_fit_chart().render().unwrap();
    assert_eq!(
        scatter
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Circle { .. }))
            .count(),
        50
    );
    assert_eq!(
        scatter
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Polyline { .. }))
            .count(),
        1
    );

    // 对数纵轴：刻度 10 / 100 / 1,000；域内每十倍像素间距相同（线性刻度下不会如此）
    let log = composite_cases::log_chart().render().unwrap();
    assert_eq!(log.y_axis.ticks.labels, vec!["10", "100", "1,000"]);
    assert_eq!(log.y_axis.domain, (2.0, 1024.0));
    // 纵轴像素向下增大，所以每十倍跨度是同一段负位移；取绝对值比较间距
    let step_a = (log.y_axis.map(20.0) - log.y_axis.map(10.0)).abs();
    let step_b = (log.y_axis.map(200.0) - log.y_axis.map(100.0)).abs();
    let step_c = (log.y_axis.map(1000.0) - log.y_axis.map(500.0)).abs();
    assert!((step_a - step_b).abs() < 1e-6 && (step_b - step_c).abs() < 1e-6);
    assert!(step_a > 0.0);

    // 柱状：2 组 × 5 根柱（10 个彩色矩形）+ 图例 2 条
    let bar = composite_cases::bar_chart().render().unwrap();
    let palette = palette();
    let bars = bar
        .shapes
        .iter()
        .filter(|shape| match shape {
            Shape::Rect { fill, .. } => *fill == palette[0] || *fill == palette[1],
            _ => false,
        })
        .count();
    // 10 根柱子 + 图例里的 2 个色块（同样是填充矩形）= 12 个彩色矩形
    assert_eq!(bars, 12, "应为 2 组 × 5 根柱 + 图例 2 个色块");
    assert_eq!(bar.legend.len(), 2);
    assert_eq!(bar.x_axis.ticks.labels, vec!["1", "2", "3", "4", "5"]);
}

#[test]
fn dual_axis_panel_has_independent_left_and_right_scales() {
    let scene = composite_cases::dual_axis_chart().render().unwrap();
    // 左轴 x²：0..100；右轴 √x：0..4
    assert_eq!(scene.y_axis.domain, (0.0, 100.0));
    let right = scene.y_right_axis.as_ref().expect("双纵轴应有右轴");
    assert_eq!(right.domain, (0.0, 4.0));
    assert_eq!(right.ticks.values, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    assert!((right.range.0 - scene.y_axis.range.0).abs() < 1e-9);
    assert!((right.range.1 - scene.y_axis.range.1).abs() < 1e-9);
    // 右轴刻度标签「4」在绘图区右侧
    let plot_right = scene.plot_area.x + scene.plot_area.width;
    assert!(scene.shapes.iter().any(|shape| matches!(
        shape,
        Shape::Text { text, anchor: TextAnchor::Start, x, .. } if text == "4" && *x > plot_right
    )));
    // 图例两条：左轴系列 / 右轴系列
    assert_eq!(scene.legend.len(), 2);
}

#[test]
fn curve3d_panel_declares_spiral_with_axis_names() {
    let curve = composite_cases::spiral_curve();
    assert_eq!(curve.points.len(), data::SPIRAL_POINTS);
    assert_eq!(curve.title, "三维曲线");
    assert_eq!(curve.axis_labels, ["x", "y", "z"]);
    assert_eq!(curve.color, palette()[0]);
}
