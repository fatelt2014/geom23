// 代码风格鸿蒙化
// USD 未涉及：网格三角化只读契约网格数据，不读写 USD 场景。
//! 网格三角化（`网格.md` §4）：把 `points + face_vertex_counts + face_vertex_indices`
//! 的任意多边形面按扇形拆成三角形下标（`(v0, vi, i+1)`，绕序不变）。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;

/// 扇形三角化网格的全部面，返回三角形顶点下标 `[a, b, c]`（保持原面绕序）。
///
/// - 顶点数 `< 3` 的退化面跳过（不产三角形）；
/// - `face_vertex_indices` 比 `face_vertex_counts` 之和短 → [`MeshError::CountMismatch`]；
/// - 面引用了不存在的顶点 → [`MeshError::IndexOutOfBounds`]（上下文 `fan_triangles`）。
pub fn fan_triangles(mesh: &Mesh) -> Result<Vec<[u32; 3]>> {
    let mut triangles = Vec::new();
    let mut cursor = 0usize;
    for &count in &mesh.face_vertex_counts {
        let count = count as usize;
        let end = cursor
            .checked_add(count)
            .ok_or(MeshError::InvalidParam("fan_triangles: 面顶点数溢出"))?;
        let face = mesh
            .face_vertex_indices
            .get(cursor..end)
            .ok_or(MeshError::CountMismatch {
                context: "fan_triangles",
                expected: end,
                got: mesh.face_vertex_indices.len(),
            })?;
        for &index in face {
            if index as usize >= mesh.points.len() {
                return Err(MeshError::IndexOutOfBounds {
                    context: "fan_triangles",
                    index: index as usize,
                    len: mesh.points.len(),
                });
            }
        }
        if count >= 3 {
            for i in 1..count - 1 {
                triangles.push([face[0], face[i], face[i + 1]]);
            }
        }
        cursor = end;
    }
    Ok(triangles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cube::CubeSpec;

    #[test]
    fn cube_fans_to_twelve_triangles() {
        let cube = crate::cube::build(&CubeSpec::default()).expect("立方体");
        let triangles = fan_triangles(&cube).expect("扇形三角化");
        assert_eq!(triangles.len(), 12);
        for [a, b, c] in triangles {
            assert!((a as usize) < cube.points.len());
            assert!((b as usize) < cube.points.len());
            assert!((c as usize) < cube.points.len());
        }
    }

    #[test]
    fn quad_fans_and_short_indices_report_mismatch() {
        let quad = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        };
        assert_eq!(fan_triangles(&quad).unwrap(), vec![[0, 1, 2], [0, 2, 3]]);
        let mut short = quad.clone();
        short.face_vertex_indices.pop();
        assert!(matches!(
            fan_triangles(&short),
            Err(MeshError::CountMismatch { .. })
        ));
        let mut bad = quad;
        bad.face_vertex_indices[1] = 99;
        assert!(matches!(
            fan_triangles(&bad),
            Err(MeshError::IndexOutOfBounds { index: 99, .. })
        ));
    }
}
