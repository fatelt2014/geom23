// 代码风格鸿蒙化
// USD 未涉及：切分 / 分离是编辑期拓扑操作；USD 网格本身仍是 `faceVertexCounts` + `faceVertexIndices`。
//! 切分与分离（`网格.md` §7）：按选择拆成独立部分。
//!
//! 实现口径（落到 V3 契约 `Mesh` 上）：
//! - 取 `selection.faces` 作「选中部分」（空选择报 `EmptySelection`，面号越界报 `IndexOutOfBounds`）；
//! - 断开（`detach = false`，仍是同一张网格）：把「同时被选中面与未选中面引用」的接缝顶点各复制一份
//!   （副本追加在 `points` 末尾，坐标相同），选中面改用副本 → 选中部分在拓扑上成为独立连通分量，
//!   其余面保持原顶点号；只在选中面内部出现的顶点不需要复制，天然属于选中部分；
//! - `fill = true`：断开后对新网格求边界环，**整条环的顶点都属于接缝复制集**的环判为断开处的洞，
//!   每个洞补一个 n 边面（绕序取边界半边的行进方向本身，和 [`crate::fill::Fill`] 同一口径），
//!   新面追加在面表末尾；
//! - 分离（`detach = true`）：[`Split::apply_detached`] 把选中面抽成一张**紧凑的独立 `Mesh`**
//!   （只保留选中面实际引用的顶点并按原号升序重映射），源网格只留未选面、同样紧凑重排；
//!   接缝顶点在两张网格里各有一份（因此两张网格的顶点数之和 = 原顶点数 + 接缝顶点数，
//!   面数之和在补盖前等于原面数）。`fill = true` 时，源网格与分离网格各自的接缝边界环都补盖，
//!   与「同网格断开后补两侧洞」的口径一致；
//! - 通用 [`MeshTool::apply`] 只有一个 `Mesh` 出口与 [`ToolResult`]，无法同时返回分离网格，
//!   因此 `detach = true` 时返回 [`MeshError::InvalidParam`] 并指向 [`Split::apply_detached`]；
//! - 输出不保留法线 / UV / 切线 / primvar（顶点表与面表都可能变了）。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::select::{SelectMode, Selection};
use crate::tool::{EmptyPreview, MeshTool, ToolResult};
use crate::topology::HalfedgeMesh;

/// 切分工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Split;

/// 切分参数。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SplitParams {
    /// 只在拓扑上断开（顶点复制），还是额外把选中部分移出成独立网格。
    ///
    /// 置 `true` 时请使用 [`Split::apply_detached`]；通用 [`MeshTool::apply`] 只有一个网格出口，
    /// 遇到该组合会返回错误并引导到专用入口。
    pub detach: bool,
    /// 断开处是否补面（`false` 时留洞）。分离模式下对源网格与分离网格各自的接缝环补盖。
    pub fill: bool,
}

/// [`Split::apply_detached`] 的结果：源网格（未选面）与分离网格（选中面）两张独立网格。
#[derive(Clone, Debug, PartialEq)]
pub struct DetachedSplit {
    /// 选中面移出后剩下的源网格；顶点按仍被引用者紧凑重排，修订号已递增。
    pub source: Mesh,
    /// 被移出的选中部分；顶点紧凑重排，`fill = true` 时末尾含补盖面。
    pub detached: Mesh,
    /// 被移走的原面号（升序、去重）。
    pub removed_faces: Vec<u32>,
    /// 源网格新增的补盖面号（源面表内的下标；`fill = false` 时为空）。
    pub source_cap_faces: Vec<u32>,
    /// 分离网格新增的补盖面号（分离面表内的下标；`fill = false` 时为空）。
    pub detached_cap_faces: Vec<u32>,
    /// 源网格的新修订号；分离网格取同一修订号。
    pub revision: u64,
}

/// 校验选中面并返回升序、去重的面号；空选择与越界在此报错。
fn selected_face_ids(mesh: &Mesh, selection: &Selection) -> Result<Vec<u32>> {
    let ids = selection.ids(SelectMode::Face).as_slice().to_vec();
    if ids.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let face_count = mesh.face_count();
    if let Some(&bad) = ids.iter().find(|&&id| id as usize >= face_count) {
        return Err(MeshError::IndexOutOfBounds {
            context: "split：面号越界",
            index: bad as usize,
            len: face_count,
        });
    }
    Ok(ids)
}

/// 统计每个顶点是否被选中面 / 未选中面引用。
fn vertex_usage(mesh: &Mesh, selected: &[u32]) -> Result<(Vec<bool>, Vec<bool>)> {
    let vertex_count = mesh.vertex_count();
    let mut used_selected = vec![false; vertex_count];
    let mut used_unselected = vec![false; vertex_count];
    for face in 0..mesh.face_count() as u32 {
        let corners = mesh.face(face)?;
        let target = if selected.contains(&face) {
            &mut used_selected
        } else {
            &mut used_unselected
        };
        for &vertex in corners {
            if let Some(slot) = target.get_mut(vertex as usize) {
                *slot = true;
            }
        }
    }
    Ok((used_selected, used_unselected))
}

/// 接缝顶点：同时被选中面与未选中面引用。
fn seam_vertices(used_selected: &[bool], used_unselected: &[bool]) -> Vec<u32> {
    (0..used_selected.len() as u32)
        .filter(|&vertex| used_selected[vertex as usize] && used_unselected[vertex as usize])
        .collect()
}

/// 把指定面抽成一张顶点紧凑的独立网格。
///
/// 返回 `(网格, new_to_old)`：`new_to_old[新顶点号] = 原顶点号`。面角按新顶点号重映射，
/// 绕序、朝向与坐标不变；只保留这些面实际引用的顶点。
fn compact_faces(mesh: &Mesh, faces: &[u32]) -> Result<(Mesh, Vec<u32>)> {
    let mut used = vec![false; mesh.vertex_count()];
    for &face in faces {
        for &vertex in mesh.face(face)? {
            used[vertex as usize] = true;
        }
    }

    let mut old_to_new = vec![u32::MAX; mesh.vertex_count()];
    let mut new_to_old = Vec::new();
    let mut points = Vec::new();
    for old in 0..mesh.vertex_count() {
        if used[old] {
            old_to_new[old] = new_to_old.len() as u32;
            new_to_old.push(old as u32);
            points.push(mesh.points[old]);
        }
    }

    let mut counts = Vec::with_capacity(faces.len());
    let mut indices = Vec::new();
    for &face in faces {
        let corners = mesh.face(face)?;
        counts.push(corners.len() as u32);
        for &vertex in corners {
            indices.push(old_to_new[vertex as usize]);
        }
    }

    let compact = Mesh {
        points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&compact)?;
    Ok((compact, new_to_old))
}

/// 对网格中“整条环的顶点都属于接缝集”的边界环补 n 边面。
///
/// 返回新追加面的面号；面的绕序沿用边界半边的行进方向（与 [`crate::fill::Fill`] 同一口径）。
/// `seam` 为按当前网格顶点号的接缝标记；非接缝的原有开口（例如选中区域本来就挨着网格边界）
/// 不会被误补。补面后重新校验，失败时调用方不得提交该网格。
fn cap_seam_boundaries(mesh: &mut Mesh, seam: &[bool]) -> Result<Vec<u32>> {
    let hmesh = HalfedgeMesh::build(mesh)?;
    let halfedge_count = hmesh.halfedge_count() as u32;
    let mut visited = vec![false; halfedge_count as usize];
    let mut created_faces = Vec::new();

    for start in 0..halfedge_count {
        if hmesh.face_of(start).is_some() || visited[start as usize] {
            continue;
        }
        let mut ring: Vec<u32> = Vec::new();
        let mut current = start;
        for _ in 0..halfedge_count {
            if visited[current as usize] {
                break;
            }
            visited[current as usize] = true;
            if let Some(origin) = hmesh.origin_of(current) {
                ring.push(origin);
            }
            match hmesh.next(current) {
                Some(next) if hmesh.face_of(next).is_none() => current = next,
                _ => break,
            }
        }
        let all_seam = ring
            .iter()
            .all(|&vertex| seam.get(vertex as usize).copied().unwrap_or(false));
        if ring.len() >= 3 && all_seam {
            created_faces.push(mesh.face_count() as u32);
            mesh.face_vertex_counts.push(ring.len() as u32);
            mesh.face_vertex_indices.extend_from_slice(&ring);
        }
    }

    if !created_faces.is_empty() {
        crate::validate::validate(mesh)?;
    }
    Ok(created_faces)
}

/// 切分（不分离）的纯计算：接缝复制 + 可选补盖；不改入参。
fn plan(mesh: &Mesh, selection: &Selection, params: &SplitParams) -> Result<(Mesh, ToolResult)> {
    let selected = selected_face_ids(mesh, selection)?;
    if params.detach {
        // 通用 MeshTool::apply 只有一个网格出口；分离网格由专用入口返回。
        return Err(MeshError::InvalidParam(
            "split：detach = true 会把选中面移到第二张独立网格，MeshTool::apply 无法同时返回；请改用 Split::apply_detached",
        ));
    }

    let (used_selected, used_unselected) = vertex_usage(mesh, &selected)?;
    let seam = seam_vertices(&used_selected, &used_unselected);
    if seam.is_empty() {
        // 没有接缝可断（例如整张网格都选中，或选中部分本就是独立分量）：原样。
        return Ok((mesh.clone(), ToolResult::new(mesh.revision)));
    }

    let mut copy_of: Vec<Option<u32>> = vec![None; mesh.vertex_count()];
    let mut points = mesh.points.clone();
    for &vertex in &seam {
        copy_of[vertex as usize] = Some(points.len() as u32);
        points.push(mesh.points[vertex as usize]);
    }
    let created_vertex_start = mesh.vertex_count() as u32;

    let face_count = mesh.face_count();
    let mut counts: Vec<u32> = Vec::with_capacity(face_count);
    let mut indices: Vec<u32> = Vec::with_capacity(mesh.face_vertex_indices.len());
    for face in 0..face_count as u32 {
        let corners = mesh.face(face)?;
        let is_selected = selected.contains(&face);
        counts.push(corners.len() as u32);
        for &vertex in corners {
            if is_selected {
                indices.push(copy_of[vertex as usize].unwrap_or(vertex));
            } else {
                indices.push(vertex);
            }
        }
    }
    let mut new_mesh = Mesh {
        points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&new_mesh)?;

    let mut created_faces = Vec::new();
    if params.fill {
        // 接缝复制集：原顶点 + 副本。
        let mut seam_set = vec![false; new_mesh.vertex_count()];
        for &vertex in &seam {
            seam_set[vertex as usize] = true;
            if let Some(copy) = copy_of[vertex as usize] {
                seam_set[copy as usize] = true;
            }
        }
        created_faces = cap_seam_boundaries(&mut new_mesh, &seam_set)?;
    }

    let result = ToolResult {
        created_vertices: (created_vertex_start..new_mesh.vertex_count() as u32).collect(),
        created_faces,
        revision: new_mesh.revision,
        ..ToolResult::default()
    };
    Ok((new_mesh, result))
}

/// 分离的纯计算：源网格（未选面）与分离网格（选中面）各自紧凑化、各自补接缝盖。
fn build_detached(mesh: &Mesh, selection: &Selection, fill: bool) -> Result<DetachedSplit> {
    let selected = selected_face_ids(mesh, selection)?;
    let face_count = mesh.face_count() as u32;
    let unselected: Vec<u32> = (0..face_count)
        .filter(|face| !selected.contains(face))
        .collect();

    let (used_selected, used_unselected) = vertex_usage(mesh, &selected)?;
    let seam = seam_vertices(&used_selected, &used_unselected);
    let mut seam_old = vec![false; mesh.vertex_count()];
    for &vertex in &seam {
        seam_old[vertex as usize] = true;
    }

    let (mut source, source_new_to_old) = compact_faces(mesh, &unselected)?;
    let (mut detached, detached_new_to_old) = compact_faces(mesh, &selected)?;

    let source_seam: Vec<bool> = source_new_to_old
        .iter()
        .map(|&old| seam_old[old as usize])
        .collect();
    let detached_seam: Vec<bool> = detached_new_to_old
        .iter()
        .map(|&old| seam_old[old as usize])
        .collect();

    let source_cap_faces = if fill {
        cap_seam_boundaries(&mut source, &source_seam)?
    } else {
        Vec::new()
    };
    let detached_cap_faces = if fill {
        cap_seam_boundaries(&mut detached, &detached_seam)?
    } else {
        Vec::new()
    };

    Ok(DetachedSplit {
        source,
        detached,
        removed_faces: selected,
        source_cap_faces,
        detached_cap_faces,
        revision: 0,
    })
}

impl Split {
    /// 把选中面移出成一张独立网格，源网格只保留未选面。
    ///
    /// 两张网格的顶点都按各自实际引用紧凑重排；接缝顶点在两侧各保留一份（坐标相同）。
    /// `params.fill = true` 时，源网格与分离网格的接缝边界环各自补盖；`detach` 字段本身
    /// 不影响本方法（入口语义就是分离），是否补盖只看 [`SplitParams::fill`]。
    ///
    /// 成功后源网格写入 `mesh`（修订号递增），分离网格随 [`DetachedSplit::detached`] 返回。
    pub fn apply_detached(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &SplitParams,
    ) -> Result<DetachedSplit> {
        let mut outcome = build_detached(mesh, selection, params.fill)?;
        outcome.source.revision = mesh.revision;
        let revision = outcome.source.touch();
        outcome.detached.revision = revision;
        outcome.revision = revision;
        *mesh = outcome.source.clone();
        Ok(outcome)
    }
}

impl MeshTool for Split {
    type Params = SplitParams;
    type Preview = EmptyPreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        if params.detach {
            // 分离预览只需验证选择、面号与补盖可行性；不提交、不递增修订号。
            let _ = build_detached(mesh, selection, params.fill)?;
        } else {
            let _ = plan(mesh, selection, params)?;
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
    use crate::select::SelectOp;

    fn cube() -> Mesh {
        crate::cube::build(&crate::cube::CubeSpec::default()).unwrap()
    }

    fn faces(ids: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, SelectOp::Set, ids);
        selection
    }

    fn manifold_report(mesh: &Mesh) -> crate::manifold::ManifoldReport {
        crate::manifold::check(&HalfedgeMesh::build(mesh).unwrap()).unwrap()
    }

    #[test]
    fn split_defaults_to_topological_separation_only() {
        let params = SplitParams::default();
        assert!(!params.detach);
        assert!(!params.fill);
    }

    #[test]
    fn splitting_the_top_face_of_a_cube_disconnects_it_and_leaves_holes() {
        let mut mesh = cube();
        let selection = faces(&[5]);
        let top: Vec<u32> = mesh.face(5).unwrap().to_vec();
        let result = Split
            .apply(&mut mesh, &selection, &SplitParams::default())
            .unwrap();
        assert_eq!(mesh.face_count(), 6, "断开不删面");
        assert_eq!(mesh.vertex_count(), 12, "4 个接缝顶点各复制一份");
        assert_eq!(result.created_vertices, vec![8, 9, 10, 11]);
        assert!(result.created_faces.is_empty());
        // 选中面改用副本（8..11），且与其余 5 个面不再共享顶点。
        let new_top = mesh.face(5).unwrap().to_vec();
        assert!(new_top.iter().all(|&v| v >= 8));
        assert_eq!(new_top.len(), top.len());
        for face in 0..5u32 {
            for &v in mesh.face(face).unwrap() {
                assert!(v < 8, "其余面仍用原顶点");
            }
        }
        crate::validate::validate(&mesh).unwrap();
        // 断开后没有闭合体：上下两个 4 边边界环 → 8 条边界边、仍流形。
        let report = manifold_report(&mesh);
        assert_eq!(report.boundary_edges, 8);
        assert!(report.is_manifold());
        assert!(!report.is_solid());
    }

    #[test]
    fn fill_caps_both_sides_of_the_cut_with_opposite_winding() {
        let mut mesh = cube();
        let selection = faces(&[5]);
        let result = Split
            .apply(
                &mut mesh,
                &selection,
                &SplitParams {
                    detach: false,
                    fill: true,
                },
            )
            .unwrap();
        assert_eq!(mesh.face_count(), 8, "原 6 面 + 两个补面");
        assert_eq!(result.created_faces, vec![6, 7]);
        crate::validate::validate(&mesh).unwrap();
        // 两侧洞补上后重新闭合：仍是实心。
        let report = manifold_report(&mesh);
        assert!(report.is_solid(), "补面后应闭合流形：{report:?}");
        assert_eq!(report.boundary_edges, 0);
    }

    #[test]
    fn selecting_every_face_leaves_the_mesh_untouched() {
        let mut mesh = cube();
        let before = mesh.revision;
        let result = Split
            .apply(
                &mut mesh,
                &faces(&[0, 1, 2, 3, 4, 5]),
                &SplitParams::default(),
            )
            .unwrap();
        assert!(result.is_empty());
        assert_eq!(mesh.revision, before);
        assert_eq!(mesh.vertex_count(), 8);
    }

    #[test]
    fn generic_apply_detach_directs_to_apply_detached_and_validates_first() {
        let mut mesh = cube();
        // 空选择与越界在 detach 分流之前报错，且不改网格。
        assert!(matches!(
            Split.apply(&mut mesh, &Selection::new(), &SplitParams::default()),
            Err(MeshError::EmptySelection)
        ));
        assert!(matches!(
            Split.apply(&mut mesh, &faces(&[9]), &SplitParams::default()),
            Err(MeshError::IndexOutOfBounds { .. })
        ));

        let before = mesh.clone();
        let error = Split
            .apply(
                &mut mesh,
                &faces(&[0]),
                &SplitParams {
                    detach: true,
                    fill: false,
                },
            )
            .unwrap_err();
        assert!(
            matches!(error, MeshError::InvalidParam(_)),
            "实际：{error:?}"
        );
        assert!(error.to_string().contains("apply_detached"));
        assert_eq!(mesh, before, "报错不改网格");
        assert_eq!(mesh.vertex_count(), 8);
        assert_eq!(mesh.face_count(), 6);
    }

    #[test]
    fn detach_moves_selected_faces_to_a_compact_second_mesh() {
        let mut mesh = cube();
        let before = mesh.clone();
        let selection = faces(&[5]);
        let top_corners = before.face(5).unwrap().to_vec();

        let outcome = Split
            .apply_detached(
                &mut mesh,
                &selection,
                &SplitParams {
                    detach: true,
                    fill: false,
                },
            )
            .unwrap();

        // 源网格只剩 5 个未选面、8 个仍被引用的顶点；分离网格是 1 个面、4 个顶点。
        assert_eq!(mesh.face_count(), 5);
        assert_eq!(mesh.vertex_count(), 8);
        assert_eq!(outcome.detached.face_count(), 1);
        assert_eq!(outcome.detached.vertex_count(), 4);
        assert_eq!(outcome.removed_faces, vec![5]);
        assert!(outcome.source_cap_faces.is_empty());
        assert!(outcome.detached_cap_faces.is_empty());
        assert_eq!(outcome.revision, mesh.revision);

        // 面数守恒（补盖前）；顶点数 = 原顶点 + 4 个接缝副本（接缝在两张网格各一份）。
        assert_eq!(
            mesh.face_count() + outcome.detached.face_count(),
            before.face_count()
        );
        assert_eq!(
            mesh.vertex_count() + outcome.detached.vertex_count(),
            before.vertex_count() + 4
        );

        // 源网格按原顺序保留未选面，且不含被移走的顶面角序列。
        for face in 0..5u32 {
            assert_eq!(mesh.face(face).unwrap(), before.face(face).unwrap());
        }
        assert!(
            !mesh
                .face_vertex_indices
                .windows(top_corners.len())
                .any(|window| window == top_corners.as_slice()),
            "源网格不应再包含被移走的顶面角序列"
        );

        // 分离网格顶点紧凑重排为 0..3，坐标等于原顶面四个角。
        assert_eq!(outcome.detached.face(0).unwrap(), &[0, 1, 2, 3]);
        for (new_index, &old_index) in (0..4u32).zip(&top_corners) {
            assert_eq!(
                outcome.detached.points[new_index as usize],
                before.points[old_index as usize]
            );
        }
        crate::validate::validate(&mesh).unwrap();
        crate::validate::validate(&outcome.detached).unwrap();

        // 两张网格各自留下一条 4 边接缝边界环（fill=false 不补）。
        assert_eq!(manifold_report(&mesh).boundary_edges, 4);
        assert_eq!(manifold_report(&outcome.detached).boundary_edges, 4);
    }

    #[test]
    fn detach_with_fill_caps_the_cut_in_both_meshes() {
        let mut mesh = cube();
        let selection = faces(&[5]);
        let outcome = Split
            .apply_detached(
                &mut mesh,
                &selection,
                &SplitParams {
                    detach: true,
                    fill: true,
                },
            )
            .unwrap();

        // 源：5 个侧面/底面 + 1 个补盖（面号 5）；分离：原顶面 + 1 个反向补盖（面号 1）。
        assert_eq!(mesh.face_count(), 6);
        assert_eq!(outcome.detached.face_count(), 2);
        assert_eq!(outcome.source_cap_faces, vec![5]);
        assert_eq!(outcome.detached_cap_faces, vec![1]);

        crate::validate::validate(&mesh).unwrap();
        crate::validate::validate(&outcome.detached).unwrap();

        let source_report = manifold_report(&mesh);
        let detached_report = manifold_report(&outcome.detached);
        assert_eq!(source_report.boundary_edges, 0);
        assert!(
            source_report.is_solid(),
            "源网格补盖后应闭合：{source_report:?}"
        );
        assert_eq!(detached_report.boundary_edges, 0);
        assert!(
            detached_report.is_manifold(),
            "分离网格补盖后应流形：{detached_report:?}"
        );
    }

    #[test]
    fn detach_every_face_gives_empty_source_and_whole_detached_mesh() {
        let mut mesh = cube();
        let before = mesh.clone();
        let selection = faces(&[0, 1, 2, 3, 4, 5]);
        let outcome = Split
            .apply_detached(
                &mut mesh,
                &selection,
                &SplitParams {
                    detach: true,
                    fill: true,
                },
            )
            .unwrap();

        // 没有未选面：源网格为空（无接缝，也就没有补盖）；分离网格保留全部 6 面 8 点。
        assert_eq!(mesh.face_count(), 0);
        assert_eq!(mesh.vertex_count(), 0);
        assert!(outcome.source_cap_faces.is_empty());
        assert_eq!(outcome.detached.face_count(), 6);
        assert_eq!(outcome.detached.vertex_count(), 8);
        assert_eq!(outcome.removed_faces, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(
            outcome.detached.face_vertex_indices,
            before.face_vertex_indices
        );
        crate::validate::validate(&mesh).unwrap();
        crate::validate::validate(&outcome.detached).unwrap();
    }

    #[test]
    fn detach_preview_does_not_commit() {
        let mesh = cube();
        let before = mesh.clone();
        let selection = faces(&[5]);
        Split
            .preview(
                &mesh,
                &selection,
                &SplitParams {
                    detach: true,
                    fill: true,
                },
            )
            .unwrap();
        assert_eq!(mesh, before, "预览不得修改网格");
    }
}
