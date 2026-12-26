//! 字形轮廓 → 路径（`文本.md` §4 `outline`、§7.4）。
//!
//! # 口径
//!
//! - 字体网格（Y 向上、原点在基线左端）→ 2D 画布（**Y 向下**，原点在文字块左上）：
//!   `x' = x * scale`，`y' = baseline - y * scale`，`scale = 字号 / units_per_em`；
//! - TrueType 的二次曲线按 OpenType 规则转段：相邻两点都在曲线上 → 直线；
//!   一个是控点 → `Quad`；两个都是控点 → 取中点当隐含落点，`Quad` 接 `Quad`（§7.4）；
//! - 一条轮廓出一个闭合 [`PathDesc`]，填充规则固定 `NonZero`（§7.4）；
//! - 段类型复用契约 `curve::Segment`（绝对端点），与 `geom23_svg` 的路径同口径。
//!
//! # 未接通
//!
//! `CFF `（OTTO）轮廓依赖 Type2 charstring 解释器，[`glyph_outline`] 对它显式报
//! `Unsupported`，**不返回空轮廓**（空轮廓会被误当成「这个字形是空的」）。

use geom23_contracts::base::Point2D;
use geom23_contracts::curve::{FillRule, PathDesc, Segment};

use crate::error::{Result, TextError};
use crate::fontdata::FontData;
use crate::glyf::{Contour as GlyfContour, OutlinePoint};

/// 一条闭合轮廓（字体网格坐标，Y 向上）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contour {
    /// 段序列，首尾由 `closed` 隐式连接。
    pub segments: Vec<Segment>,
    /// 是否闭合。
    pub closed: bool,
}

/// 取某字形的轮廓路径（§7.4 签名）。
///
/// `size` 是字号（pt），`baseline` 是基线在文字块里的 y（pt，Y 向下）。
/// 返回「一条轮廓一个 [`PathDesc`]」，已按字号缩放并翻转 Y。
pub fn glyph_outline(
    font: &FontData,
    glyph_id: u32,
    size: f64,
    baseline: f64,
) -> Result<Vec<PathDesc>> {
    if !size.is_finite() || size <= 0.0 {
        return Err(TextError::Font("字号必须为有限正数".into()));
    }
    let outline = font.outline(glyph_id)?;
    let scale = font.scale(size);
    let mut paths = Vec::with_capacity(outline.contours.len());
    for glyf_contour in &outline.contours {
        let contour = contour_of(glyf_contour)?;
        paths.push(contour_to_path(&contour, scale, baseline));
    }
    Ok(paths)
}

/// TrueType 轮廓点 → 段序列（还在字体网格里）。
///
/// 规则按 OpenType `glyf` 的「隐含落点」：两个相邻点都不在曲线上时，中间补一个中点当落点。
pub fn contour_of(contour: &GlyfContour) -> Result<Contour> {
    let points = &contour.points;
    if points.len() < 2 {
        return Ok(Contour {
            segments: Vec::new(),
            closed: true,
        });
    }
    let at = |point: &OutlinePoint| Point2D {
        x: point.x,
        y: point.y,
    };
    let mid = |a: &OutlinePoint, b: &OutlinePoint| Point2D {
        x: (a.x + b.x) * 0.5,
        y: (a.y + b.y) * 0.5,
    };

    // 起点：第一个在曲线上的点；若全是控点，取前两点中点。
    let start_index = points.iter().position(|point| point.on_curve);
    let (start, first_index) = match start_index {
        Some(index) => (at(&points[index]), index),
        None => (mid(&points[points.len() - 1], &points[0]), points.len()),
    };

    let mut segments = Vec::new();
    let mut current = start;
    let count = points.len();
    let mut step = 0;
    while step < count {
        let index = (first_index + step) % count;
        let point = points[index];
        let next = points[(index + 1) % count];
        if point.on_curve {
            let to = at(&point);
            if step == 0 && start_index.is_some() {
                // 起点本身：不产生段，只把它当 current。
                current = to;
                step += 1;
                continue;
            }
            segments.push(Segment::Line { a: current, b: to });
            current = to;
            step += 1;
        } else if next.on_curve {
            let to = at(&next);
            segments.push(Segment::Quad {
                a: current,
                c: at(&point),
                b: to,
            });
            current = to;
            step += 2;
        } else {
            let to = mid(&point, &next);
            segments.push(Segment::Quad {
                a: current,
                c: at(&point),
                b: to,
            });
            current = to;
            step += 1;
        }
    }
    // 收口：最后一个落点若不是起点，补一段回到起点。
    if (current.x - start.x).abs() > f64::EPSILON || (current.y - start.y).abs() > f64::EPSILON {
        segments.push(Segment::Line {
            a: current,
            b: start,
        });
    }
    Ok(Contour {
        segments,
        closed: true,
    })
}

/// 把字体网格坐标的段映射到 2D 画布：`x' = x * scale`，`y' = baseline - y * scale`。
pub fn place(segments: &[Segment], scale: f64, baseline: f64) -> Vec<Segment> {
    let map = |point: Point2D| Point2D {
        x: point.x * scale,
        y: baseline - point.y * scale,
    };
    segments
        .iter()
        .map(|segment| match *segment {
            Segment::Line { a, b } => Segment::Line {
                a: map(a),
                b: map(b),
            },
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
        .collect()
}

/// 一条轮廓转 [`PathDesc`]，填充规则固定 `NonZero`。
pub fn contour_to_path(contour: &Contour, scale: f64, baseline: f64) -> PathDesc {
    PathDesc {
        segments: place(&contour.segments, scale, baseline),
        closed: contour.closed,
        fill: FillRule::NonZero,
        stroke: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::font::FaceId;

    fn point(x: f64, y: f64, on_curve: bool) -> OutlinePoint {
        OutlinePoint { x, y, on_curve }
    }

    #[test]
    fn place_flips_y_and_scales() {
        let segments = vec![Segment::Line {
            a: Point2D { x: 0.0, y: 0.0 },
            b: Point2D { x: 100.0, y: 200.0 },
        }];
        let placed = place(&segments, 0.01, 10.0);
        match placed[0] {
            Segment::Line { a, b } => {
                assert!((a.x - 0.0).abs() < 1e-9 && (a.y - 10.0).abs() < 1e-9);
                assert!((b.x - 1.0).abs() < 1e-9 && (b.y - 8.0).abs() < 1e-9);
            }
            other => panic!("非预期段：{other:?}"),
        }
    }

    #[test]
    fn contour_becomes_non_zero_path() {
        let contour = Contour {
            segments: vec![Segment::Cubic {
                a: Point2D { x: 0.0, y: 0.0 },
                c1: Point2D { x: 50.0, y: 0.0 },
                c2: Point2D { x: 50.0, y: 100.0 },
                b: Point2D { x: 100.0, y: 100.0 },
            }],
            closed: true,
        };
        let path = contour_to_path(&contour, 0.5, 0.0);
        assert!(path.closed);
        assert_eq!(path.fill, FillRule::NonZero);
        assert_eq!(path.segments.len(), 1);
    }

    #[test]
    fn square_of_on_curve_points_becomes_four_lines() {
        let contour = GlyfContour {
            points: vec![
                point(0.0, 0.0, true),
                point(100.0, 0.0, true),
                point(100.0, 100.0, true),
                point(0.0, 100.0, true),
            ],
        };
        let built = contour_of(&contour).expect("轮廓");
        assert_eq!(built.segments.len(), 4, "四条边，含收口那一根");
        assert!(built
            .segments
            .iter()
            .all(|segment| matches!(segment, Segment::Line { .. })));
    }

    #[test]
    fn off_curve_pair_uses_implied_midpoint() {
        // 起点在曲线上，之后两个控点 → 一个 Quad 到中点、再一个 Quad 回起点。
        let contour = GlyfContour {
            points: vec![
                point(0.0, 0.0, true),
                point(50.0, 50.0, false),
                point(100.0, 0.0, false),
            ],
        };
        let built = contour_of(&contour).expect("轮廓");
        let quads = built
            .segments
            .iter()
            .filter(|segment| matches!(segment, Segment::Quad { .. }))
            .count();
        assert_eq!(quads, 2, "两个控点之间补隐含落点");
        match built.segments[0] {
            Segment::Quad { b, .. } => {
                assert!(
                    (b.x - 75.0).abs() < 1e-9 && (b.y - 25.0).abs() < 1e-9,
                    "中点为落点"
                );
            }
            ref other => panic!("首段应为 Quad：{other:?}"),
        }
    }

    #[test]
    fn invalid_size_is_rejected() {
        let font = crate::tests_support::tiny_font();
        assert!(matches!(
            glyph_outline(&font, 0, 0.0, 0.0),
            Err(TextError::Font(_))
        ));
    }

    #[test]
    fn glyph_outline_reads_real_contours() {
        let font = crate::tests_support::tiny_font();
        let paths = glyph_outline(&font, 1, 10.0, 8.0).expect("轮廓");
        assert_eq!(paths.len(), 1);
        assert!(paths[0].closed);
        assert_eq!(paths[0].fill, FillRule::NonZero);
        // 正方形 (0,0)-(100,0)-(100,100)-(0,100)，unitsPerEm = 100 → 10pt 时正好 10×10。
        let mut min = Point2D {
            x: f64::INFINITY,
            y: f64::INFINITY,
        };
        let mut max = Point2D {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        };
        for segment in &paths[0].segments {
            if let Segment::Line { a, b } = *segment {
                for p in [a, b] {
                    min.x = min.x.min(p.x);
                    min.y = min.y.min(p.y);
                    max.x = max.x.max(p.x);
                    max.y = max.y.max(p.y);
                }
            }
        }
        assert!((max.x - min.x - 10.0).abs() < 1e-9);
        assert!((max.y - min.y - 10.0).abs() < 1e-9);
        assert!((max.y - 8.0).abs() < 1e-9, "字体 y=0 落在基线上");
        assert!((min.y + 2.0).abs() < 1e-9, "字体 y=100 翻到基线下方 10pt");
    }

    #[test]
    fn face_id_is_still_a_plain_id() {
        // 面编号与本模块无关，只确认引用类型没被悄悄换成别的。
        assert_eq!(FaceId(3), FaceId(3));
    }
}
