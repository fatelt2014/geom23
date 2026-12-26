//! 细分方案（`网格.md` §4 `subdiv`）。
//!
//! 方案枚举定义在契约层（`geom23_contracts::mesh::SubdivisionScheme`，与 `UsdGeomMesh`
//! 的 `subdivisionScheme` 对齐）；求值入口 [`subdivide`]，两种具体方案分别见
//! [`crate::catmull_clark`] 与 [`crate::loop_subdiv`]。
//!
//! `Bilinear`（线性 / 中点细分）在本文件：面点取面内顶点平均，边点取端点中点，旧顶点不动——
//! 拓扑与 Catmull-Clark 一样每面拆成「角数」个四边面，只是不逼近、不圆角（USD `bilinear` 口径）。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::topology::HalfedgeMesh;

pub use geom23_contracts::mesh::SubdivisionScheme;

/// 单次细分后的面数上限：超过就直接报错，不把内存吃光。
const MAX_FACES: usize = 1_000_000;

/// 线性（Bilinear）细分一次：边点取中点、面点取面心、旧顶点不动。
fn bilinear_once(mesh: &Mesh) -> Result<Mesh> {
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

    let mut points: Vec<[f64; 3]> = mesh.points.clone();

    // 边点：两端点中点。
    for edge in 0..edge_count as u32 {
        let (a, b) = hmesh
            .edge_vertices(edge)
            .ok_or(MeshError::InvalidParam("subdiv::bilinear：边号越界"))?;
        let pa = mesh
            .point(a)
            .map_err(|_| MeshError::InvalidParam("subdiv::bilinear：顶点号越界"))?;
        let pb = mesh
            .point(b)
            .map_err(|_| MeshError::InvalidParam("subdiv::bilinear：顶点号越界"))?;
        points.push([
            (pa[0] + pb[0]) / 2.0,
            (pa[1] + pb[1]) / 2.0,
            (pa[2] + pb[2]) / 2.0,
        ]);
    }
    let edge_base = vertex_count as u32;

    // 面点：面内顶点平均。
    for face in 0..face_count as u32 {
        let corners = mesh
            .face(face)
            .map_err(|_| MeshError::InvalidParam("subdiv::bilinear：面号越界"))?;
        if corners.len() < 3 {
            return Err(MeshError::DegenerateFace { face });
        }
        let mut sum = [0.0; 3];
        for &vertex in corners {
            let p = mesh
                .point(vertex)
                .map_err(|_| MeshError::InvalidParam("subdiv::bilinear：顶点号越界"))?;
            for axis in 0..3 {
                sum[axis] += p[axis];
            }
        }
        let n = corners.len() as f64;
        points.push([sum[0] / n, sum[1] / n, sum[2] / n]);
    }
    let face_base = edge_base + edge_count as u32;

    // 每个角一个四边面 (v, E出, F, E入)。
    let mut indices: Vec<u32> = Vec::new();
    for face in 0..face_count as u32 {
        let mut halfedge = hmesh
            .halfedge_of_face(face)
            .ok_or(MeshError::InvalidParam("subdiv::bilinear：面号越界"))?;
        let first = halfedge;
        for _ in 0..hmesh.halfedge_count() {
            let from = hmesh
                .origin_of(halfedge)
                .ok_or(MeshError::InvalidParam("subdiv::bilinear：半边号越界"))?;
            let edge = hmesh
                .edge_of(halfedge)
                .ok_or(MeshError::InvalidParam("subdiv::bilinear：半边号越界"))?;
            let prev_edge = hmesh
                .prev(halfedge)
                .and_then(|prev| hmesh.edge_of(prev))
                .ok_or(MeshError::InvalidParam("subdiv::bilinear：半边号越界"))?;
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

/// 估算细分 `levels` 级后的面数是否超上限（超过返回 `InvalidParam`）。
fn check_face_budget(mesh: &Mesh, scheme: SubdivisionScheme, levels: u32) -> Result<()> {
    let base = mesh.face_count() as u64;
    let mut faces: u64 = match scheme {
        SubdivisionScheme::Loop => base.saturating_mul(4),
        _ => {
            // Catmull-Clark / Bilinear：第一级面数 = 各面边数之和。
            let mut total: u64 = 0;
            for face in 0..mesh.face_count() as u32 {
                total = total.saturating_add(mesh.face(face).map(|c| c.len() as u64).unwrap_or(0));
            }
            total
        }
    };
    for _ in 1..levels {
        faces = faces.saturating_mul(4);
        if faces > MAX_FACES as u64 {
            break;
        }
    }
    if faces > MAX_FACES as u64 {
        return Err(MeshError::InvalidParam(
            "subdivide：细分后的面数超过上限（100 万面），请降低 levels",
        ));
    }
    Ok(())
}

/// 按方案细分 `levels` 次，返回新网格（不改入参）。
///
/// `None` 或 `levels == 0` 原样返回副本（拷贝，不是引用）。
/// 细分后的面数估算超过 100 万面时返回 [`MeshError::InvalidParam`]，不硬吃内存。
pub fn subdivide(mesh: &Mesh, scheme: SubdivisionScheme, levels: u32) -> Result<Mesh> {
    if scheme.is_none() || levels == 0 {
        return Ok(mesh.clone());
    }
    check_face_budget(mesh, scheme, levels)?;
    let mut current = mesh.clone();
    for _ in 0..levels {
        current = match scheme {
            SubdivisionScheme::None => unreachable!("上面已提前返回"),
            SubdivisionScheme::CatmullClark => crate::catmull_clark::subdivide_once(&current)?,
            SubdivisionScheme::Loop => crate::loop_subdiv::subdivide_once(&current)?,
            SubdivisionScheme::Bilinear => bilinear_once(&current)?,
        };
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_scheme_is_none_and_has_usd_token() {
        assert_eq!(SubdivisionScheme::default(), SubdivisionScheme::None);
        assert_eq!(SubdivisionScheme::None.usd_token(), "none");
        assert_eq!(SubdivisionScheme::CatmullClark.usd_token(), "catmullClark");
        assert_eq!(SubdivisionScheme::Loop.usd_token(), "loop");
        assert_eq!(SubdivisionScheme::Bilinear.usd_token(), "bilinear");
        assert!(SubdivisionScheme::None.is_none());
        assert!(!SubdivisionScheme::Loop.is_none());
    }

    #[test]
    fn zero_levels_is_a_verbatim_copy() {
        let mesh = Mesh {
            points: vec![[1.0, 2.0, 3.0]],
            ..Mesh::new()
        };
        let copy = subdivide(&mesh, SubdivisionScheme::CatmullClark, 0).unwrap();
        assert_eq!(copy, mesh);
    }

    #[test]
    fn catmull_clark_multiplies_quad_faces_by_four_per_level() {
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
        let one = subdivide(&quad, SubdivisionScheme::CatmullClark, 1).unwrap();
        assert_eq!(one.face_count(), 4);
        let two = subdivide(&quad, SubdivisionScheme::CatmullClark, 2).unwrap();
        assert_eq!(two.face_count(), 16);
    }

    #[test]
    fn bilinear_is_a_linear_split_without_moving_corners() {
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
        let out = subdivide(&quad, SubdivisionScheme::Bilinear, 1).unwrap();
        assert_eq!(out.face_count(), 4);
        assert_eq!(out.vertex_count(), 9);
        // 角点不动。
        assert_eq!(out.points[0], [0.0, 0.0, 0.0]);
        assert_eq!(out.points[2], [1.0, 0.0, 1.0]);
        // 面心在 (0.5, 0, 0.5)。
        let center = out
            .points
            .iter()
            .find(|p| (p[0] - 0.5).abs() < 1e-12 && (p[2] - 0.5).abs() < 1e-12)
            .expect("应存在面心点");
        assert!(center[1].abs() < 1e-12);
        // 形状不变：面积还是 1。
        assert!((crate::measure::surface_area(&out).unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn loop_rejects_non_triangles_and_budget_guard_fires() {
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
            subdivide(&quad, SubdivisionScheme::Loop, 1),
            Err(MeshError::Unsupported(_))
        ));
        // 1 面 × 4^11 远超 100 万面上限 → 直接报 InvalidParam，不真去细分。
        assert!(matches!(
            subdivide(&quad, SubdivisionScheme::CatmullClark, 11),
            Err(MeshError::InvalidParam(_))
        ));
    }
}
