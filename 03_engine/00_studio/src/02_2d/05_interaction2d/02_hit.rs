// 代码风格鸿蒙化
// USD 未涉及：二维图形命中测试与包围框（只认 2D 路径与指针坐标）。
//! 是什么：**图形命中与包围框**（迁自 V2 `02_engine/2d/hit.rs` + `Canvas::hitTest`）——
//!   路径由引擎 `04_backdrop::shape_path` 现算（与落图同一条几何内核），贝塞尔按固定段数离散：
//!   - 闭合路径（矩形 / 圆 / 多边形 / 星 / 圆角路径）按描边带或已填充内部判定；
//!   - 开放路径（直线）只按描边带判定；
//!   - 未填充闭合图形的内部留给 [`hit_interior`] 做第二优先级兜底。
//!
//! 动画：`ShapeEdit` 采样按**舞台帧号**求值，指针先经动画仿射逆变换回基准空间再命中；
//! 包围框取基准包围盒四角经动画仿射后的外接盒。
//!
//! 参数和返回：`hit_surface(shape, frame, pointer, tolerance)` / `hit_interior(shape, frame, pointer)` /
//!   `shape_bounds(shape, frame) -> Option<Rect2D>`。
//!
//! 用在：`06_studio` 二维运行时的点选（[`super::Selection`]）。

use geom23_contracts::base::Rect2D;
use geom23_contracts::space::AffineTransform;
use geom23_geom2d::path::Path;
use geom23_scene2d::hit;
use geom23_scene2d::transform::{multiply, rotate_about, transformed_bounds, translation};

use crate::backdrop::shape_path;
use crate::shape::Shape;
use crate::style::Vec2;

/// 图形的动画仿射（舞台帧号求值，口径与 `04_backdrop::set_frame` 一致）：
/// 绕基准中心旋转 `θ`（度）再纵向平移 `dy`。
#[must_use]
pub fn animation_affine(shape: &Shape, frame: f64) -> AffineTransform {
    let rotate = shape
        .edit
        .rotate
        .as_ref()
        .filter(|samples| !samples.times.is_empty())
        .map_or(0.0, |samples| {
            geom23_anim::curve::sample_linear(&samples.times, &samples.values, frame)
        })
        .to_radians();
    let dy = shape
        .edit
        .translate_y
        .as_ref()
        .filter(|samples| !samples.times.is_empty())
        .map_or(0.0, |samples| {
            geom23_anim::curve::sample_linear(&samples.times, &samples.values, frame)
        });
    let base = shape.transform.unwrap_or(AffineTransform::IDENTITY);
    let spin = if rotate == 0.0 && dy == 0.0 {
        AffineTransform::IDENTITY
    } else {
        let center = shape.geometry.center();
        let spin = rotate_about(center.to_point(), rotate);
        multiply(&spin, &translation(0.0, dy))
    };
    // 与 `04_backdrop::set_frame` 同口径：先动画、后图形自带仿射。
    multiply(&spin, &base)
}

/// 图形的最外包围框（世界坐标，按 `frame` 帧的动画几何）：路径包围盒外扩
/// 「描边半幅 × 斜接上限 + 框线半幅」；旋转动画取四角外接盒。
#[must_use]
pub fn shape_bounds(shape: &Shape, frame: f64) -> Option<Rect2D> {
    let path = shape_path(&shape.geometry).ok()?;
    let raw = path.bounds()?;
    let pad = shape.stroke.width * 0.5 * f64::from(shape.stroke.miter_limit.max(1.0))
        + super::style::BOX_WIDTH;
    let base = Rect2D {
        x: raw.x - pad,
        y: raw.y - pad,
        width: raw.width + pad * 2.0,
        height: raw.height + pad * 2.0,
    };
    let affine = animation_affine(shape, frame);
    if affine == AffineTransform::IDENTITY {
        return Some(base);
    }
    Some(transformed_bounds(base, &affine))
}

/// 指针是否命中这张图形「看得见的表面」（描边带 ∪ 已填充内部）；`tolerance` 为世界单位余量。
///
/// 几何判定归 `geom23_scene2d::hit::hit_surface`（绕数 / 点到线段 / 曲线展平全在 SDK），
/// 本函数只做「按帧动画仿射逆变换 + 取图形路径 + 折算描边半宽」。
#[must_use]
pub fn hit_surface(shape: &Shape, frame: f64, pointer: Vec2, tolerance: f64) -> bool {
    let local = to_local(shape, frame, pointer);
    let reach = shape.stroke.width * 0.5 + tolerance.max(0.0);
    let Some(descs) = shape_descs(shape) else {
        return false;
    };
    descs
        .iter()
        .any(|desc| hit::hit_surface(desc, local, reach, shape.fill.is_some()))
}

/// 指针是否在这张图形的任一闭合子路径内部（不看是否填充，也不看描边宽度）。
#[must_use]
pub fn hit_interior(shape: &Shape, frame: f64, pointer: Vec2) -> bool {
    let local = to_local(shape, frame, pointer);
    let Some(descs) = shape_descs(shape) else {
        return false;
    };
    descs.iter().any(|desc| hit::hit_interior(desc, local))
}

/// 世界指针 → 图形基准空间（撤销动画仿射）。
fn to_local(shape: &Shape, frame: f64, pointer: Vec2) -> geom23_contracts::base::Point2D {
    let affine = animation_affine(shape, frame);
    if affine == AffineTransform::IDENTITY {
        return pointer.to_point();
    }
    let Some(inverse) = affine.inverse() else {
        return pointer.to_point();
    };
    inverse.apply(pointer.to_point())
}

/// 图形几何 → 每个子路径一条契约 `PathDesc`（与落图同一条 `shape_path` 内核）。
fn shape_descs(shape: &Shape) -> Option<Vec<geom23_contracts::curve::PathDesc>> {
    let path: Path = shape_path(&shape.geometry).ok()?;
    path.to_descs(None).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Shapes;
    use crate::style::{Paint, Stroke};

    #[test]
    fn filled_rect_hits_inside_and_stroke_hits_edge() {
        let rect = Shapes
            .rect(0.0, 0.0, 100.0, 60.0, 0.0, Stroke::new(4.0), Paint::WHITE)
            .filled(Paint::WHITE, crate::style::FillRule::NonZero);
        assert!(
            hit_surface(&rect, 0.0, Vec2::new(50.0, 30.0), 2.0),
            "填充内部命中"
        );
        assert!(
            hit_surface(&rect, 0.0, Vec2::new(0.0, 30.0), 2.0),
            "描边命中"
        );
        assert!(!hit_surface(&rect, 0.0, Vec2::new(150.0, 30.0), 2.0));
        let bounds = shape_bounds(&rect, 0.0).expect("有包围框");
        assert!(bounds.x < 0.0 && bounds.y < 0.0);
    }

    #[test]
    fn unfilled_circle_interior_falls_to_second_priority() {
        let circle = Shapes.circle(Vec2::new(0.0, 0.0), 40.0, Stroke::new(4.0), Paint::WHITE);
        assert!(!hit_surface(&circle, 0.0, Vec2::new(0.0, 0.0), 2.0));
        assert!(hit_interior(&circle, 0.0, Vec2::new(0.0, 0.0)));
    }

    #[test]
    fn rotated_animation_affine_maps_hit_back() {
        let mut star = Shapes.star(Vec2::new(0.0, 0.0), 70.0, Stroke::new(4.0), Paint::WHITE);
        star.edit.rotate_samples(&[0.0, 24.0], &[0.0, 90.0]);
        // 90° 时星形顶点转 90°，指针在 (70, 0) 处命中（基准空间是 (0, 70) 附近的外尖，内半径也命中）
        assert!(hit_surface(&star, 24.0, Vec2::new(70.0, 0.0), 2.0));
        let animated = shape_bounds(&star, 24.0).expect("有包围框");
        assert!(animated.x.is_finite() && animated.width > 0.0 && animated.height > 0.0);
        assert!(70.0 >= animated.x && 70.0 <= animated.x + animated.width);
    }
}
