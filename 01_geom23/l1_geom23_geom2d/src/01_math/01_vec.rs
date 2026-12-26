//! 二维点运算（契约 `base::Point2D` 只有字段，不带运算符）。
//!
//! **全部转发 `geom23_math::vec2`**（SDK 的 17 个二维算子），本库不留第二份公式
//! （协作看板裁定 ③：product 完全依赖 SDK，不复制公共设施）。两处口径差异在函数体里消化：
//!
//! 1. `geom23_math::vec2` 的角度入参按 `00_契约.md` §2.1 用**角度制**，本库的画图 API 一路用
//!    **弧度**（`0..=2π`），所以 `rotate_about` / `polar` 在调用点做 `to_degrees()`，
//!    对外签名保持不变（仍是弧度）；
//! 2. `mul` 在 SDK 里是逐分量乘（同名同义），直接转发。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_math::vec2 as sdk;

/// 加法。
pub fn add(a: Point2D, b: Point2D) -> Point2D {
    sdk::add(a, b)
}

/// 减法（`a - b`）。
pub fn sub(a: Point2D, b: Point2D) -> Point2D {
    sdk::sub(a, b)
}

/// 数乘。
pub fn scale(p: Point2D, k: f64) -> Point2D {
    sdk::scale(p, k)
}

/// 分量乘。
pub fn mul(p: Point2D, k: Point2D) -> Point2D {
    sdk::mul(p, k)
}

/// 线性插值：`t = 0` 得 `a`，`t = 1` 得 `b`。
pub fn lerp(a: Point2D, b: Point2D, t: f64) -> Point2D {
    sdk::lerp(a, b, t)
}

/// 中点。
pub fn mid(a: Point2D, b: Point2D) -> Point2D {
    sdk::mid(a, b)
}

/// 点积。
pub fn dot(a: Point2D, b: Point2D) -> f64 {
    sdk::dot(a, b)
}

/// 叉积（z 分量）；符号给出转向。
pub fn cross(a: Point2D, b: Point2D) -> f64 {
    sdk::cross(a, b)
}

/// 长度。
pub fn length(p: Point2D) -> f64 {
    sdk::length(p)
}

/// 距离。
pub fn distance(a: Point2D, b: Point2D) -> f64 {
    sdk::distance(a, b)
}

/// 单位化；零向量返回 `None`（不编造方向）。
pub fn normalize(p: Point2D) -> Option<Point2D> {
    sdk::normalize(p)
}

/// 逆时针旋转 90°。
pub fn perp(p: Point2D) -> Point2D {
    sdk::perp(p)
}

/// 绕 `center` 旋转 `angle`（**弧度**，Y 向下时正角为顺时针）。
pub fn rotate_about(p: Point2D, center: Point2D, angle: f64) -> Point2D {
    sdk::rotate_about(p, center, angle.to_degrees())
}

/// 极坐标取点：`angle` **弧度**、`radius` 沿该方向。
pub fn polar(center: Point2D, radius: f64, angle: f64) -> Point2D {
    sdk::polar(center, radius, angle.to_degrees())
}

/// 由两点做轴对齐盒（宽高非负）。
pub fn rect_of(a: Point2D, b: Point2D) -> Rect2D {
    sdk::rect_of(a, b)
}

/// 点是否有限（NaN / 无穷都不收）。
pub fn is_finite(p: Point2D) -> bool {
    sdk::is_finite(p)
}

/// 矩形并：转发 `geom23_math::vec2::union_rect`（矩形集合运算唯一真值，调用方不再手写 min/max）。
pub fn union_rect(accumulated: Option<Rect2D>, rect: Rect2D) -> Rect2D {
    sdk::union_rect(accumulated, rect)
}

/// 矩形交：转发 `geom23_math::vec2::intersect_rect`；不相交返回 `None`。
pub fn intersect_rect(lhs: Rect2D, rhs: Rect2D) -> Option<Rect2D> {
    sdk::intersect_rect(lhs, rhs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn arithmetic_and_lengths() {
        let sum = add(p(1.0, 2.0), p(3.0, 5.0));
        assert!((sum.x - 4.0).abs() < 1e-12 && (sum.y - 7.0).abs() < 1e-12);
        assert!((distance(p(0.0, 0.0), p(3.0, 4.0)) - 5.0).abs() < 1e-12);
        assert!((cross(p(1.0, 0.0), p(0.0, 1.0)) - 1.0).abs() < 1e-12);
        assert!((dot(p(1.0, 2.0), p(3.0, 4.0)) - 11.0).abs() < 1e-12);
        let product = mul(p(2.0, 3.0), p(4.0, 5.0));
        assert!((product.x - 8.0).abs() < 1e-12 && (product.y - 15.0).abs() < 1e-12);
    }

    #[test]
    fn normalize_rejects_zero_and_lerp_hits_ends() {
        assert!(normalize(p(0.0, 0.0)).is_none());
        let unit = normalize(p(0.0, 2.0)).expect("单位化");
        assert!((unit.y - 1.0).abs() < 1e-12);
        let a = p(0.0, 0.0);
        let b = p(10.0, 20.0);
        assert!((lerp(a, b, 1.0).y - 20.0).abs() < 1e-12);
        assert!((mid(a, b).x - 5.0).abs() < 1e-12);
    }

    #[test]
    fn rotation_and_polar_agree_and_keep_radians_at_the_door() {
        let c = p(0.0, 0.0);
        // Y 向下时 +90°（弧度入参）把 +X 轴转到 +Y。
        let rotated = rotate_about(p(1.0, 0.0), c, std::f64::consts::FRAC_PI_2);
        assert!(rotated.x.abs() < 1e-12 && (rotated.y - 1.0).abs() < 1e-12);
        let polar_point = polar(c, 1.0, 0.0);
        assert!((polar_point.x - 1.0).abs() < 1e-12 && polar_point.y.abs() < 1e-12);
        // 弧度口径钉住：π（半圈）把 (1,0) 送到 (−1,0)，不是 3.14° 那种小角。
        let half = polar(c, 1.0, std::f64::consts::PI);
        assert!((half.x + 1.0).abs() < 1e-12 && half.y.abs() < 1e-12);
        let rect = rect_of(p(5.0, 5.0), p(1.0, 2.0));
        assert!((rect.width - 4.0).abs() < 1e-12 && (rect.height - 3.0).abs() < 1e-12);
        assert!(is_finite(p(1.0, 1.0)) && !is_finite(p(f64::NAN, 0.0)));
    }
}
