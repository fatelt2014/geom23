//! 由圆 / 弧拼出的复合图形：环形、扇形、弓形（`2D图形生成器.md` 三）。
//!
//! # 环形为什么能被单轮廓表达
//!
//! 契约 `PathDesc` 是「一条子路径 + 填充规则」，**两个 `PathDesc` 会被分别填充**，
//! 所以「外圈一条 + 内圈一条」在契约上没有洞。这里用 keyhole 构造：外圈走一圈回到
//! 起点 → 直线接到内圈同角点 → 内圈**反向**走一圈 → 闭合。接缝两条边方向相反、
//! 在 NonZero 下互相抵消，于是单轮廓就得到真正的环。
//!
//! 三者的唯一真值在本库（product 的 `03_composite::arc_shape` 与其它前端一律再导出）。

use std::f64::consts::TAU;

use geom23_contracts::base::Point2D;

use crate::arc::Arc;
use crate::error::{Geom2dError, Result};
use crate::path::Path;

/// 环形（轴对齐）：外半径 `outer`、内半径 `inner`。
pub fn donut(center: Point2D, outer: f64, inner: f64) -> Result<Path> {
    if !outer.is_finite() || !inner.is_finite() || outer <= 0.0 || inner <= 0.0 {
        return Err(Geom2dError::Invalid("环形半径必须为正的有限数"));
    }
    if inner >= outer {
        return Err(Geom2dError::Invalid("环形内半径必须小于外半径"));
    }
    let outer_arc = Arc::circle(center, outer, 0.0, TAU);
    let inner_arc = Arc::circle(center, inner, 0.0, -TAU);
    let outer_cubics = outer_arc.cubics()?;
    let inner_cubics = inner_arc.cubics()?;
    let mut path = Path::new();
    path.move_to(outer_arc.start_point());
    for cubic in &outer_cubics {
        path.cubic_to(cubic.c1, cubic.c2, cubic.end);
    }
    // 接缝：外圈起点 → 内圈起点（同角，落在同一射线上）。
    path.line_to(inner_arc.start_point());
    for cubic in &inner_cubics {
        path.cubic_to(cubic.c1, cubic.c2, cubic.end);
    }
    path.close();
    Ok(path)
}

/// 扇形：圆心 → 起弧点 → 弧 → 闭合回圆心。
pub fn sector(center: Point2D, radius: f64, start: f64, sweep: f64) -> Result<Path> {
    if !radius.is_finite() || radius <= 0.0 {
        return Err(Geom2dError::Invalid("扇形半径必须为正的有限数"));
    }
    if !sweep.is_finite() || sweep == 0.0 {
        return Err(Geom2dError::Invalid("扇形扫过角必须是非零有限数"));
    }
    let arc = Arc::circle(center, radius, start, sweep);
    let cubics = arc.cubics()?;
    let mut path = Path::new();
    path.move_to(center).line_to(arc.start_point());
    for cubic in &cubics {
        path.cubic_to(cubic.c1, cubic.c2, cubic.end);
    }
    path.close();
    Ok(path)
}

/// 弓形：弦 + 弧封口（起点 → 弧 → 直线回起点）。
pub fn chord_shape(center: Point2D, radius: f64, start: f64, sweep: f64) -> Result<Path> {
    if !radius.is_finite() || radius <= 0.0 {
        return Err(Geom2dError::Invalid("弓形半径必须为正的有限数"));
    }
    let arc = Arc::circle(center, radius, start, sweep);
    let mut path = arc.to_path()?;
    path.close();
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn donut_is_one_contour_with_a_counter_wound_inner_ring() {
        let path = donut(p(0.0, 0.0), 10.0, 4.0).expect("环形");
        assert_eq!(path.subpaths.len(), 1, "单轮廓，才有洞");
        let sub = &path.subpaths[0];
        assert!(sub.closed);
        // 9 段 = 外圈 4 + 接缝 1 + 内圈 4。
        assert_eq!(sub.segments.len(), 9);
        let bounds = path.bounds().expect("盒");
        assert!((bounds.width - 20.0).abs() < 1e-9);
    }

    #[test]
    fn sector_and_chord_close() {
        let sector = sector(p(0.0, 0.0), 5.0, 0.0, std::f64::consts::FRAC_PI_2).expect("扇形");
        assert!(sector.subpaths[0].closed);
        // 圆心 → 起弧点 → 一段弧 → 收口。
        assert_eq!(sector.subpaths[0].segments.len(), 2);
        let chord = chord_shape(p(0.0, 0.0), 5.0, 0.0, std::f64::consts::FRAC_PI_2).expect("弓形");
        assert!(chord.subpaths[0].closed);
        assert_eq!(chord.subpaths[0].segments.len(), 1);
    }

    #[test]
    fn degenerate_shapes_are_rejected() {
        assert!(matches!(
            donut(p(0.0, 0.0), 4.0, 4.0),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            donut(p(0.0, 0.0), 4.0, 0.0),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            sector(p(0.0, 0.0), 4.0, 0.0, 0.0),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            chord_shape(p(0.0, 0.0), 0.0, 0.0, 1.0),
            Err(Geom2dError::Invalid(_))
        ));
    }
}
