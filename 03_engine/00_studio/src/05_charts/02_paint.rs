// 代码风格鸿蒙化
// USD 未涉及：图表光栅化只写二维帧缓冲（形状 + 文字），不碰 USD 场景。
//! 图表光栅化（引擎侧封装）：把 `geom23_plot::ChartScene` 的图元画到 `ImageBuffer`（线性 RGBA f32）。
//!
//! - `Rect` / `Polygon` / `Circle`：`geom23_scene2d::paint::fill_path` 抗锯齿填充（多边形先拼 `PathDesc`，
//!   圆走 `geom23_geom2d::conic::circle_path`）；
//! - `Line`：轴对齐的水平 / 竖直线按 1 px 整像素行 / 列直接填（网格、轴线、刻度保持清晰）；
//!   斜线与 `Polyline` 走 `geom23_scene2d::stroke::outline` 转轮廓再填充；
//! - `Text`：`geom23_text::layout::layout_with` 排版 + `GlyphAtlas` 字形图集落笔（按字号缓存），
//!   支持 `TextAnchor`（左 / 中 / 右）与 `TextBaseline`（顶 / 中 / 底），字体优先随 SDK 内置的 HarmonyOS Sans。
//!
//! 颜色一律是契约 `Color4`（线性 RGBA、非预乘），与 `ImageBuffer` 的线性口径一致。

use std::collections::HashMap;

use geom23_contracts::base::{Color4, Point2D};
use geom23_contracts::curve::{CapStyle, FillRule, JoinStyle, PathDesc, Segment};
use geom23_contracts::font::FaceId;
use geom23_image::blend::{fill_rect_px, stroke_line_px};
use geom23_image::buffer::ImageBuffer;
use geom23_platform::fonts::{bundled_ui_font_bytes, font_candidates, read_font_bytes};
use geom23_plot::{ChartScene, LineStyle, Shape, TextAnchor, TextBaseline};
use geom23_scene2d::glyph::GlyphAtlas;
use geom23_scene2d::paint::fill_path;
use geom23_scene2d::stroke::{outline, StrokeOptions};
use geom23_text::face::FontFaceRef;
use geom23_text::fontdata::FontData;
use geom23_text::layout;
use geom23_text::line::Layout;
use geom23_text::shaping::FontShaper;
use geom23_text::style::{CharStyle, LineHeight, ParagraphStyle};

use crate::error::StudioError;
use crate::renderer::antialias::{panel_glyph_samples, ui_shape_samples};

const FONT_ENV: &str = "GEOM23_PANEL_FONT";

struct Face {
    shaper: FontShaper,
    atlas: GlyphAtlas,
}

/// 图表文字落笔器：字体 + 按字号缓存的整形器与字形图集（图表的刻度 / 标题 / 读数 / 状态条共用）。
pub(crate) struct TextPainter {
    font: FontData,
    faces: HashMap<i32, Face>,
}

impl TextPainter {
    /// 建落笔器：优先随 SDK 内置的 HarmonyOS Sans SC，其次系统字体候选；都失败显式报错。
    pub(crate) fn new() -> Result<Self, StudioError> {
        if let Ok(font) = FontData::parse(bundled_ui_font_bytes().to_vec()) {
            return Ok(Self::with_font(font));
        }
        let candidates = font_candidates(Some(FONT_ENV));
        if candidates.is_empty() {
            return Err(StudioError::new(
                "图表字体：找不到可用字体，请设置 GEOM23_PANEL_FONT 指向一份 TrueType（.ttf）",
            ));
        }
        let mut failures = Vec::new();
        for path in &candidates {
            match read_font_bytes(path) {
                Ok(bytes) => match FontData::parse(bytes) {
                    Ok(font) => return Ok(Self::with_font(font)),
                    Err(error) => failures.push(format!("{}（解析失败：{error}）", path.display())),
                },
                Err(error) => failures.push(format!("{}（读取失败：{error}）", path.display())),
            }
        }
        Err(StudioError::new(format!(
            "图表字体：没有可解析的字体：{}",
            failures.join("；")
        )))
    }

    fn with_font(font: FontData) -> Self {
        Self {
            font,
            faces: HashMap::new(),
        }
    }

    fn face(&mut self, size: f32) -> &mut Face {
        let key = (size * 100.0).round() as i32;
        if !self.faces.contains_key(&key) {
            let face = FontFaceRef {
                face: FaceId(0),
                family: String::new(),
            };
            let pair = Face {
                shaper: FontShaper::new(self.font.clone(), face),
                atlas: GlyphAtlas::new(
                    self.font.clone(),
                    f64::from(size.max(1.0)),
                    panel_glyph_samples(),
                ),
            };
            self.faces.insert(key, pair);
        }
        self.faces.get_mut(&key).expect("刚插入的字号缓存")
    }

    /// 单行文字排版（不限宽）。
    fn layout_line(&mut self, text: &str, size: f32) -> Result<Layout, StudioError> {
        let paragraph = ParagraphStyle {
            line_height: LineHeight::Absolute(f64::from(size) * 1.25),
            max_width: None,
            ..ParagraphStyle::default()
        };
        let style = CharStyle::new(f64::from(size));
        let face = self.face(size);
        layout::layout_with(&face.shaper, text, &paragraph, &style)
            .map_err(|error| StudioError::new(format!("图表文字排版失败：{error}")))
    }

    /// 量一段单行文字的宽度（像素，用于读数值底色 / 状态条排版）。
    pub(crate) fn measure_width(&mut self, text: &str, size: f32) -> f32 {
        self.layout_line(text, size)
            .ok()
            .and_then(|laid| laid.lines.first().map(|line| line.width as f32))
            .unwrap_or(0.0)
    }

    /// 画一段文字：`x` / `y` 是锚点，`anchor` 管水平对齐、`baseline` 管垂直对齐。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &mut self,
        target: &mut ImageBuffer,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        color: Color4,
        anchor: TextAnchor,
        baseline: TextBaseline,
    ) -> Result<(), StudioError> {
        if text.is_empty() || !size.is_finite() || size <= 0.0 || color.a <= 0.0 {
            return Ok(());
        }
        let laid = self.layout_line(text, size)?;
        let Some(line) = laid.lines.first() else {
            return Ok(());
        };
        let face = self.face(size);
        let ascent = f64::from(face.atlas.ascent_px());
        let descent = f64::from(face.atlas.descent_px());
        let origin_x = match anchor {
            TextAnchor::Start => f64::from(x),
            TextAnchor::Middle => f64::from(x) - line.width * 0.5,
            TextAnchor::End => f64::from(x) - line.width,
        };
        let baseline_y = match baseline {
            TextBaseline::Top => f64::from(y) + ascent,
            TextBaseline::Middle => f64::from(y) + (ascent - descent) * 0.5,
            TextBaseline::Bottom => f64::from(y) - descent,
        };
        let _ = face
            .atlas
            .draw_line(target, line, origin_x, baseline_y, color, None);
        Ok(())
    }
}

/// 画整张图表场景（`ChartScene.shapes` 按顺序落笔）。
pub(crate) fn paint_scene(
    target: &mut ImageBuffer,
    scene: &ChartScene,
    text: &mut TextPainter,
) -> Result<(), StudioError> {
    for shape in &scene.shapes {
        paint_shape(target, shape, text)?;
    }
    Ok(())
}

/// 画一个图元。
pub(crate) fn paint_shape(
    target: &mut ImageBuffer,
    shape: &Shape,
    text: &mut TextPainter,
) -> Result<(), StudioError> {
    match shape {
        Shape::Rect {
            x,
            y,
            width,
            height,
            fill,
        } => {
            if *width <= 0.0 || *height <= 0.0 || fill.a <= 0.0 {
                return Ok(());
            }
            paint_rect(target, *x, *y, x + width, y + height, *fill);
        }
        Shape::Line { from, to, stroke } => {
            if stroke.color.a <= 0.0 || stroke.width <= 0.0 {
                return Ok(());
            }
            paint_line(target, *from, *to, *stroke)?;
        }
        Shape::Polyline { points, stroke } => {
            if points.len() < 2 || stroke.color.a <= 0.0 || stroke.width <= 0.0 {
                return Ok(());
            }
            // 不透明折线：逐段解析覆盖率画胶囊（`stroke_line_px`，每条线段只扫自己外扩几像素的小框），
            // 不必把整条折线的外接矩形按 4× 超采样铺一遍（综合图折线多、面板大，这是主要绘制热点）。
            // 半透明折线仍走轮廓填充，避免线段圆帽在节点处叠加变深。
            if stroke.color.a >= 1.0 - 1e-6
                && stroke.width.is_finite()
                && points
                    .iter()
                    .all(|point| point.x.is_finite() && point.y.is_finite())
            {
                let color = [stroke.color.r, stroke.color.g, stroke.color.b];
                for pair in points.windows(2) {
                    stroke_line_px(
                        target,
                        [pair[0].x, pair[0].y],
                        [pair[1].x, pair[1].y],
                        color,
                        stroke.width,
                    );
                }
            } else {
                let desc = polyline_path(points, false);
                paint_stroke(target, &desc, *stroke)?;
            }
        }
        Shape::Polygon { points, fill } => {
            if points.len() < 3 || fill.a <= 0.0 {
                return Ok(());
            }
            let desc = polyline_path(points, true);
            fill_path(target, &desc, *fill, ui_shape_samples())
                .map_err(|error| StudioError::new(format!("图表多边形填充失败：{error}")))?;
        }
        Shape::Circle {
            center,
            radius,
            fill,
        } => {
            if *radius <= 0.0 || fill.a <= 0.0 {
                return Ok(());
            }
            let path = geom23_geom2d::conic::circle_path(*center, *radius)
                .map_err(|error| StudioError::new(format!("图表圆路径失败：{error}")))?;
            let descs = path
                .to_descs(None)
                .map_err(|error| StudioError::new(format!("图表圆路径展开失败：{error}")))?;
            for desc in &descs {
                fill_path(target, desc, *fill, ui_shape_samples())
                    .map_err(|error| StudioError::new(format!("图表圆点填充失败：{error}")))?;
            }
        }
        Shape::Text {
            x,
            y,
            text: content,
            size,
            color,
            anchor,
            baseline,
        } => {
            text.draw(
                target,
                content,
                *x as f32,
                *y as f32,
                *size as f32,
                *color,
                *anchor,
                *baseline,
            )?;
        }
    }
    Ok(())
}

/// 实心矩形：不透明且足够大时先按整像素内部直接写（O(1) 每像素，不做逐像素 alpha 混合），
/// 只有真正被矩形边切到的像素条才交给 `fill_rect_px` 算覆盖率；半透明矩形仍整块走 `fill_rect_px`。
fn paint_rect(target: &mut ImageBuffer, x0: f64, y0: f64, x1: f64, y1: f64, fill: Color4) {
    if fill.a >= 1.0 - 1e-6 && x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()
    {
        fill_rect_opaque(target, x0, y0, x1, y1, [fill.r, fill.g, fill.b]);
        return;
    }
    fill_rect_px(
        target,
        x0,
        y0,
        x1,
        y1,
        [fill.r, fill.g, fill.b],
        fill.a.clamp(0.0, 1.0),
    );
}

/// 不透明矩形快速填充：完全覆盖的整像素内部直接写 `[r, g, b, 1]`，四条分数边用 `fill_rect_px`
/// 按覆盖率补（与逐像素混合同一抗锯齿口径）；矩形不足 1 像素宽 / 高时整块回退 `fill_rect_px`。
fn fill_rect_opaque(target: &mut ImageBuffer, x0: f64, y0: f64, x1: f64, y1: f64, rgb: [f32; 3]) {
    let left = x0.min(x1);
    let right = x0.max(x1);
    let top = y0.min(y1);
    let bottom = y0.max(y1);
    let width = f64::from(target.width());
    let height = f64::from(target.height());
    let clipped_left = left.clamp(0.0, width);
    let clipped_right = right.clamp(0.0, width);
    let clipped_top = top.clamp(0.0, height);
    let clipped_bottom = bottom.clamp(0.0, height);
    if clipped_right <= clipped_left || clipped_bottom <= clipped_top {
        return;
    }
    let ix0 = clipped_left.ceil();
    let ix1 = clipped_right.floor();
    let iy0 = clipped_top.ceil();
    let iy1 = clipped_bottom.floor();
    if ix0 >= ix1 || iy0 >= iy1 {
        fill_rect_px(
            target,
            clipped_left,
            clipped_top,
            clipped_right,
            clipped_bottom,
            rgb,
            1.0,
        );
        return;
    }
    let (ix0, ix1) = (ix0 as u32, ix1 as u32);
    let (iy0, iy1) = (iy0 as u32, iy1 as u32);
    let pixel = [rgb[0], rgb[1], rgb[2], 1.0f32];
    let stride = target.width() as usize * 4;
    let data = target.data_mut();
    for row in iy0..iy1 {
        let start = row as usize * stride + ix0 as usize * 4;
        let end = row as usize * stride + ix1 as usize * 4;
        for px in data[start..end].chunks_exact_mut(4) {
            px.copy_from_slice(&pixel);
        }
    }
    // 四条分数边（互不重叠）：上 / 下横条 + 左 / 右竖条（只跨内部行，不与横条角重叠）
    let left_edge = f64::from(ix0);
    let right_edge = f64::from(ix1);
    let top_edge = f64::from(iy0);
    let bottom_edge = f64::from(iy1);
    if top_edge > clipped_top {
        fill_rect_px(
            target,
            clipped_left,
            clipped_top,
            clipped_right,
            top_edge,
            rgb,
            1.0,
        );
    }
    if clipped_bottom > bottom_edge {
        fill_rect_px(
            target,
            clipped_left,
            bottom_edge,
            clipped_right,
            clipped_bottom,
            rgb,
            1.0,
        );
    }
    if bottom_edge > top_edge {
        if left_edge > clipped_left {
            fill_rect_px(
                target,
                clipped_left,
                top_edge,
                left_edge,
                bottom_edge,
                rgb,
                1.0,
            );
        }
        if clipped_right > right_edge {
            fill_rect_px(
                target,
                right_edge,
                top_edge,
                clipped_right,
                bottom_edge,
                rgb,
                1.0,
            );
        }
    }
}

/// 直线：轴对齐的细线按整像素行 / 列填（保持 1 px 清晰），其余走描边轮廓。
fn paint_line(
    target: &mut ImageBuffer,
    from: Point2D,
    to: Point2D,
    stroke: LineStyle,
) -> Result<(), StudioError> {
    let color = [stroke.color.r, stroke.color.g, stroke.color.b];
    let alpha = stroke.color.a.clamp(0.0, 1.0);
    let vertical = (from.x - to.x).abs() < 1e-9;
    let horizontal = (from.y - to.y).abs() < 1e-9;
    if vertical && stroke.width <= 1.5 {
        let column = from.x.floor();
        fill_rect_px(
            target,
            column,
            from.y.min(to.y),
            column + 1.0,
            from.y.max(to.y),
            color,
            alpha,
        );
        return Ok(());
    }
    if horizontal && stroke.width <= 1.5 {
        let row = from.y.floor();
        fill_rect_px(
            target,
            from.x.min(to.x),
            row,
            from.x.max(to.x),
            row + 1.0,
            color,
            alpha,
        );
        return Ok(());
    }
    let desc = polyline_path(&[from, to], false);
    paint_stroke(target, &desc, stroke)
}

/// 描边：先由 `scene2d::stroke::outline` 转填充轮廓（圆头圆接），再抗锯齿填充。
fn paint_stroke(
    target: &mut ImageBuffer,
    desc: &PathDesc,
    stroke: LineStyle,
) -> Result<(), StudioError> {
    let mut options = StrokeOptions::solid(stroke.width.max(0.1) as f32);
    options.style.cap = CapStyle::Round;
    options.style.join = JoinStyle::Round;
    let contour = outline(desc, &options)
        .map_err(|error| StudioError::new(format!("图表描边轮廓失败：{error}")))?;
    fill_path(target, &contour, stroke.color, ui_shape_samples())
        .map_err(|error| StudioError::new(format!("图表描边光栅化失败：{error}")))?;
    Ok(())
}

/// 折线 / 多边形 → `PathDesc`（直线段依次相连；闭合时补末段回起点）。
fn polyline_path(points: &[Point2D], closed: bool) -> PathDesc {
    let mut segments = Vec::with_capacity(points.len());
    for pair in points.windows(2) {
        segments.push(Segment::Line {
            a: pair[0],
            b: pair[1],
        });
    }
    if closed && points.len() >= 3 {
        segments.push(Segment::Line {
            a: points[points.len() - 1],
            b: points[0],
        });
    }
    PathDesc {
        segments,
        closed,
        fill: FillRule::NonZero,
        stroke: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_image::buffer::ImageDesc;
    use geom23_image::layout::ChannelLayout;
    use geom23_image::mode::BitDepth;
    use geom23_plot::{
        AxisSpec, Chart, ChartOptions, SeriesBinding, SeriesData, SeriesKind, SeriesSpec, Theme,
    };

    fn white_buffer(width: u32, height: u32) -> ImageBuffer {
        let mut buffer = ImageBuffer::new(ImageDesc::new(
            Extent2D { width, height },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        let white = Color4::WHITE;
        fill_rect_px(
            &mut buffer,
            0.0,
            0.0,
            f64::from(width),
            f64::from(height),
            [white.r, white.g, white.b],
            1.0,
        );
        buffer
    }

    fn dark_pixels(buffer: &ImageBuffer) -> usize {
        buffer
            .data()
            .chunks_exact(4)
            .filter(|pixel| pixel[0] < 0.5 && pixel[1] < 0.5 && pixel[2] < 0.5 && pixel[3] > 0.5)
            .count()
    }

    fn red_pixels(buffer: &ImageBuffer) -> usize {
        buffer
            .data()
            .chunks_exact(4)
            .filter(|pixel| pixel[0] > 0.8 && pixel[1] < 0.2 && pixel[2] < 0.2)
            .count()
    }

    #[test]
    fn text_painter_draws_glyphs_with_anchor_and_baseline() {
        let mut painter = TextPainter::new().unwrap();
        let mut buffer = white_buffer(200, 60);
        let black = Color4::BLACK;
        painter
            .draw(
                &mut buffer,
                "HELLO 123",
                100.0,
                30.0,
                16.0,
                black,
                TextAnchor::Middle,
                TextBaseline::Middle,
            )
            .unwrap();
        assert!(dark_pixels(&buffer) > 20, "文字应该落下可见像素");
        assert!(painter.measure_width("HELLO", 16.0) > 10.0);

        // 右对齐：文字像素应全部在中线左侧；空串不画
        let mut right = white_buffer(200, 60);
        painter
            .draw(
                &mut right,
                "AB",
                200.0,
                30.0,
                16.0,
                black,
                TextAnchor::End,
                TextBaseline::Middle,
            )
            .unwrap();
        let mut leftmost = 200usize;
        for (index, pixel) in right.data().chunks_exact(4).enumerate() {
            if pixel[0] < 0.5 && pixel[3] > 0.5 {
                leftmost = leftmost.min(index % 200);
            }
        }
        assert!(
            leftmost < 190 && leftmost > 150,
            "右对齐文字靠右，leftmost={leftmost}"
        );
        let mut empty = white_buffer(20, 20);
        painter
            .draw(
                &mut empty,
                "",
                10.0,
                10.0,
                12.0,
                black,
                TextAnchor::Start,
                TextBaseline::Top,
            )
            .unwrap();
        assert_eq!(dark_pixels(&empty), 0);
    }

    #[test]
    fn paints_chart_scene_shapes_and_text() {
        let red = Theme::default().palette[0];
        let chart = Chart::build(
            ChartOptions::new(360.0, 240.0).title("折线"),
            AxisSpec::linear().domain(0.0, 2.0),
            AxisSpec::linear().domain(0.0, 10.0),
            vec![SeriesBinding::new(
                SeriesSpec::new("线", SeriesKind::Line, 0, 1)
                    .unwrap()
                    .with_color(Color4::new(1.0, 0.0, 0.0, 1.0)),
                SeriesData::from_xy(&[0.0, 1.0, 2.0], &[0.0, 10.0, 0.0]).unwrap(),
            )],
        )
        .unwrap();
        let scene = chart.render_sized(360.0, 240.0).unwrap();
        let mut buffer = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 360,
                height: 240,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        let mut painter = TextPainter::new().unwrap();
        paint_scene(&mut buffer, &scene, &mut painter).unwrap();
        // 背景被白底覆盖
        let corner = &buffer.data()[..4];
        assert!(corner[0] > 0.9 && corner[3] > 0.9);
        // 红色折线有可见像素
        assert!(red_pixels(&buffer) > 20, "红色折线应可见");
        // 标题 / 刻度文字有深色像素
        assert!(dark_pixels(&buffer) > 40, "文字应可见");
        let _ = red;
    }

    #[test]
    fn paints_bar_area_scatter_circle_and_polygon() {
        let mut painter = TextPainter::new().unwrap();
        let mut buffer = white_buffer(120, 80);
        let blue = Color4::new(0.0, 0.0, 1.0, 1.0);
        let shapes = [
            Shape::Rect {
                x: 10.0,
                y: 10.0,
                width: 20.0,
                height: 30.0,
                fill: blue,
            },
            Shape::Circle {
                center: Point2D { x: 50.0, y: 30.0 },
                radius: 8.0,
                fill: blue,
            },
            Shape::Polygon {
                points: vec![
                    Point2D { x: 70.0, y: 10.0 },
                    Point2D { x: 110.0, y: 10.0 },
                    Point2D { x: 90.0, y: 50.0 },
                ],
                fill: blue,
            },
        ];
        for shape in &shapes {
            paint_shape(&mut buffer, shape, &mut painter).unwrap();
        }
        let blue_pixels = buffer
            .data()
            .chunks_exact(4)
            .filter(|pixel| pixel[2] > 0.8 && pixel[0] < 0.2)
            .count();
        assert!(blue_pixels > 600, "蓝形应可见：{blue_pixels}");

        // 斜线 / 折线描边
        let mut lines = white_buffer(80, 40);
        let stroke = LineStyle {
            color: Color4::new(0.0, 1.0, 0.0, 1.0),
            width: 2.0,
        };
        paint_shape(
            &mut lines,
            &Shape::Polyline {
                points: vec![Point2D { x: 5.0, y: 35.0 }, Point2D { x: 75.0, y: 5.0 }],
                stroke,
            },
            &mut painter,
        )
        .unwrap();
        let green = lines
            .data()
            .chunks_exact(4)
            .filter(|pixel| pixel[1] > 0.6 && pixel[0] < 0.4)
            .count();
        assert!(green > 20, "绿色折线应可见：{green}");
    }
}
