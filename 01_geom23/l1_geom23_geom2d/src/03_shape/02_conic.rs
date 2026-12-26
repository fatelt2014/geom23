//! 圆与椭圆（`2D图形生成器.md` 一「圆」「椭圆」）。
//!
//! 两者都走 [`crate::arc`] 的中心参数化圆弧：整圈拆成 4 段 90° 三次贝塞尔再 `close`，
//! 与圆角矩形的圆角、环形 / 扇形同口径，**不另写一套 kappa 展开**。

use geom23_contracts::base::Point2D;
use std::f64::consts::TAU;

use crate::arc::Arc;
use crate::error::{Geom2dError, Result};
use crate::path::Path;

/// 圆路径（闭合）。
pub fn circle_path(center: Point2D, radius: f64) -> Result<Path> {
    if !radius.is_finite() || radius <= 0.0 {
        return Err(Geom2dError::Invalid("圆半径必须为正的有限数"));
    }
    if !center.x.is_finite() || !center.y.is_finite() {
        return Err(Geom2dError::Invalid("圆心不是有限数"));
    }
    let mut path = Arc::circle(center, radius, 0.0, TAU).to_path()?;
    path.close();
    Ok(path)
}

/// 椭圆路径（闭合）。
pub fn ellipse_path(center: Point2D, rx: f64, ry: f64) -> Result<Path> {
    if !rx.is_finite() || !ry.is_finite() || rx <= 0.0 || ry <= 0.0 {
        return Err(Geom2dError::Invalid("椭圆半径必须为正的有限数"));
    }
    let arc = Arc {
        center,
        rx,
        ry,
        rotation: 0.0,
        start: 0.0,
        sweep: TAU,
    };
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
    fn circle_is_four_cubics_and_touches_the_box() {
        let path = circle_path(p(10.0, 10.0), 5.0).expect("圆");
        assert_eq!(path.subpaths[0].segments.len(), 4);
        assert!(path.subpaths[0].closed);
        let bounds = path.bounds().expect("盒");
        // 控制点在盒内，四段端点正好落在四条切点上。
        assert!(bounds.x <= 5.0 + 1e-9 && bounds.x >= 5.0 - 1e-9);
        assert!((bounds.width - 10.0).abs() < 1e-9 || bounds.width > 10.0);
    }

    #[test]
    fn ellipse_uses_both_radii() {
        let path = ellipse_path(p(0.0, 0.0), 8.0, 2.0).expect("椭圆");
        let bounds = path.bounds().expect("盒");
        assert!((bounds.width - 16.0).abs() < 1e-9);
        assert!((bounds.height - 4.0).abs() < 1e-9);
    }

    #[test]
    fn degenerate_radii_are_rejected() {
        assert!(matches!(
            circle_path(p(0.0, 0.0), 0.0),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            ellipse_path(p(0.0, 0.0), 1.0, -2.0),
            Err(Geom2dError::Invalid(_))
        ));
    }
}
