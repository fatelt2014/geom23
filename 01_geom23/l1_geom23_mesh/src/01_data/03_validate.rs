//! 网格校验（`网格.md` §9 第一条：操作结束必须通过校验，否则不修改并返回错误）。
//!
//! 只做**结构与长度**校验，不做几何自交判断（自交检查待雕刻 / 细分期补）。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::primvar::Interpolation;

/// 校验一份网格，返回首个问题；通过则 `Ok(())`。
///
/// 检查项：面顶点数 ≥ 3 且面内无重复顶点、`face_vertex_counts` 之和与
/// `face_vertex_indices` 长度一致、所有索引落在 `points` 内、坐标有限、
/// 法线与 UV 的长度符合各自插值口径。
pub fn validate(mesh: &Mesh) -> Result<()> {
    let declared: usize = mesh
        .face_vertex_counts
        .iter()
        .map(|count| *count as usize)
        .sum();
    if declared != mesh.face_vertex_indices.len() {
        return Err(MeshError::CountMismatch {
            context: "validate: face_vertex_counts sum vs face_vertex_indices",
            expected: declared,
            got: mesh.face_vertex_indices.len(),
        });
    }

    let mut offset = 0usize;
    for (face, count) in mesh.face_vertex_counts.iter().enumerate() {
        let count = *count as usize;
        if count < 3 {
            return Err(MeshError::DegenerateFace { face: face as u32 });
        }
        let corners = &mesh.face_vertex_indices[offset..offset + count];
        for (index, vertex) in corners.iter().enumerate() {
            if *vertex as usize >= mesh.points.len() {
                return Err(MeshError::IndexOutOfBounds {
                    context: "validate: face_vertex_indices",
                    index: *vertex as usize,
                    len: mesh.points.len(),
                });
            }
            if corners[..index].contains(vertex) {
                return Err(MeshError::DegenerateFace { face: face as u32 });
            }
        }
        offset += count;
    }

    for value in &mesh.points {
        if !value.iter().all(|component| component.is_finite()) {
            return Err(MeshError::NotFinite {
                context: "validate: points",
            });
        }
    }

    if let Some(normals) = &mesh.normals {
        validate_primvar(mesh, &normals.name, normals.interpolation, normals.len())?;
    }
    if let Some(uvs) = &mesh.uvs {
        validate_primvar(mesh, &uvs.name, uvs.interpolation, uvs.len())?;
    }
    for primvar in &mesh.primvars {
        validate_primvar(mesh, &primvar.name, primvar.interpolation, primvar.len())?;
    }

    Ok(())
}

/// 按插值口径校验一份属性的元素个数。
///
/// `constant` 为 1、`uniform` 为面数、`vertex` 为顶点数、`faceVarying` 为面角数；
/// `faceVaryingLinear` 需要细分基网格，本期返回 `Unsupported`。
pub fn validate_primvar(
    mesh: &Mesh,
    name: &str,
    interpolation: Interpolation,
    len: usize,
) -> Result<()> {
    let expected = match interpolation {
        Interpolation::Constant => 1,
        Interpolation::Uniform => mesh.face_count(),
        Interpolation::Vertex => mesh.vertex_count(),
        Interpolation::FaceVarying => mesh.face_vertex_indices.len(),
        Interpolation::FaceVaryingLinear => {
            let _ = name;
            return Err(MeshError::Unsupported(
                "faceVaryingLinear 插值需要细分基网格：期六",
            ));
        }
    };
    if expected != len {
        return Err(MeshError::CountMismatch {
            context: "validate_primvar",
            expected,
            got: len,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primvar::{Primvar, UvSet};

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
    fn well_formed_quad_passes() {
        assert_eq!(validate(&quad()), Ok(()));
    }

    #[test]
    fn count_sum_mismatch_is_caught() {
        let mut mesh = quad();
        mesh.face_vertex_indices.pop();
        assert!(matches!(
            validate(&mesh),
            Err(MeshError::CountMismatch { .. })
        ));
    }

    #[test]
    fn out_of_range_index_is_caught() {
        let mut mesh = quad();
        mesh.face_vertex_indices[2] = 9;
        assert!(matches!(
            validate(&mesh),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn face_with_less_than_three_vertices_is_degenerate() {
        let mut mesh = quad();
        mesh.face_vertex_counts = vec![2];
        mesh.face_vertex_indices = vec![0, 1];
        assert!(matches!(
            validate(&mesh),
            Err(MeshError::DegenerateFace { .. })
        ));
    }

    #[test]
    fn repeated_vertex_in_face_is_degenerate() {
        let mut mesh = quad();
        mesh.face_vertex_indices = vec![0, 1, 1, 2];
        assert!(matches!(
            validate(&mesh),
            Err(MeshError::DegenerateFace { .. })
        ));
    }

    #[test]
    fn non_finite_point_is_caught() {
        let mut mesh = quad();
        mesh.points[0][1] = f64::NAN;
        assert!(matches!(validate(&mesh), Err(MeshError::NotFinite { .. })));
    }

    #[test]
    fn uv_length_must_match_face_varying_count() {
        let mut mesh = quad();
        let uvs: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0]; 3],
            interpolation: Interpolation::FaceVarying,
        };
        mesh.uvs = Some(uvs);
        assert!(matches!(
            validate(&mesh),
            Err(MeshError::CountMismatch { .. })
        ));

        mesh.uvs = Some(Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0]; 4],
            interpolation: Interpolation::FaceVarying,
        });
        assert_eq!(validate(&mesh), Ok(()));
    }

    #[test]
    fn face_varying_linear_is_reported_as_unsupported() {
        let mesh = quad();
        assert!(matches!(
            validate_primvar(&mesh, "primvars:st", Interpolation::FaceVaryingLinear, 4),
            Err(MeshError::Unsupported(_))
        ));
    }
}
