//! 出图描述：像素坐标的图元 [`Shape`]、数据点锚点 [`DataAnchor`]、图例条目 [`LegendEntry`] 与图表场景 [`ChartScene`]。
//!
//! 全部坐标为画布像素坐标（Y 向下，原点左上），按 `ChartScene::shapes` 的顺序绘制；
//! 本层只出描述，不栅格化、不上屏（绘制归 `l4_geom23_2d`，矢量导出见 [`crate::svg`]）。

use geom23_contracts::base::{Color4, Point2D, Rect2D};

use crate::axis::Axis;

/// 线样式、文本水平 / 垂直锚点直接复用 `geom23_svg::write` 的唯一写出模型（本层只改名再导出）。
pub use geom23_svg::write::{Stroke as LineStyle, TextAnchor, TextBaseline};

/// 一个图元（画布像素坐标，Y 向下）。
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// 轴对齐矩形（背景、柱、图例色块）。
    Rect {
        /// 左上角 X。
        x: f64,
        /// 左上角 Y。
        y: f64,
        /// 宽（非负）。
        width: f64,
        /// 高（非负）。
        height: f64,
        /// 填充色。
        fill: Color4,
    },
    /// 直线段（坐标轴、刻度线、网格线）。
    Line {
        /// 起点。
        from: Point2D,
        /// 终点。
        to: Point2D,
        /// 线样式。
        stroke: LineStyle,
    },
    /// 折线（折线系列、面积系列上边界）。
    Polyline {
        /// 顶点（按绘制顺序）。
        points: Vec<Point2D>,
        /// 线样式。
        stroke: LineStyle,
    },
    /// 填充多边形（面积系列，顶点按顺序围成闭合区域）。
    Polygon {
        /// 顶点（按绘制顺序）。
        points: Vec<Point2D>,
        /// 填充色。
        fill: Color4,
    },
    /// 圆点（散点系列）。
    Circle {
        /// 圆心。
        center: Point2D,
        /// 半径（像素）。
        radius: f64,
        /// 填充色。
        fill: Color4,
    },
    /// 文字（标题、刻度标签、轴标题、图例文字）。
    Text {
        /// 锚点 X。
        x: f64,
        /// 锚点 Y。
        y: f64,
        /// 文本内容。
        text: String,
        /// 字号（像素）。
        size: f64,
        /// 文字颜色。
        color: Color4,
        /// 水平锚点。
        anchor: TextAnchor,
        /// 垂直锚点。
        baseline: TextBaseline,
    },
}

/// 一个数据点的像素锚点（鼠标读数 / 高亮用）：柱为柱顶（值端）中心、散点为圆心、折线 / 面积为顶点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DataAnchor {
    /// 对应系列在 [`crate::Chart::series`] 里的下标。
    pub series_index: usize,
    /// 对应系列数据里的点下标。
    pub point_index: usize,
    /// 数据空间坐标 `(x, y)`（与数据表 / [`crate::SeriesData`] 里的值一致）。
    pub data: Point2D,
    /// 画布像素坐标（该数据点的图元锚点）。
    pub position: Point2D,
}

/// 图例条目（含色块在画布上的位置）。
#[derive(Clone, Debug, PartialEq)]
pub struct LegendEntry {
    /// 对应系列在 [`crate::Chart::series`] 里的下标。
    pub series_index: usize,
    /// 系列名（图例文字）。
    pub name: String,
    /// 系列颜色（色块填充色）。
    pub color: Color4,
    /// 色块矩形（画布像素坐标）。
    pub swatch: Rect2D,
}

/// 图表场景：一张图表出图后的完整描述（像素坐标，可直接交给绘制方或导出 SVG）。
#[derive(Clone, Debug, PartialEq)]
pub struct ChartScene {
    /// 画布宽（像素）。
    pub width: f64,
    /// 画布高（像素）。
    pub height: f64,
    /// 绘图区（不含标题、图例、轴标签的矩形区域）。
    pub plot_area: Rect2D,
    /// 解析后的横轴（`range` 已落到绘图区像素域）。
    pub x_axis: Axis,
    /// 解析后的纵轴（左纵轴 / 单纵轴；`range` 已落到绘图区像素域，Y 反序）。
    pub y_axis: Axis,
    /// 解析后的右纵轴（双纵轴图；`range` 已落到绘图区像素域，Y 反序；单纵轴图为 `None`）。
    pub y_right_axis: Option<Axis>,
    /// 图例条目（按系列顺序；不显示图例时为空）。
    pub legend: Vec<LegendEntry>,
    /// 每个数据点的像素锚点（按系列顺序、系列内按数据原点序）。
    pub anchors: Vec<DataAnchor>,
    /// 按绘制顺序排列的图元。
    pub shapes: Vec<Shape>,
}

impl ChartScene {
    /// 图元条数。
    #[must_use]
    pub fn shape_count(&self) -> usize {
        self.shapes.len()
    }

    /// 像素 → 数据值：指针落在绘图区内时返回 `(x, y)` 数据坐标（十字光标 / 连续读数用）；
    /// 绘图区外或非有限指针返回 `None`。精确到某个数据点用 [`crate::Chart::read_at`]。
    #[must_use]
    pub fn value_at(&self, pointer: (f64, f64)) -> Option<Point2D> {
        let (px, py) = pointer;
        if !px.is_finite() || !py.is_finite() {
            return None;
        }
        let inside_x = px >= self.plot_area.x && px <= self.plot_area.x + self.plot_area.width;
        let inside_y = py >= self.plot_area.y && py <= self.plot_area.y + self.plot_area.height;
        if !inside_x || !inside_y {
            return None;
        }
        Some(Point2D {
            x: self.x_axis.invert(px),
            y: self.y_axis.invert(py),
        })
    }

    /// 平移整张场景：画布尺寸不变，绘图区、轴像素域、图例色块、锚点与全部图元坐标加 `(dx, dy)`。
    ///
    /// 用于把多张子图拼到一张大画布上（见 [`crate::figure`]）；`dx` / `dy` 应为有限值。
    #[must_use]
    pub fn translated(&self, dx: f64, dy: f64) -> Self {
        if dx == 0.0 && dy == 0.0 {
            return self.clone();
        }
        Self {
            width: self.width,
            height: self.height,
            plot_area: Rect2D {
                x: self.plot_area.x + dx,
                y: self.plot_area.y + dy,
                width: self.plot_area.width,
                height: self.plot_area.height,
            },
            x_axis: shifted_axis(&self.x_axis, dx),
            y_axis: shifted_axis(&self.y_axis, dy),
            y_right_axis: self
                .y_right_axis
                .as_ref()
                .map(|axis| shifted_axis(axis, dy)),
            legend: self
                .legend
                .iter()
                .map(|entry| LegendEntry {
                    series_index: entry.series_index,
                    name: entry.name.clone(),
                    color: entry.color,
                    swatch: Rect2D {
                        x: entry.swatch.x + dx,
                        y: entry.swatch.y + dy,
                        width: entry.swatch.width,
                        height: entry.swatch.height,
                    },
                })
                .collect(),
            anchors: self
                .anchors
                .iter()
                .map(|anchor| DataAnchor {
                    position: shifted_point(anchor.position, dx, dy),
                    ..*anchor
                })
                .collect(),
            shapes: self
                .shapes
                .iter()
                .map(|shape| shifted_shape(shape, dx, dy))
                .collect(),
        }
    }

    /// 导出为 SVG 文本（矢量图；`width × height` 像素视口，文字用 `<text>`，颜色写回 sRGB）。
    #[must_use]
    pub fn to_svg(&self) -> String {
        crate::svg::to_svg(self.width, self.height, &self.shapes)
    }
}

fn shifted_point(point: Point2D, dx: f64, dy: f64) -> Point2D {
    Point2D {
        x: point.x + dx,
        y: point.y + dy,
    }
}

fn shifted_axis(axis: &Axis, delta: f64) -> Axis {
    let range = (axis.range.0 + delta, axis.range.1 + delta);
    axis.with_range(range).unwrap_or_else(|_| axis.clone())
}

fn shifted_shape(shape: &Shape, dx: f64, dy: f64) -> Shape {
    match shape {
        Shape::Rect {
            x,
            y,
            width,
            height,
            fill,
        } => Shape::Rect {
            x: x + dx,
            y: y + dy,
            width: *width,
            height: *height,
            fill: *fill,
        },
        Shape::Line { from, to, stroke } => Shape::Line {
            from: shifted_point(*from, dx, dy),
            to: shifted_point(*to, dx, dy),
            stroke: *stroke,
        },
        Shape::Polyline { points, stroke } => Shape::Polyline {
            points: points
                .iter()
                .map(|point| shifted_point(*point, dx, dy))
                .collect(),
            stroke: *stroke,
        },
        Shape::Polygon { points, fill } => Shape::Polygon {
            points: points
                .iter()
                .map(|point| shifted_point(*point, dx, dy))
                .collect(),
            fill: *fill,
        },
        Shape::Circle {
            center,
            radius,
            fill,
        } => Shape::Circle {
            center: shifted_point(*center, dx, dy),
            radius: *radius,
            fill: *fill,
        },
        Shape::Text {
            x,
            y,
            text,
            size,
            color,
            anchor,
            baseline,
        } => Shape::Text {
            x: x + dx,
            y: y + dy,
            text: text.clone(),
            size: *size,
            color: *color,
            anchor: *anchor,
            baseline: *baseline,
        },
    }
}
