//! 圆弧（`2D图形生成器.md` 二「圆弧」）。
//!
//! # 口径
//!
//! - 圆弧按**中心参数化**：中心 + 横纵半径 + 旋转角 + 起始角 + 扫过角（弧度，
//!   画布 Y 向下，正角为顺时针方向数的角度）。
//! - 弧 → 三次贝塞尔：每段不超过 90°，控制点长度取 `k = 4/3 · tan(Δ/4)`（与 SVG 弧
//!   转路径的经典口径一致），端点误差在千分之一量级，够绘制与裁剪。
//! - 端点参数化（SVG `A` 的 `rx ry rot large sweep x y`）要解椭圆方程，见
//!   [`crate::path`] 的 `A` 指令仍是 `Unsupported`：先由调用方给中心参数化。

use geom23_contracts::base::Point2D;

use crate::error::{Geom2dError, Result};
use crate::path::Path;
use crate::vec2;

/// 单段不超过 90°。
const MAX_STEP: f64 = std::f64::consts::FRAC_PI_2;

/// 一段三次贝塞尔（起点由路径自己带）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cubic {
    /// 第一控制点。
    pub c1: Point2D,
    /// 第二控制点。
    pub c2: Point2D,
    /// 终点。
    pub end: Point2D,
}

/// 椭圆弧（中心参数化）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    /// 中心。
    pub center: Point2D,
    /// 横向半径。
    pub rx: f64,
    /// 纵向半径。
    pub ry: f64,
    /// 椭圆旋转角（弧度）。
    pub rotation: f64,
    /// 起始角（弧度）。
    pub start: f64,
    /// 扫过角（弧度，正为顺时针方向）。
    pub sweep: f64,
}

impl Arc {
    /// 正圆的一段弧。
    pub fn circle(center: Point2D, radius: f64, start: f64, sweep: f64) -> Self {
        Self {
            center,
            rx: radius,
            ry: radius,
            rotation: 0.0,
            start,
            sweep,
        }
    }

    /// 弧上 `angle` 处（相对起始角的绝对角）的点。
    pub fn point_at(&self, angle: f64) -> Point2D {
        let local = Point2D {
            x: self.rx * angle.cos(),
            y: self.ry * angle.sin(),
        };
        vec2::add(self.center, rotate(local, self.rotation))
    }

    /// 起始点。
    pub fn start_point(&self) -> Point2D {
        self.point_at(self.start)
    }

    /// 终点。
    pub fn end_point(&self) -> Point2D {
        self.point_at(self.start + self.sweep)
    }

    /// 拆成若干不超过 90° 的三次贝塞尔段。
    pub fn cubics(&self) -> Result<Vec<Cubic>> {
        Ok(self.spans()?.into_iter().map(|(_, cubic)| cubic).collect())
    }

    /// 拆成若干「每段起点 + 该段三次贝塞尔」：给需要绝对端点段（契约 `Segment::Cubic`）的
    /// 调用方用，免得下游自己再算一遍每段起点。
    pub fn spans(&self) -> Result<Vec<(Point2D, Cubic)>> {
        if !self.rx.is_finite() || !self.ry.is_finite() || self.rx <= 0.0 || self.ry <= 0.0 {
            return Err(Geom2dError::Invalid("圆弧半径必须为正的有限数"));
        }
        if !self.sweep.is_finite() {
            return Err(Geom2dError::Invalid("圆弧扫过角必须有限"));
        }
        let count = (self.sweep.abs() / MAX_STEP).ceil().max(1.0) as usize;
        let step = self.sweep / count as f64;
        let mut spans = Vec::with_capacity(count);
        for index in 0..count {
            let a0 = self.start + step * index as f64;
            let a1 = a0 + step;
            let k = 4.0 / 3.0 * (step / 4.0).tan();
            let p0 = self.point_at(a0);
            let p3 = self.point_at(a1);
            // 参数导数：d/da (rx cos a, ry sin a) = (-rx sin a, ry cos a)，再按旋转角转。
            let d0 = rotate(
                Point2D {
                    x: -self.rx * a0.sin(),
                    y: self.ry * a0.cos(),
                },
                self.rotation,
            );
            let d1 = rotate(
                Point2D {
                    x: -self.rx * a1.sin(),
                    y: self.ry * a1.cos(),
                },
                self.rotation,
            );
            spans.push((
                p0,
                Cubic {
                    c1: vec2::add(p0, vec2::scale(d0, k)),
                    c2: vec2::sub(p3, vec2::scale(d1, k)),
                    end: p3,
                },
            ));
        }
        Ok(spans)
    }

    /// 把本弧接到路径上：先移到起点，再逐段落三次曲线。
    pub fn append_to(&self, path: &mut Path) -> Result<()> {
        let cubics = self.cubics()?;
        path.move_to(self.start_point());
        for cubic in cubics {
            let from = path.current_point().unwrap_or(self.start_point());
            path.cubic_to(cubic.c1, cubic.c2, cubic.end);
            debug_assert!(vec2::distance(from, cubic.end) > 0.0 || self.sweep == 0.0);
        }
        Ok(())
    }

    /// 单独成路径（不闭合）。
    pub fn to_path(&self) -> Result<Path> {
        let mut path = Path::new();
        self.append_to(&mut path)?;
        Ok(path)
    }
}

fn rotate(p: Point2D, angle: f64) -> Point2D {
    if angle == 0.0 {
        return p;
    }
    let (sin, cos) = angle.sin_cos();
    Point2D {
        x: p.x * cos - p.y * sin,
        y: p.x * sin + p.y * cos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI, TAU};

    fn p(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn quarter_arc_is_one_cubic_and_hits_the_axis_points() {
        let arc = Arc::circle(p(0.0, 0.0), 10.0, 0.0, FRAC_PI_2);
        let cubics = arc.cubics().expect("拆段");
        assert_eq!(cubics.len(), 1, "90° 正好一段");
        let start = arc.start_point();
        assert!((start.x - 10.0).abs() < 1e-12 && start.y.abs() < 1e-12);
        let end = arc.end_point();
        assert!(end.x.abs() < 1e-12 && (end.y - 10.0).abs() < 1e-12);
        // 控制点落在切线方向上（起点切线是 +Y）。
        assert!((cubics[0].c1.x - 10.0).abs() < 1e-12);
        assert!(cubics[0].c1.y > 0.0);
    }

    #[test]
    fn full_circle_splits_into_four_and_closes_geometrically() {
        let arc = Arc::circle(p(5.0, 5.0), 3.0, 0.0, TAU);
        assert_eq!(arc.cubics().expect("拆段").len(), 4);
        let end = arc.end_point();
        assert!((end.x - 8.0).abs() < 1e-9 && (end.y - 5.0).abs() < 1e-9);
    }

    #[test]
    fn bad_radius_and_path_append() {
        let bad = Arc {
            rx: 0.0,
            ..Arc::circle(p(0.0, 0.0), 1.0, 0.0, PI)
        };
        assert!(matches!(bad.cubics(), Err(Geom2dError::Invalid(_))));
        let path = Arc::circle(p(0.0, 0.0), 1.0, 0.0, PI)
            .to_path()
            .expect("路径");
        assert_eq!(path.subpaths.len(), 1);
        assert!(!path.subpaths[0].closed);
        assert_eq!(path.subpaths[0].segments.len(), 2);
    }
}
