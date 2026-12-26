//! 图表装配：把画布选项、轴声明与「系列声明 + 数据」装配成 [`Chart`]，再出成
//! [`ChartScene`]（像素坐标的图元描述，绘制归 `l4_geom23_2d`）。
//!
//! 装配期就校验选项、系列与轴（试跑一次布局），把「轴能不能建、图例排不排得下、
//! 数据域合不合法」的问题在 [`Chart::build`] 就暴露出来；[`Chart::render`] 只做确定性的几何展开。

use geom23_contracts::base::Point2D;
use geom23_contracts::data_table::DataTable;
use geom23_contracts::viz::ScaleKind;

use crate::axis::AxisSpec;
use crate::data::SeriesBinding;
use crate::error::{PlotError, Result};
use crate::render;
use crate::scene::{ChartScene, DataAnchor};
use crate::series::SeriesSpec;
use crate::theme::ChartOptions;

/// 一次鼠标读数的命中结果：离指针最近的系列数据点。
#[derive(Clone, Debug, PartialEq)]
pub struct DataReadout {
    /// 系列下标（与 [`Chart::series`] 对齐）。
    pub series_index: usize,
    /// 系列名。
    pub series_name: String,
    /// 系列内数据点下标。
    pub point_index: usize,
    /// 数据空间坐标 `(x, y)`（与数据表 / [`crate::SeriesData`] 里的值一致）。
    pub data: Point2D,
    /// 该点的画布像素锚点。
    pub position: Point2D,
    /// 指针到锚点的像素距离。
    pub distance: f64,
}

/// 数据标注：从文字位置画箭头指向数据点（坐标都是数据空间，按 X 轴与左纵轴映射）。
///
/// 渲染为：文字 + 浅色底板（放在 `text_at` 处，`TextAnchor::Start` / 基线居中）+ 指向 `target` 的
/// 细箭头（线段 + 实心三角箭头），见 [`Chart::annotate`]。
#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    /// 被标注的数据点（箭头尖端指向它）。
    pub target: Point2D,
    /// 文字锚点（数据空间；文字从该点向右排，垂直居中）。
    pub text_at: Point2D,
    /// 标注文字（纯空白视为不画）。
    pub text: String,
}

impl Annotation {
    /// 起一条标注：`target` 是箭头指向的数据点，`text_at` 是文字锚点（都是数据坐标）。
    #[must_use]
    pub fn new(target: Point2D, text_at: Point2D, text: impl Into<String>) -> Self {
        Self {
            target,
            text_at,
            text: text.into(),
        }
    }
}

/// 一张图表：画布选项 + 两条轴声明 + 至少一条「声明 + 数据」系列（可选右纵轴与数据标注）。
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub(crate) options: ChartOptions,
    pub(crate) x_spec: AxisSpec,
    pub(crate) y_spec: AxisSpec,
    /// 双纵轴图的右纵轴声明（`None` 为单纵轴图）。
    pub(crate) y_right_spec: Option<AxisSpec>,
    pub(crate) series: Vec<SeriesBinding>,
    /// 数据标注（文字 + 箭头）。
    pub(crate) annotations: Vec<Annotation>,
}

impl Chart {
    /// 装配一张图表：至少一条系列；校验选项、系列与轴，并试跑一次布局（不生成图元）。
    ///
    /// 系列按传入顺序绘制、按序号从主题调色板取色；柱系列在类目槽内按柱系列顺序并排。
    pub fn build(
        options: ChartOptions,
        x: AxisSpec,
        y: AxisSpec,
        series: Vec<SeriesBinding>,
    ) -> Result<Self> {
        if series.is_empty() {
            return Err(PlotError::NoSeries);
        }
        options.validate()?;
        let chart = Self {
            options,
            x_spec: x,
            y_spec: y,
            y_right_spec: None,
            series,
            annotations: Vec::new(),
        };
        chart.validate()?;
        let _ = render::prepare(&chart)?;
        Ok(chart)
    }

    /// 装配双纵轴图：`left` 是左纵轴、`right` 是右纵轴；系列用 [`SeriesSpec::on_right_axis`]
    /// 声明挂哪根轴（左右各至少一条；右轴的数据域只按右轴系列自动求并）。
    pub fn build_dual(
        options: ChartOptions,
        x: AxisSpec,
        left: AxisSpec,
        right: AxisSpec,
        series: Vec<SeriesBinding>,
    ) -> Result<Self> {
        if series.is_empty() {
            return Err(PlotError::NoSeries);
        }
        options.validate()?;
        let chart = Self {
            options,
            x_spec: x,
            y_spec: left,
            y_right_spec: Some(right),
            series,
            annotations: Vec::new(),
        };
        chart.validate()?;
        let _ = render::prepare(&chart)?;
        Ok(chart)
    }

    /// 追加一条数据标注（文字 + 指向数据点的箭头）；可链式追加多条。
    #[must_use]
    pub fn annotate(mut self, annotation: Annotation) -> Self {
        self.annotations.push(annotation);
        self
    }

    /// 从契约 `data_table` 取列装配：每条系列按其声明的 `x_field` / `y_field` 读出点集。
    pub fn from_table(
        options: ChartOptions,
        x: AxisSpec,
        y: AxisSpec,
        table: &dyn DataTable,
        specs: Vec<SeriesSpec>,
    ) -> Result<Self> {
        let mut series = Vec::with_capacity(specs.len());
        for spec in specs {
            series.push(SeriesBinding::from_table(spec, table)?);
        }
        Self::build(options, x, y, series)
    }

    /// 出图：返回像素坐标的图元描述（不栅格化；像素绘制归 `l4_geom23_2d`）。
    pub fn render(&self) -> Result<ChartScene> {
        render::render_chart(self)
    }

    /// 按指定画布宽高重新布局出图（子图拼接 / 指定尺寸导出用；不修改图表自身的选项）。
    ///
    /// 宽高非法或格子排不下标题 / 图例 / 边距时返回 `BadLayout`。
    pub fn render_sized(&self, width: f64, height: f64) -> Result<ChartScene> {
        let mut options = self.options.clone();
        options.width = width;
        options.height = height;
        options.validate()?;
        render::render_chart_with(self, &options)
    }

    /// 导出为 SVG 文本（先 [`Chart::render`] 再序列化；矢量图，文字用 `<text>`，颜色写回 sRGB）。
    pub fn to_svg(&self) -> Result<String> {
        Ok(self.render()?.to_svg())
    }

    /// 鼠标读数：在 `tolerance` 像素内找离 `pointer` 最近的系列数据点（按 [`ChartScene::anchors`] 搜索）。
    ///
    /// 返回的 `data` 是该点在系列数据里的原始 `(x, y)`（与数据表一致），`position` 是它的像素锚点；
    /// 容差外、非有限指针 / 容差、或场景与图表不匹配时返回 `None`。
    #[must_use]
    pub fn read_at(
        &self,
        scene: &ChartScene,
        pointer: (f64, f64),
        tolerance: f64,
    ) -> Option<DataReadout> {
        let (px, py) = pointer;
        if !px.is_finite() || !py.is_finite() || !tolerance.is_finite() || tolerance < 0.0 {
            return None;
        }
        let mut best: Option<(f64, &DataAnchor)> = None;
        for anchor in &scene.anchors {
            if anchor.series_index >= self.series.len() {
                continue;
            }
            let dx = anchor.position.x - px;
            let dy = anchor.position.y - py;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance <= tolerance
                && best.is_none_or(|(best_distance, _)| distance < best_distance)
            {
                best = Some((distance, anchor));
            }
        }
        best.and_then(|(distance, anchor)| {
            let binding = self.series.get(anchor.series_index)?;
            Some(DataReadout {
                series_index: anchor.series_index,
                series_name: binding.spec.name.clone(),
                point_index: anchor.point_index,
                data: anchor.data,
                position: anchor.position,
                distance,
            })
        })
    }

    /// 画布与主题选项。
    #[must_use]
    pub fn options(&self) -> &ChartOptions {
        &self.options
    }

    /// 横轴声明。
    #[must_use]
    pub fn x_spec(&self) -> &AxisSpec {
        &self.x_spec
    }

    /// 纵轴声明（左纵轴 / 单纵轴）。
    #[must_use]
    pub fn y_spec(&self) -> &AxisSpec {
        &self.y_spec
    }

    /// 右纵轴声明（双纵轴图；单纵轴图为 `None`）。
    #[must_use]
    pub fn y_right_spec(&self) -> Option<&AxisSpec> {
        self.y_right_spec.as_ref()
    }

    /// 数据标注列表（按追加顺序）。
    #[must_use]
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    /// 系列（声明 + 数据），按绘制顺序。
    #[must_use]
    pub fn series(&self) -> &[SeriesBinding] {
        &self.series
    }

    /// 系列数。
    #[must_use]
    pub fn series_count(&self) -> usize {
        self.series.len()
    }

    /// 需要进图例的系列名（`options.legend == false` 时为空）。
    #[must_use]
    pub fn legend_entries(&self) -> Vec<&str> {
        if !self.options.legend {
            return Vec::new();
        }
        self.series
            .iter()
            .filter(|binding| binding.spec.legend)
            .map(|binding| binding.spec.name.as_str())
            .collect()
    }

    /// 装配校验：系列声明合法；分带 / 点 X 轴的数据 X 必须是整数格子；
    /// 右轴系列必须有右轴、右轴必须至少有一条系列；标注坐标有限。
    fn validate(&self) -> Result<()> {
        let band_x = matches!(self.x_spec.kind, ScaleKind::Band | ScaleKind::Point);
        let has_right_axis = self.y_right_spec.is_some();
        let mut right_series = 0usize;
        for binding in &self.series {
            binding.spec.validate()?;
            if binding.spec.axis == crate::series::AxisSide::Right {
                if !has_right_axis {
                    return Err(PlotError::BadDomain(
                        "series on the right axis requires Chart::build_dual",
                    ));
                }
                right_series += 1;
            }
            if band_x {
                for point in binding.data.points() {
                    if (point.x - point.x.round()).abs() > 1e-9 {
                        return Err(PlotError::BadData(
                            "band / point x axis requires integer x values",
                        ));
                    }
                }
            }
        }
        if has_right_axis && right_series == 0 {
            return Err(PlotError::BadData(
                "right y axis requires at least one series on it",
            ));
        }
        for annotation in &self.annotations {
            if !annotation.target.x.is_finite()
                || !annotation.target.y.is_finite()
                || !annotation.text_at.x.is_finite()
                || !annotation.text_at.y.is_finite()
            {
                return Err(PlotError::BadData("annotation coordinates must be finite"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axis::Axis;
    use crate::data::SeriesData;
    use crate::scene::{Shape, TextAnchor, TextBaseline};
    use crate::series::SeriesKind;
    use crate::theme::{srgb_hex, Margin, Theme};
    use geom23_contracts::base::Point2D;

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    fn binding(name: &str, kind: SeriesKind, points: Vec<(f64, f64)>) -> SeriesBinding {
        let data: Vec<Point2D> = points.into_iter().map(|(x, y)| Point2D { x, y }).collect();
        SeriesBinding::new(
            SeriesSpec::new(name, kind, 0, 1).unwrap(),
            SeriesData::new(data).unwrap(),
        )
    }

    fn fixed_options() -> ChartOptions {
        ChartOptions::new(400.0, 300.0)
            .legend(false)
            .margin(Margin {
                left: 50.0,
                right: 50.0,
                top: 40.0,
                bottom: 40.0,
            })
    }

    #[test]
    fn chart_needs_a_series() {
        let options = ChartOptions::new(400.0, 300.0);
        assert!(matches!(
            Chart::build(options, AxisSpec::linear(), AxisSpec::linear(), Vec::new()),
            Err(PlotError::NoSeries)
        ));
    }

    #[test]
    fn legend_lists_named_series_only() {
        let visible = binding("开盘", SeriesKind::Line, vec![(0.0, 0.0), (1.0, 1.0)]);
        let hidden = SeriesBinding::new(
            SeriesSpec::new("内部基准", SeriesKind::Scatter, 0, 1)
                .unwrap()
                .without_legend(),
            SeriesData::from_xy(&[0.0, 1.0], &[1.0, 0.0]).unwrap(),
        );
        let chart = Chart::build(
            ChartOptions::new(400.0, 300.0),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![visible, hidden],
        )
        .unwrap();
        assert_eq!(chart.series_count(), 2);
        assert_eq!(chart.legend_entries(), vec!["开盘"]);

        let no_legend = Chart::build(
            ChartOptions::new(400.0, 300.0).legend(false),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![
                binding("开盘", SeriesKind::Line, vec![(0.0, 0.0), (1.0, 1.0)]),
                SeriesBinding::new(
                    SeriesSpec::new("内部基准", SeriesKind::Scatter, 0, 1)
                        .unwrap()
                        .without_legend(),
                    SeriesData::from_xy(&[0.0, 1.0], &[1.0, 0.0]).unwrap(),
                ),
            ],
        )
        .unwrap();
        assert!(no_legend.legend_entries().is_empty());
    }

    #[test]
    fn bad_axis_domains_surface_from_viz() {
        assert!(matches!(
            Axis::new(ScaleKind::Log, (0.0, 10.0), (0.0, 100.0), 5),
            Err(PlotError::BadDomain(_))
        ));
        // 对数 Y 轴 + 正值柱子：自动域不并入 0，能正常装配
        let chart = Chart::build(
            ChartOptions::new(400.0, 300.0),
            AxisSpec::band(),
            AxisSpec::log(),
            vec![binding(
                "销量",
                SeriesKind::Bar,
                vec![(0.0, 1.0), (1.0, 10.0)],
            )],
        );
        assert!(chart.is_ok());

        // 对数 X 轴遇非正数据：装配期报 BadDomain
        assert!(matches!(
            Chart::build(
                ChartOptions::new(400.0, 300.0),
                AxisSpec::log(),
                AxisSpec::linear(),
                vec![binding(
                    "销量",
                    SeriesKind::Line,
                    vec![(0.0, 1.0), (1.0, 2.0)]
                )],
            ),
            Err(PlotError::BadDomain(_))
        ));
    }

    #[test]
    fn line_chart_maps_points_and_emits_primitives() {
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::linear().domain(0.0, 10.0),
            AxisSpec::linear().domain(0.0, 100.0),
            vec![binding(
                "温度",
                SeriesKind::Line,
                vec![(10.0, 100.0), (0.0, 0.0), (5.0, 50.0)],
            )],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        assert_eq!(
            scene.plot_area,
            geom23_contracts::base::Rect2D {
                x: 50.0,
                y: 40.0,
                width: 300.0,
                height: 220.0
            }
        );
        assert_eq!(scene.x_axis.range, (50.0, 350.0));
        assert_eq!(scene.y_axis.range, (260.0, 40.0));
        assert_eq!(
            scene.x_axis.ticks.values,
            vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]
        );
        assert_eq!(
            scene.y_axis.ticks.values,
            vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]
        );

        // 第一项是白色背景，接着是网格 / 轴线 / 刻度 / 标签，最后是折线
        assert!(matches!(
            scene.shapes.first(),
            Some(Shape::Rect { x, y, width, height, .. })
                if *x == 0.0 && *y == 0.0 && *width == 400.0 && *height == 300.0
        ));
        let polylines: Vec<&Shape> = scene
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Polyline { .. }))
            .collect();
        assert_eq!(polylines.len(), 1);
        let Shape::Polyline { points, stroke } = polylines[0] else {
            unreachable!();
        };
        // 输入乱序（10, 0, 5）× 坐标已被按 X 排序
        assert_eq!(points.len(), 3);
        approx(points[0].x, 50.0);
        approx(points[0].y, 260.0);
        approx(points[1].x, 200.0);
        approx(points[1].y, 150.0);
        approx(points[2].x, 350.0);
        approx(points[2].y, 40.0);
        assert_eq!(stroke.color, Theme::default().palette[0]);
        approx(stroke.width, 2.0);
        // 没有图例：不出现图例文字
        assert!(scene.legend.is_empty());
    }

    #[test]
    fn line_auto_domain_does_not_force_zero() {
        let data = SeriesData::from_xy(&[0.0, 1.0], &[100.0, 120.0]).unwrap();
        let chart = Chart::build(
            ChartOptions::new(400.0, 300.0),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![SeriesBinding::new(
                SeriesSpec::new("温度", SeriesKind::Line, 0, 1).unwrap(),
                data,
            )],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        assert_eq!(scene.y_axis.domain, (100.0, 120.0));
        assert_eq!(
            scene.y_axis.ticks.values,
            vec![100.0, 105.0, 110.0, 115.0, 120.0]
        );
    }

    #[test]
    fn bar_chart_uses_band_slots_and_includes_zero() {
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::band().categories(vec!["甲".into(), "乙".into(), "丙".into()]),
            AxisSpec::linear(),
            vec![binding(
                "销量",
                SeriesKind::Bar,
                vec![(0.0, 10.0), (1.0, 20.0), (2.0, 30.0)],
            )],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        // 柱系列 Y 自动域并入 0：0..30
        assert_eq!(scene.y_axis.domain, (0.0, 30.0));
        assert_eq!(scene.x_axis.ticks.labels, vec!["甲", "乙", "丙"]);
        let bars: Vec<(f64, f64, f64, f64)> = scene
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Rect {
                    x,
                    y,
                    width,
                    height,
                    fill,
                } if *fill == Theme::default().palette[0] && *height > 0.0 => {
                    Some((*x, *y, *width, *height))
                }
                _ => None,
            })
            .collect();
        assert_eq!(bars.len(), 3);
        // 绘图区宽 300，3 个分带 → 带宽 100；组宽 80、单柱宽 72
        approx(bars[0].2, 72.0);
        approx(bars[0].0 + bars[0].2 / 2.0, 50.0 + 50.0);
        approx(bars[1].0 + bars[1].2 / 2.0, 50.0 + 150.0);
        approx(bars[2].0 + bars[2].2 / 2.0, 50.0 + 250.0);
        // 第一根柱：值 10 → 像素高度 = 10 / 30 * 220
        approx(bars[0].3, 220.0 * 10.0 / 30.0);
        approx(bars[0].1 + bars[0].3, 260.0);
        // 标签文字里出现分类名
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Text { text, anchor: TextAnchor::Middle, baseline: TextBaseline::Top, .. } if text == "乙"
        )));
    }

    #[test]
    fn multiple_bar_series_sit_side_by_side() {
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::band(),
            AxisSpec::linear(),
            vec![
                binding("一季度", SeriesKind::Bar, vec![(0.0, 10.0)]),
                binding("二季度", SeriesKind::Bar, vec![(0.0, 20.0)]),
            ],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        let bars: Vec<(f64, f64)> = scene
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Rect {
                    x, y, width, fill, ..
                } if *fill == Theme::default().palette[0]
                    || *fill == Theme::default().palette[1] =>
                {
                    if *y < 260.0 && *width < 100.0 {
                        Some((*x, *width))
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        assert_eq!(bars.len(), 2);
        // 分带轴只有一个格子：自动域撑成 -0.5..0.5，带宽 150；组宽 120，单柱宽 54
        approx(bars[0].1, 54.0);
        approx(bars[1].1, 54.0);
        // 第一根中心在槽中心左侧 30，第二根在右侧 30；槽中心 = 50 + 150
        approx(bars[0].0 + 27.0, 200.0 - 30.0);
        approx(bars[1].0 + 27.0, 200.0 + 30.0);
    }

    #[test]
    fn scatter_and_area_geometry() {
        let scatter = Chart::build(
            fixed_options(),
            AxisSpec::linear().domain(0.0, 10.0),
            AxisSpec::linear().domain(0.0, 100.0),
            vec![SeriesBinding::new(
                SeriesSpec::new("样本", SeriesKind::Scatter, 0, 1)
                    .unwrap()
                    .with_point_radius(4.0),
                SeriesData::from_xy(&[0.0, 5.0, 10.0], &[0.0, 50.0, 100.0]).unwrap(),
            )],
        )
        .unwrap();
        let scene = scatter.render().unwrap();
        let circles: Vec<&Shape> = scene
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Circle { .. }))
            .collect();
        assert_eq!(circles.len(), 3);
        let Shape::Circle { center, radius, .. } = circles[1] else {
            unreachable!();
        };
        approx(center.x, 200.0);
        approx(center.y, 150.0);
        approx(*radius, 4.0);

        let area = Chart::build(
            fixed_options(),
            AxisSpec::linear().domain(0.0, 10.0),
            AxisSpec::linear().domain(0.0, 100.0),
            vec![binding(
                "面积",
                SeriesKind::Area,
                vec![(0.0, 0.0), (10.0, 100.0)],
            )],
        )
        .unwrap();
        let scene = area.render().unwrap();
        let polygons: Vec<&Shape> = scene
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Polygon { .. }))
            .collect();
        assert_eq!(polygons.len(), 1);
        let Shape::Polygon { points, fill } = polygons[0] else {
            unreachable!();
        };
        // 2 个数据点 + 2 个基线角点
        assert_eq!(points.len(), 4);
        approx(points[2].y, 260.0);
        approx(points[3].y, 260.0);
        approx(f64::from(fill.a), f64::from(Theme::default().area_opacity));
        assert_eq!(
            scene
                .shapes
                .iter()
                .filter(|shape| matches!(shape, Shape::Polyline { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn log_axis_chart_renders_decade_ticks() {
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::linear().domain(0.0, 2.0),
            AxisSpec::log(),
            vec![binding(
                "增长",
                SeriesKind::Line,
                vec![(0.0, 1.0), (2.0, 100.0)],
            )],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        assert_eq!(scene.y_axis.domain, (1.0, 100.0));
        assert_eq!(scene.y_axis.ticks.values, vec![1.0, 10.0, 100.0]);
        // 10 在对数轴正中：绘图区 y 40..260 → 150
        approx(scene.y_axis.map(10.0), 150.0);
    }

    #[test]
    fn title_legend_and_axes_titles_are_placed() {
        let options = ChartOptions::new(600.0, 400.0).title("月度销量");
        let chart = Chart::build(
            options.clone(),
            AxisSpec::band()
                .title("月份")
                .categories(vec!["一月".into(), "二月".into()]),
            AxisSpec::linear().title("件"),
            vec![
                binding("销量", SeriesKind::Bar, vec![(0.0, 10.0), (1.0, 20.0)]),
                binding("成本", SeriesKind::Bar, vec![(0.0, 5.0), (1.0, 8.0)]),
            ],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        assert!(scene.plot_area.width > 0.0 && scene.plot_area.height > 0.0);
        assert_eq!(scene.legend.len(), 2);
        assert_eq!(scene.legend[0].name, "销量");
        assert_eq!(scene.legend[0].series_index, 0);
        assert_eq!(scene.legend[0].color, Theme::default().palette[0]);
        assert_eq!(scene.legend[1].color, Theme::default().palette[1]);
        // 图例色块在标题下方、绘图区上方
        assert!(scene.legend[0].swatch.y + scene.legend[0].swatch.height <= scene.plot_area.y);
        // 标题文字
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Text { text, size, anchor: TextAnchor::Middle, .. } if text == "月度销量" && (*size - 18.0).abs() < 1e-9
        )));
        // 轴标题
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Text { text, .. } if text == "月份"
        )));
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Text { text, .. } if text == "件"
        )));
        // 每个图例色块与文字都在图元里
        for entry in &scene.legend {
            assert!(scene.shapes.iter().any(|shape| matches!(
                shape,
                Shape::Rect { x, y, width, height, fill }
                    if (*x - entry.swatch.x).abs() < 1e-9
                        && (*y - entry.swatch.y).abs() < 1e-9
                        && (*width - entry.swatch.width).abs() < 1e-9
                        && (*height - entry.swatch.height).abs() < 1e-9
                        && *fill == entry.color
            )));
        }
    }

    #[test]
    fn custom_series_color_overrides_palette() {
        let red = srgb_hex(0xFF0000);
        let binding = SeriesBinding::new(
            SeriesSpec::new("销量", SeriesKind::Line, 0, 1)
                .unwrap()
                .with_color(red),
            SeriesData::from_xy(&[0.0, 1.0], &[0.0, 1.0]).unwrap(),
        );
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![binding],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Polyline { stroke, .. } if stroke.color == red
        )));
    }

    #[test]
    fn legend_wraps_when_too_wide() {
        let options = ChartOptions::new(300.0, 300.0);
        let mut series = Vec::new();
        for index in 0..6 {
            series.push(binding(
                &format!("系列名称-{index}"),
                SeriesKind::Line,
                vec![(0.0, 0.0), (1.0, 1.0)],
            ));
        }
        let chart = Chart::build(options, AxisSpec::linear(), AxisSpec::linear(), series).unwrap();
        let scene = chart.render().unwrap();
        assert_eq!(scene.legend.len(), 6);
        let first_row_y = scene.legend[0].swatch.y;
        assert!(scene
            .legend
            .iter()
            .any(|entry| (entry.swatch.y - first_row_y).abs() > 1.0));
    }

    #[test]
    fn invalid_inputs_fail_at_build() {
        // 画布太小：边距挤出负绘图区
        assert!(matches!(
            Chart::build(
                ChartOptions::new(60.0, 60.0),
                AxisSpec::linear(),
                AxisSpec::linear(),
                vec![binding("a", SeriesKind::Line, vec![(0.0, 0.0), (1.0, 1.0)])],
            ),
            Err(PlotError::BadLayout(_))
        ));

        // 空调色板
        let mut theme = Theme::default();
        theme.palette.clear();
        assert!(matches!(
            Chart::build(
                ChartOptions::new(400.0, 300.0).theme(theme),
                AxisSpec::linear(),
                AxisSpec::linear(),
                vec![binding("a", SeriesKind::Line, vec![(0.0, 0.0), (1.0, 1.0)])],
            ),
            Err(PlotError::BadLayout(_))
        ));

        // 分带轴要求整数 X
        assert!(matches!(
            Chart::build(
                ChartOptions::new(400.0, 300.0),
                AxisSpec::band(),
                AxisSpec::linear(),
                vec![binding("a", SeriesKind::Bar, vec![(0.5, 1.0)])],
            ),
            Err(PlotError::BadData(_))
        ));

        // 显式上边距小于标题 + 图例占位
        assert!(matches!(
            Chart::build(
                ChartOptions::new(400.0, 300.0)
                    .title("标题")
                    .margin(Margin {
                        left: 40.0,
                        right: 40.0,
                        top: 5.0,
                        bottom: 40.0,
                    }),
                AxisSpec::linear(),
                AxisSpec::linear(),
                vec![binding("a", SeriesKind::Line, vec![(0.0, 0.0), (1.0, 1.0)])],
            ),
            Err(PlotError::BadLayout(_))
        ));

        // 线宽非法（声明字段被外部改成 0）
        let mut bad = SeriesSpec::new("a", SeriesKind::Line, 0, 1).unwrap();
        bad.line_width = 0.0;
        let series =
            SeriesBinding::new(bad, SeriesData::from_xy(&[0.0, 1.0], &[0.0, 1.0]).unwrap());
        assert!(matches!(
            Chart::build(
                ChartOptions::new(400.0, 300.0),
                AxisSpec::linear(),
                AxisSpec::linear(),
                vec![series],
            ),
            Err(PlotError::BadData(_))
        ));
    }

    #[test]
    fn read_at_finds_nearest_data_point_with_table_values() {
        let data = SeriesData::from_xy(&[0.0, 2.0, 4.0, 6.0], &[0.0, 40.0, 20.0, 80.0]).unwrap();
        let table_points = data.points().to_vec();
        let chart = Chart::build(
            ChartOptions::new(400.0, 300.0).legend(false),
            AxisSpec::linear().domain(0.0, 6.0),
            AxisSpec::linear().domain(0.0, 80.0),
            vec![SeriesBinding::new(
                SeriesSpec::new("温度", SeriesKind::Line, 0, 1).unwrap(),
                data,
            )],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        assert_eq!(scene.anchors.len(), 4);
        // 每个锚点的数据值就是数据表里的原值
        for (index, anchor) in scene.anchors.iter().enumerate() {
            assert_eq!(anchor.series_index, 0);
            assert_eq!(anchor.point_index, index);
            assert_eq!(anchor.data, table_points[index]);
        }

        // 指针落在第 2 个锚点旁边 (2, -3) 像素：读数命中第 2 个点，返回值与数据表一致
        let target = scene.anchors[2].position;
        let pointer = (target.x + 2.0, target.y - 3.0);
        let readout = chart.read_at(&scene, pointer, 10.0).unwrap();
        assert_eq!(readout.series_index, 0);
        assert_eq!(readout.series_name, "温度");
        assert_eq!(readout.point_index, 2);
        assert_eq!(readout.data, table_points[2]);
        assert_eq!(readout.position, target);
        approx(readout.distance, 13.0_f64.sqrt());

        // 离两个点都远（容差外）→ None
        assert!(chart.read_at(&scene, (395.0, 5.0), 3.0).is_none());
        // 非有限 / 负容差 → None
        assert!(chart.read_at(&scene, (f64::NAN, 0.0), 10.0).is_none());
        assert!(chart.read_at(&scene, pointer, -1.0).is_none());
    }

    #[test]
    fn read_at_uses_bar_top_centre_as_anchor() {
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::band(),
            AxisSpec::linear(),
            vec![binding(
                "销量",
                SeriesKind::Bar,
                vec![(0.0, 10.0), (1.0, 20.0)],
            )],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        // 柱锚点：x 是柱中心（与柱矩形中心一致），y 是值端像素
        let bar_rects: Vec<(f64, f64)> = scene
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Rect { x, width, fill, .. } if *fill == Theme::default().palette[0] => {
                    Some((*x + *width / 2.0, *width))
                }
                _ => None,
            })
            .collect();
        assert_eq!(bar_rects.len(), 2);
        for (index, anchor) in scene.anchors.iter().enumerate() {
            approx(anchor.position.x, bar_rects[index].0);
        }
        let target = scene.anchors[1].position;
        let readout = chart
            .read_at(&scene, (target.x - 4.0, target.y + 5.0), 12.0)
            .unwrap();
        assert_eq!(readout.point_index, 1);
        assert_eq!(
            readout.data,
            geom23_contracts::base::Point2D { x: 1.0, y: 20.0 }
        );
    }

    #[test]
    fn value_at_maps_pixels_back_to_data_inside_plot_area() {
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::linear().domain(0.0, 10.0),
            AxisSpec::linear().domain(0.0, 100.0),
            vec![binding(
                "线",
                SeriesKind::Line,
                vec![(0.0, 0.0), (10.0, 100.0)],
            )],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        // 绘图区 50,40 → 350,260
        let middle = scene.value_at((200.0, 150.0)).unwrap();
        approx(middle.x, 5.0);
        approx(middle.y, 50.0);
        let corner = scene.value_at((50.0, 260.0)).unwrap();
        approx(corner.x, 0.0);
        approx(corner.y, 0.0);
        // 绘图区外 / 非有限 → None
        assert!(scene.value_at((49.0, 150.0)).is_none());
        assert!(scene.value_at((200.0, 261.0)).is_none());
        assert!(scene.value_at((f64::NAN, 150.0)).is_none());
    }

    #[test]
    fn render_sized_relayouts_and_translated_shifts() {
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::linear().domain(0.0, 10.0),
            AxisSpec::linear().domain(0.0, 100.0),
            vec![binding(
                "线",
                SeriesKind::Line,
                vec![(0.0, 0.0), (10.0, 100.0)],
            )],
        )
        .unwrap();
        let small = chart.render_sized(200.0, 150.0).unwrap();
        assert_eq!(small.width, 200.0);
        assert_eq!(small.height, 150.0);
        // 显式边距不变 → 绘图区 300×220 缩到 100×70
        approx(small.plot_area.width, 100.0);
        approx(small.plot_area.height, 70.0);
        approx(small.x_axis.range.1, 150.0);
        approx(small.y_axis.range.0, 110.0);
        // 图表自身选项没被改动
        approx(chart.options().width, 400.0);

        // 平移：画布尺寸不变，绘图区 / 轴像素域 / 锚点 / 图元整体平移
        let moved = small.translated(30.0, 20.0);
        assert_eq!(moved.width, 200.0);
        approx(moved.plot_area.x, small.plot_area.x + 30.0);
        approx(moved.plot_area.y, small.plot_area.y + 20.0);
        approx(moved.x_axis.range.0, small.x_axis.range.0 + 30.0);
        approx(moved.y_axis.range.1, small.y_axis.range.1 + 20.0);
        approx(
            moved.anchors[1].position.x,
            small.anchors[1].position.x + 30.0,
        );
        approx(
            moved.anchors[1].position.y,
            small.anchors[1].position.y + 20.0,
        );
        // 平移后 value_at 仍按新坐标反算同一数据点
        let target = moved.anchors[1].position;
        let value = moved.value_at((target.x, target.y)).unwrap();
        approx(value.x, 10.0);
        approx(value.y, 100.0);
        // 零平移原样返回
        assert_eq!(small.translated(0.0, 0.0), small);

        // 非法尺寸在 render_sized 被拒
        assert!(matches!(
            chart.render_sized(0.0, 150.0),
            Err(PlotError::BadLayout(_))
        ));
    }

    #[test]
    fn chart_to_svg_matches_scene_export() {
        let chart = Chart::build(
            ChartOptions::new(400.0, 300.0).title("正弦"),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![binding(
                "曲线",
                SeriesKind::Line,
                vec![(0.0, 0.0), (1.0, 1.0)],
            )],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        let svg = chart.to_svg().unwrap();
        assert_eq!(svg, scene.to_svg());
        assert!(svg.contains("<svg "));
        assert!(svg.contains("<polyline "));
        assert!(svg.contains(">正弦</text>"));
        assert!(svg.ends_with("</svg>\n"));
    }

    #[test]
    fn dual_axis_maps_right_series_with_its_own_axis() {
        let left = SeriesBinding::new(
            SeriesSpec::new("x²", SeriesKind::Line, 0, 1)
                .unwrap()
                .with_color(geom23_contracts::base::Color4::new(1.0, 0.0, 0.0, 1.0)),
            SeriesData::from_xy(&[0.0, 5.0, 10.0], &[0.0, 25.0, 100.0]).unwrap(),
        );
        let right = SeriesBinding::new(
            SeriesSpec::new("√x", SeriesKind::Line, 0, 1)
                .unwrap()
                .on_right_axis()
                .with_color(geom23_contracts::base::Color4::new(0.0, 0.0, 1.0, 1.0)),
            SeriesData::from_xy(&[0.0, 5.0, 10.0], &[0.0, 5f64.sqrt(), 10f64.sqrt()]).unwrap(),
        );
        let chart = Chart::build_dual(
            ChartOptions::new(520.0, 320.0).legend(false),
            AxisSpec::linear().domain(0.0, 10.0),
            AxisSpec::linear(),
            AxisSpec::linear().title("右轴"),
            vec![left, right],
        )
        .unwrap();
        let scene = chart.render().unwrap();
        // 左轴只按左系列求并：0..100；右轴只按右系列求并：0..4（√10 ≈ 3.162 → 步长 1 的整齐端点）
        assert_eq!(scene.y_axis.domain, (0.0, 100.0));
        let right_axis = scene.y_right_axis.as_ref().expect("双纵轴图应有右轴");
        assert_eq!(right_axis.domain, (0.0, 4.0));
        assert_eq!(right_axis.ticks.values, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        approx(right_axis.range.0, scene.y_axis.range.0);
        approx(right_axis.range.1, scene.y_axis.range.1);

        let plot_right = scene.plot_area.x + scene.plot_area.width;
        let plot_bottom = scene.plot_area.y + scene.plot_area.height;
        let plot_top = scene.plot_area.y;
        // 右轴刻度标签在绘图区右侧、左对齐；右轴标题在右上
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Text { text, anchor: TextAnchor::Start, x, .. } if text == "3" && *x > plot_right
        )));
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Text { text, anchor: TextAnchor::End, x, .. } if text == "右轴" && (*x - plot_right).abs() < 1e-6
        )));
        // 右轴刻度线朝右（从 plot_right 到 plot_right + tick_length）
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Line { from, to, .. }
                if (from.x - plot_right).abs() < 1e-6
                    && from.y >= plot_top - 1e-6
                    && from.y <= plot_bottom + 1e-6
                    && (to.x - plot_right) > 0.0
        )));

        // 左系列按左轴映射（25 / 100），右系列按右轴映射（√5 / 4）
        let left_anchor = scene
            .anchors
            .iter()
            .find(|anchor| anchor.series_index == 0 && anchor.point_index == 1)
            .unwrap();
        let right_anchor = scene
            .anchors
            .iter()
            .find(|anchor| anchor.series_index == 1 && anchor.point_index == 1)
            .unwrap();
        approx(
            left_anchor.position.y,
            plot_bottom - 0.25 * (plot_bottom - plot_top),
        );
        approx(
            right_anchor.position.y,
            plot_bottom - (5f64.sqrt() / 4.0) * (plot_bottom - plot_top),
        );
        // 读数仍返回右系列原值
        let readout = chart
            .read_at(
                &scene,
                (right_anchor.position.x, right_anchor.position.y),
                4.0,
            )
            .unwrap();
        assert_eq!(readout.series_index, 1);
        assert_eq!(readout.data.y, 5f64.sqrt());

        // 平移后右轴像素域一起走
        let moved = scene.translated(30.0, 20.0);
        let moved_right = moved.y_right_axis.as_ref().unwrap();
        approx(moved_right.range.0, right_axis.range.0 + 20.0);

        // 单纵轴图里挂右轴系列 → 装配拒绝；双纵轴图右轴没有系列 → 装配拒绝
        let orphan = Chart::build(
            ChartOptions::new(400.0, 300.0),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![SeriesBinding::new(
                SeriesSpec::new("r", SeriesKind::Line, 0, 1)
                    .unwrap()
                    .on_right_axis(),
                SeriesData::from_xy(&[0.0, 1.0], &[0.0, 1.0]).unwrap(),
            )],
        );
        assert!(matches!(orphan, Err(PlotError::BadDomain(_))));
        let no_right_series = Chart::build_dual(
            ChartOptions::new(400.0, 300.0),
            AxisSpec::linear(),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![binding("l", SeriesKind::Line, vec![(0.0, 0.0), (1.0, 1.0)])],
        );
        assert!(matches!(no_right_series, Err(PlotError::BadData(_))));
    }

    #[test]
    fn annotation_draws_plate_text_and_arrow_to_target() {
        let chart = Chart::build(
            fixed_options(),
            AxisSpec::linear().domain(0.0, 10.0),
            AxisSpec::linear().domain(0.0, 100.0),
            vec![binding(
                "线",
                SeriesKind::Line,
                vec![(0.0, 0.0), (10.0, 100.0)],
            )],
        )
        .unwrap()
        .annotate(Annotation::new(
            Point2D { x: 5.0, y: 100.0 },
            Point2D { x: 2.0, y: 50.0 },
            "峰值",
        ));
        assert_eq!(chart.annotations().len(), 1);
        let scene = chart.render().unwrap();
        // 目标像素 = 绘图区 (50..350, 40..260) 上的 (5, 100) → (200, 40)；文字锚点 (2, 50) → (110, 150)
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Polygon { points, .. }
                if points.len() == 3
                    && (points[0].x - 200.0).abs() < 1e-6
                    && (points[0].y - 40.0).abs() < 1e-6
        )));
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Text { text, x, y, anchor: TextAnchor::Start, baseline: TextBaseline::Middle, .. }
                if text == "峰值"
                    && (*x - 110.0).abs() < 1e-6
                    && (*y - 150.0).abs() < 1e-6
        )));
        // 文字底板（浅色矩形）以 12 px 中线锚点为中心，四周各留 3 px：x 107、y 150 - 6 - 3 = 141、高 18
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Rect { x, y, width, height, .. }
                if (*x - 107.0).abs() < 1e-6
                    && (*y - 141.0).abs() < 1e-6
                    && *width > 29.0
                    && (*height - 18.0).abs() < 1e-6
        )));
        // 引出线从底板边缘出发、终点在目标点反方向 8 px 处
        assert!(scene.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Line { to, .. }
                if to.x > 190.0
                    && to.x < 200.0
                    && to.y > 42.0
                    && to.y < 52.0
        )));

        // 空文字标注不画；非有限坐标在出图时被拒
        let blank = Chart::build(
            fixed_options(),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![binding(
                "线",
                SeriesKind::Line,
                vec![(0.0, 0.0), (1.0, 1.0)],
            )],
        )
        .unwrap()
        .annotate(Annotation::new(
            Point2D { x: 0.5, y: 0.5 },
            Point2D { x: 0.2, y: 0.2 },
            "   ",
        ));
        assert!(!blank.render().unwrap().shapes.iter().any(|shape| matches!(
            shape,
            Shape::Text { text, .. } if text.trim().is_empty()
        )));

        let bad = Chart::build(
            fixed_options(),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![binding(
                "线",
                SeriesKind::Line,
                vec![(0.0, 0.0), (1.0, 1.0)],
            )],
        )
        .unwrap()
        .annotate(Annotation::new(
            Point2D {
                x: f64::NAN,
                y: 0.0,
            },
            Point2D { x: 0.0, y: 0.0 },
            "坏",
        ));
        assert!(matches!(bad.render(), Err(PlotError::BadData(_))));
    }
}
