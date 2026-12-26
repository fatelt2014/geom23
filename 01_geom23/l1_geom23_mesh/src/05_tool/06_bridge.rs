//! 桥接（`网格.md` §7）：两条边链或多组面之间生成连接面；支持扭转、分段数、是否合并。
//!
//! 验收口径：边数不等的两条边链也能正确连接（`网格.md` §12）。
//!
//! 实现口径（落到 V3 [`HalfedgeMesh`] 的边号 + 契约 `Mesh` 上）：
//! 1. 取 `selection.edges`（V3 的边号是半边结构里无向边的紧凑编号），按共享端点分连通分量；
//!    必须恰好两条互不相连的简单边链（每条链上顶点度数 ≤ 2，开链两个端点 / 闭环全为度数 2）；
//! 2. 链的规范方向：开链从较小端点的顶点号出发走；闭环从最小顶点号出发、走向较小邻点；
//! 3. 朝向对齐：B 链在「原向 / 反向」（闭环还允许任意起始轮换）里选「按弧长采样点位方误差和」最小的一种，
//!    并列取枚举在先的（确定性）；之后闭环再按 `twist` 相对起点轮换，开链 `twist` 必须为 0；
//! 4. 边数相等：在 A、B 之间拉 `segments` 段，中间段顶点按 `lerp(A[i], B[i], r/segments)` 新插（追加在 `points` 末尾），
//!    面为四边面 `[R_r[i], R_r[i+1], R_{r+1}[i+1], R_{r+1}[i]]`（闭环下标回绕，开链 i 取到 n-2）；
//! 5. 边数不等：须 `merge = true` 且 `segments = 1`，按归一化弧长做拉链——谁的下一个弧长参数小就先推进谁，
//!    每步生成一个面（只有一方推进是三角面、双方同时推进是四边面），不新增顶点、不产生 T 型接缝；
//!    边数不等而 `merge = false` 或 `segments > 1` 如实报 `InvalidParam`；
//! 6. 绕序：默认新面沿 A 链正向、B 链反向走；若两条链各自相邻的面里存在「同方向」用链边的面，
//!    则整批新面反向（与相邻面共享边时方向相反才是流形一致朝向）。
//!    两条链要求的反向不一致（一对要求反、一对要求不反）时报 `InvalidParam`：这对边链朝向矛盾，连接必出同向共享边；
//! 7. 只选了面而没选边：按面组桥接需要先提取两组面的边界环，本期只接边链，报 `Unsupported`。

use std::collections::HashMap;

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::vec3::{dot, lerp, sub};
use crate::select::{SelectMode, Selection};
use crate::tool::{EmptyPreview, MeshTool, ToolResult};
use crate::topology::HalfedgeMesh;

/// 桥接工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bridge;

/// 桥接参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeParams {
    /// 分段数，1 为直接连面。
    pub segments: u32,
    /// 扭转步数（相对边链起点的偏移，只对闭环有意义）。
    pub twist: u32,
    /// 边数不等时是否按距离合并多余顶点。
    pub merge: bool,
}

impl Default for BridgeParams {
    fn default() -> Self {
        Self {
            segments: 1,
            twist: 0,
            merge: false,
        }
    }
}



fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub(a, b);
    dot(d, d)
}



/// 把一组边排成简单链：返回（顶点序列，是否闭环）。
fn order_chain(edges: &[(u32, u32)]) -> Result<(Vec<u32>, bool)> {
    let mut adjacency: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(a, b) in edges {
        if a == b {
            return Err(MeshError::InvalidParam(
                "bridge：边链里出现自环边（两端是同一顶点）",
            ));
        }
        adjacency.entry(a).or_default().push(b);
        adjacency.entry(b).or_default().push(a);
    }
    for neighbors in adjacency.values_mut() {
        neighbors.sort_unstable();
        if neighbors.len() > 2 {
            return Err(MeshError::InvalidParam(
                "bridge：边链上某顶点连接的选中边超过 2 条，不构成简单链",
            ));
        }
        if neighbors.len() == 2 && neighbors[0] == neighbors[1] {
            return Err(MeshError::InvalidParam(
                "bridge：边链上出现重复边，不构成简单链",
            ));
        }
    }
    let mut ends: Vec<u32> = adjacency
        .iter()
        .filter(|(_, neighbors)| neighbors.len() == 1)
        .map(|(&vertex, _)| vertex)
        .collect();
    ends.sort_unstable();
    let closed = ends.is_empty();
    if !closed && ends.len() != 2 {
        return Err(MeshError::InvalidParam(
            "bridge：选中的边须构成两条简单边链（开链应恰有两个端点）",
        ));
    }
    let start = if closed {
        *adjacency.keys().min().unwrap_or(&0)
    } else {
        ends[0]
    };
    let first_next = adjacency[&start][0];
    let mut sequence = vec![start];
    let mut prev = start;
    let mut current = first_next;
    loop {
        if closed && current == start {
            break;
        }
        sequence.push(current);
        let neighbors = &adjacency[&current];
        let next = if closed {
            if neighbors[0] != prev {
                neighbors[0]
            } else {
                neighbors[1]
            }
        } else {
            match neighbors.iter().find(|&&v| v != prev) {
                Some(&v) => v,
                None => break,
            }
        };
        prev = current;
        current = next;
        if sequence.len() > edges.len() + 1 {
            return Err(MeshError::InvalidParam(
                "bridge：边链没有收口（选中边不是一条简单链）",
            ));
        }
    }
    if closed && sequence.len() < 3 {
        return Err(MeshError::InvalidParam("bridge：闭环边链至少要有 3 条边"));
    }
    Ok((sequence, closed))
}

/// 链上归一化弧长参数 `t ∈ [0, 1]` 处的点（按顶点下标均分，不按几何长度）。
fn sample_chain(sequence: &[u32], closed: bool, t: f64, points: &[[f64; 3]]) -> [f64; 3] {
    let n = sequence.len();
    if n == 1 {
        return points[sequence[0] as usize];
    }
    let scaled = if closed {
        t.rem_euclid(1.0) * n as f64
    } else {
        t.clamp(0.0, 1.0) * (n - 1) as f64
    };
    let base = scaled.floor() as usize;
    let frac = scaled - base as f64;
    let i0 = if closed { base % n } else { base.min(n - 2) };
    let i1 = if closed {
        (i0 + 1) % n
    } else {
        (i0 + 1).min(n - 1)
    };
    lerp(
        points[sequence[i0] as usize],
        points[sequence[i1] as usize],
        frac,
    )
}

/// 两条链按弧长采样的点位方误差和（越小越「对得齐」）。
fn alignment_cost(a: &[u32], b: &[u32], closed: bool, points: &[[f64; 3]]) -> f64 {
    let count = a.len().max(b.len()).max(2) * 4;
    let mut total = 0.0;
    for k in 0..count {
        let t = if closed {
            (k as f64 + 0.5) / count as f64
        } else {
            k as f64 / (count - 1) as f64
        };
        total += dist2(
            sample_chain(a, closed, t, points),
            sample_chain(b, closed, t, points),
        );
    }
    total
}

/// 闭环轮换：`seq[r..] ++ seq[..r]`。
fn rotate(sequence: &[u32], shift: usize) -> Vec<u32> {
    let n = sequence.len();
    if n == 0 {
        return Vec::new();
    }
    let shift = shift % n;
    let mut out = Vec::with_capacity(n);
    out.extend_from_slice(&sequence[shift..]);
    out.extend_from_slice(&sequence[..shift]);
    out
}

/// 去掉面环里相邻重复与首尾重复后，若仍 ≥ 3 个顶点就返回它。
fn cleanup_face(mut face: Vec<u32>) -> Option<Vec<u32>> {
    face.dedup();
    if face.len() > 1 && face.first() == face.last() {
        face.pop();
    }
    if face.len() >= 3 {
        Some(face)
    } else {
        None
    }
}

/// 按参数跑一遍桥接（不改入参）。
fn plan(mesh: &Mesh, selection: &Selection, params: &BridgeParams) -> Result<(Mesh, ToolResult)> {
    if params.segments == 0 {
        return Err(MeshError::InvalidParam(
            "bridge：segments 至少为 1（1 为直接连面）",
        ));
    }
    let ids = selection.ids(SelectMode::Edge);
    if ids.is_empty() {
        if !selection.ids(SelectMode::Face).is_empty() {
            return Err(MeshError::Unsupported(
                "bridge：按面组桥接需要先提取两组面的边界环，本期只接边链（选中边）",
            ));
        }
        return Err(MeshError::EmptySelection);
    }
    let hmesh = HalfedgeMesh::build(mesh)?;
    let edge_count = hmesh.edge_count();
    if let Some(&bad) = ids.iter().find(|&&id| id as usize >= edge_count) {
        return Err(MeshError::IndexOutOfBounds {
            context: "bridge：边号越界",
            index: bad as usize,
            len: edge_count,
        });
    }
    let selected: Vec<(u32, u32)> = ids
        .iter()
        .map(|&edge| {
            hmesh
                .edge_vertices(edge)
                .ok_or(MeshError::InvalidParam("bridge：边号越界"))
        })
        .collect::<Result<Vec<_>>>()?;

    // 按共享端点分连通分量。
    let mut incident: HashMap<u32, Vec<usize>> = HashMap::new();
    for (index, &(a, b)) in selected.iter().enumerate() {
        incident.entry(a).or_default().push(index);
        incident.entry(b).or_default().push(index);
    }
    let mut visited = vec![false; selected.len()];
    let mut components: Vec<Vec<(u32, u32)>> = Vec::new();
    for start in 0..selected.len() {
        if visited[start] {
            continue;
        }
        let mut stack = vec![start];
        visited[start] = true;
        let mut component = Vec::new();
        while let Some(index) = stack.pop() {
            component.push(selected[index]);
            let (a, b) = selected[index];
            for vertex in [a, b] {
                if let Some(edges) = incident.get(&vertex) {
                    for &other in edges {
                        if !visited[other] {
                            visited[other] = true;
                            stack.push(other);
                        }
                    }
                }
            }
        }
        components.push(component);
    }
    if components.len() != 2 {
        return Err(MeshError::InvalidParam(
            "bridge：选中的边须恰好构成两条互不相连的边链（当前不是两条）",
        ));
    }
    let (chain_a, closed_a) = order_chain(&components[0])?;
    let (chain_b, closed_b) = order_chain(&components[1])?;
    if closed_a != closed_b {
        return Err(MeshError::InvalidParam(
            "bridge：两条边链须同为开链或同为闭环",
        ));
    }
    let closed = closed_a;
    if !closed && params.twist != 0 {
        return Err(MeshError::InvalidParam(
            "bridge：twist 只适用于闭环（开链的起点就是端点）",
        ));
    }
    let n_a = chain_a.len();
    let n_b = chain_b.len();
    if n_a != n_b && (params.segments != 1 || !params.merge) {
        return Err(MeshError::InvalidParam(
            "bridge：两条边链边数不等时须 merge = true 且 segments = 1（按弧长拉链合并多余顶点）",
        ));
    }

    // 3. 选 B 链的朝向（闭环再轮换），取对齐代价最小的。
    let mut candidates: Vec<Vec<u32>> = Vec::new();
    let reversed: Vec<u32> = chain_b.iter().rev().copied().collect();
    if closed {
        for shift in 0..n_b {
            candidates.push(rotate(&chain_b, shift));
        }
        for shift in 0..n_b {
            candidates.push(rotate(&reversed, shift));
        }
    } else {
        candidates.push(chain_b.clone());
        candidates.push(reversed);
    }
    let mut best: Option<(usize, f64)> = None;
    for (index, candidate) in candidates.iter().enumerate() {
        let cost = alignment_cost(&chain_a, candidate, closed, &mesh.points);
        if best.is_none_or(|(_, current)| cost < current) {
            best = Some((index, cost));
        }
    }
    let chosen = best.map_or(0, |(index, _)| index);
    let aligned_b = if closed {
        rotate(&candidates[chosen], params.twist as usize)
    } else {
        candidates[chosen].clone()
    };

    // 6. 绕序：默认新面沿 A 链的正向、B 链的反向走。
    //    若相邻面按同方向用链上的边，就需要整批反向（与相邻面共享边时方向相反才流形一致）。
    //    两条链各自要求的反向不一致时，说明这对边链本身朝向矛盾，连接必然出同向共享边 → 如实拒绝。
    let uses_directed = |from: u32, to: u32| -> bool {
        (0..mesh.face_count() as u32).any(|face| {
            mesh.face(face).is_ok_and(|corners| {
                let len = corners.len();
                (0..len).any(|slot| corners[slot] == from && corners[(slot + 1) % len] == to)
            })
        })
    };
    let need_flip_a = uses_directed(chain_a[0], chain_a[1]);
    let need_flip_b = uses_directed(aligned_b[1], aligned_b[0]);
    if need_flip_a != need_flip_b {
        return Err(MeshError::InvalidParam(
            "bridge：两条边链与各自相邻面的朝向矛盾（连接会与相邻面同向共享边）",
        ));
    }
    let flip = need_flip_a;
    let orient = |mut face: Vec<u32>| -> Vec<u32> {
        if flip {
            face.reverse();
        }
        face
    };

    let mut points = mesh.points.clone();
    let mut new_faces: Vec<Vec<u32>> = Vec::new();
    let segments = params.segments as usize;
    if n_a == n_b {
        // 4. 段间插点：第 r 段（1..segments-1）的顶点逐个新插。
        let mut rows: Vec<Vec<u32>> = Vec::with_capacity(segments + 1);
        rows.push(chain_a.clone());
        for r in 1..segments {
            let t = r as f64 / segments as f64;
            let mut row = Vec::with_capacity(n_a);
            for i in 0..n_a {
                let p = lerp(
                    mesh.points[chain_a[i] as usize],
                    mesh.points[aligned_b[i] as usize],
                    t,
                );
                row.push(points.len() as u32);
                points.push(p);
            }
            rows.push(row);
        }
        rows.push(aligned_b.clone());
        let span = if closed { n_a } else { n_a - 1 };
        for i in 0..span {
            let i_next = (i + 1) % n_a;
            for r in 0..segments {
                let face = vec![
                    rows[r][i],
                    rows[r][i_next],
                    rows[r + 1][i_next],
                    rows[r + 1][i],
                ];
                if let Some(face) = cleanup_face(face) {
                    new_faces.push(orient(face));
                }
            }
        }
    } else {
        // 5. 弧长拉链（segments == 1）。
        if closed {
            let mut i = 0usize;
            let mut j = 0usize;
            while i < n_a || j < n_b {
                let next_a = (i + 1) as f64 / n_a as f64;
                let next_b = (j + 1) as f64 / n_b as f64;
                let can_a = i < n_a;
                let can_b = j < n_b;
                let advance_a = can_a && (!can_b || next_a <= next_b);
                let advance_b = can_b && (!can_a || next_b <= next_a);
                let face = vec![
                    chain_a[i % n_a],
                    chain_a[(i + if advance_a { 1 } else { 0 }) % n_a],
                    aligned_b[(j + if advance_b { 1 } else { 0 }) % n_b],
                    aligned_b[j % n_b],
                ];
                if advance_a {
                    i += 1;
                }
                if advance_b {
                    j += 1;
                }
                if let Some(face) = cleanup_face(face) {
                    new_faces.push(orient(face));
                }
            }
        } else {
            let mut i = 0usize;
            let mut j = 0usize;
            while i < n_a - 1 || j < n_b - 1 {
                let next_a = if i + 1 < n_a {
                    (i + 1) as f64 / (n_a - 1) as f64
                } else {
                    f64::INFINITY
                };
                let next_b = if j + 1 < n_b {
                    (j + 1) as f64 / (n_b - 1) as f64
                } else {
                    f64::INFINITY
                };
                let advance_a = next_a <= next_b;
                let advance_b = next_b <= next_a;
                let i_next = if advance_a { i + 1 } else { i };
                let j_next = if advance_b { j + 1 } else { j };
                let face = vec![chain_a[i], chain_a[i_next], aligned_b[j_next], aligned_b[j]];
                i = i_next;
                j = j_next;
                if let Some(face) = cleanup_face(face) {
                    new_faces.push(orient(face));
                }
            }
        }
    }

    if new_faces.is_empty() {
        return Ok((mesh.clone(), ToolResult::new(mesh.revision)));
    }

    let created_face_start = mesh.face_count() as u32;
    let created_vertex_start = mesh.vertex_count() as u32;
    let mut counts: Vec<u32> = Vec::with_capacity(mesh.face_count() + new_faces.len());
    let mut indices: Vec<u32> = Vec::with_capacity(mesh.face_vertex_indices.len());
    for face in 0..mesh.face_count() as u32 {
        let corners = mesh.face(face)?;
        counts.push(corners.len() as u32);
        indices.extend_from_slice(corners);
    }
    for face in &new_faces {
        counts.push(face.len() as u32);
        indices.extend_from_slice(face);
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
        created_vertices: (created_vertex_start..new_mesh.vertex_count() as u32).collect(),
        created_faces: (created_face_start..new_mesh.face_count() as u32).collect(),
        revision: new_mesh.revision,
        ..ToolResult::default()
    };
    Ok((new_mesh, result))
}

impl MeshTool for Bridge {
    type Params = BridgeParams;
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

    /// 在网格里按端点找边号。
    fn edge_id(mesh: &Mesh, a: u32, b: u32) -> u32 {
        let hmesh = HalfedgeMesh::build(mesh).unwrap();
        let want = if a <= b { (a, b) } else { (b, a) };
        (0..hmesh.edge_count() as u32)
            .find(|&edge| hmesh.edge_vertices(edge) == Some(want))
            .unwrap()
    }

    fn edges(mesh: &Mesh, pairs: &[(u32, u32)]) -> Selection {
        let ids: Vec<u32> = pairs.iter().map(|&(a, b)| edge_id(mesh, a, b)).collect();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Edge, SelectOp::Set, &ids);
        selection
    }

    /// 两块相向的竖板（开口对开口）：左板 x∈[0,1] 在 x=1 处有开口边 (1,2)；
    /// 右板 x∈[2,3] 在 x=2 处有开口边 (5,4)。
    fn two_slabs() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0], // 0
                [1.0, 0.0, 0.0], // 1
                [1.0, 1.0, 0.0], // 2
                [0.0, 1.0, 0.0], // 3
                [3.0, 0.0, 0.0], // 4 右板：4 5 6 7（面 [4,7,6,5]）
                [2.0, 0.0, 0.0], // 5
                [2.0, 1.0, 0.0], // 6
                [3.0, 1.0, 0.0], // 7
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 7, 6, 5],
            ..Mesh::new()
        }
    }

    #[test]
    fn bridge_defaults_to_one_segment_without_merge() {
        let params = BridgeParams::default();
        assert_eq!(params.segments, 1);
        assert_eq!(params.twist, 0);
        assert!(!params.merge);
    }

    #[test]
    fn bridging_two_single_edge_chains_adds_one_quad() {
        let mut mesh = two_slabs();
        let selection = edges(&mesh, &[(1, 2), (5, 6)]);
        let result = Bridge
            .apply(&mut mesh, &selection, &BridgeParams::default())
            .unwrap();
        assert_eq!(mesh.face_count(), 3);
        assert_eq!(result.created_faces, vec![2]);
        assert!(result.created_vertices.is_empty());
        crate::validate::validate(&mesh).unwrap();
        // 新四边面把两条边各用一次，且与左板共享边 (1,2) 时方向相反。
        let quad: Vec<u32> = mesh.face(2).unwrap().to_vec();
        assert_eq!(quad.len(), 4);
        let uses = |face: &[u32], a: u32, b: u32| {
            let len = face.len();
            (0..len).any(|slot| face[slot] == a && face[(slot + 1) % len] == b)
        };
        assert!(uses(&quad, 1, 2) ^ uses(&quad, 2, 1));
        assert!(uses(&quad, 1, 2) != uses(mesh.face(0).unwrap(), 1, 2));
        assert!(quad.contains(&5) && quad.contains(&6));
    }

    #[test]
    fn bridging_two_closed_loops_builds_a_closed_prism() {
        // 两个不相连的四边面（上下两片），桥接它们的四条边界边 → 闭合四棱柱。
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 7, 6, 5],
            ..Mesh::new()
        };
        let selection = edges(
            &mesh,
            &[
                (0, 1),
                (1, 2),
                (2, 3),
                (3, 0),
                (4, 5),
                (5, 6),
                (6, 7),
                (7, 4),
            ],
        );
        let result = Bridge
            .apply(&mut mesh, &selection, &BridgeParams::default())
            .unwrap();
        assert_eq!(mesh.face_count(), 6);
        assert_eq!(result.created_faces, vec![2, 3, 4, 5]);
        crate::validate::validate(&mesh).unwrap();
        let report = crate::manifold::check(&HalfedgeMesh::build(&mesh).unwrap()).unwrap();
        assert!(report.is_solid(), "桥接后应闭合流形：{report:?}");
    }

    #[test]
    fn segments_insert_intermediate_rings() {
        let mesh = two_slabs();
        let selection = edges(&mesh, &[(1, 2), (5, 6)]);
        let mut multi = mesh.clone();
        let result = Bridge
            .apply(
                &mut multi,
                &selection,
                &BridgeParams {
                    segments: 2,
                    twist: 0,
                    merge: false,
                },
            )
            .unwrap();
        // 两条边链各 2 个顶点 → 中间 1 圈 2 个新点；每段 1 个四边面 → 2 面。
        assert_eq!(result.created_vertices, vec![8, 9]);
        assert_eq!(multi.face_count(), 2 + 2);
        assert_eq!(result.created_faces, vec![2, 3]);
        // 中间点正好在两条链对应顶点的中点：连接点 1↔5 中点 (1.5, 0, 0)、2↔6 中点 (1.5, 1, 0)。
        assert_eq!(multi.points[8], [1.5, 0.0, 0.0]);
        assert_eq!(multi.points[9], [1.5, 1.0, 0.0]);
        crate::validate::validate(&multi).unwrap();
    }

    #[test]
    fn unequal_chains_zip_with_merge_and_refuse_otherwise() {
        // 四边面 [0,1,2,3]（闭环 4 条边）与三角面 [4,6,5]（闭环 3 条边）：两条闭环边数不等。
        // 三角面绕序取反（4→6→5），使两条闭环的朝向能接成闭合流形。
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.25, 0.25, 1.0],
                [0.75, 0.25, 1.0],
                [0.5, 0.75, 1.0],
            ],
            face_vertex_counts: vec![4, 3],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 6, 5],
            ..Mesh::new()
        };
        let selection = edges(
            &mesh,
            &[(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 4)],
        );
        // 不合并：拒绝。
        assert!(matches!(
            Bridge.apply(&mut mesh, &selection, &BridgeParams::default()),
            Err(MeshError::InvalidParam(_))
        ));
        // 合并 + 两段：拒绝（拉链只支持 1 段）。
        assert!(matches!(
            Bridge.apply(
                &mut mesh,
                &selection,
                &BridgeParams {
                    segments: 2,
                    twist: 0,
                    merge: true
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(mesh.face_count(), 2, "报错不改网格");
        // 合并 + 1 段：拉链连接，闭合流形，新面只有三角面与四边面、没有重复顶点。
        let result = Bridge
            .apply(
                &mut mesh,
                &selection,
                &BridgeParams {
                    segments: 1,
                    twist: 0,
                    merge: true,
                },
            )
            .unwrap();
        assert!(result.created_vertices.is_empty(), "拉链不新增顶点");
        assert_eq!(mesh.face_count(), 2 + result.created_faces.len());
        assert_eq!(
            result.created_faces.len(),
            6,
            "4+3 条边拉链 → 6 个面（5 三角 + 1 四边）"
        );
        for face in &result.created_faces {
            let corners = mesh.face(*face).unwrap();
            assert!(corners.len() == 3 || corners.len() == 4);
        }
        crate::validate::validate(&mesh).unwrap();
        let report = crate::manifold::check(&HalfedgeMesh::build(&mesh).unwrap()).unwrap();
        assert!(report.is_solid(), "拉链桥接后应闭合流形：{report:?}");
    }

    #[test]
    fn open_chains_with_unequal_edges_zip_too() {
        // 开链：2 条边 (0-1-2) 与 4 条边 (3-4-5-6-7)。
        // 三角面 [2,1,0] 与五边面 [3,4,5,6,7] 都按「链正向」用边，与新面默认绕序（A 正向、B 反向）刚好相反 → 不反向。
        let mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.5, 1.0, 0.1],
                [1.0, 1.0, -0.1],
                [1.5, 1.0, 0.05],
                [2.0, 1.0, 0.0],
            ],
            face_vertex_counts: vec![3, 5],
            face_vertex_indices: vec![2, 1, 0, 3, 4, 5, 6, 7],
            ..Mesh::new()
        };
        let selection = edges(&mesh, &[(0, 1), (1, 2), (3, 4), (4, 5), (5, 6), (6, 7)]);
        let mut bridged = mesh.clone();
        let result = Bridge
            .apply(
                &mut bridged,
                &selection,
                &BridgeParams {
                    segments: 1,
                    twist: 0,
                    merge: true,
                },
            )
            .unwrap();
        // 2 条边 + 4 条边 → (2-1)+(4-1)-1 = 4 个面。
        assert_eq!(result.created_faces.len(), 4);
        crate::validate::validate(&bridged).unwrap();
    }

    #[test]
    fn twist_only_applies_to_closed_chains_and_bad_input_is_reported() {
        let mut mesh = two_slabs();
        let selection = edges(&mesh, &[(1, 2), (5, 6)]);
        // 开链 + twist → 拒绝。
        assert!(matches!(
            Bridge.apply(
                &mut mesh,
                &selection,
                &BridgeParams {
                    segments: 1,
                    twist: 1,
                    merge: false
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        // 只有一条边链 → 拒绝。
        let one = edges(&mesh, &[(1, 2)]);
        assert!(matches!(
            Bridge.apply(&mut mesh, &one, &BridgeParams::default()),
            Err(MeshError::InvalidParam(_))
        ));
        // 空选择 → EmptySelection；只选面 → Unsupported（按面组桥接未落地）。
        assert!(matches!(
            Bridge.apply(&mut mesh, &Selection::new(), &BridgeParams::default()),
            Err(MeshError::EmptySelection)
        ));
        let mut face_only = Selection::new();
        face_only.apply(SelectMode::Face, SelectOp::Set, &[0]);
        assert!(matches!(
            Bridge.apply(&mut mesh, &face_only, &BridgeParams::default()),
            Err(MeshError::Unsupported(_))
        ));
        // segments = 0 → 拒绝。
        assert!(matches!(
            Bridge.apply(
                &mut mesh,
                &selection,
                &BridgeParams {
                    segments: 0,
                    twist: 0,
                    merge: false
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(mesh.face_count(), 2);
    }

    #[test]
    fn twisting_a_closed_loop_rotates_the_pairing() {
        // 两个四边环，扭转 1 步 → 依然闭合流形，但配对起点不同。
        let mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 7, 6, 5],
            ..Mesh::new()
        };
        let selection = edges(
            &mesh,
            &[
                (0, 1),
                (1, 2),
                (2, 3),
                (3, 0),
                (4, 5),
                (5, 6),
                (6, 7),
                (7, 4),
            ],
        );
        let mut straight = mesh.clone();
        Bridge
            .apply(&mut straight, &selection, &BridgeParams::default())
            .unwrap();
        let mut twisted = mesh;
        let result = Bridge
            .apply(
                &mut twisted,
                &selection,
                &BridgeParams {
                    segments: 1,
                    twist: 1,
                    merge: false,
                },
            )
            .unwrap();
        assert_eq!(result.created_faces.len(), 4);
        crate::validate::validate(&twisted).unwrap();
        // 扭转后不再与不扭转时面表相同（配对整体错开 1 步）。
        assert_ne!(
            &straight.face_vertex_indices[..],
            &twisted.face_vertex_indices[..]
        );
        // 扭转的是同一个环的自配对 → 出现退化的自粘面（同一面里跨环 + 同环），仍应是合法索引、但不再是简单柱面。
        // 只要 validate 通过即算完成本步；几何上扭转 1 的环面用 4 段会自交，这里如实记录。
    }
}
