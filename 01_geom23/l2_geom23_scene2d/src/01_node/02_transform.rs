//! 仿射变换的拼接与点映射（`2d场景.md` §6）。
//!
//! ```text
//! 口径（与契约 §2.2 同一条）：
//! 1. 矩阵运算的唯一真值在契约 `space::AffineTransform`（`multiply` / `apply` / `inverse`），
//!    本文件只做转发，不重写乘法与求逆公式（曾经的占位实现已删）。
//! 2. 2D 一律 Y 向下；矩阵行主序、行向量左乘（p' = p · M），平移在 rows()[3][0..2]。
//!    世界变换 = 本节点 → 根的逐级左乘（子在前、父在后），即 p · M_本节点 · … · M_根
//!    （点先过自己的局部变换，再逐级过父变换；`multiply(子, 父)` 是「先子后父」）。
//! 3. 契约没有「按语义造矩阵」的构造糖，这里补 `translation` / `scaling` / `rotation` /
//!    `skewing` 四个，以及常用的绕点组合 `rotate_about` / `scale_about`（其余组合用 `multiply` 拼）。
//! 4. 只处理 z = 0 的平面点：p' 的 x/y 不含 z 项，符合 §6「层内二维」。
//! ```

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::space::AffineTransform;

/// 矩阵乘法：先 `a` 后 `b`（行向量口径 `p · a · b`）；转发契约 `AffineTransform::multiply`。
pub fn multiply(a: &AffineTransform, b: &AffineTransform) -> AffineTransform {
    a.multiply(b)
}

/// 平面点映射：`p' = (x, y, 0, 1) · M`；转发契约 `AffineTransform::apply`。
pub fn apply(transform: &AffineTransform, point: Point2D) -> Point2D {
    transform.apply(point)
}

/// 二维仿射求逆（`p = p' · M⁻¹`）；行列式接近 0 时返回 `None`。
///
/// 转发契约 `AffineTransform::inverse`（同一口径：只解左上 2×2 子块 + 平移两格），
/// 额外把「非有限分量」判掉，免得 product 侧再各判一次。
pub fn inverse(transform: &AffineTransform) -> Option<AffineTransform> {
    let rows = transform.rows();
    if !rows
        .iter()
        .all(|row| row.iter().all(|value| value.is_finite()))
    {
        return None;
    }
    transform.inverse()
}

/// 平移矩阵；转发 `geom23_math::affine2d::translation`（矩阵构造的唯一真值在数学库）。
pub fn translation(dx: f64, dy: f64) -> AffineTransform {
    geom23_math::affine2d::translation(dx, dy)
}

/// 旋转矩阵（弧度；2D 口径 Y 向下，正角在屏幕上视觉顺时针）。
///
/// 转发 `geom23_math::affine2d::rotation`，本层不留第二份三角展开。
pub fn rotation(radians: f64) -> AffineTransform {
    geom23_math::affine2d::rotation(radians)
}

/// 错切矩阵：`kx` 是水平错切斜率（`x' = x + kx·y`），`ky` 是垂直错切斜率
/// （`y' = y + ky·x`）；转发 `geom23_math::affine2d::skewing`。
pub fn skewing(kx: f64, ky: f64) -> AffineTransform {
    geom23_math::affine2d::skewing(kx, ky)
}

/// 绕点旋转矩阵（弧度）：`绕 center 旋转 = 平移到原点 → 旋转 → 平移回来`。
///
/// 组合顺序与数字口径和调用方手拼 `multiply(translation(-c), rotation, translation(c))` 完全一致。
pub fn rotate_about(center: Point2D, radians: f64) -> AffineTransform {
    multiply(
        &multiply(
            &translation(-center.x, -center.y),
            &rotation(radians),
        ),
        &translation(center.x, center.y),
    )
}

/// 绕点缩放矩阵：`p' = center + (p − center) · (sx, sy)`。
pub fn scale_about(center: Point2D, sx: f64, sy: f64) -> AffineTransform {
    multiply(
        &multiply(
            &translation(-center.x, -center.y),
            &scaling(sx, sy),
        ),
        &translation(center.x, center.y),
    )
}

/// 缩放矩阵；转发 `geom23_math::affine2d::scaling`。
pub fn scaling(sx: f64, sy: f64) -> AffineTransform {
    geom23_math::affine2d::scaling(sx, sy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn identity_keeps_point() {
        let moved = apply(&AffineTransform::IDENTITY, point(3.0, -4.0));
        assert_eq!(moved, point(3.0, -4.0));
    }

    #[test]
    fn multiply_applies_a_then_b() {
        // 先平移 (10,0) 再放大 ×2：p · T · S 的 x 应为 (x+10)*2，即 2x+20。
        let t = translation(10.0, 0.0);
        let s = scaling(2.0, 2.0);
        let ts = multiply(&t, &s);
        let moved = apply(&ts, point(1.0, 0.0));
        assert!((moved.x - 22.0).abs() < 1e-12, "x = {}", moved.x);
        assert!(moved.y.abs() < 1e-12);

        // 反过来先放大再平移：x = 2x+10 = 12，验证不满足交换律。
        let st = multiply(&s, &t);
        assert_eq!(apply(&st, point(1.0, 0.0)), point(12.0, 0.0));
    }

    #[test]
    fn identity_is_the_multiply_unit() {
        let m = multiply(&translation(2.0, 3.0), &AffineTransform::IDENTITY);
        assert_eq!(m.rows(), translation(2.0, 3.0).rows());
        let n = multiply(&AffineTransform::IDENTITY, &scaling(-1.0, 1.0));
        assert_eq!(n.rows(), scaling(-1.0, 1.0).rows());
    }

    #[test]
    fn y_down_scale_flips_visually() {
        // 2D 口径 Y 向下：缩放 y 为负即上下翻转，点 (0,5) → (0,-5)。
        let flip = scaling(1.0, -1.0);
        assert_eq!(apply(&flip, point(0.0, 5.0)), point(0.0, -5.0));
    }

    #[test]
    fn inverse_round_trips_a_point() {
        let m = multiply(&translation(10.0, -3.0), &scaling(2.0, 4.0));
        let inv = inverse(&m).expect("可逆");
        let target = point(3.0, 7.0);
        let moved = apply(&inv, apply(&m, target));
        assert!((moved.x - target.x).abs() < 1e-9, "x = {}", moved.x);
        assert!((moved.y - target.y).abs() < 1e-9, "y = {}", moved.y);
    }

    #[test]
    fn inverse_times_matrix_is_identity() {
        let m = multiply(&translation(1.5, 2.5), &scaling(3.0, -2.0));
        let product = multiply(&m, &inverse(&m).expect("可逆"));
        for (row, expected) in product
            .rows()
            .iter()
            .zip(AffineTransform::IDENTITY.rows().iter())
        {
            for (value, want) in row.iter().zip(expected.iter()) {
                assert!((value - want).abs() < 1e-9, "{value} vs {want}");
            }
        }
    }

    #[test]
    fn singular_matrix_has_no_inverse() {
        assert!(inverse(&scaling(0.0, 1.0)).is_none());
    }

    #[test]
    fn rotation_quarter_turn_is_clockwise_on_screen() {
        // Y 向下：正角视觉顺时针。(1,0) 转 90° → (0,1)。
        let turned = apply(&rotation(std::f64::consts::FRAC_PI_2), point(1.0, 0.0));
        assert!(turned.x.abs() < 1e-12, "x = {}", turned.x);
        assert!((turned.y - 1.0).abs() < 1e-12, "y = {}", turned.y);
        // 旋转矩阵反着转回去就是单位阵。
        let back = multiply(&rotation(0.7), &rotation(-0.7));
        for (row, want) in back.rows().iter().zip(AffineTransform::IDENTITY.rows()) {
            for (value, expect) in row.iter().zip(want) {
                assert!((value - expect).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn skewing_moves_one_axis_only() {
        assert_eq!(apply(&skewing(0.5, 0.0), point(0.0, 2.0)), point(1.0, 2.0));
        assert_eq!(apply(&skewing(0.0, 0.5), point(2.0, 0.0)), point(2.0, 1.0));
        assert_eq!(
            apply(&skewing(0.0, 0.0), point(3.0, 4.0)),
            point(3.0, 4.0),
            "零错切即单位阵"
        );
    }
}

/// 轴对齐矩形经仿射后的轴对齐外接盒：四角分别 [`apply`] 后取 `min` / `max`。
///
/// 用于把局部包围盒换算到世界 / 屏幕空间；旋转后包围盒会变大，这是外接盒的正常语义。
#[must_use]
pub fn transformed_bounds(rect: Rect2D, transform: &AffineTransform) -> Rect2D {
    let corners = [
        Point2D {
            x: rect.x,
            y: rect.y,
        },
        Point2D {
            x: rect.x + rect.width,
            y: rect.y,
        },
        Point2D {
            x: rect.x + rect.width,
            y: rect.y + rect.height,
        },
        Point2D {
            x: rect.x,
            y: rect.y + rect.height,
        },
    ];
    let mut min = Point2D {
        x: f64::INFINITY,
        y: f64::INFINITY,
    };
    let mut max = Point2D {
        x: f64::NEG_INFINITY,
        y: f64::NEG_INFINITY,
    };
    for corner in corners {
        let moved = apply(transform, corner);
        min.x = min.x.min(moved.x);
        min.y = min.y.min(moved.y);
        max.x = max.x.max(moved.x);
        max.y = max.y.max(moved.y);
    }
    Rect2D {
        x: min.x,
        y: min.y,
        width: max.x - min.x,
        height: max.y - min.y,
    }
}

/// 2D 仿射的统一缩放因子：`sqrt(|det 2×2|)`（均匀缩放精确，非均匀是近似；退化矩阵返回 0）。
///
/// 线宽换算到世界坐标、笔触与描边宽度缩放都用这一个出口，调用方不再自算行列式。
pub fn uniform_scale(transform: &AffineTransform) -> f64 {
    let m = transform.rows();
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    det.abs().sqrt()
}

#[cfg(test)]
mod about_tests {
    use super::*;

    #[test]
    fn rotate_and_scale_about_keep_center_fixed_and_match_manual_composition() {
        let center = Point2D { x: 3.0, y: 4.0 };
        let rotated = rotate_about(center, std::f64::consts::FRAC_PI_2);
        let fixed = apply(&rotated, center);
        assert!((fixed.x - center.x).abs() < 1e-9);
        assert!((fixed.y - center.y).abs() < 1e-9);
        let corner = Point2D { x: 4.0, y: 4.0 };
        let turned = apply(&rotated, corner);
        assert!((turned.x - 3.0).abs() < 1e-9 && (turned.y - 5.0).abs() < 1e-9);
        let scaled = scale_about(center, 2.0, 3.0);
        let scaled_corner = apply(&scaled, corner);
        assert!((scaled_corner.x - 5.0).abs() < 1e-9 && (scaled_corner.y - 4.0).abs() < 1e-9);
        let manual = multiply(
            &multiply(&translation(-center.x, -center.y), &scaling(2.0, 3.0)),
            &translation(center.x, center.y),
        );
        assert_eq!(scaled, manual);
    }
}

#[cfg(test)]
mod transformed_bounds_tests {
    use super::*;

    #[test]
    fn transformed_bounds_expands_after_rotation() {
        let rect = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 2.0,
            height: 1.0,
        };
        let moved = transformed_bounds(rect, &rotation(std::f64::consts::FRAC_PI_2));
        assert!((moved.width - 1.0).abs() < 1e-9);
        assert!((moved.height - 2.0).abs() < 1e-9);
        assert!((moved.x + 1.0).abs() < 1e-9 && moved.y.abs() < 1e-9);
    }
}

#[cfg(test)]
mod uniform_scale_tests {
    use super::*;

    #[test]
    fn uniform_scale_is_sqrt_abs_det() {
        assert!((uniform_scale(&scaling(3.0, 3.0)) - 3.0).abs() < 1e-12);
        // 非均匀缩放取几何平均（近似口径）。
        assert!((uniform_scale(&scaling(2.0, 8.0)) - 4.0).abs() < 1e-12);
        // 旋转不改变缩放。
        assert!((uniform_scale(&rotation(std::f64::consts::FRAC_PI_2)) - 1.0).abs() < 1e-12);
        // 退化矩阵返回 0。
        assert_eq!(uniform_scale(&scaling(0.0, 5.0)), 0.0);
    }
}
