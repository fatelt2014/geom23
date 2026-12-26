// 代码风格鸿蒙化
// USD 未涉及：底格只是二维直线几何，不碰 USD 场景。
//! 底格几何：无限画布 / 标尺网格的横竖线生成（全仓唯一一份）。
//!
//! 口径：在给定矩形 `area`（设计稿坐标）内，取对齐 `step` 整数倍的全部列线 `x = k·step`
//! 与行线 `y = k·step`，每条线一段 `Segment::Line`（首尾不相接，`geom23_scene2d::rings` 按坐标跳变
//! 自动分段），全部合并成**一条**不闭合 [`PathDesc`]，一个矢量节点就能画出整张网格。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::curve::{FillRule, PathDesc, Segment};
use geom23_contracts::space::AffineTransform;

/// 网格线路径：`area` 内对齐 `step` 整数倍的全部横竖线（空 / 非法参数给空路径）。
///
/// - `step` 必须是正的有限数；非正、非有限或 `area` 含非有限值时返回空 `PathDesc`（不猜、不 panic）；
/// - 竖线 `x = k·step` 覆盖 `[area.y, area.y + area.height]`，横线 `y = k·step` 覆盖 `[area.x, area.x + area.width]`；
/// - 输出 `closed = false`、`fill = NonZero`、`stroke = None`（描边样式由调用方挂）。
#[must_use]
pub fn grid_path(area: Rect2D, step: f64) -> PathDesc {
    let empty = PathDesc {
        segments: Vec::new(),
        closed: false,
        fill: FillRule::NonZero,
        stroke: None,
    };
    if !step.is_finite() || step <= 0.0 {
        return empty;
    }
    if !area.x.is_finite()
        || !area.y.is_finite()
        || !area.width.is_finite()
        || !area.height.is_finite()
    {
        return empty;
    }
    let x_min = area.x;
    let x_max = area.x + area.width;
    let y_min = area.y;
    let y_max = area.y + area.height;
    let mut segments = Vec::new();
    let first_col = (x_min / step).ceil() as i64;
    let last_col = (x_max / step).floor() as i64;
    for column in first_col..=last_col {
        let gx = column as f64 * step;
        segments.push(Segment::Line {
            a: Point2D { x: gx, y: y_min },
            b: Point2D { x: gx, y: y_max },
        });
    }
    let first_row = (y_min / step).ceil() as i64;
    let last_row = (y_max / step).floor() as i64;
    for row in first_row..=last_row {
        let gy = row as f64 * step;
        segments.push(Segment::Line {
            a: Point2D { x: x_min, y: gy },
            b: Point2D { x: x_max, y: gy },
        });
    }
    PathDesc {
        segments,
        closed: false,
        fill: FillRule::NonZero,
        stroke: None,
    }
}

/// 视图内可见网格：按 2D 仿射 `view`（设计稿 → 输出像素）把视口 `[0, width] × [0, height]`
/// 反算回设计稿坐标，再调 [`grid_path`] 生成对齐 `step` 整数倍的整张网格。
///
/// 视图口径与引擎无限画布一致：只看仿射的主缩放 `rows[0][0]` 与平移 `rows[3][0..2]`；
/// 缩放为零 / 非有限或视图 / 步长非法时给空 `PathDesc`（不猜、不 panic）。
#[must_use]
pub fn grid_path_in_view(view: &AffineTransform, step: f64, width: u32, height: u32) -> PathDesc {
    let rows = view.rows();
    let k = rows[0][0];
    if !k.is_finite() || k.abs() <= 1e-12 {
        return PathDesc {
            segments: Vec::new(),
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        };
    }
    let ox = rows[3][0];
    let oy = rows[3][1];
    let w = f64::from(width);
    let h = f64::from(height);
    let area = Rect2D {
        x: -ox / k,
        y: -oy / k,
        width: (w - ox) / k - (-ox / k),
        height: (h - oy) / k - (-oy / k),
    };
    grid_path(area, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn grid_lines_align_to_step_multiples_inside_the_area() {
        // 面积 [-10, 20]×[-5, 15]、步长 10：竖线 x = -10, 0, 10, 20；横线 y = -5? 不：y ∈ [-5, 15] 内 10 的倍数只有 0, 10。
        let path = grid_path(area(-10.0, -5.0, 30.0, 20.0), 10.0);
        assert_eq!(path.segments.len(), 4 + 2);
        let mut vertical: Vec<f64> = Vec::new();
        let mut horizontal: Vec<f64> = Vec::new();
        for segment in &path.segments {
            match *segment {
                Segment::Line { a, b } => {
                    if (a.x - b.x).abs() < 1e-9 {
                        vertical.push(a.x);
                        assert!((a.y - -5.0).abs() < 1e-9 && (b.y - 15.0).abs() < 1e-9);
                    } else {
                        horizontal.push(a.y);
                        assert!((a.x - -10.0).abs() < 1e-9 && (b.x - 20.0).abs() < 1e-9);
                    }
                }
                _ => panic!("网格只由直线段组成"),
            }
        }
        assert_eq!(vertical, vec![-10.0, 0.0, 10.0, 20.0]);
        assert_eq!(horizontal, vec![0.0, 10.0]);
        assert!(!path.closed, "网格线不闭合");
    }

    #[test]
    fn invalid_step_or_area_yields_empty_path() {
        let ok = area(0.0, 0.0, 100.0, 100.0);
        assert!(grid_path(ok, 0.0).segments.is_empty());
        assert!(grid_path(ok, -5.0).segments.is_empty());
        assert!(grid_path(ok, f64::NAN).segments.is_empty());
        assert!(grid_path(area(f64::NAN, 0.0, 10.0, 10.0), 10.0).segments.is_empty());
    }

    #[test]
    fn grid_path_in_view_inverts_scale_and_translation() {
        // 屏幕 = 2·设计稿 + (100, 50)，视口 200×100：可见设计稿 x∈[-50,50]、y∈[-25,25]。
        // 步长 10 → 竖线 -50..50 共 11 条，横线 -20..20 共 5 条。
        let view = AffineTransform::from_rows([
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 2.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [100.0, 50.0, 0.0, 1.0],
        ]);
        let path = grid_path_in_view(&view, 10.0, 200, 100);
        assert_eq!(path.segments.len(), 11 + 5);
        let mut vertical = Vec::new();
        let mut horizontal = Vec::new();
        for segment in &path.segments {
            match *segment {
                Segment::Line { a, b } => {
                    if (a.x - b.x).abs() < 1e-9 {
                        vertical.push(a.x);
                        assert!((a.y - -25.0).abs() < 1e-9 && (b.y - 25.0).abs() < 1e-9);
                    } else {
                        horizontal.push(a.y);
                        assert!((a.x - -50.0).abs() < 1e-9 && (b.x - 50.0).abs() < 1e-9);
                    }
                }
                _ => panic!("网格只由直线段组成"),
            }
        }
        assert_eq!(vertical.first().copied(), Some(-50.0));
        assert_eq!(vertical.last().copied(), Some(50.0));
        assert_eq!(horizontal.first().copied(), Some(-20.0));
        assert_eq!(horizontal.last().copied(), Some(20.0));
        // 零缩放 / 非法步长不 panic，给空路径。
        let flat = AffineTransform::from_rows([
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        assert!(grid_path_in_view(&flat, 10.0, 200, 100).segments.is_empty());
        assert!(grid_path_in_view(&view, 0.0, 200, 100).segments.is_empty());
        let broken = AffineTransform::from_rows([
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 2.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [f64::NAN, 0.0, 0.0, 1.0],
        ]);
        assert!(grid_path_in_view(&broken, 10.0, 200, 100)
            .segments
            .is_empty());
    }
}