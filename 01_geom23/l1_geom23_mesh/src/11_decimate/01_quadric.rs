//! 二次误差（`网格.md` §4 `decimate`）：边塌缩减面的误差度量（Garland-Heckbert）。
//!
//! 口径：平面上一点 `p` 的误差是它到平面的距离平方 `(n·p + d)²`，展开成 4×4 对称阵
//! `Q = a aᵀ`（`a = [nₓ, n_y, n_z, d]`）；某点对一组平面的总误差是二次型之和的 `pᵀQp`。

use crate::error::{MeshError, Result};

/// 一个顶点的二次型：4×4 对称阵，存全阵便于相加。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quadric {
    /// 对称阵系数。
    pub m: [[f64; 4]; 4],
}

impl Quadric {
    /// 零二次型。
    #[must_use]
    pub fn zero() -> Self {
        Self::default()
    }

    /// 平面二次型：`(n·p + d)²` 展开成 4×4（`n` 需归一）。
    ///
    /// `n` 非有限或 `d` 非有限返回 [`MeshError::NotFinite`]；
    /// `n` 长度偏离 1（超过 1e-6）返回 [`MeshError::InvalidParam`]，不替调用方悄悄归一。
    pub fn from_plane(normal: [f64; 3], offset: f64) -> Result<Self> {
        if normal.iter().any(|v| !v.is_finite()) || !offset.is_finite() {
            return Err(MeshError::NotFinite {
                context: "quadric::from_plane",
            });
        }
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        if (length - 1.0).abs() > 1e-6 {
            return Err(MeshError::InvalidParam(
                "quadric::from_plane：normal 需单位长度（|n| = 1）",
            ));
        }
        let a = [normal[0], normal[1], normal[2], offset];
        let mut m = [[0.0; 4]; 4];
        for (row, row_value) in m.iter_mut().enumerate() {
            for (col, cell) in row_value.iter_mut().enumerate() {
                *cell = a[row] * a[col];
            }
        }
        Ok(Self { m })
    }

    /// 累加另一个二次型（同一顶点周围所有面的和）。
    pub fn add(&mut self, other: &Self) {
        for (row, other_row) in self.m.iter_mut().zip(other.m.iter()) {
            for (cell, other_cell) in row.iter_mut().zip(other_row.iter()) {
                *cell += *other_cell;
            }
        }
    }

    /// 某点上的误差取值 `pᵀQp`（`p = [x, y, z, 1]`）。
    ///
    /// 点的坐标非有限返回 [`MeshError::NotFinite`]。
    pub fn error(&self, point: [f64; 3]) -> Result<f64> {
        if point.iter().any(|v| !v.is_finite()) {
            return Err(MeshError::NotFinite {
                context: "quadric::error",
            });
        }
        let p = [point[0], point[1], point[2], 1.0];
        let mut total = 0.0;
        for (row, p_row) in p.iter().enumerate() {
            let mut inner = 0.0;
            for (col, p_col) in p.iter().enumerate() {
                inner += self.m[row][col] * p_col;
            }
            total += p_row * inner;
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_quadric_is_all_zeros_and_has_zero_error() {
        let quadric = Quadric::zero();
        assert_eq!(quadric.m[0][0], 0.0);
        assert_eq!(quadric.m[3][3], 0.0);
        assert_eq!(quadric.error([3.0, -2.0, 7.0]).unwrap(), 0.0);
    }

    #[test]
    fn plane_quadric_measures_squared_distance() {
        // 平面 y = 0：normal = [0,1,0]，offset = 0。
        let plane = Quadric::from_plane([0.0, 1.0, 0.0], 0.0).unwrap();
        assert!(plane.error([5.0, 0.0, -3.0]).unwrap().abs() < 1e-12);
        assert!((plane.error([5.0, 2.0, -3.0]).unwrap() - 4.0).abs() < 1e-12);

        // 平面 x + z = 2：normal = [1/√2, 0, 1/√2]，offset = -√2。
        let inv = std::f64::consts::FRAC_1_SQRT_2;
        let tilted = Quadric::from_plane([inv, 0.0, inv], -2.0 * inv).unwrap();
        assert!(tilted.error([1.0, 9.0, 1.0]).unwrap().abs() < 1e-12);
        // 点 (0,0,0) 到平面距离是 √2，平方 = 2。
        assert!((tilted.error([0.0, 0.0, 0.0]).unwrap() - 2.0).abs() < 1e-12);
    }

    #[test]
    fn add_sums_matrices_and_errors() {
        let x_plane = Quadric::from_plane([1.0, 0.0, 0.0], 0.0).unwrap();
        let y_plane = Quadric::from_plane([0.0, 1.0, 0.0], 0.0).unwrap();
        let mut sum = x_plane;
        sum.add(&y_plane);
        let point = [3.0, 4.0, 5.0];
        let expected = x_plane.error(point).unwrap() + y_plane.error(point).unwrap();
        assert!((sum.error(point).unwrap() - expected).abs() < 1e-12);
        assert!((sum.error(point).unwrap() - 25.0).abs() < 1e-12);
    }

    #[test]
    fn non_unit_normal_and_non_finite_inputs_are_reported() {
        assert!(matches!(
            Quadric::from_plane([0.0, 2.0, 0.0], 0.0),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            Quadric::from_plane([0.0, 1.0, 0.0], f64::NAN),
            Err(MeshError::NotFinite { .. })
        ));
        assert!(matches!(
            Quadric::zero().error([f64::INFINITY, 0.0, 0.0]),
            Err(MeshError::NotFinite { .. })
        ));
    }
}
