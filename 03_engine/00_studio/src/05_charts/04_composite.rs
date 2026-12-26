// 代码风格鸿蒙化
// USD 未涉及：综合图光栅化只写二维帧缓冲（多面板图表 + 三维曲线框），不碰 USD 场景。
//! 综合图（多面板）渲染：把 [`CompositeFigure`] 声明按给定像素尺寸排成 `rows × columns` 网格。
//!
//! - 二维面板：`Chart::render_sized(cell_w, cell_h)` 出图后 `translated` 进格子；
//! - 三维面板：曲线各轴归一化到 `[-1, 1]`，按偏航 `yaw`（绕 z 轴）+ 俯仰 `pitch`（绕水平轴）做正交投影，
//!   画立方体线框（浅灰）+ 曲线（面板色）+ 三个轴名 + 面板标题 + 「拖动旋转」提示，并登记每个数据点的投影锚点；
//! - 返回的 `shapes` 是整张图的像素坐标图元（可直接序列化 SVG），`base` 是同一份图元的线性帧缓冲
//!   （可直接写 PNG / 上屏），`panels` 存各面板的读数命中信息（鼠标读数 / 拖动旋转用）。

use std::time::Instant;

use geom23_contracts::base::{Color4, Extent2D, Point2D, Rect2D};
use geom23_image::buffer::{ImageBuffer, ImageDesc};
use geom23_image::layout::ChannelLayout;
use geom23_image::mode::BitDepth;
use geom23_plot::{
    srgb_hex, Chart, ChartScene, DataReadout, LineStyle, Shape, TextAnchor, TextBaseline,
};

use crate::charts::decl::{CompositeFigure, CompositePanel, Curve3d};
use crate::charts::paint::{paint_shape, TextPainter};
use crate::charts::{emit_step, step_log_enabled};
use crate::error::StudioError;

/// 三维面板默认朝向：偏航（绕 z 轴）弧度。
pub(crate) const DEFAULT_YAW: f32 = 0.65;
/// 三维面板默认朝向：俯仰（绕水平轴）弧度。
pub(crate) const DEFAULT_PITCH: f32 = 0.42;
/// 拖动旋转灵敏度：每像素多少弧度。
pub(crate) const DRAG_RADIANS_PER_PIXEL: f32 = 0.01;
/// 俯仰角夹取范围（弧度）：不翻过头顶 / 脚底。
pub(crate) const PITCH_LIMIT: f32 = 1.45;

/// 三维曲线的一个数据点（读数 / 命中用）：数据坐标 + 当前旋转下的投影像素坐标。
#[derive(Clone, Copy, Debug)]
pub(crate) struct CurvePointHit {
    pub data: [f64; 3],
    pub position: Point2D,
}

/// 一个面板的命中信息（读数 / 三维拖动用）。
pub(crate) struct PanelHit {
    /// 面板在画布里的格子矩形（像素）。
    pub rect: Rect2D,
    /// 二维面板：图表（与平移后的场景）；三维面板为 `None`。
    pub chart: Option<Chart>,
    /// 二维面板：平移进格子后的场景；三维面板为 `None`。
    pub scene: Option<ChartScene>,
    /// 三维面板：曲线每个点的数据与投影像素坐标；二维面板为空。
    pub curve_points: Vec<CurvePointHit>,
    /// 三维面板：曲线颜色。
    pub curve_color: Option<Color4>,
}

/// 综合图渲染结果。
pub(crate) struct CompositeRender {
    /// 画布宽（像素）。
    pub width: u32,
    /// 画布高（像素）。
    pub height: u32,
    /// 整张图的图元（与 `base` 同口径，像素坐标）。
    pub shapes: Vec<Shape>,
    /// 整张图栅格化后的线性帧缓冲（导出 PNG 用；窗口显示时可 `take()` 后拷进上屏缓冲再丢弃）。
    pub base: Option<ImageBuffer>,
    /// 各面板命中信息（行优先，与声明 panels 一一对应）。
    pub panels: Vec<PanelHit>,
    /// 三维曲线面板的下标（没有则为 `None`）。
    pub curve_panel: Option<usize>,
    /// 三维曲线面板的图元在 `shapes` 里的下标范围 `[start, end)`（拖动旋转时只替换这一段）。
    pub curve_shapes: Option<(usize, usize)>,
}

/// 综合图里的一次鼠标读数命中：二维面板的数据点，或三维曲线的点。
#[derive(Clone, Debug)]
pub(crate) enum CompositeHit {
    /// 二维面板命中（`panel` 是面板下标）。
    Chart { panel: usize, readout: DataReadout },
    /// 三维曲线命中（`panel`、`index` 是面板 / 点下标）。
    Curve3d {
        panel: usize,
        index: usize,
        data: [f64; 3],
        position: Point2D,
        distance: f64,
    },
}

impl CompositeHit {
    /// 命中距离（像素）。
    pub(crate) fn distance(&self) -> f64 {
        match self {
            Self::Chart { readout, .. } => readout.distance,
            Self::Curve3d { distance, .. } => *distance,
        }
    }
}

/// 把综合图声明渲染成 `width × height` 像素的图元 + 帧缓冲 + 命中信息。
pub(crate) fn build_composite(
    figure: &CompositeFigure,
    width: u32,
    height: u32,
    yaw: f32,
    pitch: f32,
    text: &mut TextPainter,
) -> Result<CompositeRender, StudioError> {
    build_composite_inner(figure, width, height, yaw, pitch, text, true)
}

/// 与 [`build_composite`] 同实现，但不在内部打 `composite.*` 子步骤（导出路径在外层统一量 `export.*`，
/// 免得导出的大画幅读数与窗口帧的子步骤混在同一本账里）。
pub(crate) fn build_composite_unprofiled(
    figure: &CompositeFigure,
    width: u32,
    height: u32,
    yaw: f32,
    pitch: f32,
    text: &mut TextPainter,
) -> Result<CompositeRender, StudioError> {
    build_composite_inner(figure, width, height, yaw, pitch, text, false)
}

fn build_composite_inner(
    figure: &CompositeFigure,
    width: u32,
    height: u32,
    yaw: f32,
    pitch: f32,
    text: &mut TextPainter,
    profile: bool,
) -> Result<CompositeRender, StudioError> {
    let profiling = profile && step_log_enabled();
    if figure.rows == 0
        || figure.columns == 0
        || figure.panels.len() != figure.rows * figure.columns
    {
        return Err(StudioError::new("综合图：面板数与行列数不符"));
    }
    let total_w = f64::from(width.max(1));
    let total_h = f64::from(height.max(1));
    let gap = figure.gap.max(0.0);
    let columns = figure.columns as f64;
    let rows = figure.rows as f64;
    let cell_w = (total_w - gap * (columns - 1.0)) / columns;
    let cell_h = (total_h - gap * (rows - 1.0)) / rows;
    if !cell_w.is_finite() || !cell_h.is_finite() || cell_w <= 0.0 || cell_h <= 0.0 {
        return Err(StudioError::new(format!(
            "综合图「{}」：画幅 {}×{} 排不下 {}×{} 个面板（间距 {gap}）",
            figure.name, width, height, figure.rows, figure.columns
        )));
    }

    let mut shapes: Vec<Shape> = Vec::new();
    if figure.background.a > 0.0 {
        shapes.push(Shape::Rect {
            x: 0.0,
            y: 0.0,
            width: total_w,
            height: total_h,
            fill: figure.background,
        });
    }
    let mark = Instant::now();
    let mut panels = Vec::with_capacity(figure.panels.len());
    let mut curve_panel = None;
    let mut curve_shapes = None;
    for (index, panel) in figure.panels.iter().enumerate() {
        let column = index % figure.columns;
        let row = index / figure.columns;
        let rect = Rect2D {
            x: column as f64 * (cell_w + gap),
            y: row as f64 * (cell_h + gap),
            width: cell_w,
            height: cell_h,
        };
        match panel {
            CompositePanel::Chart { chart, .. } => {
                let scene = chart.render_sized(cell_w, cell_h).map_err(|error| {
                    StudioError::new(format!(
                        "综合图「{}」第 {} 个面板出图失败：{error}",
                        figure.name,
                        index + 1
                    ))
                })?;
                let scene = scene.translated(rect.x, rect.y);
                // 面板背景与整张综合图背景同为不透明同色（如都是白底）时，这一块已被综合图背景铺过，
                // 不再重复画一遍（省下每帧首帧 / 拖动旋转 / 导出时对整块面板的大矩形填充）；
                // 半透明背景或不同色仍照常画。
                let mut first = 0;
                if figure.background.a >= 1.0 - 1e-6 {
                    if let Some(Shape::Rect {
                        x,
                        y,
                        width,
                        height,
                        fill,
                    }) = scene.shapes.first()
                    {
                        if *x == rect.x
                            && *y == rect.y
                            && (*width - rect.width).abs() < 1e-6
                            && (*height - rect.height).abs() < 1e-6
                            && *fill == figure.background
                        {
                            first = 1;
                        }
                    }
                }
                shapes.extend(scene.shapes[first..].iter().cloned());
                panels.push(PanelHit {
                    rect,
                    chart: Some(chart.clone()),
                    scene: Some(scene),
                    curve_points: Vec::new(),
                    curve_color: None,
                });
            }
            CompositePanel::Curve3d(curve) => {
                let (panel_shapes, points) = render_curve3d(curve, rect, yaw, pitch)?;
                let start = shapes.len();
                shapes.extend(panel_shapes);
                curve_shapes = Some((start, shapes.len()));
                curve_panel = Some(index);
                panels.push(PanelHit {
                    rect,
                    chart: None,
                    scene: None,
                    curve_points: points,
                    curve_color: Some(curve.color),
                });
            }
        }
    }

    if profiling {
        emit_step("composite.panels", mark.elapsed().as_secs_f64() * 1e3);
    }
    let mark = Instant::now();
    let mut base = ImageBuffer::new(ImageDesc::new(
        Extent2D { width, height },
        ChannelLayout::Rgba,
        BitDepth::F32,
    ));
    if profiling {
        emit_step("composite.buffer", mark.elapsed().as_secs_f64() * 1e3);
    }
    let mark = Instant::now();
    // 按图元种类分别累计光栅化耗时（仅在 `GEOM23_STEP_LOG` 采样时打点），用来定位综合图绘制热点。
    let mut by_kind = [0.0f64; 6];
    for shape in &shapes {
        let start = if profiling {
            Some(Instant::now())
        } else {
            None
        };
        paint_shape(&mut base, shape, text)?;
        if let Some(start) = start {
            let slot = match shape {
                Shape::Rect { .. } => 0,
                Shape::Line { .. } => 1,
                Shape::Polyline { .. } => 2,
                Shape::Polygon { .. } => 3,
                Shape::Circle { .. } => 4,
                Shape::Text { .. } => 5,
            };
            by_kind[slot] += start.elapsed().as_secs_f64() * 1e3;
        }
    }
    if profiling {
        emit_step("composite.paint", mark.elapsed().as_secs_f64() * 1e3);
        for (name, ms) in [
            ("paint.rect", by_kind[0]),
            ("paint.line", by_kind[1]),
            ("paint.polyline", by_kind[2]),
            ("paint.polygon", by_kind[3]),
            ("paint.circle", by_kind[4]),
            ("paint.text", by_kind[5]),
        ] {
            if ms > 0.0 {
                emit_step(name, ms);
            }
        }
    }

    Ok(CompositeRender {
        width,
        height,
        shapes,
        base: Some(base),
        panels,
        curve_panel,
        curve_shapes,
    })
}

/// 只重画三维曲线面板（拖动旋转用）：把 `base` 里该面板格子恢复成综合图底色，再把新朝向下的
/// 立方体线框 / 曲线 / 轴名 / 标题画回去，并就地更新命中信息与 `shapes` 里对应的图元段。
///
/// 不重排也不重画其余二维面板（它们与旋转无关）；返回 `Ok(true)` 表示已局部刷新，
/// `Ok(false)` 表示前提不满足（无三维面板 / 底色半透明 / 画幅不符），由调用方回退整幅重建。
pub(crate) fn refresh_curve3d(
    figure: &CompositeFigure,
    render: &mut CompositeRender,
    base: &mut ImageBuffer,
    yaw: f32,
    pitch: f32,
    text: &mut TextPainter,
) -> Result<bool, StudioError> {
    if figure.background.a < 1.0 - 1e-6 {
        return Ok(false);
    }
    let Some(curve_index) = render.curve_panel else {
        return Ok(false);
    };
    let Some(CompositePanel::Curve3d(curve)) = figure.panels.get(curve_index) else {
        return Ok(false);
    };
    let Some(rect) = render.panels.get(curve_index).map(|panel| panel.rect) else {
        return Ok(false);
    };
    if base.width() != render.width || base.height() < render.height {
        return Ok(false);
    }
    let profiling = step_log_enabled();
    let mark = Instant::now();
    let (panel_shapes, points) = render_curve3d(curve, rect, yaw, pitch)?;
    if profiling {
        emit_step("composite.curve_layout", mark.elapsed().as_secs_f64() * 1e3);
    }
    let mark = Instant::now();
    // 先把面板格子擦回综合图底色（不透明底色直接盖掉旧线框 / 旧曲线），再画新朝向的图元。
    let clear = Shape::Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        fill: figure.background,
    };
    paint_shape(base, &clear, text)?;
    for shape in &panel_shapes {
        paint_shape(base, shape, text)?;
    }
    if profiling {
        emit_step("composite.curve_paint", mark.elapsed().as_secs_f64() * 1e3);
    }
    // 更新该面板的三维投影锚点（读数 / 命中测试用）与整张图图元列表里的三维段（SVG 口径一致）。
    if let Some(panel) = render.panels.get_mut(curve_index) {
        panel.curve_points = points;
    }
    let new_len = panel_shapes.len();
    if let Some((start, end)) = render.curve_shapes {
        render.shapes.splice(start..end, panel_shapes);
        render.curve_shapes = Some((start, start + new_len));
    }
    Ok(true)
}

/// 渲染一个三维曲线面板：立方体线框 + 曲线 + 轴名 + 标题 + 提示；返回图元与每个点的投影锚点。
fn render_curve3d(
    curve: &Curve3d,
    rect: Rect2D,
    yaw: f32,
    pitch: f32,
) -> Result<(Vec<Shape>, Vec<CurvePointHit>), StudioError> {
    if curve.points.len() < 2 {
        return Err(StudioError::new("综合图三维曲线至少需要 2 个点"));
    }
    if curve
        .points
        .iter()
        .any(|point| point.iter().any(|value| !value.is_finite()))
    {
        return Err(StudioError::new("综合图三维曲线含非有限坐标"));
    }
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for point in &curve.points {
        for axis in 0..3 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    let center = [
        0.5 * (min[0] + max[0]),
        0.5 * (min[1] + max[1]),
        0.5 * (min[2] + max[2]),
    ];
    let half = [
        0.5 * (max[0] - min[0]),
        0.5 * (max[1] - min[1]),
        0.5 * (max[2] - min[2]),
    ];
    let normalize = |point: &[f64; 3]| -> [f64; 3] {
        let mut out = [0.0; 3];
        for axis in 0..3 {
            out[axis] = if half[axis] > 1e-12 {
                (point[axis] - center[axis]) / half[axis]
            } else {
                0.0
            };
        }
        out
    };

    let (sin_yaw, cos_yaw) = f64::from(yaw).sin_cos();
    let (sin_pitch, cos_pitch) = f64::from(pitch).sin_cos();
    let view_size = rect.width.min(rect.height - 34.0).max(16.0);
    let scale = view_size * 0.27;
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5 + 8.0;
    let project = |p: [f64; 3]| -> Point2D {
        let x1 = p[0] * cos_yaw - p[1] * sin_yaw;
        let y1 = p[0] * sin_yaw + p[1] * cos_yaw;
        let z1 = p[2];
        let z2 = y1 * sin_pitch + z1 * cos_pitch;
        Point2D {
            x: cx + x1 * scale,
            y: cy - z2 * scale,
        }
    };

    let mut shapes = Vec::new();
    // 1) 立方体线框（±1）：12 条棱
    let wire = LineStyle {
        color: srgb_hex(0xC9CDD4),
        width: 1.0,
    };
    let corners: Vec<[f64; 3]> = [-1.0, 1.0]
        .iter()
        .flat_map(|x| {
            [-1.0, 1.0]
                .iter()
                .flat_map(move |y| [-1.0, 1.0].iter().map(move |z| [*x, *y, *z]))
        })
        .collect();
    for (i, a) in corners.iter().enumerate() {
        for b in corners.iter().skip(i + 1) {
            let differences = (0..3)
                .filter(|axis| (a[*axis] - b[*axis]).abs() > 1e-9)
                .count();
            if differences == 1 {
                shapes.push(Shape::Line {
                    from: project(*a),
                    to: project(*b),
                    stroke: wire,
                });
            }
        }
    }

    // 2) 曲线折线 + 数据点投影锚点
    let mut projected = Vec::with_capacity(curve.points.len());
    let mut hits = Vec::with_capacity(curve.points.len());
    for point in &curve.points {
        let position = project(normalize(point));
        projected.push(position);
        hits.push(CurvePointHit {
            data: *point,
            position,
        });
    }
    shapes.push(Shape::Polyline {
        points: projected,
        stroke: LineStyle {
            color: curve.color,
            width: 2.0,
        },
    });

    // 3) 轴名（立方体对应轴正端外侧）
    let axis_ink = srgb_hex(0x606266);
    let label_positions = [
        project([1.34, 0.0, 0.0]),
        project([0.0, 1.34, 0.0]),
        project([0.0, 0.0, 1.34]),
    ];
    for (label, position) in curve.axis_labels.iter().zip(label_positions) {
        shapes.push(Shape::Text {
            x: position.x,
            y: position.y,
            text: label.clone(),
            size: 12.0,
            color: axis_ink,
            anchor: TextAnchor::Middle,
            baseline: TextBaseline::Middle,
        });
    }

    // 4) 面板标题 + 操作提示
    shapes.push(Shape::Text {
        x: cx,
        y: rect.y + 18.0,
        text: curve.title.clone(),
        size: 14.0,
        color: srgb_hex(0x262626),
        anchor: TextAnchor::Middle,
        baseline: TextBaseline::Middle,
    });
    shapes.push(Shape::Text {
        x: rect.x + rect.width - 10.0,
        y: rect.y + rect.height - 8.0,
        text: String::from("拖动旋转"),
        size: 11.0,
        color: srgb_hex(0x909399),
        anchor: TextAnchor::End,
        baseline: TextBaseline::Bottom,
    });

    Ok((shapes, hits))
}

/// 鼠标读数：在综合图全部面板里找离 `pointer` 最近的数据点（二维面板按 `Chart::read_at`，
/// 三维面板按当前旋转下的投影锚点）；容差外 / 非有限返回 `None`。
pub(crate) fn hit_test(
    render: &CompositeRender,
    figure: &CompositeFigure,
    pointer: (f64, f64),
    tolerance: f64,
) -> Option<CompositeHit> {
    let (px, py) = pointer;
    if !px.is_finite() || !py.is_finite() || !tolerance.is_finite() || tolerance < 0.0 {
        return None;
    }
    let mut best: Option<CompositeHit> = None;
    for (index, panel) in render.panels.iter().enumerate() {
        match figure.panels.get(index) {
            Some(CompositePanel::Chart { chart, readout }) => {
                if !*readout {
                    continue;
                }
                let Some(scene) = &panel.scene else {
                    continue;
                };
                if let Some(hit) = chart.read_at(scene, pointer, tolerance) {
                    let better = best
                        .as_ref()
                        .is_none_or(|current| hit.distance < current.distance());
                    if better {
                        best = Some(CompositeHit::Chart {
                            panel: index,
                            readout: hit,
                        });
                    }
                }
            }
            Some(CompositePanel::Curve3d(_)) => {
                for (point_index, point) in panel.curve_points.iter().enumerate() {
                    let dx = point.position.x - px;
                    let dy = point.position.y - py;
                    let distance = (dx * dx + dy * dy).sqrt();
                    if distance <= tolerance
                        && best
                            .as_ref()
                            .is_none_or(|current| distance < current.distance())
                    {
                        best = Some(CompositeHit::Curve3d {
                            panel: index,
                            index: point_index,
                            data: point.data,
                            position: point.position,
                            distance,
                        });
                    }
                }
            }
            None => {}
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_plot::{AxisSpec, ChartOptions, SeriesBinding, SeriesData, SeriesKind, SeriesSpec};

    fn small_chart() -> Chart {
        Chart::build(
            ChartOptions::new(360.0, 240.0).title("面板"),
            AxisSpec::linear().domain(0.0, 2.0),
            AxisSpec::linear().domain(0.0, 10.0),
            vec![SeriesBinding::new(
                SeriesSpec::new("线", SeriesKind::Line, 0, 1).unwrap(),
                SeriesData::from_xy(&[0.0, 1.0, 2.0], &[0.0, 10.0, 0.0]).unwrap(),
            )],
        )
        .unwrap()
    }

    fn spiral() -> Curve3d {
        let points = (0..40)
            .map(|index| {
                let t = 6.0 * std::f64::consts::PI * f64::from(index) / 39.0;
                [t.cos(), t.sin(), t / (3.0 * std::f64::consts::PI)]
            })
            .collect();
        Curve3d::new(points, Color4::new(0.0, 0.0, 1.0, 1.0), "螺旋")
    }

    fn figure() -> CompositeFigure {
        CompositeFigure::new("测试综合图", 720.0, 480.0, 1, 2)
            .gap(8.0)
            .panel(CompositePanel::chart(small_chart()))
            .panel(CompositePanel::curve3d(spiral()))
    }

    #[test]
    fn builds_two_panel_figure_with_chart_and_3d_curve() {
        let figure = figure();
        let mut text = TextPainter::new().unwrap();
        let render =
            build_composite(&figure, 720, 480, DEFAULT_YAW, DEFAULT_PITCH, &mut text).unwrap();
        assert_eq!(render.panels.len(), 2);
        assert_eq!(render.curve_panel, Some(1));
        assert!(render.base.is_some());
        // 三维面板：40 个点都有投影锚点，且在面板格子里
        let curve_panel = &render.panels[1];
        assert_eq!(curve_panel.curve_points.len(), 40);
        for point in &curve_panel.curve_points {
            assert!(point.position.x >= curve_panel.rect.x - 60.0);
            assert!(point.position.x <= curve_panel.rect.x + curve_panel.rect.width + 60.0);
            assert!(point.position.y >= curve_panel.rect.y - 20.0);
            assert!(point.position.y <= curve_panel.rect.y + curve_panel.rect.height + 20.0);
        }
        // 图元里有三维曲线的蓝色折线与文字「螺旋」「拖动旋转」
        assert!(render.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Polyline { stroke, .. } if stroke.color == Color4::new(0.0, 0.0, 1.0, 1.0)
        )));
        assert!(render
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Text { text, .. } if text == "螺旋")));
        assert!(render
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Text { text, .. } if text == "拖动旋转")));
        // SVG 序列化可用（整张图一份根）
        let svg = geom23_plot::svg::to_svg(720.0, 480.0, &render.shapes);
        assert_eq!(svg.matches("<svg ").count(), 1);
        assert!(svg.contains(">螺旋</text>"));
        // 二维面板的图元被平移进左格
        let left_rect = render.panels[0].rect;
        let scene = render.panels[0].scene.as_ref().unwrap();
        assert!(
            (scene.plot_area.x - (left_rect.x + 48.8)).abs() < 2.0
                || scene.plot_area.x > left_rect.x
        );
    }

    #[test]
    fn rotation_moves_projected_curve_points() {
        let figure = figure();
        let mut text = TextPainter::new().unwrap();
        let a = build_composite(&figure, 720, 480, 0.2, 0.2, &mut text).unwrap();
        let b = build_composite(&figure, 720, 480, 1.2, 0.2, &mut text).unwrap();
        let pa = a.panels[1].curve_points[10].position;
        let pb = b.panels[1].curve_points[10].position;
        let moved = ((pa.x - pb.x).powi(2) + (pa.y - pb.y).powi(2)).sqrt();
        assert!(moved > 5.0, "旋转后投影点应移动：{moved}");
        // 数据坐标本身不变
        assert_eq!(
            a.panels[1].curve_points[10].data,
            b.panels[1].curve_points[10].data
        );
    }

    #[test]
    fn hit_test_finds_chart_and_3d_points() {
        let figure = figure();
        let mut text = TextPainter::new().unwrap();
        let render =
            build_composite(&figure, 720, 480, DEFAULT_YAW, DEFAULT_PITCH, &mut text).unwrap();

        // 二维面板：指针落在第 2 个数据点锚点旁
        let scene = render.panels[0].scene.as_ref().unwrap();
        let anchor = scene.anchors[1].position;
        let hit = hit_test(&render, &figure, (anchor.x + 1.0, anchor.y), 10.0).unwrap();
        match hit {
            CompositeHit::Chart { panel, readout } => {
                assert_eq!(panel, 0);
                assert_eq!(readout.point_index, 1);
                assert_eq!(readout.data.y, 10.0);
            }
            other => panic!("应命中二维面板：{other:?}"),
        }

        // 三维面板：指针落在某个投影点旁 → 返回原始 [x, y, z]
        let curve_point = render.panels[1].curve_points[7];
        let hit = hit_test(
            &render,
            &figure,
            (curve_point.position.x + 2.0, curve_point.position.y - 1.0),
            12.0,
        )
        .unwrap();
        match hit {
            CompositeHit::Curve3d {
                panel, index, data, ..
            } => {
                assert_eq!(panel, 1);
                assert_eq!(index, 7);
                assert_eq!(data, curve_point.data);
            }
            other => panic!("应命中三维曲线：{other:?}"),
        }

        // 空白处 / 非有限 / 负容差 → None
        assert!(hit_test(&render, &figure, (719.0, 2.0), 1.0).is_none());
        assert!(hit_test(&render, &figure, (f64::NAN, 0.0), 10.0).is_none());
        assert!(hit_test(&render, &figure, (anchor.x, anchor.y), -1.0).is_none());
    }

    #[test]
    fn refresh_curve3d_repaints_only_the_curve_panel() {
        let figure = figure();
        let mut text = TextPainter::new().unwrap();
        let mut render = build_composite(&figure, 720, 480, 0.2, 0.2, &mut text).unwrap();
        let before_len = render.shapes.len();
        let before_point = render.panels[1].curve_points[10].position;
        let mut base = render.base.take().unwrap();
        let before = base.clone();
        let left = render.panels[0].rect;
        let curve_rect = render.panels[1].rect;

        let refreshed =
            refresh_curve3d(&figure, &mut render, &mut base, 1.2, 0.2, &mut text).unwrap();
        assert!(refreshed);
        // 三维投影点与图元段更新了（图元数量不变）
        let after_point = render.panels[1].curve_points[10].position;
        let moved = ((after_point.x - before_point.x).powi(2)
            + (after_point.y - before_point.y).powi(2))
        .sqrt();
        assert!(moved > 5.0, "旋转后投影点应移动：{moved}");
        assert_eq!(render.shapes.len(), before_len);

        // 左侧二维面板的像素一个都没动；三维面板格子里确实有像素变了。
        let mut left_changed = 0usize;
        let mut curve_changed = 0usize;
        for y in 0..base.height() {
            for x in 0..base.width() {
                let old = before.pixel(x, y).unwrap();
                let new = base.pixel(x, y).unwrap();
                if old == new {
                    continue;
                }
                let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                let in_left = fx >= left.x
                    && fx <= left.x + left.width
                    && fy >= left.y
                    && fy <= left.y + left.height;
                let in_curve = fx >= curve_rect.x
                    && fx <= curve_rect.x + curve_rect.width
                    && fy >= curve_rect.y
                    && fy <= curve_rect.y + curve_rect.height;
                if in_left {
                    left_changed += 1;
                }
                if in_curve {
                    curve_changed += 1;
                }
            }
        }
        assert_eq!(left_changed, 0, "二维面板不应被重画");
        assert!(curve_changed > 0, "三维面板应被重画");

        // 底色半透明时局部刷新不适用，返回 false 由调用方整幅重建。
        let translucent = figure.clone().background(Color4::new(1.0, 1.0, 1.0, 0.5));
        let mut render2 = build_composite(&translucent, 720, 480, 0.2, 0.2, &mut text).unwrap();
        let mut base2 = render2.base.take().unwrap();
        assert!(
            !refresh_curve3d(&translucent, &mut render2, &mut base2, 1.2, 0.2, &mut text).unwrap()
        );
    }

    #[test]
    fn invalid_figures_are_rejected() {
        let mut text = TextPainter::new().unwrap();
        // 面板数不符
        let bad = CompositeFigure::new("缺面板", 400.0, 300.0, 2, 2)
            .panel(CompositePanel::chart(small_chart()));
        assert!(build_composite(&bad, 400, 300, 0.0, 0.0, &mut text).is_err());
        // 画幅太小排不下
        let ok = CompositeFigure::new("正常", 400.0, 300.0, 1, 2)
            .gap(8.0)
            .panel(CompositePanel::chart(small_chart()))
            .panel(CompositePanel::curve3d(spiral()));
        assert!(build_composite(&ok, 40, 20, 0.0, 0.0, &mut text).is_err());
    }
}
