// 代码风格鸿蒙化
// USD 未涉及：只在内存网格上做面内网格细分，不读写 USD。
//! 面内网格细分（`grid`）：把全四边形网格的每个面按 `cells × cells` 双线性加密，
//! 顶点位置 / 法线 / UV 都在面内双线性插值（法线插值后重新归一化），面内绕序与父面一致。
//!
//! 这是「渲染网格加密」而不是 Catmull-Clark 平滑：外形与 UV 面域不变，
//! 细分后三角数 = 父面四边形数 × 2 × cells²（65 格立方体 = 12 × 65² = 50,700 三角）。

use crate::error::{MeshError, Result};
use crate::mesh::{Interpolation, Mesh, Primvar};

/// 双线性插值：四角顺序 `a=p0(0,0) / b=p1(1,0) / c=p2(1,1) / d=p3(0,1)`（`t=1` 那行是 `d→c`）。
fn bilerp(a: f64, b: f64, c: f64, d: f64, s: f64, t: f64) -> f64 {
    let bottom = a * (1.0 - s) + b * s;
    let top = d * (1.0 - s) + c * s;
    bottom * (1.0 - t) + top * t
}

/// 面内网格细分：每面切成 `cells × cells` 格（`cells ≤ 1` 原样返回）；只收全四边形网格。
///
/// 逐顶点属性（法线 / UV）要求是 `Vertex` 插值且值数 = 顶点数，否则原样保留为 `None`
/// 或忽略属性（位置照常细分）。
///
/// # 错误
///
/// 存在非四边形面 → [`MeshError::InvalidParam`]。
pub fn subdivide_grid(mesh: &Mesh, cells: u32) -> Result<Mesh> {
    if cells <= 1 {
        return Ok(mesh.clone());
    }
    if mesh.face_vertex_counts.iter().any(|&count| count != 4) {
        return Err(MeshError::InvalidParam(
            "grid::subdivide_grid: 只收全四边形网格",
        ));
    }
    let cells = cells as usize;
    let stride = cells + 1;
    let normals_in = mesh.normals.as_ref().filter(|normals| {
        normals.interpolation == Interpolation::Vertex && normals.values.len() == mesh.points.len()
    });
    let uvs_in = mesh.uvs.as_ref().filter(|uvs| {
        uvs.interpolation == Interpolation::Vertex && uvs.values.len() == mesh.points.len()
    });
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut normals: Vec<[f64; 3]> = Vec::new();
    let mut uvs: Vec<[f64; 2]> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for face in mesh.face_vertex_indices.chunks_exact(4) {
        let [i0, i1, i2, i3] = [face[0], face[1], face[2], face[3]];
        let at = |index: u32| -> &[f64; 3] { &mesh.points[index as usize] };
        let (p0, p1, p2, p3) = (at(i0), at(i1), at(i2), at(i3));
        let base = points.len() as u32;
        for tj in 0..=cells {
            let t = tj as f64 / cells as f64;
            for si in 0..=cells {
                let s = si as f64 / cells as f64;
                points.push([
                    bilerp(p0[0], p1[0], p2[0], p3[0], s, t),
                    bilerp(p0[1], p1[1], p2[1], p3[1], s, t),
                    bilerp(p0[2], p1[2], p2[2], p3[2], s, t),
                ]);
                if let Some(source) = normals_in {
                    let (n0, n1, n2, n3) = (
                        &source.values[i0 as usize],
                        &source.values[i1 as usize],
                        &source.values[i2 as usize],
                        &source.values[i3 as usize],
                    );
                    let n = [
                        bilerp(n0[0], n1[0], n2[0], n3[0], s, t),
                        bilerp(n0[1], n1[1], n2[1], n3[1], s, t),
                        bilerp(n0[2], n1[2], n2[2], n3[2], s, t),
                    ];
                    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    normals.push(if length > 1.0e-12 {
                        [n[0] / length, n[1] / length, n[2] / length]
                    } else {
                        n
                    });
                }
                if let Some(source) = uvs_in {
                    let (t0, t1, t2, t3) = (
                        &source.values[i0 as usize],
                        &source.values[i1 as usize],
                        &source.values[i2 as usize],
                        &source.values[i3 as usize],
                    );
                    uvs.push([
                        bilerp(t0[0], t1[0], t2[0], t3[0], s, t),
                        bilerp(t0[1], t1[1], t2[1], t3[1], s, t),
                    ]);
                }
            }
        }
        for tj in 0..cells {
            for si in 0..cells {
                let corner = |di: usize, dj: usize| -> u32 { base + (dj * stride + di) as u32 };
                counts.push(4);
                indices.extend_from_slice(&[
                    corner(si, tj),
                    corner(si + 1, tj),
                    corner(si + 1, tj + 1),
                    corner(si, tj + 1),
                ]);
            }
        }
    }
    Ok(Mesh {
        points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        normals: normals_in.map(|_| Primvar {
            name: "primvars:normals".to_string(),
            values: normals,
            interpolation: Interpolation::Vertex,
        }),
        uvs: uvs_in.map(|_| Primvar {
            name: "primvars:st".to_string(),
            values: uvs,
            interpolation: Interpolation::Vertex,
        }),
        tangents: None,
        primvars: Vec::new(),
        subdiv: mesh.subdiv,
        revision: mesh.revision.wrapping_add(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textured_cube::build as textured_cube;

    #[test]
    fn subdivide_grid_keeps_every_cell_planar_and_outward_facing() {
        let cube = textured_cube(1.0).expect("立方体可建");
        let fine = subdivide_grid(&cube, 4).expect("4 格细分可建");
        let normals = fine.normals.as_ref().expect("带法线");
        for face in fine.face_vertex_indices.chunks_exact(4) {
            let p = [
                fine.points[face[0] as usize],
                fine.points[face[1] as usize],
                fine.points[face[2] as usize],
                fine.points[face[3] as usize],
            ];
            let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let v = [p[3][0] - p[0][0], p[3][1] - p[0][1], p[3][2] - p[0][2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let normal = normals.values[face[0] as usize];
            let dot = cross[0] * normal[0] + cross[1] * normal[1] + cross[2] * normal[2];
            assert!(dot > 0.0, "子格不能翻折（绕序朝外），读到 dot = {dot}");
            let plane = p[0][0] * normal[0] + p[0][1] * normal[1] + p[0][2] * normal[2];
            for corner in p {
                let at = corner[0] * normal[0] + corner[1] * normal[1] + corner[2] * normal[2];
                assert!((at - plane).abs() < 1e-9, "子格四角应共面");
            }
        }
    }

    #[test]
    fn subdivide_grid_matches_expected_face_count_and_keeps_uvs() {
        let cube = textured_cube(1.0).expect("立方体可建");
        let fine = subdivide_grid(&cube, 65).expect("65 格细分可建");
        let triangles: u32 = fine.face_vertex_counts.iter().sum::<u32>() / 2;
        assert_eq!(triangles, 12 * 65 * 65, "12 × 65² = 50,700 三角");
        assert_eq!(fine.points.len(), 6 * 66 * 66);
        let uvs = fine.uvs.as_ref().expect("细分保留 UV");
        assert_eq!(uvs.values.len(), fine.points.len(), "逐顶点 UV 保留");
        let normals = fine.normals.as_ref().expect("细分保留法线");
        assert_eq!(normals.values.len(), fine.points.len());
        assert!(uvs
            .values
            .iter()
            .all(|uv| uv[0] >= 0.0 && uv[0] <= 1.0 && uv[1] >= 0.0 && uv[1] <= 1.0));
        assert!(subdivide_grid(&cube, 1).unwrap().face_vertex_counts == vec![4; 6]);
        assert!(subdivide_grid(&cube, 0).unwrap().face_vertex_counts == vec![4; 6]);
    }

    #[test]
    fn subdivide_grid_rejects_non_quad_faces() {
        let mut triangle = Mesh::new();
        triangle.points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        triangle.face_vertex_counts = vec![3];
        triangle.face_vertex_indices = vec![0, 1, 2];
        assert!(matches!(
            subdivide_grid(&triangle, 2),
            Err(MeshError::InvalidParam(_))
        ));
    }
}
