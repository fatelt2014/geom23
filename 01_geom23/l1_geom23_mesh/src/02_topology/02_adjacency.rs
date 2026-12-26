//! 邻接查询（`网格.md` §4 `topology`：按相连扩展选择要用到的一环 / 面环 / 边环）。
//!
//! 全部以 [`crate::topology::HalfedgeMesh`] 为输入，不重复扫扁平数组。
//!
//! 实现口径（自 V2 `mesh/geom/ops/topo.rs` 的邻接模型迁入，落到 V3 半边结构上）：
//! - 顶点的一环 / 面环按半边绕顶点转一圈枚举（`rot(h) = next(twin(h))`），每个相邻顶点 /
//!   相邻面恰好访问一次，天然去重；顺序即绕顶点一圈的顺序（与面绕序同向）；
//! - 边的两个面取边的代表半边及其对偶所属的面，边界边第二位为 `None`；
//! - 边环（循环边）跨四边面的「对边」推进（`next(next(h))`），遇到三角面或边界即止；
//!   从边两侧各走一遍并去重，回到起点边即闭合。

use crate::error::{MeshError, Result};
use crate::topology::HalfedgeMesh;

/// 绕顶点转一格：`h` 的出发点 `v` 的下一条出边。
///
/// 面内半边与边界半边都适用：`twin(h)` 是进入 `v` 的半边，它的 `next` 在所在环上
/// 从 `v` 出发（边界环由 `chain_boundary` 串好）。
fn rotate_around_origin(hmesh: &HalfedgeMesh, halfedge: u32) -> Option<u32> {
    let twin = hmesh.twin(halfedge)?;
    hmesh.next(twin)
}

/// 顶点的一环相邻顶点（绕顶点一圈的顺序，去重）。
///
/// `vertex` 越界返回 [`MeshError::IndexOutOfBounds`]；孤立顶点（没有出边）返回空表。
pub fn vertex_ring(hmesh: &HalfedgeMesh, vertex: u32) -> Result<Vec<u32>> {
    let vertex_count = hmesh.vertex_count();
    if vertex as usize >= vertex_count {
        return Err(MeshError::IndexOutOfBounds {
            context: "adjacency::vertex_ring",
            index: vertex as usize,
            len: vertex_count,
        });
    }
    let Some(start) = hmesh.halfedge_from(vertex) else {
        return Ok(Vec::new());
    };
    let mut ring = Vec::new();
    let mut current = start;
    for _ in 0..hmesh.halfedge_count() {
        if let Some(to) = hmesh.vertex_of(current) {
            if to != vertex && !ring.contains(&to) {
                ring.push(to);
            }
        }
        match rotate_around_origin(hmesh, current) {
            Some(next) if next != start => current = next,
            _ => break,
        }
    }
    Ok(ring)
}

/// 顶点的面环（共用该顶点的面，按绕顶点一圈的顺序，去重）。
///
/// `vertex` 越界返回 [`MeshError::IndexOutOfBounds`]；孤立顶点返回空表。
/// 边界顶点只列面内半边所属的面，挂在顶点上的边界半边（`face = None`）不占位。
pub fn face_ring(hmesh: &HalfedgeMesh, vertex: u32) -> Result<Vec<u32>> {
    let vertex_count = hmesh.vertex_count();
    if vertex as usize >= vertex_count {
        return Err(MeshError::IndexOutOfBounds {
            context: "adjacency::face_ring",
            index: vertex as usize,
            len: vertex_count,
        });
    }
    let Some(start) = hmesh.halfedge_from(vertex) else {
        return Ok(Vec::new());
    };
    let mut faces = Vec::new();
    let mut current = start;
    for _ in 0..hmesh.halfedge_count() {
        if let Some(face) = hmesh.face_of(current) {
            if !faces.contains(&face) {
                faces.push(face);
            }
        }
        match rotate_around_origin(hmesh, current) {
            Some(next) if next != start => current = next,
            _ => break,
        }
    }
    Ok(faces)
}

/// 边的两个面；边界边第二个位置为 `None`。
///
/// `edge` 越界返回 [`MeshError::IndexOutOfBounds`]。
pub fn edge_faces(hmesh: &HalfedgeMesh, edge: u32) -> Result<[Option<u32>; 2]> {
    let Some(halfedge) = hmesh.halfedge_of_edge(edge) else {
        return Err(MeshError::IndexOutOfBounds {
            context: "adjacency::edge_faces",
            index: edge as usize,
            len: hmesh.edge_count(),
        });
    };
    let first = hmesh.face_of(halfedge);
    let second = hmesh.twin(halfedge).and_then(|twin| hmesh.face_of(twin));
    Ok([first, second])
}

/// 面的一环相邻面（共边的面，去重）。
///
/// `face` 越界返回 [`MeshError::IndexOutOfBounds`]；全边界面的邻居表为空。
pub fn face_neighbors(hmesh: &HalfedgeMesh, face: u32) -> Result<Vec<u32>> {
    let Some(start) = hmesh.halfedge_of_face(face) else {
        return Err(MeshError::IndexOutOfBounds {
            context: "adjacency::face_neighbors",
            index: face as usize,
            len: hmesh.face_count(),
        });
    };
    let mut neighbors = Vec::new();
    let mut current = start;
    for _ in 0..hmesh.halfedge_count() {
        if let Some(twin) = hmesh.twin(current) {
            if let Some(other) = hmesh.face_of(twin) {
                if other != face && !neighbors.contains(&other) {
                    neighbors.push(other);
                }
            }
        }
        match hmesh.next(current) {
            Some(next) if next != start => current = next,
            _ => break,
        }
    }
    Ok(neighbors)
}

/// 半边所在面若是四边面，返回它与它相对的那条半边（同面内隔一条）；否则 `None`。
///
/// 三角面、多边形面（>4 边）与边界半边一律不走边环（V2 `topo` 口径：循环边只对四边面成立）。
fn opposite_in_quad(hmesh: &HalfedgeMesh, halfedge: u32) -> Option<u32> {
    let face = hmesh.face_of(halfedge)?;
    let first = hmesh.halfedge_of_face(face)?;
    let mut sides = 0usize;
    let mut current = first;
    loop {
        sides += 1;
        if sides > hmesh.halfedge_count() {
            return None;
        }
        match hmesh.next(current) {
            Some(next) if next != first => current = next,
            _ => break,
        }
    }
    if sides != 4 {
        return None;
    }
    let next = hmesh.next(halfedge)?;
    hmesh.next(next)
}

/// 边环：沿一组边连续推进时不拐弯的那串边（倒角 / 循环切割的选择基础）。
///
/// 从 `edge` 出发，在它两侧的四边面里各沿「对边」一路推进，回到起点边或遇边界 /
/// 非四边面即止；返回值第一个元素恒为 `edge` 本身。
/// `edge` 越界返回 [`MeshError::IndexOutOfBounds`]。
pub fn edge_ring(hmesh: &HalfedgeMesh, edge: u32) -> Result<Vec<u32>> {
    let Some(start) = hmesh.halfedge_of_edge(edge) else {
        return Err(MeshError::IndexOutOfBounds {
            context: "adjacency::edge_ring",
            index: edge as usize,
            len: hmesh.edge_count(),
        });
    };
    let mut ring = vec![edge];
    let limit = hmesh.edge_count().max(1);
    let mut seeds = vec![start];
    if let Some(twin) = hmesh.twin(start) {
        seeds.push(twin);
    }
    for seed in seeds {
        let mut current = seed;
        for _ in 0..limit {
            let Some(opposite) = opposite_in_quad(hmesh, current) else {
                break;
            };
            let Some(next_edge) = hmesh.edge_of(opposite) else {
                break;
            };
            if next_edge == edge {
                // 回到了起点边：环闭合。
                break;
            }
            if !ring.contains(&next_edge) {
                ring.push(next_edge);
            }
            let Some(cross) = hmesh.twin(opposite) else {
                break;
            };
            if hmesh.edge_of(cross) == Some(edge) {
                break;
            }
            current = cross;
        }
    }
    Ok(ring)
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

    fn two_quads() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [2.0, 0.0, 0.0],
                [2.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 1, 4, 5, 2],
            ..Mesh::new()
        }
    }

    /// 按顶点对找边号。
    fn edge_between(hmesh: &HalfedgeMesh, a: u32, b: u32) -> u32 {
        (0..hmesh.edge_count() as u32)
            .find(|&edge| hmesh.edge_vertices(edge) == Some((a.min(b), a.max(b))))
            .expect("边应存在")
    }

    #[test]
    fn quad_vertex_ring_and_face_ring() {
        let hmesh = HalfedgeMesh::build(&quad()).unwrap();
        assert_eq!(vertex_ring(&hmesh, 0).unwrap(), vec![1, 3]);
        assert_eq!(vertex_ring(&hmesh, 2).unwrap(), vec![3, 1]);
        assert_eq!(face_ring(&hmesh, 0).unwrap(), vec![0]);
        for vertex in 0..4 {
            assert_eq!(face_ring(&hmesh, vertex).unwrap(), vec![0]);
        }
    }

    #[test]
    fn shared_edge_has_two_faces_and_boundary_edges_have_one() {
        let hmesh = HalfedgeMesh::build(&two_triangles()).unwrap();
        let shared = edge_between(&hmesh, 1, 2);
        let faces = edge_faces(&hmesh, shared).unwrap();
        assert!(faces[0].is_some());
        assert!(faces[1].is_some());
        assert_ne!(faces[0], faces[1]);

        let boundary = edge_between(&hmesh, 0, 1);
        let faces = edge_faces(&hmesh, boundary).unwrap();
        assert!(faces[0].is_some());
        assert_eq!(faces[1], None);
    }

    #[test]
    fn rings_cover_all_neighbors_of_a_shared_vertex() {
        let hmesh = HalfedgeMesh::build(&two_triangles()).unwrap();
        let mut ring = vertex_ring(&hmesh, 1).unwrap();
        ring.sort_unstable();
        assert_eq!(ring, vec![0, 2, 3]);
        let mut faces = face_ring(&hmesh, 1).unwrap();
        faces.sort_unstable();
        assert_eq!(faces, vec![0, 1]);
    }

    #[test]
    fn face_neighbors_follow_shared_edges() {
        let hmesh = HalfedgeMesh::build(&two_triangles()).unwrap();
        assert_eq!(face_neighbors(&hmesh, 0).unwrap(), vec![1]);
        assert_eq!(face_neighbors(&hmesh, 1).unwrap(), vec![0]);

        let quad_mesh = HalfedgeMesh::build(&quad()).unwrap();
        assert!(face_neighbors(&quad_mesh, 0).unwrap().is_empty());
    }

    #[test]
    fn edge_ring_crosses_opposite_edges_of_quads() {
        let hmesh = HalfedgeMesh::build(&two_quads()).unwrap();
        let bottom = edge_between(&hmesh, 0, 1);
        let top = edge_between(&hmesh, 2, 3);
        let left = edge_between(&hmesh, 0, 3);
        let right = edge_between(&hmesh, 4, 5);
        let middle = edge_between(&hmesh, 1, 2);

        // 中间竖边：（左四边面的对边 = 左竖边）+（右四边面的对边 = 右竖边）
        let ring = edge_ring(&hmesh, middle).unwrap();
        assert_eq!(ring[0], middle);
        assert!(
            ring.contains(&left),
            "中间竖边应经四边面连到左竖边: {ring:?}"
        );
        assert!(
            ring.contains(&right),
            "中间竖边应经四边面连到右竖边: {ring:?}"
        );
        assert_eq!(ring.len(), 3);

        // 底边：所在四边面的对边是顶边；对偶一侧是边界，不再往外走。
        let ring = edge_ring(&hmesh, bottom).unwrap();
        assert_eq!(ring, vec![bottom, top]);
    }

    #[test]
    fn out_of_range_indices_are_reported() {
        let hmesh = HalfedgeMesh::build(&quad()).unwrap();
        assert!(matches!(
            vertex_ring(&hmesh, 99),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
        assert!(matches!(
            face_ring(&hmesh, 99),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
        assert!(matches!(
            edge_faces(&hmesh, 99),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
        assert!(matches!(
            edge_ring(&hmesh, 99),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
        assert!(matches!(
            face_neighbors(&hmesh, 99),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn isolated_vertex_has_empty_adjacency() {
        let mesh = Mesh {
            points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![1, 2, 3],
            ..Mesh::new()
        };
        let hmesh = HalfedgeMesh::build(&mesh).unwrap();
        assert!(vertex_ring(&hmesh, 0).unwrap().is_empty());
        assert!(face_ring(&hmesh, 0).unwrap().is_empty());
    }
}
