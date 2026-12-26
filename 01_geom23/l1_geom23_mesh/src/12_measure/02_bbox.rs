//! 包围盒（`网格.md` §4 `measure`）。
//!
//! 唯一口径是契约层的 [`BBox3D`]；求值直接复用 [`geom23_math::bbox`]，本 crate 不另写一份。

use geom23_contracts::base::{BBox3D, Point3D};
use geom23_math::bbox;

use crate::mesh::Mesh;

/// 顶点包围盒；空网格返回 `None`。
#[must_use]
pub fn bounds(mesh: &Mesh) -> Option<BBox3D> {
    let points: Vec<Point3D> = mesh
        .points
        .iter()
        .map(|point| Point3D {
            x: point[0],
            y: point[1],
            z: point[2],
        })
        .collect();
    bbox::from_points(&points)
}

/// 包围盒对角线长度（空网格为 `None`），可作雕刻格子尺寸的缺省值。
#[must_use]
pub fn diagonal(mesh: &Mesh) -> Option<f64> {
    let bounds = bounds(mesh)?;
    let extent = bbox::extent(&bounds);
    Some((extent.x * extent.x + extent.y * extent.y + extent.z * extent.z).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_mesh_has_no_bounds() {
        assert!(bounds(&Mesh::new()).is_none());
        assert!(diagonal(&Mesh::new()).is_none());
    }

    #[test]
    fn bounds_match_the_points() {
        let mesh = Mesh {
            points: vec![[-1.0, 0.0, 2.0], [3.0, -2.0, 0.0], [0.0, 1.0, 0.0]],
            ..Mesh::new()
        };
        let bounds = bounds(&mesh).unwrap();
        assert_eq!(
            bounds.min,
            Point3D {
                x: -1.0,
                y: -2.0,
                z: 0.0
            }
        );
        assert_eq!(
            bounds.max,
            Point3D {
                x: 3.0,
                y: 1.0,
                z: 2.0
            }
        );
        let expected = (4.0f64 * 4.0 + 3.0 * 3.0 + 2.0 * 2.0).sqrt();
        assert!((diagonal(&mesh).unwrap() - expected).abs() < 1e-12);
    }
}
