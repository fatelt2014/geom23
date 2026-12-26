//! 面积与体积（`网格.md` §4 `measure`）。
//!
//! 面积按面内三角扇累加，对凸面精确、对凹面是多边形面积的正确分解（扇形分解对简单多边形
//! 无重叠）；体积需要闭合网格，未闭合时返回 `Unsupported` 而不是给个错数。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::vec3::{cross_len, sub};

/// 单个面的面积（面内三角扇累加）。
pub fn face_area(mesh: &Mesh, face: u32) -> Result<f64> {
    let corners = mesh.face(face)?;
    if corners.len() < 3 {
        return Err(MeshError::DegenerateFace { face });
    }
    let anchor = mesh.point(corners[0])?;
    let mut area = 0.0;
    for pair in corners[1..].windows(2) {
        let b = mesh.point(pair[0])?;
        let c = mesh.point(pair[1])?;
        area += 0.5 * cross_len(sub(b, anchor), sub(c, anchor));
    }
    Ok(area)
}

/// 整份网格的表面积。
pub fn surface_area(mesh: &Mesh) -> Result<f64> {
    let mut total = 0.0;
    for face in 0..mesh.face_count() as u32 {
        total += face_area(mesh, face)?;
    }
    Ok(total)
}

/// 闭合网格的体积（散度定理）；未闭合或非流形时返回 `Unsupported`。
///
/// 口径：先建半边结构做流形体检（[`crate::manifold::check`]），要求闭合且流形；
/// 再按面内三角扇累加带符号体积 `Σ (a × b) · c / 6`，取绝对值（绕序朝内也给出正体积，
/// 朝向对不对是 `flip::recalc_outward` 的事）。空网格体积为 0。
pub fn volume(mesh: &Mesh) -> Result<f64> {
    let hmesh = crate::topology::HalfedgeMesh::build(mesh)?;
    let report = crate::manifold::check(&hmesh)?;
    if !report.is_solid() {
        return Err(MeshError::Unsupported(
            "measure::volume：需要闭合流形网格（存在边界边或非流形）",
        ));
    }
    let mut total = 0.0;
    for face in 0..mesh.face_count() as u32 {
        let corners = mesh.face(face)?;
        if corners.len() < 3 {
            return Err(MeshError::DegenerateFace { face });
        }
        let a = mesh.point(corners[0])?;
        for slot in 1..corners.len() - 1 {
            let b = mesh.point(corners[slot])?;
            let c = mesh.point(corners[slot + 1])?;
            total += (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
        }
    }
    Ok(total.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 边长 1 的正方形。
    fn quad() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        }
    }

    #[test]
    fn unit_quad_has_area_one() {
        let mesh = quad();
        assert!((face_area(&mesh, 0).unwrap() - 1.0).abs() < 1e-12);
        assert!((surface_area(&mesh).unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn two_triangles_sum_to_two() {
        let mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 0.0, 2.0],
                [0.0, 0.0, 2.0],
            ],
            face_vertex_counts: vec![3, 3],
            face_vertex_indices: vec![0, 1, 2, 0, 2, 3],
            ..Mesh::new()
        };
        assert!((surface_area(&mesh).unwrap() - 4.0).abs() < 1e-12);
    }

    #[test]
    fn out_of_range_face_is_an_error() {
        assert!(face_area(&quad(), 3).is_err());
        assert!(matches!(volume(&quad()), Err(MeshError::Unsupported(_))));
    }

    #[test]
    fn closed_cube_has_volume_one_even_when_flipped() {
        let mut cube = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        assert!((volume(&cube).unwrap() - 1.0).abs() < 1e-12);
        // 整份翻面（朝内）后体积取绝对值，仍是 1。
        for face in 0..cube.face_count() as u32 {
            let range = cube.face_range(face).unwrap();
            cube.face_vertex_indices[range].reverse();
        }
        assert!((volume(&cube).unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn empty_mesh_has_zero_volume() {
        assert_eq!(volume(&Mesh::new()).unwrap(), 0.0);
    }

    #[test]
    fn non_manifold_or_open_mesh_is_refused_not_guessed() {
        // 两个共边三角形：有边界边 → 不是闭合体。
        let open = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![3, 3],
            face_vertex_indices: vec![0, 2, 1, 1, 2, 3],
            ..Mesh::new()
        };
        assert!(matches!(volume(&open), Err(MeshError::Unsupported(_))));
    }
}
