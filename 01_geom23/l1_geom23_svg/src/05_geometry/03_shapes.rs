//! 基本形状转路径（`svg.md` §4 `geometry`）。
//!
//! `rect` / `circle` / `ellipse` / `line` / `polyline` / `polygon` 全部落成 [`Path`]，
//! 这样下游 scene2d 只认一种几何。圆角矩形与椭圆用 `κ = 4/3·(√2−1) ≈ 0.5523` 的四段三次逼近。

use geom23_contracts::base::{Point2D, Rect2D};

use crate::path::Path;

/// 圆弧贝塞尔逼近常数 `κ`（`4/3·(√2−1)`）：唯一真值在 `geom23_geom2d::KAPPA`，本层只再导出。
pub use geom23_geom2d::KAPPA;

/// 矩形（`rx` / `ry` 都给才有圆角，按标准夹到半宽半高）。
///
/// 直角矩形转发 `geom23_geom2d::basic::rect_path`；圆角带 `rx ≠ ry` 的椭圆角是 SVG 专有语义
/// （CSS 式 border-radius），在这里用同一个 `KAPPA` 拼，形状本身不另算公式。
pub fn rect(x: f64, y: f64, width: f64, height: f64, corner: Option<(f64, f64)>) -> Path {
    let rect = Rect2D {
        x,
        y,
        width,
        height,
    };
    let (rx, ry) = match corner {
        Some((rx, ry)) if rx > 0.0 && ry > 0.0 => (rx.min(width / 2.0), ry.min(height / 2.0)),
        _ => {
            return match geom23_geom2d::basic::rect_path(rect, 0.0) {
                Ok(path) => Path::from_geom2d(&path),
                Err(_) => Path::new(),
            };
        }
    };
    let mut path = Path::new();
    let (kx, ky) = (KAPPA * rx, KAPPA * ry);
    let (left, top) = (x, y);
    let (right, bottom) = (x + width, y + height);
    path.move_to(Point2D {
        x: left + rx,
        y: top,
    });
    path.line_to(Point2D {
        x: right - rx,
        y: top,
    });
    path.cubic_to(
        Point2D {
            x: right - rx + kx,
            y: top,
        },
        Point2D {
            x: right,
            y: top + ry - ky,
        },
        Point2D {
            x: right,
            y: top + ry,
        },
    );
    path.line_to(Point2D {
        x: right,
        y: bottom - ry,
    });
    path.cubic_to(
        Point2D {
            x: right,
            y: bottom - ry + ky,
        },
        Point2D {
            x: right - rx + kx,
            y: bottom,
        },
        Point2D {
            x: right - rx,
            y: bottom,
        },
    );
    path.line_to(Point2D {
        x: left + rx,
        y: bottom,
    });
    path.cubic_to(
        Point2D {
            x: left + rx - kx,
            y: bottom,
        },
        Point2D {
            x: left,
            y: bottom - ry + ky,
        },
        Point2D {
            x: left,
            y: bottom - ry,
        },
    );
    path.line_to(Point2D {
        x: left,
        y: top + ry,
    });
    path.cubic_to(
        Point2D {
            x: left,
            y: top + ry - ky,
        },
        Point2D {
            x: left + rx - kx,
            y: top,
        },
        Point2D {
            x: left + rx,
            y: top,
        },
    );
    path.close();
    path
}

/// 椭圆（`circle` 是 `rx == ry` 的特例）；几何转发 `geom23_geom2d::conic::ellipse_path`。
pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Path {
    match geom23_geom2d::conic::ellipse_path(Point2D { x: cx, y: cy }, rx, ry) {
        Ok(path) => Path::from_geom2d(&path),
        // 半径非正 / 非有限：SVG 渲染为不出图，给空路径而不是画个假的圆。
        Err(_) => Path::new(),
    }
}

/// 圆；转发 `geom23_geom2d::conic::circle_path`。
pub fn circle(cx: f64, cy: f64, r: f64) -> Path {
    match geom23_geom2d::conic::circle_path(Point2D { x: cx, y: cy }, r) {
        Ok(path) => Path::from_geom2d(&path),
        Err(_) => Path::new(),
    }
}

/// 直线段。
pub fn line(from: Point2D, to: Point2D) -> Path {
    let mut path = Path::new();
    path.move_to(from);
    path.line_to(to);
    path
}

/// 折线 / 多边形（`closed` 决定是否补 `Z`）。
pub fn polyline(points: &[Point2D], closed: bool) -> Path {
    let mut path = Path::new();
    let Some(first) = points.first().copied() else {
        return path;
    };
    path.move_to(first);
    for point in &points[1..] {
        path.line_to(*point);
    }
    if closed {
        path.close();
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn plain_rect_has_three_segments_and_closes_implicitly() {
        // 闭合边由 `closed` 表达（与契约 `PathDesc` 同口径），不再补一条回起点的直线段。
        let path = rect(0.0, 0.0, 10.0, 20.0, None);
        assert_eq!(path.subpaths.len(), 1);
        assert!(path.subpaths[0].closed);
        assert_eq!(path.segment_count(), 3);
        let bbox = path.bbox().unwrap();
        assert!((bbox.width - 10.0).abs() < 1e-9 && (bbox.height - 20.0).abs() < 1e-9);
    }

    #[test]
    fn rounded_rect_clamps_radius_to_half_side() {
        let path = rect(0.0, 0.0, 10.0, 10.0, Some((100.0, 100.0)));
        // 半径夹到 5：起笔在 (5,0)
        assert_eq!(path.subpaths[0].start, point(5.0, 0.0));
    }

    #[test]
    fn circle_endpoints_match_diameter() {
        let path = circle(5.0, 5.0, 5.0);
        let bbox = path.bbox().unwrap();
        assert!((bbox.x - 0.0).abs() < 1e-6);
        assert!((bbox.width - 10.0).abs() < 0.02);
    }

    #[test]
    fn polygon_closes_polyline_does_not() {
        let points = [point(0.0, 0.0), point(10.0, 0.0), point(10.0, 10.0)];
        assert!(polyline(&points, true).subpaths[0].closed);
        assert!(!polyline(&points, false).subpaths[0].closed);
        assert!(polyline(&[], false).is_empty());
    }
}
