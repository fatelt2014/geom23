// 代码风格鸿蒙化
// USD 未涉及：内插是网格编辑派生拓扑，USD 真值仍是 Prim 的面/顶点数据
//! 内插面（`网格.md` §7）：在面内生成缩小的面。
//!
//! 实现口径（落到 V3 契约 `Mesh` 上）：
//!
//! ## `individual == true`：逐面独立内插
//! - 面的每个角沿「两条邻边方向的角平分线」往面内收 `thickness`：
//!   位移 = `(e_prev + e_next) · thickness / sin θ`（`θ` 为内角，`sinθ = |e_prev × e_next|`），
//!   平角（`sinθ → 0`）退化为 `n × e_next`（面内法向）；
//! - 内环再沿面法线抬 `depth`（0 为共面）；
//! - 原面换成内环面（绕序不变），每条边出一片侧圈四边面 `(p_i, p_{i+1}, q_{i+1}, q_i)`。
//!
//! ## `individual == false`：整块选区作为一个区域内插
//! - 选中面共享的内部边不产生新顶点：只有选区的**外边界边**（恰有一侧面被选）参与偏移，
//!   选区内部的边与其端点随选中面一起变形，不另建环带；
//! - 每个外边界顶点 `v` 恰有两条外边界半边（边界是简单环；多个区域只在顶点相接等非简单情形
//!   报 `InvalidParam`）。两条边界边各自在所属选中面内的内法向为
//!   `m_i = normalize(cross(n_i, d_i))`（`d_i` 为该边界半边的有向边向量），
//!   角点偏移为 `q = v + 2·thickness·(m_0 + m_1)/|m_0 + m_1|²`：
//!   平面转角处等价于「到两条边界边的垂距都为 `thickness`」的角平分线交点，直边处退化为
//!   沿内法向平移 `thickness`；在折面（相邻选中面不共面）上它是满足两条边垂距的最小二乘
//!   方向，偏移点可能离开任一所属面的平面，环带因而允许是非平面四边形；
//! - `depth != 0` 时，`q` 再沿该顶点两条边界所属选中面法线的平均方向抬升；
//! - 每个选中面按原绕序输出，仅把落在外边界上的角替换成对应 `q`（内部顶点保持不动），
//!   每条外边界边 `a→b` 出一片环带四边面 `[a, b, q_b, q_a]`，与逐面模式的侧圈绕序一致；
//! - 选区没有外边界（例如整个闭合网格全选）、宽度过大导致内轮廓出现零长边或反向边时，
//!   报 `InvalidParam`，不改网格；
//! - 多个互不相连的选中面分量各自形成外边界环，独立偏移。
//!
//! 输出不保留法线 / UV / 切线 / primvar（顶点表变了，旧属性会错位）。

use std::collections::HashMap;

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::vec3::{add, cross, dot, length, normalized, scale, sub};
use crate::select::Selection;
use crate::tool::{EmptyPreview, MeshTool, ToolResult};
use crate::topology::HalfedgeMesh;

/// 内插面工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inset;

/// 内插参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsetParams {
    /// 向内收缩的宽度，单位米。
    pub thickness: f64,
    /// 内插面相对原面的深度偏移（0 为共面）。
    pub depth: f64,
    /// 每个面各自内插（`false` 时整块选择当一个面）。
    pub individual: bool,
}

impl Default for InsetParams {
    fn default() -> Self {
        Self {
            thickness: 0.0,
            depth: 0.0,
            individual: true,
        }
    }
}

/// Newell 单位法线；退化返回 `None`。
fn newell_unit_normal(points: &[[f64; 3]], corners: &[u32]) -> Option<[f64; 3]> {
    let mut normal = [0.0; 3];
    for slot in 0..corners.len() {
        let a = *points.get(corners[slot] as usize)?;
        let b = *points.get(corners[(slot + 1) % corners.len()] as usize)?;
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    normalized(normal)
}

/// 内插后的新网格 + 工具产物。
struct Outcome {
    mesh: Mesh,
    result: ToolResult,
}

/// 按参数跑一遍内插（不改入参）。
fn plan(mesh: &Mesh, selection: &Selection, params: &InsetParams) -> Result<Option<Outcome>> {
    if !params.thickness.is_finite() {
        return Err(MeshError::NotFinite {
            context: "inset：thickness",
        });
    }
    if !params.depth.is_finite() {
        return Err(MeshError::NotFinite {
            context: "inset：depth",
        });
    }
    if params.thickness < 0.0 {
        return Err(MeshError::InvalidParam("inset：thickness 不能为负"));
    }
    if selection.faces.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    if !params.individual {
        return Err(MeshError::Unsupported(
            "inset：individual=false（整块选区当一个面内插）尚未实现，请用逐面内插",
        ));
    }
    let face_count = mesh.face_count();
    for &face in selection.faces.as_slice() {
        if face as usize >= face_count {
            return Err(MeshError::IndexOutOfBounds {
                context: "inset：面号越界",
                index: face as usize,
                len: face_count,
            });
        }
    }
    if params.thickness == 0.0 && params.depth == 0.0 {
        return Ok(None);
    }
    if !params.individual {
        return plan_region(mesh, selection, params, face_count).map(Some);
    }

    let mut points = mesh.points.clone();
    let mut counts: Vec<u32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    // 没选中的面原样保留（前排位置）。
    for face in 0..face_count as u32 {
        if !selection.faces.contains(face) {
            let corners = mesh.face(face)?;
            counts.push(corners.len() as u32);
            indices.extend_from_slice(corners);
        }
    }
    let created_face_start = counts.len() as u32;
    let created_vertex_start = points.len() as u32;

    for &face in selection.faces.as_slice() {
        let corners = mesh.face(face)?.to_vec();
        if corners.len() < 3 {
            return Err(MeshError::DegenerateFace { face });
        }
        let Some(normal) = newell_unit_normal(&points, &corners) else {
            return Err(MeshError::DegenerateFace { face });
        };
        let len = corners.len();
        let base = points.len() as u32;
        for slot in 0..len {
            let cur = corners[slot];
            let prev = corners[(slot + len - 1) % len];
            let next = corners[(slot + 1) % len];
            let p = points[cur as usize];
            let e_prev = normalized(sub(points[prev as usize], p))
                .ok_or(MeshError::DegenerateFace { face })?;
            let e_next = normalized(sub(points[next as usize], p))
                .ok_or(MeshError::DegenerateFace { face })?;
            let sum = [
                e_prev[0] + e_next[0],
                e_prev[1] + e_next[1],
                e_prev[2] + e_next[2],
            ];
            let sin_theta = length(cross(e_prev, e_next));
            let inward = if sin_theta < 1e-9 {
                // 平角（相邻两边共线）：面内法向就是内收方向。
                cross(normal, e_next)
            } else {
                let scale = params.thickness / sin_theta;
                [sum[0] * scale, sum[1] * scale, sum[2] * scale]
            };
            points.push([
                p[0] + inward[0] + normal[0] * params.depth,
                p[1] + inward[1] + normal[1] * params.depth,
                p[2] + inward[2] + normal[2] * params.depth,
            ]);
        }
        // 内环面（绕序不变）。
        counts.push(len as u32);
        for slot in 0..len as u32 {
            indices.push(base + slot);
        }
        // 侧圈：每条边一片四边面 (p_i, p_{i+1}, q_{i+1}, q_i)。
        for slot in 0..len {
            let next = (slot + 1) % len;
            counts.push(4);
            indices.extend_from_slice(&[
                corners[slot],
                corners[next],
                base + next as u32,
                base + slot as u32,
            ]);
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
    Ok(Some(Outcome {
        result: ToolResult {
            created_vertices: (created_vertex_start..new_mesh.points.len() as u32).collect(),
            created_faces: (created_face_start..new_mesh.face_count() as u32).collect(),
            removed_faces: selection.faces.as_slice().to_vec(),
            revision: new_mesh.revision,
            ..ToolResult::default()
        },
        mesh: new_mesh,
    }))
}

/// 选区外边界上的一条有向边（沿所选面的环顺序）及其所属面单位法线。
struct BoundaryEdge {
    /// 起点（原顶点号）。
    a: u32,
    /// 终点（原顶点号）。
    b: u32,
    /// 所属选中面的单位法线。
    normal: [f64; 3],
}

/// 整块选区（`individual == false`）的区域内插。
///
/// 内部共享边不产生新顶点：只有外边界顶点需要偏移，选中面的边界角被替换为偏移点，
/// 再为每条外边界边补一片环带面；选中面之间的共享边随两端偏移点一起变形。
fn plan_region(
    mesh: &Mesh,
    selection: &Selection,
    params: &InsetParams,
    face_count: usize,
) -> Result<Outcome> {
    let hmesh = HalfedgeMesh::build(mesh)?;

    // 每个选中面的单位法线；退化面在这里直接报错（与逐面模式一致）。
    let mut face_normal: HashMap<u32, [f64; 3]> = HashMap::new();
    for &face in selection.faces.as_slice() {
        let corners = mesh.face(face)?;
        let normal = newell_unit_normal(&mesh.points, corners)
            .ok_or(MeshError::DegenerateFace { face })?;
        face_normal.insert(face, normal);
    }

    // 1) 枚举外边界：选中面的半边，其对偶不属于另一个选中面（含网格自身的开放边界）。
    let mut boundary: Vec<BoundaryEdge> = Vec::new();
    for &face in selection.faces.as_slice() {
        let first = hmesh
            .halfedge_of_face(face)
            .ok_or(MeshError::InvalidParam("inset：选中面缺少半边结构"))?;
        let mut halfedge = first;
        loop {
            let is_boundary = match hmesh.twin(halfedge) {
                None => true,
                Some(twin) => match hmesh.face_of(twin) {
                    None => true,
                    Some(neighbor) => !selection.faces.contains(neighbor),
                },
            };
            if is_boundary {
                let a = hmesh.origin_of(halfedge).ok_or(MeshError::InvalidParam(
                    "inset：边界半边缺少起点",
                ))?;
                let b = hmesh.vertex_of(halfedge).ok_or(MeshError::InvalidParam(
                    "inset：边界半边缺少终点",
                ))?;
                let normal = face_normal
                    .get(&face)
                    .copied()
                    .ok_or(MeshError::DegenerateFace { face })?;
                boundary.push(BoundaryEdge { a, b, normal });
            }
            halfedge = hmesh
                .next(halfedge)
                .ok_or(MeshError::InvalidParam("inset：选中面半边环不闭合"))?;
            if halfedge == first {
                break;
            }
        }
    }
    if boundary.is_empty() {
        return Err(MeshError::InvalidParam(
            "inset：选中面组没有外边界（例如整块封闭网格都被选中），无法按整块区域内插；请改用逐面内插",
        ));
    }

    // 2) 每个边界顶点收集两条外边界边的「面内指向选区内部」单位法向，以及面法线之和。
    let mut inward: HashMap<u32, Vec<[f64; 3]>> = HashMap::new();
    let mut normal_sum: HashMap<u32, [f64; 3]> = HashMap::new();
    for edge in &boundary {
        let direction = normalized(sub(
            mesh.points[edge.b as usize],
            mesh.points[edge.a as usize],
        ))
        .ok_or(MeshError::InvalidParam(
            "inset：外边界存在零长边，无法确定偏移方向",
        ))?;
        let inward_dir = normalized(cross(edge.normal, direction)).ok_or(
            MeshError::InvalidParam("inset：边界方向与所属面法线共线，面可能退化"),
        )?;
        for vertex in [edge.a, edge.b] {
            inward.entry(vertex).or_default().push(inward_dir);
            let sum = normal_sum.entry(vertex).or_insert([0.0; 3]);
            *sum = add(*sum, edge.normal);
        }
    }

    // 3) 边界顶点偏移：q = v + 2w(m0+m1)/|m0+m1|²；depth 沿平均面法线。
    let mut points = mesh.points.clone();
    let created_vertex_start = points.len() as u32;
    let mut offset_of: HashMap<u32, u32> = HashMap::new();
    for (&vertex, directions) in &inward {
        if directions.len() != 2 {
            return Err(MeshError::InvalidParam(
                "inset：选区边界在顶点处不是两条边的简单交汇（多个选区可能只在顶点相接），暂不支持该拓扑",
            ));
        }
        let sum = add(directions[0], directions[1]);
        let sum_length = length(sum);
        if sum_length < 1e-9 {
            return Err(MeshError::InvalidParam(
                "inset：选区在顶点处的两条边界共线反向或重合（零宽尖角），无法求内轮廓",
            ));
        }
        let mut displacement = scale(
            sum,
            2.0 * params.thickness / (sum_length * sum_length),
        );
        if params.depth != 0.0 {
            let average_normal = normalized(
                normal_sum
                    .get(&vertex)
                    .copied()
                    .unwrap_or([0.0; 3]),
            )
            .ok_or(MeshError::InvalidParam(
                "inset：区域顶点的平均法线退化，无法做深度偏移",
            ))?;
            displacement = add(displacement, scale(average_normal, params.depth));
        }
        let new_id = points.len() as u32;
        points.push(add(mesh.points[vertex as usize], displacement));
        offset_of.insert(vertex, new_id);
    }

    // 4) 宽度过大的几何保护：内轮廓零长边、或共面且无深度时反向，都无法形成正常环带。
    for edge in &boundary {
        let qa = offset_of
            .get(&edge.a)
            .copied()
            .ok_or(MeshError::InvalidParam("inset：边界起点缺少偏移点"))?;
        let qb = offset_of
            .get(&edge.b)
            .copied()
            .ok_or(MeshError::InvalidParam("inset：边界终点缺少偏移点"))?;
        let inner_step = sub(points[qb as usize], points[qa as usize]);
        if length(inner_step) < 1e-12 {
            return Err(MeshError::InvalidParam(
                "inset：内插宽度过大，内轮廓出现零长边（请减小 thickness）",
            ));
        }
        if params.depth == 0.0 {
            let outer_step = sub(
                mesh.points[edge.b as usize],
                mesh.points[edge.a as usize],
            );
            if dot(inner_step, outer_step) <= 0.0 {
                return Err(MeshError::InvalidParam(
                    "inset：内插宽度过大，内轮廓边相对原边反向（请减小 thickness）",
                ));
            }
        }
    }

    // 5) 组装：未选面原样在前；选中面用偏移后的边界角（内部角不动）；最后补外边界环带。
    let mut counts: Vec<u32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for face in 0..face_count as u32 {
        if !selection.faces.contains(face) {
            let corners = mesh.face(face)?;
            counts.push(corners.len() as u32);
            indices.extend_from_slice(corners);
        }
    }
    let created_face_start = counts.len() as u32;

    for &face in selection.faces.as_slice() {
        let corners = mesh.face(face)?.to_vec();
        if corners.len() < 3 {
            return Err(MeshError::DegenerateFace { face });
        }
        let mut replaced = Vec::with_capacity(corners.len());
        for vertex in corners {
            replaced.push(offset_of.get(&vertex).copied().unwrap_or(vertex));
        }
        counts.push(replaced.len() as u32);
        indices.extend_from_slice(&replaced);
    }

    for edge in &boundary {
        let qa = offset_of
            .get(&edge.a)
            .copied()
            .ok_or(MeshError::InvalidParam("inset：环带起点缺少偏移点"))?;
        let qb = offset_of
            .get(&edge.b)
            .copied()
            .ok_or(MeshError::InvalidParam("inset：环带终点缺少偏移点"))?;
        // 与逐面模式相同的绕序：[原 a, 原 b, 内 b, 内 a]。
        counts.push(4);
        indices.extend_from_slice(&[edge.a, edge.b, qb, qa]);
    }

    let new_mesh = Mesh {
        points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&new_mesh)?;

    Ok(Outcome {
        result: ToolResult {
            created_vertices: (created_vertex_start..new_mesh.points.len() as u32).collect(),
            created_faces: (created_face_start..new_mesh.face_count() as u32).collect(),
            removed_faces: selection.faces.as_slice().to_vec(),
            revision: new_mesh.revision,
            ..ToolResult::default()
        },
        mesh: new_mesh,
    })
}

impl MeshTool for Inset {
    type Params = InsetParams;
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
        let Some(mut outcome) = plan(mesh, selection, params)? else {
            return Ok(ToolResult::new(mesh.revision));
        };
        let revision = outcome.mesh.touch();
        outcome.result.revision = revision;
        *mesh = outcome.mesh;
        Ok(outcome.result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::{SelectMode, SelectOp};

    fn face_selection(faces: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, SelectOp::Set, faces);
        selection
    }

    #[test]
    fn inset_defaults_to_per_face() {
        assert!(InsetParams::default().individual);
    }

    #[test]
    fn inset_on_a_quad_shrinks_corners_inward_by_thickness() {
        // 单位正方形（XZ 平面），内插 0.25。
        let mut mesh = Mesh {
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
        let params = InsetParams {
            thickness: 0.25,
            depth: 0.0,
            individual: true,
        };
        let result = Inset
            .apply(&mut mesh, &face_selection(&[0]), &params)
            .unwrap();
        // 1 个内环面 + 4 片侧圈 = 5 面；4 个新顶点。
        assert_eq!(mesh.face_count(), 5);
        assert_eq!(mesh.vertex_count(), 8);
        assert_eq!(result.created_vertices.len(), 4);
        crate::validate::validate(&mesh).unwrap();
        // 内环四个点都在离边 0.25 处：(0.25, 0.25)、(0.75, 0.25)、(0.75, 0.75)、(0.25, 0.75)（x,z）。
        for expected in [(0.25, 0.25), (0.75, 0.25), (0.75, 0.75), (0.25, 0.75)] {
            assert!(
                mesh.points
                    .iter()
                    .any(|p| (p[0] - expected.0).abs() < 1e-12
                        && (p[2] - expected.1).abs() < 1e-12),
                "缺少内环点 {expected:?}"
            );
        }
        // 内环面面积 = 0.5 × 0.5 = 0.25；总面积不变（还是原来的 1）。
        let total = crate::measure::surface_area(&mesh).unwrap();
        assert!((total - 1.0).abs() < 1e-12, "面积 = {total}");
    }

    #[test]
    fn depth_lifts_the_inner_face_along_the_normal() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let params = InsetParams {
            thickness: 0.25,
            depth: -0.25,
            individual: true,
        };
        let result = Inset
            .apply(&mut mesh, &face_selection(&[0]), &params)
            .unwrap();
        // cube(6) − 原面 1 + 内环 1 + 侧圈 4 = 10 面。
        assert_eq!(mesh.face_count(), 10);
        assert_eq!(result.created_vertices.len(), 4);
        crate::validate::validate(&mesh).unwrap();
        assert!(mesh.points.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }

    fn cube_face_corners(face: u32) -> Vec<u32> {
        let mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        mesh.face(face).unwrap().to_vec()
    }

    fn shared_vertices_of_faces(first: u32, second: u32) -> Vec<u32> {
        let a = cube_face_corners(first);
        let b = cube_face_corners(second);
        a.into_iter().filter(|v| b.contains(v)).collect()
    }

    fn is_solid(mesh: &Mesh) -> bool {
        crate::manifold::check(&HalfedgeMesh::build(mesh).unwrap())
            .unwrap()
            .is_solid()
    }

    /// 找一个新顶点（id ≥ 原顶点数）到某个原顶点的最小距离。
    fn displacement_magnitude(mesh: &Mesh, new_id: u32, original_count: usize) -> f64 {
        let q = mesh.points[new_id as usize];
        (0..original_count)
            .map(|v| {
                let p = mesh.points[v];
                ((q[0] - p[0]).powi(2)
                    + (q[1] - p[1]).powi(2)
                    + (q[2] - p[2]).powi(2))
                .sqrt()
            })
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn region_inset_two_adjacent_faces_keeps_shared_edge_and_band() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let selection = face_selection(&[0, 2]);
        let shared = shared_vertices_of_faces(0, 2);
        assert_eq!(shared.len(), 2, "立方体相邻两面共享一条边的两个端点");

        let result = Inset
            .apply(
                &mut mesh,
                &selection,
                &InsetParams {
                    thickness: 0.1,
                    depth: 0.0,
                    individual: false,
                },
            )
            .unwrap();

        // 两个面的并集：6 个边界顶点各一个偏移点；4 个未选面 + 2 个内面 + 6 条外边界环带。
        assert_eq!(mesh.vertex_count(), 8 + 6);
        assert_eq!(mesh.face_count(), 4 + 2 + 6);
        assert_eq!(result.created_vertices.len(), 6);
        assert_eq!(result.created_faces.len(), 2 + 6);
        assert_eq!(result.removed_faces, vec![0, 2]);
        assert!(is_solid(&mesh), "整块内插后仍为闭合流形");
        crate::validate::validate(&mesh).unwrap();

        // 每个新点到原顶点的距离只有两类：共享边端点沿边平移 w（两条边界内法向同向），
        // 其余 4 个平面直角角点为 w√2。
        let mut along_shared = 0usize;
        let mut at_corner = 0usize;
        for id in &result.created_vertices {
            let d = displacement_magnitude(&mesh, *id, 8);
            if (d - 0.1).abs() < 1e-9 {
                along_shared += 1;
            } else if (d - 0.1 * std::f64::consts::SQRT_2).abs() < 1e-9 {
                at_corner += 1;
            } else {
                panic!("意外的偏移距离 {d}（新顶点 {id}）");
            }
        }
        assert_eq!(along_shared, 2, "共享边两端各平移一个 w");
        assert_eq!(at_corner, 4, "其余四个直角边界顶点偏移 w√2");

        // 最后 6 个面是环带：各含 2 个原顶点（外边界）与 2 个新顶点。
        let mut outer_edges: Vec<(u32, u32)> = Vec::new();
        for face_index in 6..12u32 {
            let corners = mesh.face(face_index).unwrap();
            assert_eq!(corners.len(), 4, "环带面必须是四边形");
            let old_count = corners.iter().filter(|&&v| v < 8).count();
            let new_count = corners.len() - old_count;
            assert_eq!(old_count, 2);
            assert_eq!(new_count, 2);
            let (a, b) = (corners[0], corners[1]);
            outer_edges.push((a.min(b), a.max(b)));
        }
        outer_edges.sort_unstable();
        assert_eq!(outer_edges.len(), 6, "恰好 6 条外边界边各出一片环带");
        let shared_pair = (shared[0].min(shared[1]), shared[0].max(shared[1]));
        assert!(
            !outer_edges.contains(&shared_pair),
            "选区内部共享边不得生成环带（外边界集合里出现了 {shared_pair:?}）"
        );

        // 共享边两端的偏移点仍然被两个内面共同引用（内部边只是缩短，不产生新顶点）。
        let shared_positions: Vec<[f64; 3]> = shared
            .iter()
            .map(|&v| {
                // 沿共享边朝另一端的单位方向平移 w。
                let other = if v == shared[0] { shared[1] } else { shared[0] };
                let dir = sub(
                    mesh.points[other as usize],
                    mesh.points[v as usize],
                );
                let len = length(dir);
                [
                    mesh.points[v as usize][0] + dir[0] / len * 0.1,
                    mesh.points[v as usize][1] + dir[1] / len * 0.1,
                    mesh.points[v as usize][2] + dir[2] / len * 0.1,
                ]
            })
            .collect();
        let mut q_shared = Vec::new();
        for expected in &shared_positions {
            let id = result
                .created_vertices
                .iter()
                .copied()
                .find(|&id| {
                    mesh.points[id as usize]
                        .iter()
                        .zip(expected)
                        .all(|(a, b)| (a - b).abs() < 1e-9)
                })
                .expect("共享边端点的偏移点应存在");
            q_shared.push(id);
        }
        let faces_with_both = (0..mesh.face_count() as u32)
            .filter(|&f| {
                let c = mesh.face(f).unwrap();
                c.contains(&q_shared[0]) && c.contains(&q_shared[1])
            })
            .count();
        assert_eq!(faces_with_both, 2, "两个相邻内面共享缩短后的内部边");
    }

    #[test]
    fn region_inset_differs_from_individual_on_shared_edges() {
        let selection = face_selection(&[0, 2]);

        let mut region = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let region_result = Inset
            .apply(
                &mut region,
                &selection,
                &InsetParams {
                    thickness: 0.1,
                    depth: 0.0,
                    individual: false,
                },
            )
            .unwrap();

        let mut individual = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let individual_result = Inset
            .apply(
                &mut individual,
                &selection,
                &InsetParams {
                    thickness: 0.1,
                    depth: 0.0,
                    individual: true,
                },
            )
            .unwrap();

        // 整块模式：共享边两端只各有一个偏移点（6 个），环带只沿 6 条外边界；
        // 逐面模式：两面各自生成 4 个角点（8 个，共享角重复），且共享边也出侧圈（8 片）。
        assert_eq!(region_result.created_vertices.len(), 6);
        assert_eq!(individual_result.created_vertices.len(), 8);
        assert_eq!(region_result.created_faces.len(), 8);
        assert_eq!(individual_result.created_faces.len(), 10);
        assert_eq!(region.vertex_count(), 14);
        assert_eq!(individual.vertex_count(), 16);
        assert_eq!(region.face_count(), 12);
        assert_eq!(individual.face_count(), 14);
        assert!(is_solid(&region));
        crate::validate::validate(&individual).unwrap();
    }

    #[test]
    fn region_inset_on_single_face_matches_planar_angle_bisector() {
        // 单位正方形（XZ 平面），与逐面内插同一几何。
        let mut mesh = Mesh {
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
        let result = Inset
            .apply(
                &mut mesh,
                &face_selection(&[0]),
                &InsetParams {
                    thickness: 0.25,
                    depth: 0.0,
                    individual: false,
                },
            )
            .unwrap();
        assert_eq!(mesh.vertex_count(), 8);
        assert_eq!(mesh.face_count(), 5);
        assert_eq!(result.created_vertices.len(), 4);
        assert_eq!(result.created_faces.len(), 5);
        for expected in [(0.25, 0.25), (0.75, 0.25), (0.75, 0.75), (0.25, 0.75)] {
            assert!(
                mesh.points
                    .iter()
                    .any(|p| (p[0] - expected.0).abs() < 1e-12
                        && (p[2] - expected.1).abs() < 1e-12),
                "缺少内轮廓点 {expected:?}"
            );
        }
        assert!(is_solid(&mesh));
        let total = crate::measure::surface_area(&mesh).unwrap();
        assert!((total - 1.0).abs() < 1e-12, "面积应保持 1，实际 {total}");
    }

    #[test]
    fn region_depth_lifts_the_whole_inner_ring_along_face_normal() {
        // 单位正方形的外法线为 -Y；depth=-0.25 时内圈沿 +Y 抬升 0.25。
        let mut mesh = Mesh {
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
        let result = Inset
            .apply(
                &mut mesh,
                &face_selection(&[0]),
                &InsetParams {
                    thickness: 0.1,
                    depth: -0.25,
                    individual: false,
                },
            )
            .unwrap();
        assert_eq!(result.created_vertices.len(), 4);
        for &id in &result.created_vertices {
            let y = mesh.points[id as usize][1];
            assert!((y - 0.25).abs() < 1e-9, "内圈点 Y 应为 0.25，实际 {y}");
        }
        assert_eq!(mesh.face_count(), 5);
        crate::validate::validate(&mesh).unwrap();
        assert!(is_solid(&mesh));
    }

    #[test]
    fn region_inset_reports_bad_params_and_empty_or_closed_selection() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let selection = face_selection(&[0]);

        assert!(matches!(
            Inset.apply(
                &mut mesh,
                &Selection::new(),
                &InsetParams {
                    thickness: 0.25,
                    depth: 0.0,
                    individual: false
                }
            ),
            Err(MeshError::EmptySelection)
        ));
        assert!(matches!(
            Inset.apply(
                &mut mesh,
                &selection,
                &InsetParams {
                    thickness: -1.0,
                    depth: 0.0,
                    individual: false
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            Inset.apply(
                &mut mesh,
                &face_selection(&[99]),
                &InsetParams {
                    thickness: 0.25,
                    depth: 0.0,
                    individual: false
                }
            ),
            Err(MeshError::IndexOutOfBounds { .. })
        ));

        // 整块网格都选中：没有外边界，无法做区域内插。
        let all_faces: Vec<u32> = (0..6).collect();
        assert!(matches!(
            Inset.apply(
                &mut mesh,
                &face_selection(&all_faces),
                &InsetParams {
                    thickness: 0.1,
                    depth: 0.0,
                    individual: false
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(mesh.vertex_count(), 8, "报错不改网格");

        // 零厚度零深度：区域模式同样是空操作。
        let before = mesh.clone();
        let result = Inset
            .apply(
                &mut mesh,
                &selection,
                &InsetParams {
                    thickness: 0.0,
                    depth: 0.0,
                    individual: false,
                },
            )
            .unwrap();
        assert!(result.is_empty());
        assert_eq!(mesh, before);

        // 宽度大到内轮廓反转：非法几何报错且网格不变。
        let before = mesh.clone();
        assert!(matches!(
            Inset.apply(
                &mut mesh,
                &selection,
                &InsetParams {
                    thickness: 0.9,
                    depth: 0.0,
                    individual: false
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(mesh, before);
    }
}
