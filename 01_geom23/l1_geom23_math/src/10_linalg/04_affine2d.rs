//! 二维仿射矩阵的**构造糖**（`2d场景.md` §6、`svg.md` §6.1）。
//!
//! # 口径
//!
//! - 类型是契约的 `space::AffineTransform`（行主序、行向量左乘 `p' = p · M`，
//!   平移在 `rows[3][0..2]`）；乘法、点映射、求逆已经在契约里（`multiply` / `apply` /
//!   `inverse`），本模块**不重写**它们。
//! - 这里只补契约没有的「按语义造矩阵」四个构造：`translation` / `scaling` / `rotation` /
//!   `skewing`。2D 一律 Y 向下，正角在屏幕上视觉顺时针。
//! - 旋转角用**弧度**（格式侧的角度制在这里之前换算完，例如 SVG 的 `rotate(45)`）。
//! - 带旋转中心的组合不在这里造：调用方用 `translation(–c) → rotation(θ) → translation(c)`
//!   三步 `multiply` 拼出来，免得再出一个只有一种叫法的 `rotate_about`。

use geom23_contracts::space::AffineTransform;

/// 平移矩阵。
pub fn translation(dx: f64, dy: f64) -> AffineTransform {
    let mut rows = [[0.0_f64; 4]; 4];
    rows[0][0] = 1.0;
    rows[1][1] = 1.0;
    rows[2][2] = 1.0;
    rows[3][3] = 1.0;
    rows[3][0] = dx;
    rows[3][1] = dy;
    AffineTransform::from_rows(rows)
}

/// 缩放矩阵（`z` 不缩放，2D 层内恒 1）。
pub fn scaling(sx: f64, sy: f64) -> AffineTransform {
    let mut rows = [[0.0_f64; 4]; 4];
    rows[0][0] = sx;
    rows[1][1] = sy;
    rows[2][2] = 1.0;
    rows[3][3] = 1.0;
    AffineTransform::from_rows(rows)
}

/// 旋转矩阵（弧度；Y 向下，正角视觉顺时针）。
///
/// 行向量口径 `p · M`：`x' = x·cosθ + y·sinθ`、`y' = -x·sinθ + y·cosθ`。
pub fn rotation(radians: f64) -> AffineTransform {
    let (sin, cos) = radians.sin_cos();
    let mut rows = [[0.0_f64; 4]; 4];
    rows[0][0] = cos;
    rows[0][1] = sin;
    rows[1][0] = -sin;
    rows[1][1] = cos;
    rows[2][2] = 1.0;
    rows[3][3] = 1.0;
    AffineTransform::from_rows(rows)
}

/// 错切矩阵：`kx` 水平斜率（`x' = x + kx·y`）、`ky` 垂直斜率（`y' = y + ky·x`）。
///
/// SVG 的 `skewX(a) / skewY(a)` 是「角度制斜率」，换算成 `tan a` 后调这里。
pub fn skewing(kx: f64, ky: f64) -> AffineTransform {
    let mut rows = [[0.0_f64; 4]; 4];
    rows[0][0] = 1.0;
    rows[0][1] = ky;
    rows[1][0] = kx;
    rows[1][1] = 1.0;
    rows[2][2] = 1.0;
    rows[3][3] = 1.0;
    AffineTransform::from_rows(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;

    fn point(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn translation_moves_only_the_wanted_axes() {
        let moved = translation(3.0, -2.0).apply(point(1.0, 1.0));
        assert_eq!(moved, point(4.0, -1.0));
        assert_eq!(
            translation(0.0, 0.0).rows(),
            AffineTransform::IDENTITY.rows()
        );
    }

    #[test]
    fn scaling_multiplies_each_axis() {
        assert_eq!(scaling(2.0, 3.0).apply(point(2.0, 2.0)), point(4.0, 6.0));
        // Y 取负即上下翻转（Y 向下口径）。
        assert_eq!(scaling(1.0, -1.0).apply(point(0.0, 5.0)), point(0.0, -5.0));
    }

    #[test]
    fn rotation_quarter_turn_is_clockwise_on_screen() {
        let turned = rotation(std::f64::consts::FRAC_PI_2).apply(point(1.0, 0.0));
        assert!(turned.x.abs() < 1e-12, "x = {}", turned.x);
        assert!((turned.y - 1.0).abs() < 1e-12, "y = {}", turned.y);
        // 正反旋转互为逆。
        let back = rotation(0.7).multiply(&rotation(-0.7));
        for (row, want) in back.rows().iter().zip(AffineTransform::IDENTITY.rows()) {
            for (value, expect) in row.iter().zip(want) {
                assert!((value - expect).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn skewing_moves_one_axis_only() {
        assert_eq!(skewing(0.5, 0.0).apply(point(0.0, 2.0)), point(1.0, 2.0));
        assert_eq!(skewing(0.0, 0.5).apply(point(2.0, 0.0)), point(2.0, 1.0));
        assert_eq!(skewing(0.0, 0.0).apply(point(3.0, 4.0)), point(3.0, 4.0));
    }

    #[test]
    fn composition_follows_row_vector_order() {
        // 先平移 (10,0) 再放大 ×2：(1,0) → (11,0) → (22,0)。
        let combined = translation(10.0, 0.0).multiply(&scaling(2.0, 2.0));
        assert!((combined.apply(point(1.0, 0.0)).x - 22.0).abs() < 1e-12);
    }
}
