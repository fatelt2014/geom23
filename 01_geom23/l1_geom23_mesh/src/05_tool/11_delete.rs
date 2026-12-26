//! 删点、删边、删面（`网格.md` §7）：删除并清理孤立元素。
//!
//! 实现口径（落到 V3 契约 `Mesh` 的扁平数组上，面是唯一拓扑载体）：
//! - 删面：把选中的面整段从 `face_vertex_indices` 里去掉；
//! - 删边：边由「相邻两顶点在同一条面环里」承载——删一条边 = 去掉用到这条边的面（两条端点相邻出现在面环里）；
//! - 删点：去掉用到该点的所有面，点本身一并从 `points` 里删；
//! - `cleanup` 为真时把没被任何面引用的孤立顶点也清掉（删点目标下选中的点始终会清掉，不由 `cleanup` 决定）；
//! - 顶点表压紧后其余顶点的编号前移，`removed_vertices` / `removed_faces` / `removed_edges` 记的是**删前编号**；
//! - 输出不保留法线 / UV / 切线 / primvar（顶点表变了，旧属性会错位）。

use std::collections::HashSet;

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::select::{SelectMode, Selection};
use crate::tool::{EmptyPreview, MeshTool, ToolResult};
use crate::topology::HalfedgeMesh;

/// 删除工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Delete;

/// 删除参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeleteParams {
    /// 删哪种元素：由选择集里对应集合给编号。
    pub target: SelectMode,
    /// 删完是否清理孤立顶点（没有面引用且没有边连接）。
    pub cleanup: bool,
}

impl Default for DeleteParams {
    fn default() -> Self {
        Self {
            target: SelectMode::Face,
            cleanup: true,
        }
    }
}

/// 删除后的新网格 + 工具产物。
struct Outcome {
    mesh: Mesh,
    result: ToolResult,
}

/// 一条边在某个面的面环里是否相邻出现（无向）。
fn face_uses_edge(corners: &[u32], a: u32, b: u32) -> bool {
    let len = corners.len();
    (0..len).any(|slot| {
        let x = corners[slot];
        let y = corners[(slot + 1) % len];
        (x == a && y == b) || (x == b && y == a)
    })
}

/// 按参数跑一遍删除（不改入参）。
fn plan(mesh: &Mesh, selection: &Selection, params: &DeleteParams) -> Result<Outcome> {
    let ids = selection.ids(params.target);
    if ids.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let vertex_count = mesh.vertex_count();
    let face_count = mesh.face_count();

    // 先做范围校验，再算要删的面。
    let mut edge_pairs: Vec<(u32, u32)> = Vec::new();
    match params.target {
        SelectMode::Vertex => {
            if let Some(&bad) = ids.iter().find(|&&id| id as usize >= vertex_count) {
                return Err(MeshError::IndexOutOfBounds {
                    context: "delete：顶点号越界",
                    index: bad as usize,
                    len: vertex_count,
                });
            }
        }
        SelectMode::Edge => {
            let hmesh = HalfedgeMesh::build(mesh)?;
            if let Some(&bad) = ids.iter().find(|&&id| id as usize >= hmesh.edge_count()) {
                return Err(MeshError::IndexOutOfBounds {
                    context: "delete：边号越界",
                    index: bad as usize,
                    len: hmesh.edge_count(),
                });
            }
            for &edge in ids.as_slice() {
                let (a, b) = hmesh
                    .edge_vertices(edge)
                    .ok_or(MeshError::InvalidParam("delete：边号越界"))?;
                edge_pairs.push((a, b));
            }
        }
        SelectMode::Face => {
            if let Some(&bad) = ids.iter().find(|&&id| id as usize >= face_count) {
                return Err(MeshError::IndexOutOfBounds {
                    context: "delete：面号越界",
                    index: bad as usize,
                    len: face_count,
                });
            }
        }
    }

    let mut kept_faces: Vec<Vec<u32>> = Vec::new();
    let mut removed_faces: Vec<u32> = Vec::new();
    for face in 0..face_count as u32 {
        let corners = mesh.face(face)?;
        let drop = match params.target {
            SelectMode::Face => ids.contains(face),
            SelectMode::Vertex => corners.iter().any(|v| ids.contains(*v)),
            SelectMode::Edge => edge_pairs
                .iter()
                .any(|&(a, b)| face_uses_edge(corners, a, b)),
        };
        if drop {
            removed_faces.push(face);
        } else {
            kept_faces.push(corners.to_vec());
        }
    }

    // 顶点清理：删点目标下选中的点必删；cleanup 为真时顺带清没被面引用的孤立点。
    let mut used = vec![false; vertex_count];
    for face in &kept_faces {
        for &vertex in face {
            if let Some(slot) = used.get_mut(vertex as usize) {
                *slot = true;
            }
        }
    }
    let removed_set: HashSet<u32> = (0..vertex_count as u32)
        .filter(|&vertex| {
            let forced = params.target == SelectMode::Vertex && ids.contains(vertex);
            let orphan = !used[vertex as usize];
            forced || (params.cleanup && orphan)
        })
        .collect();
    let mut removed_vertices: Vec<u32> = removed_set.iter().copied().collect();
    removed_vertices.sort_unstable();

    // 被删的点不能还被保留下来的面引用（删点目标已把所有碰到它的面去掉，这里做兜底）。
    if kept_faces
        .iter()
        .any(|face| face.iter().any(|v| removed_set.contains(v)))
    {
        return Err(MeshError::InvalidParam(
            "delete：保留下来的面仍引用被删的顶点",
        ));
    }

    // 压紧顶点表。
    let mut remap = vec![0u32; vertex_count];
    let mut points: Vec<[f64; 3]> =
        Vec::with_capacity(vertex_count.saturating_sub(removed_set.len()));
    for vertex in 0..vertex_count as u32 {
        if removed_set.contains(&vertex) {
            continue;
        }
        remap[vertex as usize] = points.len() as u32;
        points.push(mesh.points[vertex as usize]);
    }

    let mut counts: Vec<u32> = Vec::with_capacity(kept_faces.len());
    let mut indices: Vec<u32> = Vec::new();
    for face in &kept_faces {
        counts.push(face.len() as u32);
        for &vertex in face {
            indices.push(remap[vertex as usize]);
        }
    }
    let new_mesh = Mesh {
        points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&new_mesh)?;

    let result = ToolResult {
        removed_vertices,
        removed_edges: if params.target == SelectMode::Edge {
            ids.as_slice().to_vec()
        } else {
            Vec::new()
        },
        removed_faces,
        revision: new_mesh.revision,
        ..ToolResult::default()
    };
    Ok(Outcome {
        mesh: new_mesh,
        result,
    })
}

impl MeshTool for Delete {
    type Params = DeleteParams;
    type Preview = EmptyPreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        let _ = plan(mesh, selection, params)?;
        Ok(EmptyPreview)
    }

    fn apply(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<ToolResult> {
        let mut outcome = plan(mesh, selection, params)?;
        let revision = outcome.mesh.touch();
        outcome.result.revision = revision;
        *mesh = outcome.mesh;
        Ok(outcome.result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::SelectOp;

    fn cube() -> Mesh {
        crate::cube::build(&crate::cube::CubeSpec::default()).unwrap()
    }

    fn selection_of(mode: SelectMode, ids: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.apply(mode, SelectOp::Set, ids);
        selection
    }

    #[test]
    fn delete_defaults_to_faces_with_cleanup() {
        let params = DeleteParams::default();
        assert_eq!(params.target, SelectMode::Face);
        assert!(params.cleanup);
    }

    #[test]
    fn deleting_a_face_leaves_the_rest_of_the_cube_intact() {
        let mut mesh = cube();
        let selection = selection_of(SelectMode::Face, &[0]);
        let result = Delete
            .apply(&mut mesh, &selection, &DeleteParams::default())
            .unwrap();
        assert_eq!(mesh.face_count(), 5);
        // 立方体每个顶点挂 3 个面，删 1 个面后仍然都被引用 → 8 个点都在。
        assert_eq!(mesh.vertex_count(), 8);
        assert_eq!(result.removed_faces, vec![0]);
        assert!(result.removed_vertices.is_empty());
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn deleting_a_vertex_removes_its_faces_and_the_vertex_itself() {
        let mut mesh = cube();
        let selection = selection_of(SelectMode::Vertex, &[0]);
        let result = Delete
            .apply(
                &mut mesh,
                &selection,
                &DeleteParams {
                    target: SelectMode::Vertex,
                    cleanup: true,
                },
            )
            .unwrap();
        // 立方体每个顶点挂 3 个面 → 剩 3 面；顶点 0 必删，其他点仍被引用。
        assert_eq!(mesh.face_count(), 3);
        assert_eq!(mesh.vertex_count(), 7);
        assert_eq!(result.removed_faces.len(), 3);
        assert_eq!(result.removed_vertices, vec![0]);
        crate::validate::validate(&mesh).unwrap();

        // cleanup 关闭：选中的点仍删，只是不清别的孤立点。
        let mut mesh = cube();
        let result = Delete
            .apply(
                &mut mesh,
                &selection,
                &DeleteParams {
                    target: SelectMode::Vertex,
                    cleanup: false,
                },
            )
            .unwrap();
        assert_eq!(mesh.vertex_count(), 7);
        assert_eq!(result.removed_vertices, vec![0]);
    }

    #[test]
    fn deleting_an_edge_removes_the_faces_using_it() {
        let mut mesh = cube();
        let hmesh = HalfedgeMesh::build(&mesh).unwrap();
        let edge = 0;
        let (a, b) = hmesh.edge_vertices(edge).unwrap();
        let selection = selection_of(SelectMode::Edge, &[edge]);
        let result = Delete
            .apply(
                &mut mesh,
                &selection,
                &DeleteParams {
                    target: SelectMode::Edge,
                    cleanup: true,
                },
            )
            .unwrap();
        // 闭合流形每条边挂两个面 → 删 2 个面。
        assert_eq!(mesh.face_count(), 4);
        assert_eq!(result.removed_faces.len(), 2);
        assert_eq!(result.removed_edges, vec![edge]);
        // 删掉的两个面不能再引用这条边。
        for face in 0..4 {
            let corners = mesh.face(face).unwrap();
            assert!(!corners
                .windows(2)
                .any(|pair| { (pair[0] == a && pair[1] == b) || (pair[0] == b && pair[1] == a) }));
        }
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn cleanup_removes_orphan_vertices_when_enabled() {
        // 两个不相连的三角形：删一个面后它的 3 个顶点成孤立点。
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [5.0, 0.0, 0.0],
                [6.0, 0.0, 0.0],
                [5.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![3, 3],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 5],
            ..Mesh::new()
        };
        let selection = selection_of(SelectMode::Face, &[0]);
        let result = Delete
            .apply(
                &mut mesh,
                &selection,
                &DeleteParams {
                    target: SelectMode::Face,
                    cleanup: true,
                },
            )
            .unwrap();
        assert_eq!(mesh.face_count(), 1);
        assert_eq!(mesh.vertex_count(), 3);
        assert_eq!(result.removed_vertices, vec![0, 1, 2]);
        assert_eq!(mesh.face(0).unwrap(), &[0, 1, 2], "顶点压紧后编号前移");
    }

    #[test]
    fn empty_selection_and_out_of_range_ids_are_errors() {
        let mut mesh = cube();
        let before = mesh.clone();
        assert!(matches!(
            Delete.apply(&mut mesh, &Selection::new(), &DeleteParams::default()),
            Err(MeshError::EmptySelection)
        ));
        assert!(matches!(
            Delete.apply(
                &mut mesh,
                &selection_of(SelectMode::Face, &[99]),
                &DeleteParams::default()
            ),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
        assert_eq!(mesh, before, "失败时网格必须原样");
    }
}
