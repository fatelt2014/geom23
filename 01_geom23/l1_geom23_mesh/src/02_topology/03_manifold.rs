//! 流形检查（`网格.md` §3 `topology`：半边结构、邻接、流形检查）。
//!
//! 判据（自 V2 `mesh/geom/ops/topo.rs` 的「边→面邻接」口径迁入）：
//! - 一条边最多被两个面共用：恰好 1 个面是边界边，≥3 个面是非流形边；
//! - 顶点周围的面首尾相连成**单环**：绕顶点一圈的半边数必须等于该顶点全部出边数
//!   （两圈及以上 = 蝴蝶结顶点，非流形）。
//!
//! [`HalfedgeMesh::build`] 已经拒绝「同一有向边被两个面同向使用」；本文件是对建好的
//! 结构做体检（不重建结构），边界边、孤立顶点原样计数。

use crate::error::{MeshError, Result};
use crate::topology::HalfedgeMesh;

/// 流形检查结果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ManifoldReport {
    /// 边界边数（只有一个面）。
    pub boundary_edges: usize,
    /// 非流形边数（三个及以上面共用）。
    pub non_manifold_edges: usize,
    /// 非流形顶点数（面环断开或多环）。
    pub non_manifold_vertices: usize,
}

impl ManifoldReport {
    /// 没有边界边（闭合实体）。
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.boundary_edges == 0
    }

    /// 既无非流形边也无非流形顶点。
    #[must_use]
    pub fn is_manifold(&self) -> bool {
        self.non_manifold_edges == 0 && self.non_manifold_vertices == 0
    }

    /// 闭合且流形（可做体积、布尔、雕刻保护）。
    #[must_use]
    pub fn is_solid(&self) -> bool {
        self.is_closed() && self.is_manifold()
    }
}

/// 一条边挂着的面数（0 / 1 / 2；半边结构表达不了 3 个以上，但计数口径按实际面数走）。
fn edge_face_count(hmesh: &HalfedgeMesh, edge: u32) -> usize {
    let Some(halfedge) = hmesh.halfedge_of_edge(edge) else {
        return 0;
    };
    let mut count = usize::from(hmesh.face_of(halfedge).is_some());
    if let Some(twin) = hmesh.twin(halfedge) {
        count += usize::from(hmesh.face_of(twin).is_some());
    }
    count
}

/// 从 `start` 出发绕顶点一圈能访问到的不同半边数。
///
/// 单环扇面时等于该顶点全部出边数；断环（走不回起点）或多环时更少。
fn fan_size(hmesh: &HalfedgeMesh, start: u32) -> usize {
    let limit = hmesh.halfedge_count();
    let mut visited: Vec<u32> = Vec::new();
    let mut current = start;
    for _ in 0..limit {
        if visited.contains(&current) {
            break;
        }
        visited.push(current);
        let Some(twin) = hmesh.twin(current) else {
            break;
        };
        let Some(next) = hmesh.next(twin) else {
            break;
        };
        current = next;
    }
    visited.len()
}

/// 检查整份网格的流形性。
pub fn check(hmesh: &HalfedgeMesh) -> Result<ManifoldReport> {
    let mut report = ManifoldReport::default();
    for edge in 0..hmesh.edge_count() as u32 {
        match edge_face_count(hmesh, edge) {
            1 => report.boundary_edges += 1,
            count if count > 2 => report.non_manifold_edges += 1,
            _ => {}
        }
    }

    // 每个顶点的出边总数（`origin_of == vertex` 的半边条数），一次扫描 O(H)。
    let mut outgoing = vec![0usize; hmesh.vertex_count()];
    for halfedge in 0..hmesh.halfedge_count() as u32 {
        if let Some(origin) = hmesh.origin_of(halfedge) {
            if let Some(slot) = outgoing.get_mut(origin as usize) {
                *slot += 1;
            }
        }
    }
    for (vertex, &total) in outgoing.iter().enumerate() {
        if total == 0 {
            // 孤立顶点：没有面可谈流形，不计数。
            continue;
        }
        match hmesh.halfedge_from(vertex as u32) {
            None => report.non_manifold_vertices += 1,
            Some(start) => {
                if fan_size(hmesh, start) != total {
                    report.non_manifold_vertices += 1;
                }
            }
        }
    }
    Ok(report)
}

/// 检查一条边是否非流形（面数 > 2）。
///
/// `edge` 越界返回 [`MeshError::IndexOutOfBounds`]。
pub fn check_edge(hmesh: &HalfedgeMesh, edge: u32) -> Result<bool> {
    let edge_count = hmesh.edge_count();
    if edge as usize >= edge_count {
        return Err(MeshError::IndexOutOfBounds {
            context: "manifold::check_edge",
            index: edge as usize,
            len: edge_count,
        });
    }
    Ok(edge_face_count(hmesh, edge) > 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Mesh;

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

    fn two_triangles() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![3, 3],
            face_vertex_indices: vec![0, 2, 1, 1, 2, 3],
            ..Mesh::new()
        }
    }

    /// 两个三角形只在顶点 0 相接（蝴蝶结顶点：顶点周围两圈扇面）。
    fn bowtie() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [-1.0, 0.0, 0.0],
                [0.0, 0.0, -1.0],
            ],
            face_vertex_counts: vec![3, 3],
            face_vertex_indices: vec![0, 1, 2, 0, 3, 4],
            ..Mesh::new()
        }
    }

    #[test]
    fn open_quad_is_manifold_with_four_boundary_edges() {
        let hmesh = HalfedgeMesh::build(&quad()).unwrap();
        let report = check(&hmesh).unwrap();
        assert_eq!(report.boundary_edges, 4);
        assert_eq!(report.non_manifold_edges, 0);
        assert_eq!(report.non_manifold_vertices, 0);
        assert!(report.is_manifold());
        assert!(!report.is_closed());
        assert!(!report.is_solid());
        for edge in 0..hmesh.edge_count() as u32 {
            assert!(!check_edge(&hmesh, edge).unwrap());
        }
    }

    #[test]
    fn two_triangles_share_one_edge_and_keep_four_boundary_edges() {
        let hmesh = HalfedgeMesh::build(&two_triangles()).unwrap();
        let report = check(&hmesh).unwrap();
        assert_eq!(report.boundary_edges, 4);
        assert_eq!(report.non_manifold_edges, 0);
        assert_eq!(report.non_manifold_vertices, 0);
    }

    #[test]
    fn bowtie_vertex_is_reported_as_non_manifold() {
        let hmesh = HalfedgeMesh::build(&bowtie()).unwrap();
        let report = check(&hmesh).unwrap();
        assert_eq!(report.non_manifold_vertices, 1, "顶点 0 是两圈扇面");
        assert_eq!(report.non_manifold_edges, 0);
        assert_eq!(report.boundary_edges, 6);
        assert!(!report.is_manifold());
    }

    #[test]
    fn out_of_range_edge_is_reported() {
        let hmesh = HalfedgeMesh::build(&quad()).unwrap();
        assert!(matches!(
            check_edge(&hmesh, 99),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn empty_report_is_solid() {
        let report = ManifoldReport::default();
        assert!(report.is_closed());
        assert!(report.is_manifold());
        assert!(report.is_solid());
    }

    #[test]
    fn boundary_or_non_manifold_breaks_solidity() {
        let open = ManifoldReport {
            boundary_edges: 4,
            ..ManifoldReport::default()
        };
        assert!(!open.is_closed());
        assert!(open.is_manifold());
        assert!(!open.is_solid());

        let bad = ManifoldReport {
            non_manifold_edges: 1,
            ..ManifoldReport::default()
        };
        assert!(bad.is_closed());
        assert!(!bad.is_manifold());
        assert!(!bad.is_solid());
    }
}
