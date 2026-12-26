// 代码风格鸿蒙化
// USD 未涉及：连接边是编辑期辅助拓扑；USD `UsdGeomMesh` 只经面角隐式表达面边，不存独立边表。
//! 连接（`网格.md` §7）：在同一面的两个或多个顶点之间生成边，可切面。
//!
//! 顶点按选择集里的顺序成对连接；`cut_faces` 为真时同时把面切开。
//!
//! 实现口径（落到 V3 契约 `Mesh` 的扁平面上——V3 没有独立边表，新生成的面内弦必须由面承载）：
//! - 取 `selection.vertices`（`IdSet` 的升序即「选择集里的顺序」），两两成对：(v0,v1)、(v2,v3)…；
//!   顶点数为奇数、空选择、顶点号越界、某一对不在同一面上，都如实报错；顶点号 / 边号 / 面号选择里只认顶点；
//! - 每一对在同一面上的顶点 = 一条「弦」：被选中的面按这条弦切成两片（`[a..=b]` 与 `[b..]++[..=a]`，绕序保持）；
//!   原面槽位放第一片，第二片追加在面表末尾（`created_faces` 记这些新面号，`removed_faces` 记被切过的原面号）；
//! - `shortest_path` 为真：一对顶点若同处多个面（例如共享一条边的两个面），取环上距离较短的那个面（并列取面号小的）；
//!   为假：取面号最小的那个面；两顶点在所选面上本来就相邻（环上距离 1）时这一对不切（已是一条边）；
//! - `cut_faces = false` 是「只生成连接边、不切面」：这条弦不被任何面的角承载，无法写进 `Mesh`，
//!   因此由 [`Connect::connect_edges`] 以 [`ConnectEdge`] 顶点对返回；任一共面中已经相邻的顶点对
//!   视为已有边、不重复返回。通用 [`MeshTool::apply`] 只回 [`ToolResult`]（没有顶点对字段），
//!   在 `cut_faces = false` 时返回 [`MeshError::InvalidParam`] 并指向 [`Connect::connect_edges`]；
//! - 一对都没切到（切面模式）或没有新弦（仅连边模式）时网格原样不动，返回空产物。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::select::Selection;
use crate::tool::{EmptyPreview, MeshTool, ToolResult};

/// 连接工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Connect;

/// 连接参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnectParams {
    /// 同时把被连接的面切开（Blender 的 `Face Split`）。
    pub cut_faces: bool,
    /// 边路径是否走最短（`false` 时按选择顺序）。
    pub shortest_path: bool,
}

impl Default for ConnectParams {
    fn default() -> Self {
        Self {
            cut_faces: true,
            shortest_path: true,
        }
    }
}

/// 仅连接模式产出的一条连接边（弦），用两端顶点号表示。
///
/// 它是编辑期产物：不写入 `Mesh`（契约没有独立边表），由调用方用于画辅助线、加入选择集或后续桥接。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectEdge {
    /// 配对顺序中的第一个顶点号。
    pub a: u32,
    /// 配对顺序中的第二个顶点号。
    pub b: u32,
}

/// [`Connect::connect_edges`] 的结果：不修改网格，只给出新生成的连接边。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectEdges {
    /// 新生成的连接边（按选择配对顺序）；已是面边的顶点对不会出现。
    pub edges: Vec<ConnectEdge>,
}

impl ConnectEdges {
    /// 没有新的连接边（选择为空以外的情形下，可能是所有配对都已相邻）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }
}

/// 一条弦在环上的位置（升序）。
fn pair_positions(corners: &[u32], a: u32, b: u32) -> Option<(usize, usize)> {
    let ia = corners.iter().position(|&v| v == a)?;
    let ib = corners.iter().position(|&v| v == b)?;
    if ia == ib {
        return None;
    }
    Some(if ia < ib { (ia, ib) } else { (ib, ia) })
}

/// 环上两点之间的最短环距（边数）。
fn ring_distance(len: usize, ia: usize, ib: usize) -> usize {
    let along = ib - ia;
    along.min(len - along)
}

/// 校验顶点选择并按顺序两两配对：空选择 / 越界 / 奇数个都在这里报错。
fn paired_vertex_ids(mesh: &Mesh, selection: &Selection) -> Result<Vec<(u32, u32)>> {
    let ids = selection.ids(crate::select::SelectMode::Vertex);
    if ids.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let vertex_count = mesh.vertex_count();
    if let Some(&bad) = ids
        .as_slice()
        .iter()
        .find(|&&id| id as usize >= vertex_count)
    {
        return Err(MeshError::IndexOutOfBounds {
            context: "connect：顶点号越界",
            index: bad as usize,
            len: vertex_count,
        });
    }
    if ids.len() % 2 != 0 {
        return Err(MeshError::InvalidParam(
            "connect：选中顶点数为奇数，须成对连接（按选择顺序两两成对）",
        ));
    }
    Ok(ids
        .as_slice()
        .chunks_exact(2)
        .map(|pair| (pair[0], pair[1]))
        .collect())
}

/// 按参数跑一遍连接切面（不改入参）；仅连边模式由 [`Connect::connect_edges`] 承担。
fn plan(mesh: &Mesh, selection: &Selection, params: &ConnectParams) -> Result<(Mesh, ToolResult)> {
    let pairs = paired_vertex_ids(mesh, selection)?;
    if !params.cut_faces {
        return Err(MeshError::InvalidParam(
            "connect：cut_faces = false 时只生成连接边、不切面，新边不被面表承载；请改用 Connect::connect_edges 取回顶点对",
        ));
    }

    let mut faces: Vec<Vec<u32>> = Vec::with_capacity(mesh.face_count());
    for face in 0..mesh.face_count() as u32 {
        faces.push(mesh.face(face)?.to_vec());
    }
    let original_face_count = faces.len();

    let mut removed_faces: Vec<u32> = Vec::new();
    let mut created_faces: Vec<u32> = Vec::new();
    for &(a, b) in &pairs {
        // 在（可能已被前一对切过的）面表里找同时含 a、b 的面。
        let mut best: Option<(u32, usize, usize, usize)> = None;
        for (face, corners) in faces.iter().enumerate() {
            let Some((ia, ib)) = pair_positions(corners, a, b) else {
                continue;
            };
            let distance = ring_distance(corners.len(), ia, ib);
            if distance <= 1 {
                continue; // 已经是同一条边的两端，不需要切。
            }
            let consider = match best {
                None => true,
                Some((_, _, _, best_distance)) => params.shortest_path && distance < best_distance,
            };
            if consider {
                best = Some((face as u32, ia, ib, distance));
            }
        }
        let Some((face_id, ia, ib, _)) = best else {
            // 这一对要么不在同一面上，要么本来就是相邻顶点。
            let shares_face = faces
                .iter()
                .any(|corners| pair_positions(corners, a, b).is_some());
            if shares_face {
                continue;
            }
            return Err(MeshError::InvalidParam(
                "connect：成对的两个顶点不在同一面上",
            ));
        };
        let corners = faces[face_id as usize].clone();
        let len = corners.len();
        let first: Vec<u32> = corners[ia..=ib].to_vec();
        let mut second: Vec<u32> = corners[ib..].to_vec();
        second.extend_from_slice(&corners[..=ia]);
        debug_assert_eq!(first.len() + second.len(), len + 2);
        faces[face_id as usize] = first;
        faces.push(second);
        removed_faces.push(face_id);
        created_faces.push((faces.len() - 1) as u32);
    }

    if created_faces.is_empty() {
        return Ok((mesh.clone(), ToolResult::new(mesh.revision)));
    }

    let mut counts: Vec<u32> = Vec::with_capacity(faces.len());
    let mut indices: Vec<u32> = Vec::new();
    for face in &faces {
        counts.push(face.len() as u32);
        indices.extend_from_slice(face);
    }
    let new_mesh = Mesh {
        points: mesh.points.clone(),
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&new_mesh)?;
    removed_faces.sort_unstable();
    removed_faces.dedup();
    debug_assert_eq!(
        created_faces.first().copied(),
        Some(original_face_count as u32)
    );
    let result = ToolResult {
        created_faces,
        removed_faces,
        revision: new_mesh.revision,
        ..ToolResult::default()
    };
    Ok((new_mesh, result))
}

impl Connect {
    /// 只在成对选中顶点之间生成连接边（弦），**不切分面、不修改网格**。
    ///
    /// 每对顶点必须共面（与切面模式同一作用域）；若它们在任意共面中已经相邻（本身就是一条
    /// 面边），则不重复产出。返回的 [`ConnectEdge`] 是顶点对，因为契约 `Mesh` 没有独立边表，
    /// 这条弦在不切面时没有任何面角承载。
    ///
    /// 本入口只依赖顶点配对与共面判定，[`ConnectParams::cut_faces`] 与
    /// [`ConnectParams::shortest_path`] 不影响结果（不切面就没有“切哪一面 / 走哪条弧”的选择）；
    /// 需要真正切开面时请用 [`MeshTool::apply`] 且令 `cut_faces = true`。
    pub fn connect_edges(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &ConnectParams,
    ) -> Result<ConnectEdges> {
        let _ = params; // 见方法文档：切面相关字段在仅连边模式下不参与计算。
        let pairs = paired_vertex_ids(mesh, selection)?;

        // `mesh.face` 返回契约错误；先转成 `MeshError`，才能收集为 `MeshResult`。
        let faces: Vec<Vec<u32>> = (0..mesh.face_count() as u32)
            .map(|face| {
                mesh.face(face)
                    .map(|corners| corners.to_vec())
                    .map_err(MeshError::from)
            })
            .collect::<Result<Vec<Vec<u32>>>>()?;

        let mut edges = Vec::new();
        for &(a, b) in &pairs {
            let mut shares_face = false;
            let mut already_an_edge = false;
            for corners in &faces {
                if let Some((ia, ib)) = pair_positions(corners, a, b) {
                    shares_face = true;
                    if ring_distance(corners.len(), ia, ib) <= 1 {
                        already_an_edge = true;
                    }
                }
            }
            if !shares_face {
                return Err(MeshError::InvalidParam(
                    "connect：成对的两个顶点不在同一面上",
                ));
            }
            if already_an_edge {
                // 已经是某条面边的两端，不再生成重复连接边。
                continue;
            }
            edges.push(ConnectEdge { a, b });
        }
        Ok(ConnectEdges { edges })
    }
}

impl MeshTool for Connect {
    type Params = ConnectParams;
    type Preview = EmptyPreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        if params.cut_faces {
            let _ = plan(mesh, selection, params)?;
        } else {
            let _ = self.connect_edges(mesh, selection, params)?;
        }
        Ok(EmptyPreview)
    }

    fn apply(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<ToolResult> {
        let (mut new_mesh, mut result) = plan(mesh, selection, params)?;
        if result.is_empty() {
            result.revision = mesh.revision;
            return Ok(result);
        }
        let revision = new_mesh.touch();
        result.revision = revision;
        *mesh = new_mesh;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::{SelectMode, SelectOp};

    fn quad() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        }
    }

    fn vertices(ids: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, SelectOp::Set, ids);
        selection
    }

    fn edge_only_params() -> ConnectParams {
        ConnectParams {
            cut_faces: false,
            shortest_path: true,
        }
    }

    #[test]
    fn connect_defaults_to_cutting_faces() {
        let params = ConnectParams::default();
        assert!(params.cut_faces);
        assert!(params.shortest_path);
    }

    #[test]
    fn cutting_a_quad_between_opposite_corners_yields_two_triangles() {
        let mut mesh = quad();
        let result = Connect
            .apply(&mut mesh, &vertices(&[0, 2]), &ConnectParams::default())
            .unwrap();
        assert_eq!(mesh.face_count(), 2);
        assert_eq!(mesh.face(0).unwrap(), &[0, 1, 2]);
        assert_eq!(mesh.face(1).unwrap(), &[2, 3, 0]);
        assert_eq!(result.created_faces, vec![1]);
        assert_eq!(result.removed_faces, vec![0]);
        assert!(result.created_vertices.is_empty());
        crate::validate::validate(&mesh).unwrap();
        // 两片绕序一致：第一片 [0,1,2] 与第二片 [2,3,0] 共享的弦 2→0 在两片里方向相反。
        assert_eq!(mesh.face(0).unwrap()[2], 2);
        assert_eq!(mesh.face(1).unwrap()[0], 2);
        assert_eq!(mesh.face(1).unwrap()[2], 0);
        assert_eq!(mesh.revision, result.revision);
    }

    #[test]
    fn already_adjacent_pair_leaves_the_mesh_untouched() {
        let mut mesh = quad();
        let before = mesh.revision;
        let result = Connect
            .apply(&mut mesh, &vertices(&[0, 1]), &ConnectParams::default())
            .unwrap();
        assert!(result.is_empty());
        assert_eq!(mesh.revision, before);
        assert_eq!(mesh.face_count(), 1);
    }

    #[test]
    fn two_pairs_split_one_hexagon_into_three_faces() {
        // 六边面 0-1-2-3-4-5，两对弦：(0,2) 与 (3,5)，两刀互不相交。
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            face_vertex_counts: vec![6],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 5],
            ..Mesh::new()
        };
        let result = Connect
            .apply(
                &mut mesh,
                &vertices(&[0, 2, 3, 5]),
                &ConnectParams::default(),
            )
            .unwrap();
        // 第一刀 0–2 把六边面切成 3 边 + 5 边；第二刀 3–5 落在 5 边那片上 → 4 边 + 3 边。
        assert_eq!(mesh.face_count(), 3);
        assert_eq!(result.created_faces, vec![1, 2]);
        assert_eq!(result.removed_faces, vec![0, 1]);
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn odd_vertex_count_and_cross_face_pairs_are_refused() {
        let mut mesh = quad();
        let before = mesh.revision;
        assert!(matches!(
            Connect.apply(&mut mesh, &vertices(&[0, 1, 2]), &ConnectParams::default()),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(mesh.revision, before);

        // 两个不相连的四边面各取一个顶点：不在同一面上。
        let mut two_quads = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [3.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                [4.0, 1.0, 0.0],
                [3.0, 1.0, 0.0],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 5, 6, 7],
            ..Mesh::new()
        };
        assert!(matches!(
            Connect.apply(
                &mut two_quads,
                &vertices(&[0, 5]),
                &ConnectParams::default()
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(two_quads.face_count(), 2);
    }

    #[test]
    fn empty_selection_out_of_range_and_edge_only_entry_are_reported() {
        let mut mesh = quad();
        assert!(matches!(
            Connect.apply(&mut mesh, &Selection::new(), &ConnectParams::default()),
            Err(MeshError::EmptySelection)
        ));
        assert!(matches!(
            Connect.apply(&mut mesh, &vertices(&[0, 9]), &ConnectParams::default()),
            Err(MeshError::IndexOutOfBounds { .. })
        ));

        // 通用 apply 在 cut_faces=false 时不能承载连接边，明确引导到 connect_edges。
        let error = Connect
            .apply(&mut mesh, &vertices(&[0, 2]), &edge_only_params())
            .unwrap_err();
        assert!(
            matches!(error, MeshError::InvalidParam(_)),
            "实际：{error:?}"
        );
        assert!(error.to_string().contains("connect_edges"));
        assert_eq!(mesh.face_count(), 1);
        assert_eq!(mesh.face(0).unwrap(), &[0, 1, 2, 3]);
    }

    #[test]
    fn shortest_path_picks_the_shorter_arc_and_preview_matches_apply() {
        // 两个四边面共享对角顶点对 (0,2)：面 A = [0,1,2,3]（0、2 隔 2 条边），面 B = [0,2,4,5]（0、2 相邻）。
        let mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.9, 1.1, 0.4],
                [-0.3, 1.4, 0.2],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 0, 2, 4, 5],
            ..Mesh::new()
        };
        let selection = vertices(&[0, 2]);
        // 面 B 里 0、2 相邻 → 距离 1 → 跳过；只有面 A 距离 2 → 切面 A。
        let mut cut = mesh.clone();
        let result = Connect
            .apply(&mut cut, &selection, &ConnectParams::default())
            .unwrap();
        assert_eq!(result.removed_faces, vec![0]);
        assert_eq!(cut.face_count(), 3);
        Connect
            .preview(&mesh, &selection, &ConnectParams::default())
            .unwrap();

        // shortest_path = false：同样只取面号最小且距离 > 1 的面（面 A），结果一致。
        let mut plain = mesh.clone();
        let result = Connect
            .apply(
                &mut plain,
                &selection,
                &ConnectParams {
                    cut_faces: true,
                    shortest_path: false,
                },
            )
            .unwrap();
        assert_eq!(result.removed_faces, vec![0]);
    }

    #[test]
    fn edge_only_returns_chords_and_leaves_every_face_unchanged() {
        let mesh = quad();
        let before = mesh.clone();
        let selection = vertices(&[0, 2]);

        let edges = Connect
            .connect_edges(&mesh, &selection, &edge_only_params())
            .unwrap();

        assert_eq!(edges.edges, vec![ConnectEdge { a: 0, b: 2 }]);
        assert!(!edges.is_empty());
        // 面表、顶点、修订号都不变。
        assert_eq!(mesh.face_count(), 1);
        assert_eq!(mesh.face(0).unwrap(), &[0, 1, 2, 3]);
        assert_eq!(mesh, before);
        assert_eq!(mesh.revision, before.revision);

        // 预览在仅连边模式下也成功，且同样不改网格。
        Connect
            .preview(&mesh, &selection, &edge_only_params())
            .unwrap();
        assert_eq!(mesh, before);
    }

    #[test]
    fn edge_only_pairs_multiple_chords_in_selection_order() {
        let mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            face_vertex_counts: vec![6],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 5],
            ..Mesh::new()
        };
        let selection = vertices(&[0, 2, 3, 5]);
        let edges = Connect
            .connect_edges(&mesh, &selection, &edge_only_params())
            .unwrap();
        assert_eq!(
            edges.edges,
            vec![ConnectEdge { a: 0, b: 2 }, ConnectEdge { a: 3, b: 5 }]
        );
        assert_eq!(mesh.face_count(), 1, "不切面：仍为原来的六边面");
    }

    #[test]
    fn edge_only_skips_existing_edges_and_rejects_cross_face_pairs() {
        let mesh = quad();
        // 0–1 本来就是四边面的边：没有新连接边。
        let edges = Connect
            .connect_edges(&mesh, &vertices(&[0, 1]), &edge_only_params())
            .unwrap();
        assert!(edges.is_empty());

        // 奇数个顶点 / 越界在仅连边模式同样报错。
        assert!(matches!(
            Connect.connect_edges(&mesh, &vertices(&[0, 1, 2]), &edge_only_params()),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            Connect.connect_edges(&mesh, &vertices(&[0, 9]), &edge_only_params()),
            Err(MeshError::IndexOutOfBounds { .. })
        ));

        // 两个不共面的顶点：连接工具的作用域是同一面上的弦，仍然报错（而不是造悬空边）。
        let two_quads = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [3.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                [4.0, 1.0, 0.0],
                [3.0, 1.0, 0.0],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 5, 6, 7],
            ..Mesh::new()
        };
        let error = Connect
            .connect_edges(&two_quads, &vertices(&[0, 5]), &edge_only_params())
            .unwrap_err();
        assert!(matches!(error, MeshError::InvalidParam(_)));
        assert_eq!(two_quads.face_count(), 2);
    }
}
