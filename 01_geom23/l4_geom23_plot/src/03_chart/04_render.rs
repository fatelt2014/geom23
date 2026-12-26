//! 出图（内部）：把 [`Chart`] 变成 [`ChartScene`] —— 布局 → 像素域轴 → 网格 / 轴 / 刻度 / 标签 /
//! 标题 / 系列图元 / 图例，并登记每个数据点的像素锚点（读数用）。全部是像素坐标的描述结构，不栅格化。

use std::cmp::Ordering;

use geom23_contracts::base::{Color4, Point2D, Rect2D};
use geom23_contracts::viz::ScaleKind;

use crate::axis::Axis;
use crate::chart::Chart;
use crate::data::SeriesData;
use crate::error::Result;
use crate::layout::{estimate_text_width, layout_chart, Layout};
use crate::scene::{ChartScene, DataAnchor, LineStyle, Shape, TextAnchor, TextBaseline};
use crate::series::{AxisSide, Marker, SeriesKind};
use crate::theme::{ChartOptions, Theme};

/// 柱组占一个槽位的比例（ECharts 风格的类目间隙）。
const BAR_GROUP_FRACTION: f64 = 0.8;
/// 组内单根柱占分到的宽度的比例（留组内间隙）。
const BAR_FILL_FRACTION: f64 = 0.9;
/// 坐标轴 / 刻度 / 网格线宽（像素）。
const LINE_WIDTH: f64 = 1.0;
/// 轴标题与刻度标签之间的间距（像素）。
const AXIS_TITLE_GAP: f64 = 6.0;
/// 只有一个不同 X 时柱槽宽的回退值（绘图区宽度的比例）。
const FALLBACK_BAR_SLOT: f64 = 0.2;

/// 预装配结果：像素域轴（左 / 右纵轴）与布局。
pub(crate) struct Prepared {
    pub x: Axis,
    pub y: Axis,
    pub y_right: Option<Axis>,
    pub layout: Layout,
}

/// 预装配（按图表自带选项）：解析轴（先占位像素域）→ 布局 → 用真实像素域重建轴。装配期也会调用它做校验。
pub(crate) fn prepare(chart: &Chart) -> Result<Prepared> {
    prepare_with(chart, &chart.options)
}

/// 按指定选项预装配（`render_sized` 用覆盖后的宽高与主题）。
pub(crate) fn prepare_with(chart: &Chart, options: &ChartOptions) -> Result<Prepared> {
    let domains = auto_domains(chart);
    let x_plan = Axis::resolve(&chart.x_spec, Some(domains.x), (0.0, 1.0))?;
    let y_plan = Axis::resolve(&chart.y_spec, Some(domains.y), (0.0, 1.0))?;
    let right_plan = match (&chart.y_right_spec, domains.y_right) {
        (Some(spec), Some(domain)) => Some(Axis::resolve(spec, Some(domain), (0.0, 1.0))?),
        (Some(spec), None) => Some(Axis::resolve(spec, None, (0.0, 1.0))?),
        (None, _) => None,
    };
    let colors = series_colors(chart, options);
    let legend_items = legend_drafts(chart, options, &colors);
    let layout = layout_chart(
        options,
        &x_plan,
        &y_plan,
        right_plan.as_ref(),
        &legend_items,
    )?;
    let plot = layout.plot;
    let x_axis = x_plan.with_range((plot.x, plot.x + plot.width))?;
    let y_axis = y_plan.with_range((plot.y + plot.height, plot.y))?;
    let y_right = match right_plan {
        Some(plan) => Some(plan.with_range((plot.y + plot.height, plot.y))?),
        None => None,
    };
    Ok(Prepared {
        x: x_axis,
        y: y_axis,
        y_right,
        layout,
    })
}

/// 出图（按图表自带选项）。
pub(crate) fn render_chart(chart: &Chart) -> Result<ChartScene> {
    render_chart_with(chart, &chart.options)
}

/// 按指定选项出图：生成 [`ChartScene`]。
pub(crate) fn render_chart_with(chart: &Chart, options: &ChartOptions) -> Result<ChartScene> {
    // `annotate(..)` 是装配后的链式追加：出图前再校验一次标注坐标（`build` 时的校验只覆盖已有标注）。
    for annotation in &chart.annotations {
        if !annotation.target.x.is_finite()
            || !annotation.target.y.is_finite()
            || !annotation.text_at.x.is_finite()
            || !annotation.text_at.y.is_finite()
        {
            return Err(crate::error::PlotError::BadData(
                "annotation coordinates must be finite",
            ));
        }
    }
    let theme = &options.theme;
    let Prepared {
        x: x_axis,
        y: y_axis,
        y_right: y_right_axis,
        layout,
    } = prepare_with(chart, options)?;
    let plot = layout.plot;
    let colors = series_colors(chart, options);
    let mut shapes: Vec<Shape> = Vec::new();
    let mut anchors: Vec<DataAnchor> = Vec::new();

    // 1) 背景
    if theme.background.a > 0.0 {
        shapes.push(Shape::Rect {
            x: 0.0,
            y: 0.0,
            width: options.width,
            height: options.height,
            fill: theme.background,
        });
    }

    // 2) 网格线
    let grid_style = LineStyle {
        color: theme.grid_color,
        width: LINE_WIDTH,
    };
    for value in &y_axis.ticks.values {
        let py = y_axis.map(*value);
        shapes.push(Shape::Line {
            from: Point2D { x: plot.x, y: py },
            to: Point2D {
                x: plot.x + plot.width,
                y: py,
            },
            stroke: grid_style,
        });
    }
    if matches!(
        x_axis.kind,
        ScaleKind::Linear | ScaleKind::Log | ScaleKind::Time
    ) {
        for value in &x_axis.ticks.values {
            let px = x_axis.map(*value);
            shapes.push(Shape::Line {
                from: Point2D { x: px, y: plot.y },
                to: Point2D {
                    x: px,
                    y: plot.y + plot.height,
                },
                stroke: grid_style,
            });
        }
    }

    // 2b) 坐标区细边框（主题声明了边框色才画；四条 1 px 线围住绘图区）
    if let Some(border) = theme.border_color {
        let style = LineStyle {
            color: border,
            width: LINE_WIDTH,
        };
        let left = plot.x;
        let right = plot.x + plot.width;
        let top = plot.y;
        let bottom = plot.y + plot.height;
        for (from, to) in [
            (Point2D { x: left, y: top }, Point2D { x: right, y: top }),
            (Point2D { x: right, y: top }, Point2D { x: right, y: bottom }),
            (Point2D { x: right, y: bottom }, Point2D { x: left, y: bottom }),
            (Point2D { x: left, y: bottom }, Point2D { x: left, y: top }),
        ] {
            shapes.push(Shape::Line {
                from,
                to,
                stroke: style,
            });
        }
    }

    // 3) 坐标轴线（X 轴沿绘图区下边，Y 轴沿左边）
    let axis_style = LineStyle {
        color: theme.axis_color,
        width: LINE_WIDTH,
    };
    let plot_bottom = plot.y + plot.height;
    let plot_right = plot.x + plot.width;
    shapes.push(Shape::Line {
        from: Point2D {
            x: plot.x,
            y: plot_bottom,
        },
        to: Point2D {
            x: plot_right,
            y: plot_bottom,
        },
        stroke: axis_style,
    });
    shapes.push(Shape::Line {
        from: Point2D {
            x: plot.x,
            y: plot.y,
        },
        to: Point2D {
            x: plot.x,
            y: plot_bottom,
        },
        stroke: axis_style,
    });

    // 4) 刻度线与刻度标签
    for (value, label) in y_axis.ticks.values.iter().zip(&y_axis.ticks.labels) {
        let py = y_axis.map(*value);
        shapes.push(Shape::Line {
            from: Point2D {
                x: plot.x - theme.tick_length,
                y: py,
            },
            to: Point2D { x: plot.x, y: py },
            stroke: axis_style,
        });
        shapes.push(Shape::Text {
            x: plot.x - theme.tick_length - theme.label_gap,
            y: py,
            text: label.clone(),
            size: theme.tick_label_size,
            color: theme.text_color,
            anchor: TextAnchor::End,
            baseline: TextBaseline::Middle,
        });
    }
    let x_label_y = plot_bottom + theme.tick_length + theme.label_gap;
    for (value, label) in x_axis.ticks.values.iter().zip(&x_axis.ticks.labels) {
        let px = x_axis.map(*value);
        shapes.push(Shape::Line {
            from: Point2D {
                x: px,
                y: plot_bottom,
            },
            to: Point2D {
                x: px,
                y: plot_bottom + theme.tick_length,
            },
            stroke: axis_style,
        });
        shapes.push(Shape::Text {
            x: px,
            y: x_label_y,
            text: label.clone(),
            size: theme.tick_label_size,
            color: theme.text_color,
            anchor: TextAnchor::Middle,
            baseline: TextBaseline::Top,
        });
    }

    // 5) 轴标题：X 轴标题居中放在刻度标签下方；Y 轴标题放在 Y 轴顶端上方（横向排，不旋转）
    if let Some(title) = &x_axis.title {
        let ty = x_label_y + theme.tick_label_size + AXIS_TITLE_GAP + theme.axis_title_size / 2.0;
        shapes.push(Shape::Text {
            x: plot.x + plot.width / 2.0,
            y: ty,
            text: title.clone(),
            size: theme.axis_title_size,
            color: theme.text_color,
            anchor: TextAnchor::Middle,
            baseline: TextBaseline::Middle,
        });
    }
    if let Some(title) = &y_axis.title {
        shapes.push(Shape::Text {
            x: plot.x,
            y: plot.y - AXIS_TITLE_GAP,
            text: title.clone(),
            size: theme.axis_title_size,
            color: theme.text_color,
            anchor: TextAnchor::Start,
            baseline: TextBaseline::Bottom,
        });
    }

    // 5b) 右纵轴（双纵轴图）：轴线沿绘图区右边，刻度线朝右，标签在右侧左对齐
    if let Some(right_axis) = &y_right_axis {
        shapes.push(Shape::Line {
            from: Point2D {
                x: plot_right,
                y: plot.y,
            },
            to: Point2D {
                x: plot_right,
                y: plot_bottom,
            },
            stroke: axis_style,
        });
        for (value, label) in right_axis.ticks.values.iter().zip(&right_axis.ticks.labels) {
            let py = right_axis.map(*value);
            shapes.push(Shape::Line {
                from: Point2D {
                    x: plot_right,
                    y: py,
                },
                to: Point2D {
                    x: plot_right + theme.tick_length,
                    y: py,
                },
                stroke: axis_style,
            });
            shapes.push(Shape::Text {
                x: plot_right + theme.tick_length + theme.label_gap,
                y: py,
                text: label.clone(),
                size: theme.tick_label_size,
                color: theme.text_color,
                anchor: TextAnchor::Start,
                baseline: TextBaseline::Middle,
            });
        }
        if let Some(title) = &right_axis.title {
            shapes.push(Shape::Text {
                x: plot_right,
                y: plot.y - AXIS_TITLE_GAP,
                text: title.clone(),
                size: theme.axis_title_size,
                color: theme.text_color,
                anchor: TextAnchor::End,
                baseline: TextBaseline::Bottom,
            });
        }
    }

    // 6) 系列图元 + 锚点
    let bar_count = chart
        .series
        .iter()
        .filter(|binding| binding.spec.kind == SeriesKind::Bar)
        .count();
    let bar_slot = if bar_count > 0 {
        Some(shared_bar_slot(chart, &x_axis, plot))
    } else {
        None
    };
    let mut bar_ordinal = 0usize;
    for (index, binding) in chart.series.iter().enumerate() {
        let spec = &binding.spec;
        let color = colors[index];
        // 系列挂左 / 右纵轴：右轴系列用右轴像素域映射。
        let sy_axis = if spec.axis == AxisSide::Right {
            y_right_axis.as_ref().unwrap_or(&y_axis)
        } else {
            &y_axis
        };
        match spec.kind {
            SeriesKind::Bar => {
                let slot = bar_slot.unwrap_or(plot.width * FALLBACK_BAR_SLOT);
                let group = (slot * BAR_GROUP_FRACTION).max(1.0);
                let per_bar = group / bar_count as f64;
                let width = (per_bar * BAR_FILL_FRACTION).max(1.0);
                let baseline = sy_axis.map(0.0);
                for (point_index, point) in binding.data.points().iter().enumerate() {
                    let px = x_axis.map(point.x);
                    let py = sy_axis.map(point.y);
                    let center = px - group / 2.0 + (bar_ordinal as f64 + 0.5) * per_bar;
                    let top = py.min(baseline);
                    shapes.push(Shape::Rect {
                        x: center - width / 2.0,
                        y: top,
                        width,
                        height: (py - baseline).abs(),
                        fill: color,
                    });
                    // 柱的锚点取柱顶（值端）中心。
                    anchors.push(DataAnchor {
                        series_index: index,
                        point_index,
                        data: *point,
                        position: Point2D { x: center, y: py },
                    });
                }
                bar_ordinal += 1;
            }
            SeriesKind::Scatter => {
                // 标记形状：系列显式指定优先，否则按系列序号循环（圆 → 方 → 三角 → 菱形）。
                let marker = spec.marker.unwrap_or_else(|| Marker::cycle(index));
                for (point_index, point) in binding.data.points().iter().enumerate() {
                    let center = Point2D {
                        x: x_axis.map(point.x),
                        y: sy_axis.map(point.y),
                    };
                    push_marker(&mut shapes, marker, center, spec.point_radius, color);
                    anchors.push(DataAnchor {
                        series_index: index,
                        point_index,
                        data: *point,
                        position: center,
                    });
                }
            }
            SeriesKind::Line => {
                for (point_index, point) in binding.data.points().iter().enumerate() {
                    anchors.push(DataAnchor {
                        series_index: index,
                        point_index,
                        data: *point,
                        position: Point2D {
                            x: x_axis.map(point.x),
                            y: sy_axis.map(point.y),
                        },
                    });
                }
                let points = mapped_points(&binding.data, &x_axis, sy_axis);
                // 大数据量折线按像素列取 min/max 包络抽稀（每列至多 4 个点），图元与 SVG 不再膨胀，
                // 视觉与全量折线一致；小数据量（点数 ≤ 阈值）原样返回，输出不变。
                let drawn = decimate_points(&points, plot.width);
                if drawn.len() >= 2 {
                    shapes.push(Shape::Polyline {
                        points: drawn,
                        stroke: LineStyle {
                            color,
                            width: spec.line_width,
                        },
                    });
                }
                if let Some(marker) = spec.marker {
                    for point in &points {
                        push_marker(&mut shapes, marker, *point, spec.point_radius, color);
                    }
                }
            }
            SeriesKind::Step => {
                for (point_index, point) in binding.data.points().iter().enumerate() {
                    anchors.push(DataAnchor {
                        series_index: index,
                        point_index,
                        data: *point,
                        position: Point2D {
                            x: x_axis.map(point.x),
                            y: sy_axis.map(point.y),
                        },
                    });
                }
                let points = mapped_points(&binding.data, &x_axis, sy_axis);
                let drawn = decimate_points(&points, plot.width);
                if drawn.len() >= 2 {
                    shapes.push(Shape::Polyline {
                        points: step_points(&drawn),
                        stroke: LineStyle {
                            color,
                            width: spec.line_width,
                        },
                    });
                }
                if let Some(marker) = spec.marker {
                    for point in &points {
                        push_marker(&mut shapes, marker, *point, spec.point_radius, color);
                    }
                }
            }
            SeriesKind::Area => {
                for (point_index, point) in binding.data.points().iter().enumerate() {
                    anchors.push(DataAnchor {
                        series_index: index,
                        point_index,
                        data: *point,
                        position: Point2D {
                            x: x_axis.map(point.x),
                            y: sy_axis.map(point.y),
                        },
                    });
                }
                let points = mapped_points(&binding.data, &x_axis, sy_axis);
                let drawn = decimate_points(&points, plot.width);
                if drawn.len() >= 2 {
                    let baseline = sy_axis.map(0.0);
                    let first = drawn[0];
                    let last = drawn[drawn.len() - 1];
                    let mut polygon = drawn.clone();
                    polygon.push(Point2D {
                        x: last.x,
                        y: baseline,
                    });
                    polygon.push(Point2D {
                        x: first.x,
                        y: baseline,
                    });
                    shapes.push(Shape::Polygon {
                        points: polygon,
                        fill: color.with_alpha(color.a * theme.area_opacity),
                    });
                    shapes.push(Shape::Polyline {
                        points: drawn,
                        stroke: LineStyle {
                            color,
                            width: spec.line_width,
                        },
                    });
                }
                if let Some(marker) = spec.marker {
                    for point in &points {
                        push_marker(&mut shapes, marker, *point, spec.point_radius, color);
                    }
                }
            }
        }
    }

    // 6b) 数据标注（文字 + 底板 + 指向目标点的箭头；按 X 轴与左纵轴映射）
    for annotation in &chart.annotations {
        if annotation.text.trim().is_empty() {
            continue;
        }
        let target = Point2D {
            x: x_axis.map(annotation.target.x),
            y: y_axis.map(annotation.target.y),
        };
        let text_at = Point2D {
            x: x_axis.map(annotation.text_at.x),
            y: y_axis.map(annotation.text_at.y),
        };
        push_annotation(&mut shapes, target, text_at, &annotation.text, theme);
    }

    // 7) 标题（居中，位于上边距内）
    if let (Some(position), Some(text)) = (&layout.title_position, &layout.title_text) {
        shapes.push(Shape::Text {
            x: position.x,
            y: position.y,
            text: text.clone(),
            size: theme.title_size,
            color: theme.title_color,
            anchor: TextAnchor::Middle,
            baseline: TextBaseline::Middle,
        });
    }

    // 8) 图例（色块 + 文字）
    for entry in &layout.legend {
        shapes.push(Shape::Rect {
            x: entry.swatch.x,
            y: entry.swatch.y,
            width: entry.swatch.width,
            height: entry.swatch.height,
            fill: entry.color,
        });
        shapes.push(Shape::Text {
            x: entry.swatch.x + entry.swatch.width + theme.legend_marker_gap,
            y: entry.swatch.y + entry.swatch.height / 2.0,
            text: entry.name.clone(),
            size: theme.legend_size,
            color: theme.text_color,
            anchor: TextAnchor::Start,
            baseline: TextBaseline::Middle,
        });
    }

    Ok(ChartScene {
        width: options.width,
        height: options.height,
        plot_area: plot,
        x_axis,
        y_axis,
        y_right_axis,
        legend: layout.legend,
        anchors,
        shapes,
    })
}

/// 数据标注：文字 + 浅色底板（`text_at`）+ 从底板边缘指向 `target` 的箭头（线段 + 实心三角箭头）。
fn push_annotation(
    shapes: &mut Vec<Shape>,
    target: Point2D,
    text_at: Point2D,
    text: &str,
    theme: &Theme,
) {
    let size = theme.tick_label_size;
    let width = estimate_text_width(text, size);
    let pad = 3.0;
    // 底板以 text_at 为左侧中线锚点；文字从 text_at 向右排、垂直居中。
    let plate_x = text_at.x - pad;
    let plate_y = text_at.y - size * 0.5 - pad;
    let plate_w = width + pad * 2.0;
    let plate_h = size + pad * 2.0;
    let center = Point2D {
        x: text_at.x + width * 0.5,
        y: text_at.y,
    };
    let dx = target.x - center.x;
    let dy = target.y - center.y;
    let distance = (dx * dx + dy * dy).sqrt();
    if distance > 1e-6 {
        let ux = dx / distance;
        let uy = dy / distance;
        let half_w = width * 0.5 + pad;
        let half_h = size * 0.5 + pad;
        let along_x = if ux.abs() > 1e-9 {
            half_w / ux.abs()
        } else {
            f64::INFINITY
        };
        let along_y = if uy.abs() > 1e-9 {
            half_h / uy.abs()
        } else {
            f64::INFINITY
        };
        let edge = along_x.min(along_y);
        let start = Point2D {
            x: center.x + ux * edge,
            y: center.y + uy * edge,
        };
        let arrow_len = 8.0;
        let arrow_half = 4.0;
        let back = Point2D {
            x: target.x - ux * arrow_len,
            y: target.y - uy * arrow_len,
        };
        if (back.x - start.x) * ux + (back.y - start.y) * uy > 0.0 {
            shapes.push(Shape::Line {
                from: start,
                to: back,
                stroke: LineStyle {
                    color: theme.text_color,
                    width: 1.2,
                },
            });
        }
        let perp = Point2D { x: -uy, y: ux };
        shapes.push(Shape::Polygon {
            points: vec![
                target,
                Point2D {
                    x: back.x + perp.x * arrow_half,
                    y: back.y + perp.y * arrow_half,
                },
                Point2D {
                    x: back.x - perp.x * arrow_half,
                    y: back.y - perp.y * arrow_half,
                },
            ],
            fill: theme.text_color,
        });
    }
    shapes.push(Shape::Rect {
        x: plate_x,
        y: plate_y,
        width: plate_w,
        height: plate_h,
        fill: theme.background.with_alpha(0.88),
    });
    shapes.push(Shape::Text {
        x: text_at.x,
        y: text_at.y,
        text: text.to_string(),
        size,
        color: theme.text_color,
        anchor: TextAnchor::Start,
        baseline: TextBaseline::Middle,
    });
}

/// 自动数据域（左 / 右纵轴各自求并）。
struct AutoDomains {
    x: (f64, f64),
    y: (f64, f64),
    y_right: Option<(f64, f64)>,
}

/// 自动数据域：扫全部系列求 X 的并；左 / 右纵轴各自只扫挂在自己轴上的系列；
/// 柱 / 面积系列在线性纵轴上把 0 并进来。
fn auto_domains(chart: &Chart) -> AutoDomains {
    let mut x_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut left_min = f64::INFINITY;
    let mut left_max = f64::NEG_INFINITY;
    let mut right_min = f64::INFINITY;
    let mut right_max = f64::NEG_INFINITY;
    let mut include_zero_left = false;
    let mut include_zero_right = false;
    for binding in &chart.series {
        let (x0, x1) = binding.data.x_range();
        let (y0, y1) = binding.data.y_range();
        x_min = x_min.min(x0);
        x_max = x_max.max(x1);
        let is_bar_or_area = matches!(binding.spec.kind, SeriesKind::Bar | SeriesKind::Area);
        if binding.spec.axis == AxisSide::Right {
            right_min = right_min.min(y0);
            right_max = right_max.max(y1);
            include_zero_right |= is_bar_or_area;
        } else {
            left_min = left_min.min(y0);
            left_max = left_max.max(y1);
            include_zero_left |= is_bar_or_area;
        }
    }
    if include_zero_left && chart.y_spec.kind == ScaleKind::Linear {
        left_min = left_min.min(0.0);
        left_max = left_max.max(0.0);
    }
    let y_right = chart.y_right_spec.as_ref().map(|spec| {
        let mut min = right_min;
        let mut max = right_max;
        if include_zero_right && spec.kind == ScaleKind::Linear {
            min = min.min(0.0);
            max = max.max(0.0);
        }
        (min, max)
    });
    AutoDomains {
        x: (x_min, x_max),
        y: (left_min, left_max),
        y_right,
    }
}

/// 系列颜色：声明里指定了就用指定的，否则按系列序号取主题调色板。
fn series_colors(chart: &Chart, options: &ChartOptions) -> Vec<Color4> {
    chart
        .series
        .iter()
        .enumerate()
        .map(|(index, binding)| {
            binding
                .spec
                .color
                .unwrap_or_else(|| options.theme.series_color(index))
        })
        .collect()
}

/// 图例草稿：`(系列下标, 系列名, 颜色)`，只收需要显示的系列。
fn legend_drafts(
    chart: &Chart,
    options: &ChartOptions,
    colors: &[Color4],
) -> Vec<(usize, String, Color4)> {
    if !options.legend {
        return Vec::new();
    }
    chart
        .series
        .iter()
        .enumerate()
        .filter(|(_, binding)| binding.spec.legend)
        .map(|(index, binding)| (index, binding.spec.name.clone(), colors[index]))
        .collect()
}

/// 数据点 → 像素点：折线 / 面积按 X 升序（稳定排序，同 X 保持输入顺序）。
fn mapped_points(data: &SeriesData, x: &Axis, y: &Axis) -> Vec<Point2D> {
    let mut points: Vec<Point2D> = data
        .points()
        .iter()
        .map(|point| Point2D {
            x: x.map(point.x),
            y: y.map(point.y),
        })
        .collect();
    points.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal));
    points
}

/// 每个像素列最多保留的点数倍率（密集折线抽稀阈值）：点数超过 `4 × 绘图区宽度` 才抽稀。
const DECIMATE_FACTOR: f64 = 4.0;

/// 大数据量折线抽稀：按 X 像素列分桶，每列只保留「首点、Y 最小点、Y 最大点、尾点」（按原始顺序、去重），
/// 保留该列纵向包络与折线首尾。点列已按 X 升序；点数不超过 `4 × plot_width`（或宽度非正）时原样返回，
/// 因此小数据量图表的图元 / SVG 输出完全不变。
fn decimate_points(points: &[Point2D], plot_width: f64) -> Vec<Point2D> {
    if points.len() < 2 || !plot_width.is_finite() || plot_width <= 0.0 {
        return points.to_vec();
    }
    let threshold = (plot_width * DECIMATE_FACTOR).ceil() as usize;
    if points.len() <= threshold.max(4) {
        return points.to_vec();
    }
    let columns = plot_width.ceil().max(1.0) as usize;
    let x0 = points[0].x;
    let x1 = points[points.len() - 1].x;
    let span = (x1 - x0).max(f64::MIN_POSITIVE);
    let column_of = |point: &Point2D| -> usize {
        let t = ((point.x - x0) / span * columns as f64).floor();
        t.clamp(0.0, (columns - 1) as f64) as usize
    };
    let mut out: Vec<Point2D> = Vec::with_capacity(columns * 4);
    let mut flush = |column: &[Point2D]| {
        if column.is_empty() {
            return;
        }
        let mut low = 0usize;
        let mut high = 0usize;
        for (index, point) in column.iter().enumerate() {
            if point.y < column[low].y {
                low = index;
            }
            if point.y > column[high].y {
                high = index;
            }
        }
        // 首点、Y 最小、Y 最大、尾点按原始下标升序输出并去重（保持折线 X 单调）。
        let mut picks = [0usize, low, high, column.len() - 1];
        picks.sort_unstable();
        let mut last_pick: Option<usize> = None;
        for pick in picks {
            if last_pick == Some(pick) {
                continue;
            }
            last_pick = Some(pick);
            if let Some(previous) = out.last() {
                let point = &column[pick];
                if previous.x == point.x && previous.y == point.y {
                    continue;
                }
            }
            out.push(column[pick]);
        }
    };
    let mut start = 0usize;
    let mut current_column = column_of(&points[0]);
    for (index, point) in points.iter().enumerate().skip(1) {
        let column = column_of(point);
        if column != current_column {
            flush(&points[start..index]);
            start = index;
            current_column = column;
        }
    }
    flush(&points[start..]);
    out
}

/// 折线点列 → 阶梯折线点列（相邻两点先水平走到新 X、再竖直走到新 Y；点不足 2 个原样返回）。
fn step_points(points: &[Point2D]) -> Vec<Point2D> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * 2);
    out.push(points[0]);
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        out.push(Point2D { x: b.x, y: a.y });
        out.push(b);
    }
    out
}

/// 追加一个数据点标记（圆 / 方 / 三角 / 菱形；方用矩形、三角与菱形用多边形，都走已有 [`Shape`]）。
fn push_marker(
    shapes: &mut Vec<Shape>,
    marker: Marker,
    center: Point2D,
    radius: f64,
    color: Color4,
) {
    let r = radius.max(1.0);
    match marker {
        Marker::Circle => shapes.push(Shape::Circle {
            center,
            radius: r,
            fill: color,
        }),
        Marker::Square => shapes.push(Shape::Rect {
            x: center.x - r,
            y: center.y - r,
            width: 2.0 * r,
            height: 2.0 * r,
            fill: color,
        }),
        Marker::Triangle => shapes.push(Shape::Polygon {
            points: vec![
                Point2D {
                    x: center.x,
                    y: center.y - 1.2 * r,
                },
                Point2D {
                    x: center.x + 1.1 * r,
                    y: center.y + 0.95 * r,
                },
                Point2D {
                    x: center.x - 1.1 * r,
                    y: center.y + 0.95 * r,
                },
            ],
            fill: color,
        }),
        Marker::Diamond => shapes.push(Shape::Polygon {
            points: vec![
                Point2D {
                    x: center.x,
                    y: center.y - 1.25 * r,
                },
                Point2D {
                    x: center.x + 1.05 * r,
                    y: center.y,
                },
                Point2D {
                    x: center.x,
                    y: center.y + 1.25 * r,
                },
                Point2D {
                    x: center.x - 1.05 * r,
                    y: center.y,
                },
            ],
            fill: color,
        }),
    }
}

/// 柱槽位宽度（像素）：分带轴取带宽；点轴取 `绘图区宽 / 格子数`；
/// 连续轴取全部柱系列映射后相邻不同 X 的最小间距，只有一个不同 X 时退回绘图区宽度的 20%。
fn shared_bar_slot(chart: &Chart, x_axis: &Axis, plot: Rect2D) -> f64 {
    match x_axis.kind {
        ScaleKind::Band => x_axis
            .scale
            .band_width()
            .unwrap_or(plot.width * FALLBACK_BAR_SLOT),
        ScaleKind::Point => {
            let (min, max) = x_axis.domain;
            let cells = ((max - min).round().max(0.0) as usize)
                .saturating_add(1)
                .max(1);
            (plot.width / cells as f64).abs()
        }
        _ => {
            let mut xs: Vec<f64> = Vec::new();
            for binding in &chart.series {
                if binding.spec.kind != SeriesKind::Bar {
                    continue;
                }
                for point in binding.data.points() {
                    xs.push(x_axis.map(point.x));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            let mut gap = f64::INFINITY;
            for pair in xs.windows(2) {
                let delta = pair[1] - pair[0];
                if delta > 1e-9 && delta < gap {
                    gap = delta;
                }
            }
            if gap.is_finite() && gap > 0.0 {
                gap
            } else {
                plot.width * FALLBACK_BAR_SLOT
            }
        }
    }
}
