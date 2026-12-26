//! 三角与双曲函数（大模块 7 的第二块）。
//!
//! 角度制是家族默认（§2.1），但**这里的 `sin/cos/tan` 一律吃弧度**——
//! 三角函数的自变量是"角"，不是"方向"，跨软件没有歧义；界面上的角度换算走
//! `deg2rad` / `rad2deg`，相机与灯光参数（fov 等）才按角度制暴露。

use crate::array::Array;
use crate::ufunc::{map_binary, map_scalar, map_unary};

/// 正弦（弧度）。
pub fn sin(array: &Array) -> Array {
    map_unary(array, f64::sin)
}

/// 余弦（弧度）。
pub fn cos(array: &Array) -> Array {
    map_unary(array, f64::cos)
}

/// 正切（弧度）。
pub fn tan(array: &Array) -> Array {
    map_unary(array, f64::tan)
}

/// 反正弦，返回弧度。
pub fn asin(array: &Array) -> Array {
    map_unary(array, f64::asin)
}

/// 反余弦，返回弧度。
pub fn acos(array: &Array) -> Array {
    map_unary(array, f64::acos)
}

/// 反正切，返回弧度。
pub fn atan(array: &Array) -> Array {
    map_unary(array, f64::atan)
}

/// 四象限反正切 `atan2(y, x)`，返回弧度（`atan2` 的第一个参数是 y）。
pub fn atan2(y: &Array, x: &Array) -> crate::error::MathResult<Array> {
    map_binary(y, x, f64::atan2)
}

/// 双曲正弦。
pub fn sinh(array: &Array) -> Array {
    map_unary(array, f64::sinh)
}

/// 双曲余弦。
pub fn cosh(array: &Array) -> Array {
    map_unary(array, f64::cosh)
}

/// 双曲正切，S 曲线驱动常用。
pub fn tanh(array: &Array) -> Array {
    map_unary(array, f64::tanh)
}

/// 反双曲正弦。
pub fn asinh(array: &Array) -> Array {
    map_unary(array, f64::asinh)
}

/// 反双曲余弦。
pub fn acosh(array: &Array) -> Array {
    map_unary(array, f64::acosh)
}

/// 反双曲正切。
pub fn atanh(array: &Array) -> Array {
    map_unary(array, f64::atanh)
}

/// 角度 → 弧度。
pub fn deg2rad(array: &Array) -> Array {
    map_scalar(array, std::f64::consts::PI / 180.0, |v, k| v * k)
}

/// 弧度 → 角度。
pub fn rad2deg(array: &Array) -> Array {
    map_scalar(array, 180.0 / std::f64::consts::PI, |v, k| v * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trig_and_angle_conversion() {
        let deg = Array::vector(vec![0.0, 90.0, 180.0]);
        let rad = deg2rad(&deg);
        assert!(crate::error::approx_eq(
            rad.data()[1],
            std::f64::consts::FRAC_PI_2
        ));
        let s = sin(&rad);
        assert!(crate::error::approx_eq(s.data()[1], 1.0));
        let back = rad2deg(&rad);
        assert!(crate::error::approx_eq(back.data()[2], 180.0));
    }

    #[test]
    fn atan2_takes_y_then_x() {
        let y = Array::vector(vec![1.0]);
        let x = Array::vector(vec![0.0]);
        let a = atan2(&y, &x).unwrap();
        assert!(crate::error::approx_eq(
            a.data()[0],
            std::f64::consts::FRAC_PI_2
        ));
    }
}
