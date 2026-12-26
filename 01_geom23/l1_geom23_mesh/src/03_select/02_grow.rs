//! 按相连扩展选择（`网格.md` §4 `select`：按相连扩展、选择历史）。
//!
//! 全部以 [`crate::topology::HalfedgeMesh`] 的邻接为基础，不自己扫面。
//!
//! 实现口径（V2 `mesh/edit/select.rs` 的按相连扩展迁入，落到 V3 `Selection` / `HalfedgeMesh` 上）：
//! - `grow` / `shrink` 只改所选模式对应的集合，其余两个集合原样保留；
//! - `grow`：点加一环邻点；边加共端点的边；面加共边的面；
//! - `shrink`：grow 的逆——只保留「自己的全部邻居都在选择集里」的元素；
//! - `edge_loop` 直接走 [`crate::adjacency::edge_ring`]；`face_loop` 沿种子面首条半边所在的
//!   一对对边展开（四边面才有环，三角面 / 多边形面只返回种子面本身）；
//! - `linked`：取选择集所在连通分量的整块，结果只含该模式的集合（其余两集为空）。

use crate::adjacency::{edge_ring, face_neighbors, vertex_ring};
use crate::error::{MeshError, Result};
use crate::select::{IdSet, SelectMode, Selection};
use crate::topology::HalfedgeMesh;

/// 该模式的元素总数（越界校验用）。
fn element_count(hmesh: &HalfedgeMesh, mode: SelectMode) -> usize {
    match mode {
        SelectMode::Vertex => hmesh.vertex_count(),
        SelectMode::Edge => hmesh.edge_count(),
        SelectMode::Face => hmesh.face_count(),
    }
}

/// 选择集里该模式的编号必须在范围内。
fn ensure_in_range(
    hmesh: &HalfedgeMesh,
    ids: &IdSet,
    mode: SelectMode,
    context: &'static str,
) -> Result<()> {
    let len = element_count(hmesh, mode);
    if let Some(&bad) = ids.iter().find(|&&id| id as usize >= len) {
        return Err(MeshError::IndexOutOfBounds {
            context,
            index: bad as usize,
            len,
        });
    }
    Ok(())
}

/// 顶点 → 挂在该顶点上的边（一条边挂两个端点）。
fn vertex_edges(hmesh: &HalfedgeMesh) -> Vec<Vec<u32>> {
    let mut table = vec![Vec::new(); hmesh.vertex_count()];
    for edge in 0..hmesh.edge_count() as u32 {
        let Some((a, b)) = hmesh.edge_vertices(edge) else {
            continue;
        };
        if let Some(slot) = table.get_mut(a as usize) {
            slot.push(edge);
        }
        if let Some(slot) = table.get_mut(b as usize) {
            slot.push(edge);
        }
    }
    table
}

/// 门外扩一环（Ctrl + 加选相连元素）。
///
/// 所选模式之外的集合原样保留；空选择集返回空扩展（不报错）。
/// 选择集含越界编号返回 [`MeshError::IndexOutOfBounds`]。
pub fn grow(hmesh: &HalfedgeMesh, selection: &Selection, mode: SelectMode) -> Result<Selection> {
    let ids = selection.ids(mode);
    ensure_in_range(hmesh, ids, mode, "grow::grow")?;
    let mut result = selection.clone();
    match mode {
        SelectMode::Vertex => {
            for &vertex in ids.iter() {
                for neighbor in vertex_ring(hmesh, vertex)? {
                    result.vertices.insert(neighbor);
                }
            }
        }
        SelectMode::Edge => {
            let incidence = vertex_edges(hmesh);
            for &edge in ids.iter() {
                let Some((a, b)) = hmesh.edge_vertices(edge) else {
                    continue;
                };
                for start in [a, b] {
                    if let Some(edges) = incidence.get(start as usize) {
                        for &next in edges {
                            result.edges.insert(next);
                        }
                    }
                }
            }
        }
        SelectMode::Face => {
            for &face in ids.iter() {
                for neighbor in face_neighbors(hmesh, face)? {
                    result.faces.insert(neighbor);
                }
            }
        }
    }
    Ok(result)
}

/// 向内收一环（扩展的逆操作）。
///
/// 只保留「自己的全部邻居都在选择集里」的元素：点看一环邻点，边看两个端点上挂的全部边，
/// 面看共边的相邻面。空选择集返回空（不报错）；越界编号返回 [`MeshError::IndexOutOfBounds`]。
pub fn shrink(hmesh: &HalfedgeMesh, selection: &Selection, mode: SelectMode) -> Result<Selection> {
    let ids = selection.ids(mode);
    ensure_in_range(hmesh, ids, mode, "grow::shrink")?;
    let mut result = selection.clone();
    match mode {
        SelectMode::Vertex => {
            let mut kept = IdSet::new();
            for &vertex in ids.iter() {
                let ring = vertex_ring(hmesh, vertex)?;
                if ring.iter().all(|neighbor| ids.contains(*neighbor)) {
                    kept.insert(vertex);
                }
            }
            result.vertices = kept;
        }
        SelectMode::Edge => {
            let incidence = vertex_edges(hmesh);
            let mut kept = IdSet::new();
            for &edge in ids.iter() {
                let Some((a, b)) = hmesh.edge_vertices(edge) else {
                    continue;
                };
                let mut all_selected = true;
                for start in [a, b] {
                    if let Some(edges) = incidence.get(start as usize) {
                        if !edges.iter().all(|neighbor| ids.contains(*neighbor)) {
                            all_selected = false;
                            break;
                        }
                    }
                }
                if all_selected {
                    kept.insert(edge);
                }
            }
            result.edges = kept;
        }
        SelectMode::Face => {
            let mut kept = IdSet::new();
            for &face in ids.iter() {
                let neighbors = face_neighbors(hmesh, face)?;
                if neighbors.iter().all(|neighbor| ids.contains(*neighbor)) {
                    kept.insert(face);
                }
            }
            result.faces = kept;
        }
    }
    Ok(result)
}

/// 由当前元素求边环（循环边选择的基础）。
pub fn edge_loop(hmesh: &HalfedgeMesh, seed: u32) -> Result<Vec<u32>> {
    edge_ring(hmesh, seed)
}

/// 面所在面若是四边面，返回 `halfedge` 在它所在面内的对边（同面内隔一条）。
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

/// 由当前元素求面环（循环面选择的基础）。
///
/// 口径：以种子面首条半边 `h0` 为进入边，沿 `h0` 所在的那一对对边（`h0` 与它的对边）
/// 向两侧展开——跨对边进入相邻四边面后，在相邻面里接着跨「进入边的对边」。
/// 三角面、多边形面（>4 边）以及边界都止步；返回第一个元素恒为 `seed`。
/// `seed` 越界返回 [`MeshError::IndexOutOfBounds`]。
pub fn face_loop(hmesh: &HalfedgeMesh, seed: u32) -> Result<Vec<u32>> {
    let Some(start) = hmesh.halfedge_of_face(seed) else {
        return Err(MeshError::IndexOutOfBounds {
            context: "grow::face_loop",
            index: seed as usize,
            len: hmesh.face_count(),
        });
    };
    if opposite_in_quad(hmesh, start).is_none() {
        return Ok(vec![seed]);
    }
    let mut faces = vec![seed];
    let limit = hmesh.face_count().max(1);

    // 正向：跨 start 的对边出去。
    let mut entry = start;
    for _ in 0..limit {
        let Some(exit) = opposite_in_quad(hmesh, entry) else {
            break;
        };
        let Some(twin) = hmesh.twin(exit) else {
            break;
        };
        let Some(next_face) = hmesh.face_of(twin) else {
            break;
        };
        if next_face == seed || faces.contains(&next_face) {
            break;
        }
        faces.push(next_face);
        entry = twin;
    }

    // 反向：跨 start 本身（它的对偶所在的面）出去。
    if let Some(twin) = hmesh.twin(start) {
        if let Some(first_face) = hmesh.face_of(twin) {
            if first_face != seed && !faces.contains(&first_face) {
                faces.push(first_face);
                let mut entry = twin;
                for _ in 0..limit {
                    let Some(exit) = opposite_in_quad(hmesh, entry) else {
                        break;
                    };
                    let Some(next_twin) = hmesh.twin(exit) else {
                        break;
                    };
                    let Some(next_face) = hmesh.face_of(next_twin) else {
                        break;
                    };
                    if next_face == seed || faces.contains(&next_face) {
                        break;
                    }
                    faces.push(next_face);
                    entry = next_twin;
                }
            }
        }
    }
    Ok(faces)
}

/// 选到相连的整块（连通分量）。
///
/// 结果只填所选模式的集合（其余两个集合为空）；空选择集返回空结果。
/// 越界编号返回 [`MeshError::IndexOutOfBounds`]。
pub fn linked(hmesh: &HalfedgeMesh, selection: &Selection, mode: SelectMode) -> Result<Selection> {
    let ids = selection.ids(mode);
    ensure_in_range(hmesh, ids, mode, "grow::linked")?;
    let mut result = Selection::new();
    if ids.is_empty() {
        return Ok(result);
    }
    let incidence = if mode == SelectMode::Edge {
        vertex_edges(hmesh)
    } else {
        Vec::new()
    };
    let mut visited = IdSet::new();
    let mut stack: Vec<u32> = ids.iter().copied().collect();
    while let Some(current) = stack.pop() {
        if !visited.insert(current) {
            continue;
        }
        result.ids_mut(mode).insert(current);
        let neighbors: Vec<u32> = match mode {
            SelectMode::Vertex => vertex_ring(hmesh, current)?,
            SelectMode::Face => face_neighbors(hmesh, current)?,
            SelectMode::Edge => {
                let mut around = Vec::new();
                if let Some((a, b)) = hmesh.edge_vertices(current) {
                    for start in [a, b] {
                        if let Some(edges) = incidence.get(start as usize) {
                            around.extend_from_slice(edges);
                        }
                    }
                }
                around
            }
        };
        for neighbor in neighbors {
            if !visited.contains(neighbor) {
                stack.push(neighbor);
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad() -> crate::mesh::Mesh {
        crate::mesh::Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..crate::mesh::Mesh::new()
        }
    }

    /// 两个四边面左右并排，共用边 (1,2)。
    fn two_quads() -> crate::mesh::Mesh {
        crate::mesh::Mesh {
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
            ..crate::mesh::Mesh::new()
        }
    }

    /// 两个四边面上下叠放，共用边 (2,3)：种子面 A 的首条半边 0→1 的对边 2→3 正好跨到 C。
    fn stacked_quads() -> crate::mesh::Mesh {
        crate::mesh::Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 2.0],
                [0.0, 0.0, 2.0],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 3, 2, 4, 5],
            ..crate::mesh::Mesh::new()
        }
    }

    /// 两块互不相连的四边面（0..=3 与 4..=7）。
    fn two_islands() -> crate::mesh::Mesh {
        crate::mesh::Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [10.0, 0.0, 0.0],
                [11.0, 0.0, 0.0],
                [11.0, 0.0, 1.0],
                [10.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 5, 6, 7],
            ..crate::mesh::Mesh::new()
        }
    }

    fn vertex_selection(ids: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.vertices = IdSet::from_slice(ids);
        selection
    }

    fn face_selection(ids: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.faces = IdSet::from_slice(ids);
        selection
    }

    #[test]
    fn grow_vertex_adds_one_ring_neighbors() {
        let hmesh = HalfedgeMesh::build(&quad()).unwrap();
        let selection = vertex_selection(&[0]);
        let grown = grow(&hmesh, &selection, SelectMode::Vertex).unwrap();
        assert_eq!(grown.vertices.as_slice(), &[0, 1, 3]);
    }

    #[test]
    fn shrink_vertex_keeps_only_vertices_with_all_neighbors_selected() {
        let hmesh = HalfedgeMesh::build(&quad()).unwrap();
        let all = vertex_selection(&[0, 1, 2, 3]);
        let kept = shrink(&hmesh, &all, SelectMode::Vertex).unwrap();
        assert_eq!(kept.vertices.as_slice(), &[0, 1, 2, 3]);

        // 去掉 2：顶点 1 的邻点是 {0,2}、3 的邻点是 {2,0}，都不是全部在集合里；只剩 0。
        let partial = vertex_selection(&[0, 1, 3]);
        let kept = shrink(&hmesh, &partial, SelectMode::Vertex).unwrap();
        assert_eq!(kept.vertices.as_slice(), &[0]);
    }

    #[test]
    fn grow_and_shrink_faces_follow_shared_edges() {
        let hmesh = HalfedgeMesh::build(&two_quads()).unwrap();
        let grown = grow(&hmesh, &face_selection(&[0]), SelectMode::Face).unwrap();
        assert_eq!(grown.faces.as_slice(), &[0, 1]);
        assert_eq!(grown.vertices.len(), 0, "其余模式的集合保持原样");

        // 两个面一块选：各自的邻居都在集合里 → 收一环不动。
        let kept = shrink(&hmesh, &face_selection(&[0, 1]), SelectMode::Face).unwrap();
        assert_eq!(kept.faces.as_slice(), &[0, 1]);
        // 只选一个面：它的邻居面没选 → 收没了。
        let kept = shrink(&hmesh, &face_selection(&[0]), SelectMode::Face).unwrap();
        assert!(kept.faces.is_empty());
    }

    #[test]
    fn grow_edges_adds_edges_sharing_endpoints() {
        let hmesh = HalfedgeMesh::build(&two_quads()).unwrap();
        let middle = (0..hmesh.edge_count() as u32)
            .find(|&edge| hmesh.edge_vertices(edge) == Some((1, 2)))
            .unwrap();
        let mut selection = Selection::new();
        selection.edges = IdSet::from_slice(&[middle]);
        let grown = grow(&hmesh, &selection, SelectMode::Edge).unwrap();
        // 中间竖边的两个端点 1、2 各挂 3 条边，去重后是 5 条（中间边 + 四条邻边）。
        assert_eq!(grown.edges.len(), 5);
        assert!(grown.edges.contains(middle));
        // 收一环回去：只剩中间边。
        let kept = shrink(&hmesh, &grown, SelectMode::Edge).unwrap();
        assert!(kept.edges.contains(middle));
        assert!(kept.edges.len() < grown.edges.len());
    }

    #[test]
    fn edge_loop_matches_edge_ring() {
        let hmesh = HalfedgeMesh::build(&two_quads()).unwrap();
        let middle = (0..hmesh.edge_count() as u32)
            .find(|&edge| hmesh.edge_vertices(edge) == Some((1, 2)))
            .unwrap();
        assert_eq!(
            edge_loop(&hmesh, middle).unwrap(),
            crate::adjacency::edge_ring(&hmesh, middle).unwrap()
        );
    }

    #[test]
    fn face_loop_walks_across_the_opposite_edge_pair() {
        let hmesh = HalfedgeMesh::build(&stacked_quads()).unwrap();
        // 种子面 0 的首条半边 0→1 在底边，它的对边 2→3 与面 1 共用 → 面环 = [0, 1]。
        assert_eq!(face_loop(&hmesh, 0).unwrap(), vec![0, 1]);
        assert_eq!(face_loop(&hmesh, 1).unwrap(), vec![1, 0]);

        // 三角面没有面环，只返回种子面本身。
        let tri = crate::mesh::Mesh {
            points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..crate::mesh::Mesh::new()
        };
        let hmesh = HalfedgeMesh::build(&tri).unwrap();
        assert_eq!(face_loop(&hmesh, 0).unwrap(), vec![0]);
    }

    #[test]
    fn linked_selects_the_whole_connected_component() {
        let hmesh = HalfedgeMesh::build(&two_islands()).unwrap();
        let linked_vertices = linked(&hmesh, &vertex_selection(&[0]), SelectMode::Vertex).unwrap();
        assert_eq!(linked_vertices.vertices.as_slice(), &[0, 1, 2, 3]);

        let linked_faces = linked(&hmesh, &face_selection(&[1]), SelectMode::Face).unwrap();
        assert_eq!(linked_faces.faces.as_slice(), &[1]);
    }

    #[test]
    fn empty_selection_grows_to_nothing_and_out_of_range_is_reported() {
        let hmesh = HalfedgeMesh::build(&quad()).unwrap();
        let empty = Selection::new();
        assert!(grow(&hmesh, &empty, SelectMode::Vertex).unwrap().is_empty());
        assert!(shrink(&hmesh, &empty, SelectMode::Face).unwrap().is_empty());
        assert!(linked(&hmesh, &empty, SelectMode::Edge).unwrap().is_empty());

        assert!(matches!(
            grow(&hmesh, &vertex_selection(&[99]), SelectMode::Vertex),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
        assert!(matches!(
            edge_loop(&hmesh, 99),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
        assert!(matches!(
            face_loop(&hmesh, 99),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
    }
}
