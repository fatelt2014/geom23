//! Loop 细分（`网格.md` §4 `subdiv`）：三角网格的逼近型细分，细分后仍是三角形。
//!
//! 实现口径（经典 Loop 规则，落到 V3 [`HalfedgeMesh`] 上）：
//! - 边点：内部边 `(3/8)(P₁ + P₂) + (1/8)(对面两点)`；边界边取中点；
//! - 旧顶点更新：内点 `(1 − nβ)P + βΣ邻点`，`β = (1/n)(5/8 − (3/8 + (1/4)cos(2π/n))²)`
//!   （`n = 3` 时 `β = 3/16`，与公式一致）；边界点 `(3/4)P + (1/8)(两个边界邻点)`；
//! - 每个三角面拆成四个：三个角上的（顶点新位置、两条邻边点）加正中一个（三条边点）。
//!
//! 输入必须全三角面，否则返回 `Unsupported`（不猜面种、不降级成别的方案）。

use std::f64::consts::TAU;

use crate::adjacency::{edge_faces, vertex_ring};
use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::topology::HalfedgeMesh;

/// 顶点的边界邻点（沿边界边与它相连的顶点）。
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

/// 面 `face` 里除 `a`、`b` 之外的第三个顶点（三角面的对面点）。
fn opposite_vertex(mesh: &Mesh, face: u32, a: u32, b: u32) -> Result<u32> {
    let corners = mesh
        .face(face)
        .map_err(|_| MeshError::InvalidParam("loop_subdiv：面号越界"))?;
    corners
        .iter()
        .copied()
        .find(|&vertex| vertex != a && vertex != b)
        .ok_or(MeshError::DegenerateFace { face })
}

/// 细分一次（输入必须全三角面，否则返回 `Unsupported`）。
pub fn subdivide_once(mesh: &Mesh) -> Result<Mesh> {
    if mesh.face_count() == 0 {
        let mut copy = mesh.clone();
        copy.normals = None;
        copy.uvs = None;
        copy.tangents = None;
        copy.primvars.clear();
        return Ok(copy);
    }
    if (0..mesh.face_count() as u32)
        .any(|face| mesh.face(face).map(|c| c.len() != 3).unwrap_or(true))
    {
        return Err(MeshError::Unsupported(
            "loop_subdiv：输入必须全三角面（多边形网格请走 Catmull-Clark）",
        ));
    }
    let hmesh = HalfedgeMesh::build(mesh)?;
    let vertex_count = hmesh.vertex_count();
    let edge_count = hmesh.edge_count();
    let face_count = hmesh.face_count();

    // 1. 边点。
    let mut edge_points = Vec::with_capacity(edge_count);
    for edge in 0..edge_count as u32 {
        let (a, b) = hmesh
            .edge_vertices(edge)
            .ok_or(MeshError::InvalidParam("loop_subdiv：边号越界"))?;
        let pa = mesh
            .point(a)
            .map_err(|_| MeshError::InvalidParam("loop_subdiv：顶点号越界"))?;
        let pb = mesh
            .point(b)
            .map_err(|_| MeshError::InvalidParam("loop_subdiv：顶点号越界"))?;
        let faces = edge_faces(&hmesh, edge)?;
        let point = match faces {
            [Some(f0), Some(f1)] => {
                let c = opposite_vertex(mesh, f0, a, b)?;
                let d = opposite_vertex(mesh, f1, a, b)?;
                let pc = mesh.point(c).unwrap_or(pa);
                let pd = mesh.point(d).unwrap_or(pa);
                [
                    0.375 * (pa[0] + pb[0]) + 0.125 * (pc[0] + pd[0]),
                    0.375 * (pa[1] + pb[1]) + 0.125 * (pc[1] + pd[1]),
                    0.375 * (pa[2] + pb[2]) + 0.125 * (pc[2] + pd[2]),
                ]
            }
            _ => [
                (pa[0] + pb[0]) / 2.0,
                (pa[1] + pb[1]) / 2.0,
                (pa[2] + pb[2]) / 2.0,
            ],
        };
        edge_points.push(point);
    }

    // 2. 旧顶点重定位。
    let mut points: Vec<[f64; 3]> = Vec::with_capacity(vertex_count + edge_count);
    for vertex in 0..vertex_count as u32 {
        let p = mesh
            .point(vertex)
            .map_err(|_| MeshError::InvalidParam("loop_subdiv：顶点号越界"))?;
        let neighbors = vertex_ring(&hmesh, vertex)?;
        if neighbors.is_empty() {
            points.push(p);
            continue;
        }
        if hmesh.is_boundary_vertex(vertex) {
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
        let n = neighbors.len() as f64;
        let omega = 0.375 + 0.25 * (TAU / n).cos();
        let beta = (0.625 - omega * omega) / n;
        let mut sum = [0.0; 3];
        for &other in &neighbors {
            let q = mesh.point(other).unwrap_or(p);
            for axis in 0..3 {
                sum[axis] += q[axis];
            }
        }
        let keep = 1.0 - n * beta;
        points.push([
            keep * p[0] + beta * sum[0],
            keep * p[1] + beta * sum[1],
            keep * p[2] + beta * sum[2],
        ]);
    }
    let edge_base = vertex_count as u32;
    points.extend(edge_points.iter().copied());

    // 3. 每个三角面拆四个。
    let mut indices: Vec<u32> = Vec::with_capacity(face_count * 4 * 3);
    for face in 0..face_count as u32 {
        let h0 = hmesh
            .halfedge_of_face(face)
            .ok_or(MeshError::InvalidParam("loop_subdiv：面号越界"))?;
        let h1 = hmesh
            .next(h0)
            .ok_or(MeshError::InvalidParam("loop_subdiv：半边号越界"))?;
        let h2 = hmesh
            .next(h1)
            .ok_or(MeshError::InvalidParam("loop_subdiv：半边号越界"))?;
        let a = hmesh
            .origin_of(h0)
            .ok_or(MeshError::InvalidParam("loop_subdiv：半边号越界"))?;
        let b = hmesh
            .origin_of(h1)
            .ok_or(MeshError::InvalidParam("loop_subdiv：半边号越界"))?;
        let c = hmesh
            .origin_of(h2)
            .ok_or(MeshError::InvalidParam("loop_subdiv：半边号越界"))?;
        let e_ab = edge_base
            + hmesh
                .edge_of(h0)
                .ok_or(MeshError::InvalidParam("loop_subdiv：半边号越界"))?;
        let e_bc = edge_base
            + hmesh
                .edge_of(h1)
                .ok_or(MeshError::InvalidParam("loop_subdiv：半边号越界"))?;
        let e_ca = edge_base
            + hmesh
                .edge_of(h2)
                .ok_or(MeshError::InvalidParam("loop_subdiv：半边号越界"))?;
        indices.extend_from_slice(&[a, e_ab, e_ca]);
        indices.extend_from_slice(&[b, e_bc, e_ab]);
        indices.extend_from_slice(&[c, e_ca, e_bc]);
        indices.extend_from_slice(&[e_ab, e_bc, e_ca]);
    }
    let new_face_count = indices.len() / 3;
    Ok(Mesh {
        points,
        face_vertex_counts: vec![3; new_face_count],
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一个三角形（XZ 平面，逆时针朝 +Y）。
    fn tri() -> Mesh {
        Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        }
    }

    #[test]
    fn one_triangle_becomes_four_triangles() {
        let out = subdivide_once(&tri()).unwrap();
        assert_eq!(out.face_count(), 4);
        assert!(out.face_vertex_counts.iter().all(|&c| c == 3));
        // 3 个角点 + 3 个边点 = 6 个点。
        assert_eq!(out.vertex_count(), 6);
        // 三条边都是边界边 → 边点取中点：0–1 中点是 (0.5, 0, 0)。
        assert!(out
            .points
            .iter()
            .any(|p| (p[0] - 0.5).abs() < 1e-12 && p[2].abs() < 1e-12));
        // 边界角点按边界规则：角点 0 → 3/4·0 + 1/8·(点1 + 点2) = (0.125, 0, 0.125)。
        let p0 = out.points[0];
        assert!((p0[0] - 0.125).abs() < 1e-12);
        assert!((p0[2] - 0.125).abs() < 1e-12);
    }

    #[test]
    fn four_triangles_around_a_vertex_use_the_interior_loop_rule() {
        // 正方形拆成两个三角形 + 一个内部正方形（八面体去掉下半）：用正四面体更直接。
        // 正四面体：每个顶点价数 3（内点），β = 3/16，权重 1 − 3β = 7/16，其余各 3/16。
        let s = 1.0;
        let mesh = Mesh {
            points: vec![[s, s, s], [s, -s, -s], [-s, s, -s], [-s, -s, s]],
            face_vertex_counts: vec![3, 3, 3, 3],
            // 四个面都朝外（逆时针看进去）。
            face_vertex_indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
            ..Mesh::new()
        };
        let hmesh = HalfedgeMesh::build(&mesh).unwrap();
        assert!(
            crate::manifold::check(&hmesh).unwrap().is_solid(),
            "正四面体应为闭合流形"
        );
        let out = subdivide_once(&mesh).unwrap();
        assert_eq!(out.face_count(), 16);
        assert_eq!(out.vertex_count(), 4 + 6);
        // 顶点 0 的邻点是 1、2、3，全部对称：新位置 = 7/16·P + 3/16·(P1+P2+P3)。
        // P0 = (1,1,1)，P1+P2+P3 = (-1,-1,-1) → 新位置 = (7/16 - 3/16)*(1,1,1) = (0.25,0.25,0.25)。
        let p0 = out.points[0];
        assert!((p0[0] - 0.25).abs() < 1e-12);
        assert!((p0[1] - 0.25).abs() < 1e-12);
        assert!((p0[2] - 0.25).abs() < 1e-12);
        let hmesh = HalfedgeMesh::build(&out).unwrap();
        assert!(crate::manifold::check(&hmesh).unwrap().is_solid());
    }

    #[test]
    fn non_triangle_input_is_refused() {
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
        assert!(matches!(
            subdivide_once(&quad),
            Err(MeshError::Unsupported(_))
        ));
    }

    #[test]
    fn empty_mesh_passes_through() {
        assert!(subdivide_once(&Mesh::new()).unwrap().is_empty());
    }
}
