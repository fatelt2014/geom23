//! Catmull-Clark 细分（`网格.md` §4 `subdiv`）：任意多边形网格的四边化插值细分。
//!
//! 实现口径（经典 Catmull-Clark 规则，落到 V3 [`HalfedgeMesh`] 上）：
//! - 面点 `F` = 面内顶点坐标的平均；
//! - 边点 `E` = 两端点与两侧面点的平均 `(P₁ + P₂ + F₁ + F₂) / 4`；边界边取两端点中点；
//! - 旧顶点更新：内点 `(F̄ + 2R̄ + (n−3)P) / n`（`F̄` 相邻面点平均、`R̄` 相邻边中点平均、
//!   `n` 价数）；边界点取 `(3/4)P + (1/8)(两个边界邻点)`；孤立点不动；
//! - 每个角出一个四边面 `(v′, E出, F, E入)`，绕序与原子面一致；面数每级乘「每个面的边数」。
//!
//! 输出只保留拓扑与位置（法线 / UV / 切线 / primvar 置空，不留与新区号错位的悬空数据）。

use crate::adjacency::{edge_faces, face_ring, vertex_ring};
use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::topology::HalfedgeMesh;
use crate::vec3::{add as add3, scale as scale3};

/// 顶点的两个边界邻点（沿边界边与它相连的顶点；角点 / 非边界顶点返回空）。
fn boundary_neighbors(hmesh: &HalfedgeMesh, vertex: u32) -> Vec<u32> {
    let mut neighbors = Vec::new();
    for halfedge in 0..hmesh.halfedge_count() as u32 {
        if hmesh.origin_of(halfedge) != Some(vertex) {
            continue;
        }
        let is_boundary = hmesh.face_of(halfedge).is_none()
            || hmesh
                .twin(halfedge)
                .is_some_and(|twin| hmesh.face_of(twin).is_none());
        if !is_boundary {
            continue;
        }
        if let Some(to) = hmesh.vertex_of(halfedge) {
            if to != vertex && !neighbors.contains(&to) {
                neighbors.push(to);
            }
        }
    }
    neighbors
}

/// 面点：面内顶点坐标的平均。
fn face_point(mesh: &Mesh, face: u32) -> Result<[f64; 3]> {
    let corners = mesh
        .face(face)
        .map_err(|_| MeshError::InvalidParam("catmull_clark：面号越界"))?;
    if corners.len() < 3 {
        return Err(MeshError::DegenerateFace { face });
    }
    let mut sum = [0.0; 3];
    for &vertex in corners {
        let p = mesh
            .point(vertex)
            .map_err(|_| MeshError::InvalidParam("catmull_clark：顶点号越界"))?;
        for axis in 0..3 {
            sum[axis] += p[axis];
        }
    }
    let n = corners.len() as f64;
    Ok([sum[0] / n, sum[1] / n, sum[2] / n])
}

/// 细分一次：面点 + 边点 + 顶点更新，输出全四边面网格。
///
/// 空网格原样返回；非流形（同向边）由 [`HalfedgeMesh::build`] 如实报 `Unsupported`。
pub fn subdivide_once(mesh: &Mesh) -> Result<Mesh> {
    if mesh.face_count() == 0 {
        let mut copy = mesh.clone();
        copy.normals = None;
        copy.uvs = None;
        copy.tangents = None;
        copy.primvars.clear();
        return Ok(copy);
    }
    let hmesh = HalfedgeMesh::build(mesh)?;
    let vertex_count = hmesh.vertex_count();
    let edge_count = hmesh.edge_count();
    let face_count = hmesh.face_count();

    // 1. 面点。
    let mut face_points = Vec::with_capacity(face_count);
    for face in 0..face_count as u32 {
        face_points.push(face_point(mesh, face)?);
    }

    // 2. 边点。
    let mut edge_points = Vec::with_capacity(edge_count);
    for edge in 0..edge_count as u32 {
        let (a, b) = hmesh
            .edge_vertices(edge)
            .ok_or(MeshError::InvalidParam("catmull_clark：边号越界"))?;
        let pa = mesh
            .point(a)
            .map_err(|_| MeshError::InvalidParam("catmull_clark：顶点号越界"))?;
        let pb = mesh
            .point(b)
            .map_err(|_| MeshError::InvalidParam("catmull_clark：顶点号越界"))?;
        let faces = edge_faces(&hmesh, edge)?;
        let point = match faces {
            [Some(f0), Some(f1)] => {
                let fa = face_points[f0 as usize];
                let fb = face_points[f1 as usize];
                [
                    (pa[0] + pb[0] + fa[0] + fb[0]) / 4.0,
                    (pa[1] + pb[1] + fa[1] + fb[1]) / 4.0,
                    (pa[2] + pb[2] + fa[2] + fb[2]) / 4.0,
                ]
            }
            _ => {
                // 边界边（只挂一个面）：取中点。
                [
                    (pa[0] + pb[0]) / 2.0,
                    (pa[1] + pb[1]) / 2.0,
                    (pa[2] + pb[2]) / 2.0,
                ]
            }
        };
        edge_points.push(point);
    }

    // 3. 旧顶点更新。
    let mut points: Vec<[f64; 3]> = Vec::with_capacity(vertex_count + edge_count + face_count);
    for vertex in 0..vertex_count as u32 {
        let p = mesh
            .point(vertex)
            .map_err(|_| MeshError::InvalidParam("catmull_clark：顶点号越界"))?;
        let neighbors = vertex_ring(&hmesh, vertex)?;
        if neighbors.is_empty() {
            points.push(p);
            continue;
        }
        if hmesh.is_boundary_vertex(vertex) {
            // 边界规则：(3/4)P + (1/8)(两个边界邻点)；流形边界点上恰好两个。
            let boundary = boundary_neighbors(&hmesh, vertex);
            let sum = boundary.iter().fold([0.0; 3], |acc, &other| {
                let q = mesh.point(other).unwrap_or(p);
                [acc[0] + q[0], acc[1] + q[1], acc[2] + q[2]]
            });
            points.push([
                0.75 * p[0] + 0.125 * sum[0],
                0.75 * p[1] + 0.125 * sum[1],
                0.75 * p[2] + 0.125 * sum[2],
            ]);
            continue;
        }
        let faces = face_ring(&hmesh, vertex)?;
        let face_sum = faces
            .iter()
            .fold([0.0; 3], |acc, &face| add3(acc, face_points[face as usize]));
        let face_avg = scale3(face_sum, 1.0 / faces.len().max(1) as f64);
        // 相邻边中点平均 R̄（每个邻点一条边）。
        let mid_sum = neighbors.iter().fold([0.0; 3], |acc, &other| {
            let q = mesh.point(other).unwrap_or(p);
            add3(acc, scale3(add3(p, q), 0.5))
        });
        let n = neighbors.len() as f64;
        let mid_avg = scale3(mid_sum, 1.0 / n);
        let updated = std::array::from_fn(|axis| {
            (face_avg[axis] + 2.0 * mid_avg[axis] + (n - 3.0) * p[axis]) / n
        });
        points.push(updated);
    }
    let edge_base = vertex_count as u32;
    points.extend(edge_points.iter().copied());
    let face_base = edge_base + edge_count as u32;
    points.extend(face_points.iter().copied());

    // 4. 新面：每个角一个四边面 (v′, E出, F, E入)。
    let mut indices: Vec<u32> = Vec::with_capacity(face_count * 4 * 4);
    for face in 0..face_count as u32 {
        let mut halfedge = hmesh
            .halfedge_of_face(face)
            .ok_or(MeshError::InvalidParam("catmull_clark：面号越界"))?;
        let first = halfedge;
        for _ in 0..hmesh.halfedge_count() {
            let from = hmesh
                .origin_of(halfedge)
                .ok_or(MeshError::InvalidParam("catmull_clark：半边号越界"))?;
            let edge = hmesh
                .edge_of(halfedge)
                .ok_or(MeshError::InvalidParam("catmull_clark：半边号越界"))?;
            let prev_edge = hmesh
                .prev(halfedge)
                .and_then(|prev| hmesh.edge_of(prev))
                .ok_or(MeshError::InvalidParam("catmull_clark：半边号越界"))?;
            indices.extend_from_slice(&[
                from,
                edge_base + edge,
                face_base + face,
                edge_base + prev_edge,
            ]);
            match hmesh.next(halfedge) {
                Some(next) if next != first => halfedge = next,
                _ => break,
            }
        }
    }
    let new_face_count = indices.len() / 4;
    Ok(Mesh {
        points,
        face_vertex_counts: vec![4; new_face_count],
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 单位正方形（XZ 平面，逆时针朝 +Y）。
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
    fn one_quad_becomes_four_quads_with_face_point_in_the_center() {
        let out = subdivide_once(&quad()).unwrap();
        assert_eq!(out.face_count(), 4);
        assert!(out.face_vertex_counts.iter().all(|&count| count == 4));
        // 点序：4 个更新后的角点 + 4 个边点 + 1 个面点（中心）。
        assert_eq!(out.vertex_count(), 9);
        let center = out.points[8];
        assert!((center[0] - 0.5).abs() < 1e-12);
        assert!((center[2] - 0.5).abs() < 1e-12);
        // 四个新面绕序与原子面一致：原四边面 0→1→2→3 的法线是 (1,0,0)×(1,0,1) = (0,−1,0)。
        let expected = [0.0, -1.0, 0.0];
        for face in 0..out.face_count() as u32 {
            let corners = out.face(face).unwrap();
            let p0 = out.point(corners[0]).unwrap();
            let p1 = out.point(corners[1]).unwrap();
            let p2 = out.point(corners[2]).unwrap();
            let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let v = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let dot = cross[0] * expected[0] + cross[1] * expected[1] + cross[2] * expected[2];
            assert!(dot > 0.0, "面 {face} 绕序反了");
        }
    }

    #[test]
    fn closed_cube_keeps_being_closed_and_keeps_its_volume() {
        let cube = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let out = subdivide_once(&cube).unwrap();
        // 6 个四边面 → 24 个四边面。
        assert_eq!(out.face_count(), 24);
        assert_eq!(out.vertex_count(), 8 + 12 + 6);
        let hmesh = HalfedgeMesh::build(&out).unwrap();
        let report = crate::manifold::check(&hmesh).unwrap();
        assert!(report.is_solid(), "细分后的立方体应仍闭合流形");
        let volume = crate::measure::volume(&out).unwrap();
        // Catmull-Clark 是逼近型细分：立方体角点被拉向内部，体积略小于 1，但不会塌掉。
        assert!(volume > 0.4 && volume < 1.0, "细分后体积 = {volume}");
    }

    #[test]
    fn boundary_edge_point_is_the_midpoint_and_boundary_vertex_uses_the_edge_rule() {
        let out = subdivide_once(&quad()).unwrap();
        // 角点 1（1,0,0）：边界点 → (3/4)P + (1/8)(角点 0 与角点 2) = (0.875, 0, 0.125)。
        let p = out.points[1];
        assert!((p[0] - 0.875).abs() < 1e-12);
        assert!((p[2] - 0.125).abs() < 1e-12);
        assert!(p[1].abs() < 1e-12);
        // 边点：顶点 0–1 的中点是 (0.5, 0, 0)。
        let edge_point = out
            .points
            .iter()
            .find(|q| (q[0] - 0.5).abs() < 1e-12 && q[2].abs() < 1e-12)
            .expect("应存在 0–1 边的中点");
        assert!((edge_point[1]).abs() < 1e-12);
    }

    #[test]
    fn triangle_mesh_is_quadrangulated() {
        let tri = Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        };
        let out = subdivide_once(&tri).unwrap();
        assert_eq!(out.face_count(), 3);
        assert!(out.face_vertex_counts.iter().all(|&c| c == 4));
    }

    #[test]
    fn empty_mesh_passes_through() {
        let out = subdivide_once(&Mesh::new()).unwrap();
        assert!(out.is_empty());
    }
}
