// 代码风格鸿蒙化
// USD 未涉及：只构造内存里的扁平网格（硬边 UV 立方体），不读写 USD。
//! 硬边 UV 立方体（`textured_cube`）：6 面 × 4 顶点 = 24 顶点，每面独立法线与 UV
//!（UV 0..1 满铺），6 个四边形面（面内逆时针 = 外法线朝外）；尺寸 `size` 是边长（米），
//! 中心在原点、轴对齐。
//!
//! 与 [`crate::cube`]（焊点、按坐标共享顶点）的区别：这里的每个面自带独立顶点，
//! 法线硬边、UV 不跨面共享，供带贴图的立方体渲染直接用。

use crate::error::{MeshError, Result};
use crate::mesh::{Interpolation, Mesh, Orientation, Primvar};

/// 单个立方体面的定义：`(面原点, u 轴, v 轴, 法线)`。
type FaceDef = ([f64; 3], [f64; 3], [f64; 3], [f64; 3]);

/// 立方体 6 面定义（半边长 `h` → 边长 `side = 2h`）；`u × v = 法线`（面内逆时针朝外），
/// `u` / `v` 轴长都是整条边 `side`（不是单位向量：边长不为 1 时面也要撑满 `[-h, h]`）。
fn cube_faces(h: f64) -> [FaceDef; 6] {
    let side = 2.0 * h;
    let zero = 0.0;
    [
        (
            [h, -h, h],
            [zero, zero, -side],
            [zero, side, zero],
            [1.0, 0.0, 0.0],
        ),
        (
            [-h, -h, -h],
            [zero, zero, side],
            [zero, side, zero],
            [-1.0, 0.0, 0.0],
        ),
        (
            [-h, h, h],
            [side, zero, zero],
            [zero, zero, -side],
            [0.0, 1.0, 0.0],
        ),
        (
            [-h, -h, -h],
            [side, zero, zero],
            [zero, zero, side],
            [0.0, -1.0, 0.0],
        ),
        (
            [-h, -h, h],
            [side, zero, zero],
            [zero, side, zero],
            [0.0, 0.0, 1.0],
        ),
        (
            [h, -h, -h],
            [-side, zero, zero],
            [zero, side, zero],
            [0.0, 0.0, -1.0],
        ),
    ]
}

/// 每面四角的 UV（`(0,0) → (1,0) → (1,1) → (0,1)`，四边面同口径）。
const QUAD_UV: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// 硬边 UV 立方体：边长 `size`（米，正数）；24 顶点 / 6 四边形面，带逐顶点法线与 UV。
///
/// # 错误
///
/// `size` 非有限或非正 → [`MeshError::InvalidParam`]。
pub fn build(size: f64) -> Result<Mesh> {
    if !(size.is_finite() && size > 0.0) {
        return Err(MeshError::InvalidParam(
            "textured_cube: 立方体边长要在 (0, +∞)",
        ));
    }
    let h = size * 0.5;
    let mut points: Vec<[f64; 3]> = Vec::with_capacity(24);
    let mut normals: Vec<[f64; 3]> = Vec::with_capacity(24);
    let mut uvs: Vec<[f64; 2]> = Vec::with_capacity(24);
    let mut indices: Vec<u32> = Vec::with_capacity(24);
    for (origin, u_axis, v_axis, normal) in cube_faces(h) {
        let base = points.len() as u32;
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        for (s, t) in corners {
            points.push([
                origin[0] + u_axis[0] * s + v_axis[0] * t,
                origin[1] + u_axis[1] * s + v_axis[1] * t,
                origin[2] + u_axis[2] * s + v_axis[2] * t,
            ]);
            normals.push(normal);
        }
        for uv in QUAD_UV {
            uvs.push(uv);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 3]);
    }
    Ok(Mesh {
        points,
        face_vertex_counts: vec![4; 6],
        face_vertex_indices: indices,
        orientation: Orientation::default(),
        normals: Some(Primvar {
            name: "primvars:normals".to_string(),
            values: normals,
            interpolation: Interpolation::Vertex,
        }),
        uvs: Some(Primvar {
            name: "primvars:st".to_string(),
            values: uvs,
            interpolation: Interpolation::Vertex,
        }),
        tangents: None,
        primvars: Vec::new(),
        subdiv: Default::default(),
        revision: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_has_24_vertices_and_six_quads_with_outward_normals() {
        let cube = build(1.0).expect("立方体可建");
        assert_eq!(cube.points.len(), 24);
        assert_eq!(cube.face_vertex_counts, vec![4; 6]);
        assert_eq!(cube.face_vertex_indices.len(), 24);
        let normals = cube.normals.as_ref().expect("带法线");
        assert_eq!(normals.interpolation, Interpolation::Vertex);
        let uvs = cube.uvs.as_ref().expect("带 UV");
        assert_eq!(uvs.values[0], [0.0, 0.0]);
        assert_eq!(uvs.values[2], [1.0, 1.0]);
        for face in cube.face_vertex_indices.chunks_exact(4) {
            let p = [
                cube.points[face[0] as usize],
                cube.points[face[1] as usize],
                cube.points[face[3] as usize],
            ];
            let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let normal = normals.values[face[0] as usize];
            assert!(
                (cross[0] * normal[0] + cross[1] * normal[1] + cross[2] * normal[2]) > 0.0,
                "绕序朝外"
            );
        }
    }

    #[test]
    fn non_unit_size_scales_every_face_to_the_requested_side() {
        // 边长非 1 时六个面都必须撑满 [-size/2, size/2]（回归：轴长曾写死 1.0，size=1.2 只有 0.4~0.6）。
        for size in [1.2, 2.0, 0.5] {
            let cube = build(size).expect("立方体可建");
            let h = size * 0.5;
            for point in &cube.points {
                for axis in 0..3 {
                    assert!(
                        (point[axis].abs() - h).abs() < 1e-12,
                        "size={size} 顶点 {point:?} 应在 ±{h}"
                    );
                }
            }
            for face in cube.face_vertex_indices.chunks_exact(4) {
                let a = cube.points[face[0] as usize];
                let b = cube.points[face[1] as usize];
                let c = cube.points[face[3] as usize];
                let edge_u = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
                let edge_v = ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2) + (c[2] - a[2]).powi(2)).sqrt();
                assert!((edge_u - size).abs() < 1e-12, "size={size} 每条边应长 {size}");
                assert!((edge_v - size).abs() < 1e-12, "size={size} 每条边应长 {size}");
            }
        }
    }

    #[test]
    fn non_positive_size_is_rejected() {
        assert!(build(0.0).is_err());
        assert!(build(-1.0).is_err());
        assert!(build(f64::NAN).is_err());
    }
}
