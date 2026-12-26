//! 矢量内容光栅化（`2d场景.md` §7 填充 / 描边 → 像素，§8 第一步「取内容」的矢量子步）。
//!
//! 口径：路径先变换到像素空间，再按设备像素弦高容差 [`FLATTEN_TOLERANCE_PX`]（V2 同口径 0.1px）
//! 自适应展平成环（[`crate::rings::rings_adaptive`]）；描边先转填充（[`crate::stroke::outline`]），
//! 再按解析覆盖率光栅化：每像素行 `samples × 4` 条精确子扫描线求内外区间，横向按区间与像素列
//! 的解析重叠长度累加（默认 `samples = 4` → 每像素 16 条子扫描线），覆盖率连续。
//! 输出是**线性、非预乘、RGBA `f32`**，与 [`crate::composite`] 的中间结果同口径；
//! 2D 矢量不经过 3D 的 MSAA / SSAA / TAA / FXAA。
//!
//! 已知口径（不静默降级，写在签名与文档里）：
//! - 描边色：契约 `curve` 的 `StrokeStyle` 没有颜色字段、`content::Fill` 也只有纯色；V3 迁移
//!   案例 `10_graphic_2d` 反推出来要「填充与描边可异色、也能只描边」，所以 [`rasterize`] 加
//!   `stroke_color: Option<Color4>`：`Some(c)` 用 c 画描边（`Fill::None` 也能单独画），
//!   `None` 沿用旧口径（描边与填充同色）。等契约补 `paint`（填充 / 描边各自一份）后收回该参数；
//! - 只做「内外判定覆盖率」，不做抗锯齿的解析面积（超采样档位越高越准，见 [`DEFAULT_SAMPLES`]）；
//! - 填充与描边重叠处按「描边压填充」合成（与 PS 的绘制顺序一致）。

use geom23_contracts::base::{Color4, Extent2D, Point2D};
use geom23_contracts::curve::{FillRule, PathDesc, Segment};
use geom23_contracts::render::PixelRect;
use geom23_contracts::space::AffineTransform;
use geom23_image::buffer::{ImageBuffer, ImageDesc};
use geom23_image::layout::ChannelLayout;
use geom23_image::mode::BitDepth;

use crate::content::Fill;
use crate::error::{Result, SceneError};
use crate::rings::{edges, rings_adaptive};
use crate::stroke::{outline, StrokeOptions};
use crate::transform::{apply, inverse};

/// 曲线自适应细分容差（设备像素，V2 `05_flatten` 同口径 `0.1px`）。
pub const FLATTEN_TOLERANCE_PX: f64 = 0.1;

/// 兼容旧导出：固定段数口径已由 [`FLATTEN_TOLERANCE_PX`] 自适应细分替代。
pub const FLATTEN_STEPS: usize = 16;

/// 每像素默认超采样档位（`4` = 每像素 16 个采样点）。
pub const DEFAULT_SAMPLES: u32 = 4;

/// 一层要光栅化的形状：环 + 展平后的边表 + 填充规则 + 颜色。
///
/// 边表在构造时摊一次：`inside` 是逐采样点调用的，若每次现摊 `edges(rings)` 会为每个采样点
/// 分配一次 `Vec`（页面级尺寸下这是主要开销），摊好的边表只读不分配。
struct Shape {
    rings: Vec<Vec<geom23_contracts::base::Point2D>>,
    edge_list: Vec<(
        geom23_contracts::base::Point2D,
        geom23_contracts::base::Point2D,
    )>,
    rule: FillRule,
    color: Color4,
}

impl Shape {
    /// 由路径建形状：先变换到像素空间，再按设备像素容差自适应展平成环并摊好边表。
    fn new(path: &PathDesc, color: Color4, rule: FillRule, transform: &AffineTransform) -> Self {
        let pixel_path = transform_path(path, transform);
        let rings = rings_adaptive(&pixel_path, FLATTEN_TOLERANCE_PX);
        let edge_list = edges(&rings);
        Self {
            rings,
            edge_list,
            rule,
            color,
        }
    }
}

/// 把路径的所有控制点先映射到像素坐标（V2 口径：先变换再按设备像素误差细分）。
fn transform_path(path: &PathDesc, transform: &AffineTransform) -> PathDesc {
    let map = |point: Point2D| apply(transform, point);
    let segments = path
        .segments
        .iter()
        .map(|segment| match *segment {
            Segment::Line { a, b } => Segment::Line { a: map(a), b: map(b) },
            Segment::Quad { a, c, b } => Segment::Quad {
                a: map(a),
                c: map(c),
                b: map(b),
            },
            Segment::Cubic { a, c1, c2, b } => Segment::Cubic {
                a: map(a),
                c1: map(c1),
                c2: map(c2),
                b: map(b),
            },
        })
        .collect();
    PathDesc {
        segments,
        closed: path.closed,
        fill: path.fill,
        stroke: path.stroke,
    }
}

/// 一次光栅化里的一个同色形状（路径 + 颜色，填充规则取路径自己的 `fill`）。
///
/// 文字层就是这样进来的：一个字形的每条轮廓一个 [`StyledPath`]，彼此按「后压前」叠加
/// （同色叠加只抬 alpha，不会出洞，见 [`crate::text_raster`]）。
#[derive(Clone, Debug)]
pub struct StyledPath {
    /// 路径。
    pub path: PathDesc,
    /// 纯色（线性、非预乘）。
    pub color: Color4,
}

impl StyledPath {
    /// 建一个同色形状。
    pub fn new(path: PathDesc, color: Color4) -> Self {
        Self { path, color }
    }
}

/// 把一串同色形状按顺序光栅化到一块 `size` 的缓冲。
///
/// 与 [`rasterize`] 同样的超采样口径；形状之间按「源覆盖目标」合成，
/// 每个像素最后反预乘回线性非预乘 RGBA。
pub fn rasterize_paths(
    paths: &[StyledPath],
    size: Extent2D,
    transform: &AffineTransform,
    samples: u32,
) -> Result<ImageBuffer> {
    let shapes: Vec<Shape> = paths
        .iter()
        .map(|styled| Shape::new(&styled.path, styled.color, styled.path.fill, transform))
        .collect();
    let (buffer, _bounds) = rasterize_shapes(&shapes, size, transform, samples)?;
    Ok(buffer)
}

/// 把矢量内容（填充 + 可选描边）光栅化到一块 `size` 的缓冲。
///
/// `transform` 是「路径坐标 → 像素坐标」的仿射（含节点世界变换与区域原点平移），
/// 奇异矩阵直接报错（画不出来比画错好）。
/// 填充色取 `fill`，描边色取 `stroke_color`（`None` 时沿用填充色）；两者都没有时，描边也无线可画，结果全透明。
pub fn rasterize(
    path: &PathDesc,
    fill: Fill,
    stroke: Option<&StrokeOptions>,
    stroke_color: Option<Color4>,
    size: Extent2D,
    transform: &AffineTransform,
    samples: u32,
) -> Result<ImageBuffer> {
    let (buffer, _bounds) =
        rasterize_with_bounds(path, fill, stroke, stroke_color, size, transform, samples)?;
    Ok(buffer)
}

/// [`rasterize`] 的带包围盒版本（`pub(crate)`，供组合流程收紧混合区域）：
/// 返回 `(缓冲, 画出内容的像素包围盒)`；一个像素都没画到时包围盒是 `None`。
pub(crate) fn rasterize_with_bounds(
    path: &PathDesc,
    fill: Fill,
    stroke: Option<&StrokeOptions>,
    stroke_color: Option<Color4>,
    size: Extent2D,
    transform: &AffineTransform,
    samples: u32,
) -> Result<(ImageBuffer, Option<PixelRect>)> {
    let mut shapes: Vec<Shape> = Vec::new();
    let fill_color = match fill {
        Fill::Color(color) => Some(color),
        Fill::None => None,
    };
    if let Some(color) = fill_color {
        shapes.push(Shape::new(path, color, path.fill, transform));
    }
    if let Some(options) = stroke {
        let outline_path = outline(path, options)?;
        // 描边色：显式给的就用它（`Fill::None` 也能只画描边）；没给沿用旧口径（与填充同色）。
        if let Some(color) = stroke_color.or(fill_color) {
            shapes.push(Shape::new(&outline_path, color, FillRule::NonZero, transform));
        }
    }
    rasterize_shapes(&shapes, size, transform, samples)
}

fn rasterize_shapes(
    shapes: &[Shape],
    size: Extent2D,
    transform: &AffineTransform,
    samples: u32,
) -> Result<(ImageBuffer, Option<PixelRect>)> {
    if size.width == 0 || size.height == 0 {
        return Err(SceneError::Invalid("光栅化目标尺寸不能为 0"));
    }
    let samples = samples.max(1);
    // 变换必须可逆：退化矩阵画不出确定的图形，直接报错。
    let _ =
        inverse(transform).ok_or(SceneError::Invalid("矢量光栅化的变换不可逆（行列式为 0）"))?;

    let mut buffer = ImageBuffer::new(ImageDesc::new(size, ChannelLayout::Rgba, BitDepth::F32));
    if shapes.is_empty() {
        return Ok((buffer, None));
    }

    let width = size.width as usize;

    // 每个形状在像素空间的轴对齐包围盒：像素格与它不相交就整格跳过。
    let shape_bounds: Vec<Option<(f64, f64, f64, f64)>> = shapes
        .iter()
        .map(shape_pixel_bounds)
        .collect();

    // 整层只处理所有形状包围盒的并集（裁到画幅内）：包围盒外一律透明，不用逐像素扫。
    let Some((min_x, min_y, max_x, max_y)) = union_shape_bounds(&shape_bounds) else {
        return Ok((buffer, None));
    };
    let x0 = min_x.floor().clamp(0.0, width as f64) as usize;
    let y0 = min_y.floor().clamp(0.0, size.height as f64) as usize;
    let x1 = max_x.ceil().clamp(0.0, width as f64) as usize;
    let y1 = max_y.ceil().clamp(0.0, size.height as f64) as usize;
    if x0 >= x1 || y0 >= y1 {
        return Ok((buffer, None));
    }
    let region_w = x1 - x0;
    let region_h = y1 - y0;

    // 覆盖率光栅化（非零 / 偶奇绕数均支持）：
    // - 纵向按 `samples × 4` 条精确子扫描线求交（默认档位 4 → 每像素 16 条）；
    // - 每条子扫描线上把内外区间按「解析横向重叠面积」累加进像素，横向不再是阶梯量化；
    // - 整像素区间用差分组 O(1) 加覆盖，只有区间两端的像素做部分覆盖。
    // 这样既比 `samples × samples` 逐点判定更平滑（横向连续覆盖率），也避免大形状逐像素乘采样数。
    let sub_scanlines = samples.clamp(1, 8).saturating_mul(4);
    let sub_weight = 1.0_f32 / sub_scanlines as f32;
    let mut accum = vec![[0.0_f32; 4]; region_w * region_h];
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    let mut partial: Vec<f32> = Vec::new();
    let mut diff: Vec<f32> = Vec::new();
    for (index, shape) in shapes.iter().enumerate() {
        if shape.rings.is_empty() || shape.edge_list.is_empty() {
            continue;
        }
        let Some((min_x, min_y, max_x, max_y)) = shape_bounds[index] else {
            continue;
        };
        let sx0 = min_x.floor().clamp(x0 as f64, x1 as f64) as usize;
        let sy0 = min_y.floor().clamp(y0 as f64, y1 as f64) as usize;
        let sx1 = max_x.ceil().clamp(x0 as f64, x1 as f64) as usize;
        let sy1 = max_y.ceil().clamp(y0 as f64, y1 as f64) as usize;
        if sx0 >= sx1 || sy0 >= sy1 {
            continue;
        }
        let span_w = sx1 - sx0;
        // 环在构造阶段已经变换到像素空间并摊成边表：子扫描线直接使用，不再重复变换。
        let pixel_edges = &shape.edge_list;
        partial.resize(span_w, 0.0);
        diff.resize(span_w + 1, 0.0);
        for y in sy0..sy1 {
            partial.fill(0.0);
            diff.fill(0.0);
            for sub in 0..sub_scanlines {
                let py = y as f64 + (f64::from(sub) + 0.5) / f64::from(sub_scanlines);
                crossings.clear();
                let mut winding_at_left = 0_i32;
                for &(a, b) in pixel_edges.iter() {
                    let upward = a.y <= py && b.y > py;
                    let downward = b.y <= py && a.y > py;
                    if !upward && !downward {
                        continue;
                    }
                    let t = (py - a.y) / (b.y - a.y);
                    let cross_x = a.x + (b.x - a.x) * t;
                    let direction = if upward { 1 } else { -1 };
                    crossings.push((cross_x, direction));
                    winding_at_left += direction;
                }
                if crossings.is_empty() {
                    continue;
                }
                crossings.sort_by(|left, right| left.0.total_cmp(&right.0));
                let inside = |winding: i32| match shape.rule {
                    FillRule::NonZero => winding != 0,
                    FillRule::EvenOdd => winding % 2 != 0,
                };
                let mut winding = winding_at_left;
                let mut span_start: Option<f64> = None;
                let mut cursor = 0_usize;
                while cursor < crossings.len() {
                    let x = crossings[cursor].0;
                    let mut delta = 0_i32;
                    while cursor < crossings.len() && crossings[cursor].0 == x {
                        delta += crossings[cursor].1;
                        cursor += 1;
                    }
                    let before = inside(winding);
                    let next_winding = winding - delta;
                    let after = inside(next_winding);
                    if !before && after {
                        span_start = Some(x);
                    } else if before && !after {
                        if let Some(start) = span_start.take() {
                            add_span_coverage(
                                start,
                                x,
                                sx0 as f64,
                                sx1 as f64,
                                sub_weight,
                                &mut partial,
                                &mut diff,
                            );
                        }
                    }
                    winding = next_winding;
                }
            }
            let row_offset = (y - y0) * region_w;
            let mut running = 0.0_f32;
            for local in 0..span_w {
                running += diff[local];
                let coverage = (partial[local] + running).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                // 源在目标上面：目标先按 (1 - 源 alpha) 衰减，再压上源。
                let source_alpha = shape.color.a * coverage;
                let keep = 1.0 - source_alpha;
                let slot = &mut accum[row_offset + (sx0 - x0) + local];
                slot[0] = shape.color.r * source_alpha + slot[0] * keep;
                slot[1] = shape.color.g * source_alpha + slot[1] * keep;
                slot[2] = shape.color.b * source_alpha + slot[2] * keep;
                slot[3] = source_alpha + slot[3] * keep;
            }
        }
    }

    // 累积结果反预乘回线性非预乘 RGBA 写进输出缓冲（只写并集包围盒内的非透明像素）。
    let data = buffer.data_mut();
    for local_y in 0..region_h {
        let y = y0 + local_y;
        let row_offset = local_y * region_w;
        for local_x in 0..region_w {
            let slot = accum[row_offset + local_x];
            let alpha = slot[3];
            if alpha <= 0.0 {
                continue;
            }
            let offset = (y * width + x0 + local_x) * 4;
            data[offset] = slot[0] / alpha;
            data[offset + 1] = slot[1] / alpha;
            data[offset + 2] = slot[2] / alpha;
            data[offset + 3] = alpha;
        }
    }

    let bounds = PixelRect {
        x: x0 as u32,
        y: y0 as u32,
        width: region_w as u32,
        height: region_h as u32,
    };
    Ok((buffer, Some(bounds)))
}

/// 把一条横向内外区间 `[span_start, span_end]`（像素坐标）按解析重叠宽度累加进当前像素行。
///
/// `partial` 记区间端点的部分覆盖，`diff` 用差分记整像素区间（前缀和还原），权重 `weight`
/// 是当前子扫描线的纵向占比（`1 / 子扫描线数`）；区间先裁到 `[clip_x0, clip_x1]`。
fn add_span_coverage(
    span_start: f64,
    span_end: f64,
    clip_x0: f64,
    clip_x1: f64,
    weight: f32,
    partial: &mut [f32],
    diff: &mut [f32],
) {
    let xa = span_start.max(clip_x0).min(clip_x1);
    let xb = span_end.max(clip_x0).min(clip_x1);
    if xb <= xa {
        return;
    }
    let local_x0 = xa - clip_x0;
    let local_x1 = xb - clip_x0;
    let width = partial.len();
    let first = local_x0.floor().clamp(0.0, width as f64) as usize;
    let last = (local_x1.ceil() as usize).min(width);
    if first >= last {
        return;
    }
    if first + 1 == last {
        partial[first] += ((local_x1 - local_x0) as f32) * weight;
        return;
    }
    let mut full_start = first;
    if local_x0 > first as f64 {
        let cover = ((first + 1) as f64 - local_x0) as f32;
        partial[first] += cover * weight;
        full_start = first + 1;
    }
    let mut full_end = last;
    if local_x1 < last as f64 {
        let cover = (local_x1 - (last - 1) as f64) as f32;
        partial[last - 1] += cover * weight;
        full_end = last - 1;
    }
    if full_start < full_end {
        diff[full_start] += weight;
        diff[full_end] -= weight;
    }
}

/// 所有形状像素包围盒的并集 `(min_x, min_y, max_x, max_y)`；一个有效包围盒都没有时返回 `None`。
fn union_shape_bounds(
    shape_bounds: &[Option<(f64, f64, f64, f64)>],
) -> Option<(f64, f64, f64, f64)> {
    let mut union: Option<(f64, f64, f64, f64)> = None;
    for &(min_x, min_y, max_x, max_y) in shape_bounds.iter().flatten() {
        union = Some(match union {
            None => (min_x, min_y, max_x, max_y),
            Some((u_min_x, u_min_y, u_max_x, u_max_y)) => (
                u_min_x.min(min_x),
                u_min_y.min(min_y),
                u_max_x.max(max_x),
                u_max_y.max(max_y),
            ),
        });
    }
    union
}

/// 形状在像素空间的轴对齐包围盒（环已在构造时变换到像素坐标）。
fn shape_pixel_bounds(shape: &Shape) -> Option<(f64, f64, f64, f64)> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for ring in &shape.rings {
        for point in ring {
            if !(point.x.is_finite() && point.y.is_finite()) {
                return None;
            }
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
    }
    if !(min_x.is_finite() && min_y.is_finite() && max_x.is_finite() && max_y.is_finite()) {
        return None;
    }
    Some((min_x, min_y, max_x, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;
    use geom23_contracts::curve::Segment;

    use crate::stroke::{StrokeAlign, StrokeOptions};

    fn square(size: f64, closed: bool) -> PathDesc {
        let a = Point2D { x: 0.0, y: 0.0 };
        let b = Point2D { x: size, y: 0.0 };
        let c = Point2D { x: size, y: size };
        let d = Point2D { x: 0.0, y: size };
        let mut segments = vec![
            Segment::Line { a, b },
            Segment::Line { a: b, b: c },
            Segment::Line { a: c, b: d },
        ];
        if closed {
            segments.push(Segment::Line { a: d, b: a });
        }
        PathDesc {
            segments,
            closed,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    fn extent(width: u32, height: u32) -> Extent2D {
        Extent2D { width, height }
    }

    fn alpha_at(buffer: &ImageBuffer, x: u32, y: u32) -> f32 {
        px(buffer, x, y)[3]
    }

    /// 取一个 RGBA 像素。
    fn px(buffer: &ImageBuffer, x: u32, y: u32) -> [f32; 4] {
        let pixel = buffer.pixel(x, y).expect("像素在缓冲内");
        [pixel[0], pixel[1], pixel[2], pixel[3]]
    }

    const RED: Color4 = Color4 {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    #[test]
    fn fill_covers_inside_pixels_completely() {
        let path = square(4.0, true);
        let buffer = rasterize(
            &path,
            Fill::Color(RED),
            None,
            None,
            extent(8, 8),
            &AffineTransform::IDENTITY,
            4,
        )
        .expect("光栅化");
        assert!((alpha_at(&buffer, 1, 1) - 1.0).abs() < 1e-6, "内部全覆盖");
        assert_eq!(alpha_at(&buffer, 6, 6), 0.0, "外部不覆盖");
        let pixel = px(&buffer, 1, 1);
        assert!(
            (pixel[0] - 1.0).abs() < 1e-6 && pixel[1].abs() < 1e-6,
            "颜色为纯红"
        );
    }

    #[test]
    fn non_zero_and_even_odd_differ_on_self_intersection() {
        // 五角星（隔点连线）：中心被绕两圈——非零填充整块实心，偶奇在中心出洞。
        let center = 8.0_f64;
        let radius = 7.0_f64;
        let points: Vec<Point2D> = (0..5)
            .map(|step| {
                let angle =
                    -std::f64::consts::FRAC_PI_2 + step as f64 * 4.0 * std::f64::consts::PI / 5.0;
                Point2D {
                    x: center + radius * angle.cos(),
                    y: center + radius * angle.sin(),
                }
            })
            .collect();
        let mut segments = Vec::new();
        for step in 0..5 {
            segments.push(Segment::Line {
                a: points[step],
                b: points[(step + 1) % 5],
            });
        }
        let path = PathDesc {
            segments,
            closed: true,
            fill: FillRule::NonZero,
            stroke: None,
        };
        let solid = rasterize(
            &path,
            Fill::Color(RED),
            None,
            None,
            extent(16, 16),
            &AffineTransform::IDENTITY,
            3,
        )
        .expect("非零");
        let mut even_odd_path = path.clone();
        even_odd_path.fill = FillRule::EvenOdd;
        let hollow = rasterize(
            &even_odd_path,
            Fill::Color(RED),
            None,
            None,
            extent(16, 16),
            &AffineTransform::IDENTITY,
            3,
        )
        .expect("偶奇");
        assert!(
            alpha_at(&solid, 8, 8) > alpha_at(&hollow, 8, 8),
            "非零 {} 应大于偶奇 {}",
            alpha_at(&solid, 8, 8),
            alpha_at(&hollow, 8, 8)
        );
        assert!(alpha_at(&solid, 8, 8) > 0.99, "非零中心是实心");
        assert!(alpha_at(&hollow, 8, 8) < 0.01, "偶奇中心是洞");
    }

    #[test]
    fn transform_moves_the_shape() {
        let path = square(4.0, true);
        let moved = crate::transform::translation(4.0, 0.0);
        let buffer = rasterize(
            &path,
            Fill::Color(RED),
            None,
            None,
            extent(12, 8),
            &moved,
            4,
        )
        .expect("平移");
        assert_eq!(alpha_at(&buffer, 1, 1), 0.0, "原始位置被让空");
        assert!((alpha_at(&buffer, 5, 1) - 1.0).abs() < 1e-6, "平移后覆盖");
    }

    #[test]
    fn stroke_extends_the_coverage_outside_the_fill() {
        let path = square(6.0, true);
        let plain = rasterize(
            &path,
            Fill::Color(RED),
            None,
            None,
            extent(8, 8),
            &AffineTransform::IDENTITY,
            2,
        )
        .expect("只有填充");
        assert_eq!(alpha_at(&plain, 6, 3), 0.0, "填充不外扩");

        let options = StrokeOptions::solid(2.0).with_align(StrokeAlign::Center);
        let stroked = rasterize(
            &path,
            Fill::Color(RED),
            Some(&options),
            None,
            extent(8, 8),
            &AffineTransform::IDENTITY,
            2,
        )
        .expect("填充 + 描边");
        assert_eq!(alpha_at(&stroked, 7, 3), 0.0, "描边也不越出 7");
        assert!(
            alpha_at(&stroked, 6, 3) > 0.99,
            "居中描边把边上让出去一半：{}",
            alpha_at(&stroked, 6, 3)
        );
    }

    #[test]
    fn singular_transform_and_zero_size_are_rejected() {
        let path = square(4.0, true);
        let singular = geom23_contracts::space::AffineTransform::from_rows([
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        assert!(matches!(
            rasterize(
                &path,
                Fill::Color(RED),
                None,
                None,
                extent(4, 4),
                &singular,
                1
            ),
            Err(SceneError::Invalid(_))
        ));
        assert!(matches!(
            rasterize(
                &path,
                Fill::Color(RED),
                None,
                None,
                extent(0, 4),
                &AffineTransform::IDENTITY,
                1
            ),
            Err(SceneError::Invalid(_))
        ));
    }

    #[test]
    fn empty_shapes_give_transparent_buffer() {
        let path = square(4.0, true);
        let buffer = rasterize(
            &path,
            Fill::None,
            None,
            None,
            extent(4, 4),
            &AffineTransform::IDENTITY,
            1,
        )
        .expect("无填充无描边");
        assert_eq!(alpha_at(&buffer, 1, 1), 0.0);
    }

    #[test]
    fn explicit_stroke_color_draws_without_fill() {
        // 只描边、描边色与填充无关：Fill::None + stroke_color=Some(绿) 要能画出绿色描边。
        let path = square(6.0, true);
        let options = StrokeOptions::solid(2.0);
        let green = Color4 {
            r: 0.0,
            g: 1.0,
            b: 0.0,
            a: 1.0,
        };
        let stroked = rasterize(
            &path,
            Fill::None,
            Some(&options),
            Some(green),
            extent(8, 8),
            &AffineTransform::IDENTITY,
            2,
        )
        .expect("只描边");
        let edge = px(&stroked, 6, 3);
        assert!(edge[3] > 0.99, "边上被描边覆盖：{}", edge[3]);
        assert!(edge[1] > 0.99 && edge[0] < 0.01, "颜色是描边色（绿）");
        assert_eq!(alpha_at(&stroked, 2, 2), 0.0, "内部不填充");
        // 没给描边色且不填充：沿用旧口径，无线可画。
        let invisible = rasterize(
            &path,
            Fill::None,
            Some(&options),
            None,
            extent(8, 8),
            &AffineTransform::IDENTITY,
            2,
        )
        .expect("无描边色");
        assert_eq!(alpha_at(&invisible, 6, 3), 0.0);
    }
}
