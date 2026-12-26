//! 文字内容光栅化（`2d场景.md` §7 文字、§8 第 1 步的文字子步）。
//!
//! # 分工
//!
//! 排版归 `geom23_text`（本层只拿 [`Layout`] 句柄），**取字形轮廓也归 `geom23_text`**
//! （[`geom23_text::outline::glyph_outline`]），本层只做两件事：
//!
//! 1. 按 `PlacedRun::origin` + 逐字形推进量 / 附加偏移，把每条轮廓搬到文字块坐标；
//! 2. 把这些轮廓交给 [`crate::raster::rasterize_paths`] 出像素。
//!
//! # 坐标
//!
//! 文字块坐标就是图层内容坐标：**原点在文字块左上、Y 向下**（`文本.md` §7.1）。
//! 节点世界变换与区域平移由调用方并进 `content_to_buffer`，本模块不碰。
//!
//! # 口径
//!
//! - 字号取 `PlacedRun::size`（排版时按 `TextStyle::size` 落下），不在这里猜；
//! - 字体字节由调用方放 [`geom23_text::store::FontStore`]，缺面**显式报错**（不画空白）；
//! - 一层文字一种颜色（`content::Fill` 只有纯色，契约无 `paint`，见 `lib.rs` 交接提醒第 2 条）；
//! - **一个字形合并成一条 NonZero 路径**：字形所有轮廓（外环 + 内孔）的段拼进同一份
//!   [`PathDesc`]（`fill = NonZero`）再整体光栅化——孔按绕数成洞；若逐轮廓各画一次
//!   「后压前」，内孔会被同色填实（口 / 目 / o 变成实心块）。字形之间的叠放次序仍是后压前。
//!
//! # 未接通
//!
//! `CFF `（OTTO）字体轮廓由 `geom23_text` 显式报 `Unsupported`，本层原样上抛。

use geom23_contracts::base::{Color4, Extent2D, Point2D};
use geom23_contracts::curve::{FillRule, PathDesc, Segment};
use geom23_contracts::space::AffineTransform;
use geom23_image::buffer::ImageBuffer;
use geom23_text::line::Layout;
use geom23_text::outline::glyph_outline;
use geom23_text::store::FontStore;

use crate::error::Result;
use crate::raster::{rasterize_paths, StyledPath};

/// 把一份排版结果里的所有字形轮廓取出来，落在文字块坐标。
///
/// 行内段的原点已经是「本段起点的基线位置」，逐字形再加上推进量与 `offset`。
pub fn text_paths(layout: &Layout, fonts: &FontStore) -> Result<Vec<PathDesc>> {
    let mut paths = Vec::new();
    for line in &layout.lines {
        for placed in &line.runs {
            let font = fonts.require_ref(&placed.run.font)?;
            let mut pen_x = placed.origin[0];
            let baseline = line.baseline + placed.origin[1];
            for glyph in &placed.run.glyphs {
                let x = pen_x + glyph.offset[0];
                let y = baseline + glyph.offset[1];
                // `glyph_outline` 的 baseline 参数已在 `place` 里做 Y 翻转，这里传 0 再整体平移。
                // 一个字形所有轮廓并成一条 NonZero 路径（外环 + 内孔一起判定绕数，洞才对）。
                let mut segments = Vec::new();
                for contour in glyph_outline(font, glyph.glyph_id, placed.size, 0.0)? {
                    segments.extend(offset_path(&contour, x, y).segments);
                }
                if !segments.is_empty() {
                    paths.push(PathDesc {
                        segments,
                        closed: true,
                        fill: FillRule::NonZero,
                        stroke: None,
                    });
                }
                pen_x += glyph.advance[0];
            }
        }
    }
    Ok(paths)
}

/// 排版结果的像素包围盒（文字块坐标，Y 向下）；没有字形时返回 `None`。
///
/// 供绘制列表与导出收紧区域用，不算像素。
pub fn text_extent(
    layout: &Layout,
    fonts: &FontStore,
) -> Result<Option<geom23_contracts::base::Rect2D>> {
    let mut min = Point2D {
        x: f64::INFINITY,
        y: f64::INFINITY,
    };
    let mut max = Point2D {
        x: f64::NEG_INFINITY,
        y: f64::NEG_INFINITY,
    };
    let mut any = false;
    for path in text_paths(layout, fonts)? {
        for segment in &path.segments {
            for point in endpoints(segment) {
                min.x = min.x.min(point.x);
                min.y = min.y.min(point.y);
                max.x = max.x.max(point.x);
                max.y = max.y.max(point.y);
                any = true;
            }
        }
    }
    if !any {
        return Ok(None);
    }
    Ok(Some(geom23_contracts::base::Rect2D {
        x: min.x,
        y: min.y,
        width: (max.x - min.x).max(0.0),
        height: (max.y - min.y).max(0.0),
    }))
}

/// 文字层出像素：取轮廓 → 上色 → 光栅化。
pub fn rasterize_text(
    layout: &Layout,
    fonts: &FontStore,
    color: Color4,
    size: Extent2D,
    transform: &AffineTransform,
    samples: u32,
) -> Result<ImageBuffer> {
    let paths = text_paths(layout, fonts)?;
    let styled: Vec<StyledPath> = paths
        .into_iter()
        .map(|path| StyledPath::new(path, color))
        .collect();
    rasterize_paths(&styled, size, transform, samples)
}

/// 整条路径平移（文字块坐标里摆字形用）。
fn offset_path(path: &PathDesc, dx: f64, dy: f64) -> PathDesc {
    let shift = |point: Point2D| Point2D {
        x: point.x + dx,
        y: point.y + dy,
    };
    PathDesc {
        segments: path
            .segments
            .iter()
            .map(|segment| match *segment {
                Segment::Line { a, b } => Segment::Line {
                    a: shift(a),
                    b: shift(b),
                },
                Segment::Quad { a, c, b } => Segment::Quad {
                    a: shift(a),
                    c: shift(c),
                    b: shift(b),
                },
                Segment::Cubic { a, c1, c2, b } => Segment::Cubic {
                    a: shift(a),
                    c1: shift(c1),
                    c2: shift(c2),
                    b: shift(b),
                },
            })
            .collect(),
        closed: path.closed,
        fill: path.fill,
        stroke: path.stroke,
    }
}

/// 一段的起止点（算包围盒用，控制点也算进去，宁可偏大不漏）。
fn endpoints(segment: &Segment) -> [Point2D; 4] {
    match *segment {
        Segment::Line { a, b } => [a, b, a, b],
        Segment::Quad { a, c, b } => [a, c, b, c],
        Segment::Cubic { a, c1, c2, b } => [a, c1, c2, b],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::font::FaceId;
    use geom23_text::bidi::TextDirection;
    use geom23_text::face::FontFaceRef;
    use geom23_text::fontdata::FontData;
    use geom23_text::line::{Line, PlacedRun};
    use geom23_text::shaping::{GlyphRun, ShapedGlyph};

    use crate::error::SceneError;

    const FACE: FaceId = FaceId(7);

    fn store() -> FontStore {
        let mut store = FontStore::new();
        store.insert(
            FACE,
            FontData::parse(geom23_text::tests_support::tiny_font_bytes()).expect("夹具字体"),
        );
        store
    }

    /// 一行两字：字形 1（正方形）与字形 0（空），第二个字往右推 50pt。
    fn layout_two_glyphs(size: f64) -> Layout {
        let run = GlyphRun {
            font: FontFaceRef {
                face: FACE,
                family: "Tiny".into(),
            },
            direction: TextDirection::LeftToRight,
            glyphs: vec![ShapedGlyph::new(1, 0, 50.0), ShapedGlyph::new(0, 1, 50.0)],
        };
        let line = Line::new(
            0.0,
            size,
            size,
            vec![PlacedRun::new(run, [0.0, 0.0], size)],
            100.0,
        );
        Layout::from_lines(vec![line])
    }

    #[test]
    fn glyph_paths_land_on_the_baseline() {
        let fonts = store();
        let layout = layout_two_glyphs(10.0);
        let paths = text_paths(&layout, &fonts).expect("取轮廓");
        // 夹具字形 1 是 (0,0)-(100,100) 的正方形，unitsPerEm = 100：
        // 10pt 时 y ∈ [baseline-10, baseline] = [0, 10]（基线 10）。
        assert_eq!(paths.len(), 1, "字形 0 是空字形，不出路径");
        let extent = text_extent(&layout, &fonts)
            .expect("包围盒")
            .expect("有内容");
        assert!((extent.x - 0.0).abs() < 1e-9);
        assert!((extent.width - 10.0).abs() < 1e-9, "宽 {} ", extent.width);
        assert!((extent.y - 0.0).abs() < 1e-9, "上沿贴基线之上 10pt");
        assert!((extent.height - 10.0).abs() < 1e-9);
    }

    #[test]
    fn pen_advances_move_later_glyphs() {
        let fonts = store();
        // 两个字都是实心字形时第二个应有位移：这里把第二个换成字形 1，推进 50。
        let run = GlyphRun {
            font: FontFaceRef {
                face: FACE,
                family: "Tiny".into(),
            },
            direction: TextDirection::LeftToRight,
            glyphs: vec![ShapedGlyph::new(1, 0, 50.0), ShapedGlyph::new(1, 1, 50.0)],
        };
        let line = Line::new(
            0.0,
            10.0,
            10.0,
            vec![PlacedRun::new(run, [0.0, 0.0], 10.0)],
            100.0,
        );
        let layout = Layout::from_lines(vec![line]);
        let extent = text_extent(&layout, &fonts)
            .expect("包围盒")
            .expect("有内容");
        assert!((extent.width - 60.0).abs() < 1e-9, "宽 {}", extent.width);
    }

    #[test]
    fn rasterized_text_covers_pixels_and_reports_missing_font() {
        let fonts = store();
        let layout = layout_two_glyphs(4.0);
        let buffer = rasterize_text(
            &layout,
            &fonts,
            Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            Extent2D {
                width: 8,
                height: 8,
            },
            &AffineTransform::IDENTITY,
            4,
        )
        .expect("出像素");
        // 基线 4、字号 4 → 字形覆盖 y ∈ [0, 4)、x ∈ [0, 4)。
        let inside = buffer.pixel(1, 1).expect("像素");
        assert!(
            (inside[3] - 1.0).abs() < 1e-6,
            "字形内部实心：{}",
            inside[3]
        );
        let outside = buffer.pixel(6, 6).expect("像素");
        assert_eq!(outside[3], 0.0, "字形外透明");

        let empty = FontStore::new();
        assert!(matches!(
            text_paths(&layout, &empty),
            Err(SceneError::Lower(_))
        ));
    }

    #[test]
    fn empty_layout_has_no_extent() {
        let fonts = store();
        let layout = Layout::from_lines(Vec::new());
        assert!(text_extent(&layout, &fonts).expect("空排版").is_none());
        assert!(text_paths(&layout, &fonts).expect("空排版").is_empty());
    }
}
