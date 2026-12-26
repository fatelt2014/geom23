//! 二维点 / 向量算子（大模块 10 的第二块）。
//!
//! `10_linalg/01_mat.rs` 收的是 3D 向量算子，2D 一直缺一块，导致 product 侧
//! （`03_engine/01_generation/2d`）自己留了一份 `Point2D` 加减——那是 SDK 缺件，
//! 不是 product 该干的活。这里补齐后，product 只调用、不再留本地版。
//!
//! 口径与 `mat` 一致：**点与向量共用 [`Point2D`]**（契约 `base` 只有这一个二维点位类型，
//! 不为「向量」再造一个），运算符一律自由函数、不进类型（§2.2）；角度制入参按 §2.1 用角度。
//!
//! 与 3D 的对应关系：
//!
//! | 这里 | 3D 那边 |
//! |---|---|
//! | [`add`] / [`sub`] | 无（3D 直接用 `Point3D` 字段或 `transform`） |
//! | [`dot`] / [`cross`] | `mat::dot` / `mat::cross`（`cross` 在 2D 返回标量） |
//! | [`normalize`] | `mat::normalize` |
//! | [`distance`] | `mat::distance` |

use geom23_contracts::base::{Point2D, Rect2D};

/// 角度 → 弧度（与 `mat::DEG_TO_RAD` 同一个常量口径，§2.1）。
const DEG_TO_RAD: f64 = std::f64::consts::PI / 180.0;

/// 加法。
pub fn add(lhs: Point2D, rhs: Point2D) -> Point2D {
    Point2D {
        x: lhs.x + rhs.x,
        y: lhs.y + rhs.y,
    }
}

/// 减法 `lhs - rhs`。
pub fn sub(lhs: Point2D, rhs: Point2D) -> Point2D {
    Point2D {
        x: lhs.x - rhs.x,
        y: lhs.y - rhs.y,
    }
}

/// 数乘。
pub fn scale(point: Point2D, factor: f64) -> Point2D {
    Point2D {
        x: point.x * factor,
        y: point.y * factor,
    }
}

/// 分量乘（逐分量相乘，不是点积）。
pub fn mul(lhs: Point2D, rhs: Point2D) -> Point2D {
    Point2D {
        x: lhs.x * rhs.x,
        y: lhs.y * rhs.y,
    }
}

/// 线性插值；`t = 0` 取 `lhs`，`t = 1` 取 `rhs`。
pub fn lerp(lhs: Point2D, rhs: Point2D, t: f64) -> Point2D {
    Point2D {
        x: lhs.x + (rhs.x - lhs.x) * t,
        y: lhs.y + (rhs.y - lhs.y) * t,
    }
}

/// 中点。
pub fn mid(lhs: Point2D, rhs: Point2D) -> Point2D {
    lerp(lhs, rhs, 0.5)
}

/// 点积。
pub fn dot(lhs: Point2D, rhs: Point2D) -> f64 {
    lhs.x * rhs.x + lhs.y * rhs.y
}

/// 二维叉积的标量值 `a.x * b.y - a.y * b.x`（正负即左右）。
pub fn cross(lhs: Point2D, rhs: Point2D) -> f64 {
    lhs.x * rhs.y - lhs.y * rhs.x
}

/// 模长（hypot，避免大/小分量平方时溢出或下溢）。
pub fn length(point: Point2D) -> f64 {
    point.x.hypot(point.y)
}

/// 两点距离。
pub fn distance(lhs: Point2D, rhs: Point2D) -> f64 {
    length(sub(lhs, rhs))
}

/// 单位化；零向量返回 `None`（不返回 `NaN` 冒充单位向量）。
pub fn normalize(point: Point2D) -> Option<Point2D> {
    let len = length(point);
    if len == 0.0 || !len.is_finite() {
        return None;
    }
    Some(scale(point, 1.0 / len))
}

/// 左法向：逆时针转 90°（`(x, y) → (-y, x)`）。
pub fn perp(point: Point2D) -> Point2D {
    Point2D {
        x: -point.y,
        y: point.x,
    }
}

/// 绕原点旋转，`degrees` 为角度制，逆时针为正。
pub fn rotate(point: Point2D, degrees: f64) -> Point2D {
    let (sin, cos) = (degrees * DEG_TO_RAD).sin_cos();
    Point2D {
        x: point.x * cos - point.y * sin,
        y: point.x * sin + point.y * cos,
    }
}

/// 绕 `center` 旋转，角度制，逆时针为正。
pub fn rotate_about(point: Point2D, center: Point2D, degrees: f64) -> Point2D {
    add(center, rotate(sub(point, center), degrees))
}

/// 极坐标取点：`center` 为极点，`radius` 沿 +X，`degrees` 逆时针。
pub fn polar(center: Point2D, radius: f64, degrees: f64) -> Point2D {
    add(center, rotate(Point2D { x: radius, y: 0.0 }, degrees))
}

/// 由两个对角点造矩形；四边自动取正（与 `Rect2D` 的「宽高为非负」口径一致）。
pub fn rect_of(lhs: Point2D, rhs: Point2D) -> Rect2D {
    Rect2D {
        x: lhs.x.min(rhs.x),
        y: lhs.y.min(rhs.y),
        width: (rhs.x - lhs.x).abs(),
        height: (rhs.y - lhs.y).abs(),
    }
}

/// 两个分量是否都有限（`NaN` / `±inf` 返回 `false`）。
pub fn is_finite(point: Point2D) -> bool {
    point.x.is_finite() && point.y.is_finite()
}

/// 矩形并集：把 `rect` 并进 `accumulated`（`None` 表示还没有，直接给 `rect`）。
///
/// 这是「路径包围盒逐段累加」的公共算子，`geom23_scene2d::extent::union` 与
/// 2D 几何内核都转发它，避免同一条 min/max 在三层各写一遍。
pub fn union_rect(accumulated: Option<Rect2D>, rect: Rect2D) -> Rect2D {
    match accumulated {
        None => rect,
        Some(acc) => {
            let x = acc.x.min(rect.x);
            let y = acc.y.min(rect.y);
            let right = (acc.x + acc.width).max(rect.x + rect.width);
            let bottom = (acc.y + acc.height).max(rect.y + rect.height);
            Rect2D {
                x,
                y,
                width: right - x,
                height: bottom - y,
            }
        }
    }
}

/// 矩形交集；两者不相交（含只贴一条边）返回 `None`。
pub fn intersect_rect(lhs: Rect2D, rhs: Rect2D) -> Option<Rect2D> {
    let x = lhs.x.max(rhs.x);
    let y = lhs.y.max(rhs.y);
    let right = (lhs.x + lhs.width).min(rhs.x + rhs.width);
    let bottom = (lhs.y + lhs.height).min(rhs.y + rhs.height);
    if right <= x || bottom <= y {
        return None;
    }
    Some(Rect2D {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn rect_union_and_intersect_follow_min_max() {
        let a = rect_of(p(0.0, 0.0), p(10.0, 10.0));
        let b = rect_of(p(5.0, -5.0), p(20.0, 5.0));
        let joined = union_rect(Some(a), b);
        assert_eq!((joined.x, joined.y), (0.0, -5.0));
        assert_eq!((joined.width, joined.height), (20.0, 15.0));
        assert_eq!(union_rect(None, b), b);
        let shared = intersect_rect(a, b).expect("相交");
        assert_eq!((shared.x, shared.y), (5.0, 0.0));
        assert_eq!((shared.width, shared.height), (5.0, 5.0));
        // 只贴边不算相交。
        let touching = rect_of(p(10.0, 0.0), p(20.0, 10.0));
        assert!(intersect_rect(a, touching).is_none());
    }

    #[test]
    fn add_sub_are_inverse() {
        let a = p(1.0, 2.0);
        let b = p(-3.0, 0.5);
        assert_eq!(sub(add(a, b), b), a);
    }

    #[test]
    fn dot_and_cross_follow_the_2d_formulas() {
        let a = p(1.0, 0.0);
        let b = p(0.0, 1.0);
        assert_eq!(dot(a, b), 0.0);
        // +X 叉 +Y 为正，说明 b 在 a 的左边。
        assert_eq!(cross(a, b), 1.0);
        assert_eq!(cross(b, a), -1.0);
    }

    #[test]
    fn normalize_rejects_the_zero_vector() {
        assert_eq!(normalize(p(0.0, 0.0)), None);
        let unit = normalize(p(3.0, 4.0)).expect("非零向量应能单位化");
        assert!((length(unit) - 1.0).abs() < 1e-12);
        assert!((unit.x - 0.6).abs() < 1e-12);
    }

    #[test]
    fn rotate_about_keeps_the_center_fixed() {
        let center = p(10.0, -2.0);
        assert_eq!(rotate_about(center, center, 37.0), center);
        // 绕中心转 90°：(11, -2) 应落到 (10, -1)。
        let moved = rotate_about(p(11.0, -2.0), center, 90.0);
        assert!((moved.x - 10.0).abs() < 1e-12);
        assert!((moved.y + 1.0).abs() < 1e-12);
    }

    #[test]
    fn rect_of_puts_the_corner_first() {
        let rect = rect_of(p(5.0, 7.0), p(1.0, 2.0));
        assert_eq!(rect.x, 1.0);
        assert_eq!(rect.y, 2.0);
        assert_eq!(rect.width, 4.0);
        assert_eq!(rect.height, 5.0);
    }

    #[test]
    fn is_finite_flags_nan_per_component() {
        assert!(is_finite(p(0.0, -1.0)));
        assert!(!is_finite(p(f64::NAN, 0.0)));
        assert!(!is_finite(p(0.0, f64::INFINITY)));
    }
}
