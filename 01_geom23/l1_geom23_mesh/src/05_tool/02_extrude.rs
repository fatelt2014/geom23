// 代码风格鸿蒙化
// USD 未涉及：几何编辑算子；USD 真值是 `UsdGeomMesh`，本文件只产出扁平拓扑与编辑期顶点对。
//! 挤出（`网格.md` §7 表首行）：面挤出、沿法线挤出、边挤出成面、点挤出只长连接边。
//!
//! 实现口径（自 V2 `mesh/geom/ops/extrude.rs` 迁入，落到 V3 `Mesh` 的扁平数组上）：
//! - 面挤出：每个选中面独立处理（相邻面一起选时各自一圈侧壁，不合并选区——与 V2 已知边界同口径）：
//!   原面换成平移后的盖面（新顶点副本，绕序不变），每条边出一片侧壁 `(a, b, b′, a′)`；
//! - 边挤出：只对**边界边**（只挂一个面）成立，用该面的法线作挤出方向，出一片 `(a, b, b′, a′)`；
//!   两侧都有面的内部边不适用，跳过（不瞎挤）；
//! - 点挤出（[`Extrude::apply_vertices`]）：复制每个选中顶点，偏移方向取其邻接面法线之和的归一化
//!   （`along_normal == false` 时用 [`ExtrudeParams::direction`]）；副本追加在 `points` 末尾，
//!   **原面表与原顶点坐标不变**。点挤出只产生连接边（原顶点 → 副本），而契约 `Mesh` 没有独立边表、
//!   连接边也不是任何面的角，因此顶点对通过 [`VertexExtrudeResult::edges`] 返回，不写进 `Mesh`；
//!   邻接法线平均为零（孤立点或法线相互抵消）的顶点记入
//!   [`VertexExtrudeResult::skipped_vertices`]，与 V2 `extrude::vertices` 的 `notApplicable` 同口径；
//! - 通用 [`MeshTool::apply`] 只回 [`ToolResult`]（没有承载顶点对的字段），所以纯点选且挤出距离
//!   非零时返回 [`MeshError::InvalidParam`] 并指向 [`Extrude::apply_vertices`]，不静默丢弃连接边；
//! - 输出不保留法线 / UV / 切线 / primvar（顶点表变了，旧属性会错位），由调用方重算。

use crate::adjacency::{edge_faces, face_ring};
use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::select::Selection;
use crate::tool::{EmptyPreview, MeshTool, ToolResult};
use crate::topology::HalfedgeMesh;

/// 挤出工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extrude;

/// 挤出参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtrudeParams {
    /// 挤出距离，单位米；负值表示压入。
    pub distance: f64,
    /// 沿选中元素法线挤出（`false` 时沿指定方向 [`ExtrudeParams::direction`]）。
    pub along_normal: bool,
    /// `along_normal == false` 时使用的方向。
    pub direction: [f64; 3],
}

impl Default for ExtrudeParams {
    fn default() -> Self {
        Self {
            distance: 0.0,
            along_normal: true,
            direction: [0.0, 1.0, 0.0],
        }
    }
}

/// 点挤出产生的一条连接边：被挤出的原顶点到偏移副本。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexExtrusionEdge {
    /// 被挤出的原顶点号。
    pub source: u32,
    /// 沿平均法线 / 指定方向偏移后新建的副本顶点号。
    pub copy: u32,
}

/// 点挤出的产物。
///
/// 新顶点只追加在网格点表末尾，面表不变；连接边不是面的角，无法存入 USD 扁平数组，
/// 故以顶点对形式随结果返回（编辑器可据此画辅助线 / 加入边选择集）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VertexExtrudeResult {
    /// 新建副本顶点号（按选中顶点升序），与 [`Self::edges`] 一一对应。
    pub created_vertices: Vec<u32>,
    /// 每条连接边 `(原顶点, 副本顶点)`；被跳过的顶点不在其中。
    pub edges: Vec<VertexExtrusionEdge>,
    /// 因邻接面法线平均为零（孤立点或法线抵消）而未挤出的原顶点号。
    pub skipped_vertices: Vec<u32>,
    /// 改后网格的修订号；没有任何副本时保持原修订号。
    pub revision: u64,
}

impl VertexExtrudeResult {
    /// 没有生成任何副本（距离为零或全部被跳过）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.created_vertices.is_empty() && self.edges.is_empty()
    }
}

/// 参数校验：距离有限；非法线模式时方向有限且非零。
fn validate_params(params: &ExtrudeParams) -> Result<()> {
    if !params.distance.is_finite() {
        return Err(MeshError::NotFinite {
            context: "extrude：distance",
        });
    }
    if !params.along_normal {
        if params.direction.iter().any(|v| !v.is_finite()) {
            return Err(MeshError::NotFinite {
                context: "extrude：direction",
            });
        }
        let len2 = params.direction.iter().map(|v| v * v).sum::<f64>();
        if len2 < 1e-24 {
            return Err(MeshError::InvalidParam("extrude：direction 不能是零向量"));
        }
    }
    Ok(())
}

/// 单位挤出方向：法线模式用面法线，方向模式用归一的 `direction`。
fn extrusion_direction(normal: [f64; 3], params: &ExtrudeParams) -> Option<[f64; 3]> {
    if params.along_normal {
        return Some(normal);
    }
    let len = params.direction.iter().map(|v| v * v).sum::<f64>().sqrt();
    if len < 1e-12 {
        return None;
    }
    Some([
        params.direction[0] / len,
        params.direction[1] / len,
        params.direction[2] / len,
    ])
}

/// Newell 法线（单位）；退化面返回 `None`。
fn newell_unit_normal(points: &[[f64; 3]], corners: &[u32]) -> Option<[f64; 3]> {
    let mut normal = [0.0; 3];
    for slot in 0..corners.len() {
        let a = *points.get(corners[slot] as usize)?;
        let b = *points.get(corners[(slot + 1) % corners.len()] as usize)?;
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if len < 1e-12 {
        return None;
    }
    Some([normal[0] / len, normal[1] / len, normal[2] / len])
}

/// 顶点邻接面法线之和的归一化方向。
///
/// 没有有效邻接面，或各面法线相加后长度平方低于 `1e-12`（孤立点 / 法线抵消）时返回 `None`；
/// 退化面（面积为零）不计入求和，与 V2 对点扇法线的处理一致。
fn average_vertex_normal(
    mesh: &Mesh,
    hmesh: &HalfedgeMesh,
    vertex: u32,
) -> Result<Option<[f64; 3]>> {
    let faces = face_ring(hmesh, vertex)?;
    let mut sum = [0.0; 3];
    let mut valid = 0usize;
    for face in faces {
        let corners = mesh.face(face)?;
        if let Some(normal) = newell_unit_normal(&mesh.points, corners) {
            sum[0] += normal[0];
            sum[1] += normal[1];
            sum[2] += normal[2];
            valid += 1;
        }
    }
    if valid == 0 {
        return Ok(None);
    }
    let len2 = sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2];
    if len2 < 1e-12 {
        return Ok(None);
    }
    let len = len2.sqrt();
    Ok(Some([sum[0] / len, sum[1] / len, sum[2] / len]))
}

/// 挤出后的新网格 + 工具产物。
struct Outcome {
    mesh: Mesh,
    result: ToolResult,
}

/// 按参数跑一遍面 / 边挤出（不改入参）；选择为空 / 参数非法在这里报错。
///
/// 纯点选的连接边无法由 [`ToolResult`] 承载，这里返回明确的参数错误，引导调用方使用
/// [`Extrude::apply_vertices`]；距离为零时仍是不产生副本的空操作。
fn plan(mesh: &Mesh, selection: &Selection, params: &ExtrudeParams) -> Result<Option<Outcome>> {
    validate_params(params)?;
    if selection.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    if params.distance == 0.0 {
        return Ok(None);
    }
    if !selection.faces.is_empty() {
        return plan_faces(mesh, selection, params).map(Some);
    }
    if !selection.edges.is_empty() {
        return plan_edges(mesh, selection, params).map(Some);
    }
    Err(MeshError::InvalidParam(
        "extrude：点挤出只产生不被面表承载的连接边，MeshTool::apply 的 ToolResult 没有顶点对字段；请改用 Extrude::apply_vertices",
    ))
}

/// 点挤出的纯计算：追加副本顶点，面表与原坐标保持不变；返回新网格与顶点对产物。
///
/// 距离为零、或所有选中点的平均法线都为零时不追加顶点，`revision` 保持入参网格的修订号。
fn plan_vertices(
    mesh: &Mesh,
    selection: &Selection,
    params: &ExtrudeParams,
) -> Result<(Mesh, VertexExtrudeResult)> {
    validate_params(params)?;
    let ids = selection.vertices.as_slice();
    if ids.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let vertex_count = mesh.vertex_count();
    for &vertex in ids {
        if vertex as usize >= vertex_count {
            return Err(MeshError::IndexOutOfBounds {
                context: "extrude：顶点号越界",
                index: vertex as usize,
                len: vertex_count,
            });
        }
    }

    let mut result = VertexExtrudeResult {
        revision: mesh.revision,
        ..VertexExtrudeResult::default()
    };
    if params.distance == 0.0 {
        return Ok((mesh.clone(), result));
    }

    let hmesh = HalfedgeMesh::build(mesh)?;
    let mut points = mesh.points.clone();
    for &source in ids {
        let direction = if params.along_normal {
            match average_vertex_normal(mesh, &hmesh, source)? {
                Some(normal) => normal,
                None => {
                    result.skipped_vertices.push(source);
                    continue;
                }
            }
        } else {
            extrusion_direction([0.0; 3], params)
                .ok_or_else(|| MeshError::InvalidParam("extrude：direction 不能是零向量"))?
        };
        let offset = [
            direction[0] * params.distance,
            direction[1] * params.distance,
            direction[2] * params.distance,
        ];
        let original = points[source as usize];
        let copy = points.len() as u32;
        points.push([
            original[0] + offset[0],
            original[1] + offset[1],
            original[2] + offset[2],
        ]);
        result.created_vertices.push(copy);
        result.edges.push(VertexExtrusionEdge { source, copy });
    }

    if result.created_vertices.is_empty() {
        // 距离非零但每个点都被跳过：不产生几何变化，也不递增修订号。
        return Ok((mesh.clone(), result));
    }

    let new_mesh = Mesh {
        points,
        face_vertex_counts: mesh.face_vertex_counts.clone(),
        face_vertex_indices: mesh.face_vertex_indices.clone(),
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&new_mesh)?;
    Ok((new_mesh, result))
}

/// 面挤出。
fn plan_faces(mesh: &Mesh, selection: &Selection, params: &ExtrudeParams) -> Result<Outcome> {
    let face_count = mesh.face_count();
    for &face in selection.faces.as_slice() {
        if face as usize >= face_count {
            return Err(MeshError::IndexOutOfBounds {
                context: "extrude：面号越界",
                index: face as usize,
                len: face_count,
            });
        }
    }
    let mut points = mesh.points.clone();
    let mut counts: Vec<u32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // 没选中的面原样保留（相对顺序不变，前排位置）。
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
        let Some(normal) = newell_unit_normal(&points, &corners) else {
            return Err(MeshError::DegenerateFace { face });
        };
        let Some(direction) = extrusion_direction(normal, params) else {
            return Err(MeshError::InvalidParam("extrude：direction 不能是零向量"));
        };
        let offset = [
            direction[0] * params.distance,
            direction[1] * params.distance,
            direction[2] * params.distance,
        ];
        let base = points.len() as u32;
        for &vertex in &corners {
            let p = points[vertex as usize];
            points.push([p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]]);
        }
        // 盖面：绕序不变（平移不改朝向），顶点换成新副本。
        counts.push(corners.len() as u32);
        for slot in 0..corners.len() as u32 {
            indices.push(base + slot);
        }
        // 侧壁：每条边一片四边面 (a, b, b′, a′)，法线朝外 (b−a)×offset。
        let len = corners.len();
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

/// 边界边挤出成面（内部边跳过）。
fn plan_edges(mesh: &Mesh, selection: &Selection, params: &ExtrudeParams) -> Result<Outcome> {
    let hmesh = HalfedgeMesh::build(mesh)?;
    let edge_count = hmesh.edge_count();
    for &edge in selection.edges.as_slice() {
        if edge as usize >= edge_count {
            return Err(MeshError::IndexOutOfBounds {
                context: "extrude：边号越界",
                index: edge as usize,
                len: edge_count,
            });
        }
    }
    let mut points = mesh.points.clone();
    let mut counts: Vec<u32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for face in 0..mesh.face_count() as u32 {
        let corners = mesh.face(face)?;
        counts.push(corners.len() as u32);
        indices.extend_from_slice(corners);
    }
    let created_face_start = counts.len() as u32;
    let created_vertex_start = points.len() as u32;

    for &edge in selection.edges.as_slice() {
        let faces = edge_faces(&hmesh, edge)?;
        let face = match faces {
            [Some(face), None] | [None, Some(face)] => face,
            _ => continue,
        };
        // 取落在面内侧的那条半边，保证 (a → b) 是该面的逆时针边界方向。
        let Some(representative) = hmesh.halfedge_of_edge(edge) else {
            continue;
        };
        let inside = if hmesh.face_of(representative) == Some(face) {
            representative
        } else {
            match hmesh.twin(representative) {
                Some(twin) => twin,
                None => continue,
            }
        };
        let (Some(a), Some(b)) = (hmesh.origin_of(inside), hmesh.vertex_of(inside)) else {
            continue;
        };
        let corners = mesh.face(face)?.to_vec();
        let Some(normal) = newell_unit_normal(&points, &corners) else {
            return Err(MeshError::DegenerateFace { face });
        };
        let Some(direction) = extrusion_direction(normal, params) else {
            return Err(MeshError::InvalidParam("extrude：direction 不能是零向量"));
        };
        let offset = [
            direction[0] * params.distance,
            direction[1] * params.distance,
            direction[2] * params.distance,
        ];
        let pa = points[a as usize];
        let pb = points[b as usize];
        let a2 = points.len() as u32;
        points.push([pa[0] + offset[0], pa[1] + offset[1], pa[2] + offset[2]]);
        let b2 = points.len() as u32;
        points.push([pb[0] + offset[0], pb[1] + offset[1], pb[2] + offset[2]]);
        counts.push(4);
        indices.extend_from_slice(&[a, b, b2, a2]);
    }

    if counts.len() as u32 == created_face_start {
        // 一条边界边都没挤到（全是内部边）：网格原样不动。
        return Ok(Outcome {
            result: ToolResult::new(mesh.revision),
            mesh: mesh.clone(),
        });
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
            revision: new_mesh.revision,
            ..ToolResult::default()
        },
        mesh: new_mesh,
    })
}

impl Extrude {
    /// 点挤出：复制选中顶点并沿邻接平均法线（或指定方向）偏移。
    ///
    /// 只追加顶点、**不改变任何面**；每条原顶点到副本的连接边作为
    /// [`VertexExtrusionEdge`] 返回（契约没有独立边表，连接边不写入 `Mesh`）。
    /// 零法线 / 孤立点在 [`VertexExtrudeResult::skipped_vertices`] 中显式列出；
    /// 没有任何副本时网格与修订号都不变。
    ///
    /// 与通用 [`MeshTool::apply`] 的区别：后者的 [`ToolResult`] 无法携带顶点对，
    /// 纯点选且距离非零时会返回 [`MeshError::InvalidParam`] 引导到本方法。
    pub fn apply_vertices(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &ExtrudeParams,
    ) -> Result<VertexExtrudeResult> {
        let (mut new_mesh, mut result) = plan_vertices(mesh, selection, params)?;
        if result.created_vertices.is_empty() {
            result.revision = mesh.revision;
            return Ok(result);
        }
        new_mesh.revision = mesh.revision;
        let revision = new_mesh.touch();
        result.revision = revision;
        *mesh = new_mesh;
        Ok(result)
    }
}

impl MeshTool for Extrude {
    type Params = ExtrudeParams;
    type Preview = EmptyPreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        // 预览只做可行性判断：参数 / 选择 / 退化面 / 点法线在这一步就会报出来。
        let vertex_only = selection.faces.is_empty()
            && selection.edges.is_empty()
            && !selection.vertices.is_empty();
        if vertex_only {
            let _ = plan_vertices(mesh, selection, params)?;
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
        let Some(mut outcome) = plan(mesh, selection, params)? else {
            // 距离为 0：不改网格，返回空产物。
            return Ok(ToolResult::new(mesh.revision));
        };
        if outcome.result.is_empty() {
            return Ok(ToolResult::new(mesh.revision));
        }
        let revision = outcome.mesh.touch();
        outcome.result.revision = revision;
        *mesh = outcome.mesh;
        Ok(outcome.result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::SelectMode;
    use crate::select::SelectOp;

    fn face_selection(faces: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, SelectOp::Set, faces);
        selection
    }

    fn vertex_selection(vertices: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, SelectOp::Set, vertices);
        selection
    }

    #[test]
    fn default_params_follow_the_normal() {
        let params = ExtrudeParams::default();
        assert!(params.along_normal);
        assert_eq!(params.distance, 0.0);
    }

    #[test]
    fn extruding_a_cube_face_along_normal_adds_a_cap_and_four_walls() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let selection = face_selection(&[0]);
        let params = ExtrudeParams {
            distance: 1.0,
            ..ExtrudeParams::default()
        };
        let result = Extrude.apply(&mut mesh, &selection, &params).unwrap();
        // 6 面 − 1 原面 + 1 盖面 + 4 侧壁 = 10 面；8 + 4 = 12 个点。
        assert_eq!(mesh.face_count(), 10);
        assert_eq!(mesh.vertex_count(), 12);
        assert_eq!(result.created_vertices.len(), 4);
        assert_eq!(result.created_faces.len(), 5);
        assert_eq!(result.removed_faces, vec![0]);
        crate::validate::validate(&mesh).unwrap();
        // 单位立方体挤出一格 → 体积变成 2。
        let volume = crate::measure::volume(&mesh).unwrap();
        assert!((volume - 2.0).abs() < 1e-12, "体积 = {volume}");
    }

    #[test]
    fn fixed_direction_ignores_the_face_normal() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let selection = face_selection(&[0]);
        let params = ExtrudeParams {
            distance: 0.5,
            along_normal: false,
            direction: [0.0, 1.0, 0.0],
        };
        Extrude.apply(&mut mesh, &selection, &params).unwrap();
        assert_eq!(mesh.face_count(), 10);
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn zero_distance_is_a_no_op_and_empty_selection_is_refused() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let before = mesh.clone();
        let selection = face_selection(&[0]);
        let result = Extrude
            .apply(
                &mut mesh,
                &selection,
                &ExtrudeParams {
                    distance: 0.0,
                    ..ExtrudeParams::default()
                },
            )
            .unwrap();
        assert!(result.is_empty());
        assert_eq!(mesh, before);

        assert!(matches!(
            Extrude.apply(
                &mut mesh,
                &Selection::new(),
                &ExtrudeParams {
                    distance: 1.0,
                    ..ExtrudeParams::default()
                }
            ),
            Err(MeshError::EmptySelection)
        ));
        assert_eq!(mesh, before, "失败时网格必须原样");
    }

    #[test]
    fn boundary_edge_extrudes_into_a_quad_and_interior_edge_is_skipped() {
        // 单个四边面：每条边都是边界边。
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
        let mut selection = Selection::new();
        selection.apply(SelectMode::Edge, SelectOp::Set, &[0]);
        let params = ExtrudeParams {
            distance: 1.0,
            ..ExtrudeParams::default()
        };
        let result = Extrude.apply(&mut mesh, &selection, &params).unwrap();
        assert_eq!(mesh.face_count(), 2);
        assert_eq!(mesh.vertex_count(), 6);
        assert_eq!(result.created_faces.len(), 1);
        crate::validate::validate(&mesh).unwrap();

        // 两个共边的四边面：中间那条边挂两个面 → 内部边，不适用、跳过。
        let mut joined = Mesh {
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
        };
        let before = joined.clone();
        let hmesh = HalfedgeMesh::build(&joined).unwrap();
        let interior = (0..hmesh.edge_count() as u32)
            .find(|&edge| hmesh.edge_vertices(edge) == Some((1, 2)))
            .unwrap();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Edge, SelectOp::Set, &[interior]);
        let result = Extrude.apply(&mut joined, &selection, &params).unwrap();
        assert!(result.is_empty());
        assert_eq!(joined, before);
    }

    #[test]
    fn vertex_extrusion_copies_along_average_normal_and_keeps_faces() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let before = mesh.clone();
        let selection = vertex_selection(&[0]);
        let params = ExtrudeParams {
            distance: 1.0,
            ..ExtrudeParams::default()
        };

        let result = Extrude
            .apply_vertices(&mut mesh, &selection, &params)
            .unwrap();

        // 只追加一个点；6 个面、面角数组与前 8 个坐标全部不变。
        assert_eq!(mesh.vertex_count(), 9);
        assert_eq!(mesh.face_count(), before.face_count());
        assert_eq!(
            mesh.face_vertex_counts, before.face_vertex_counts,
            "面表（每面顶点数）不得变化"
        );
        assert_eq!(
            mesh.face_vertex_indices, before.face_vertex_indices,
            "面角索引不得变化"
        );
        assert_eq!(&mesh.points[..8], &before.points[..8]);
        assert_eq!(result.created_vertices, vec![8]);
        assert_eq!(
            result.edges,
            vec![VertexExtrusionEdge { source: 0, copy: 8 }]
        );
        assert!(result.skipped_vertices.is_empty());
        assert_eq!(mesh.revision, result.revision);
        crate::validate::validate(&mesh).unwrap();

        // 期望偏移 = 顶点 0 的三个邻接面单位法线之和归一化后乘距离。
        let hmesh = HalfedgeMesh::build(&before).unwrap();
        let mut sum = [0.0; 3];
        for face in crate::adjacency::face_ring(&hmesh, 0).unwrap() {
            let normal = newell_unit_normal(&before.points, before.face(face).unwrap()).unwrap();
            sum[0] += normal[0];
            sum[1] += normal[1];
            sum[2] += normal[2];
        }
        let len = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
        let expected = [
            before.points[0][0] + sum[0] / len,
            before.points[0][1] + sum[1] / len,
            before.points[0][2] + sum[2] / len,
        ];
        for axis in 0..3 {
            assert!(
                (mesh.points[8][axis] - expected[axis]).abs() < 1e-12,
                "轴 {axis}：实际 {:?}，期望 {expected:?}",
                mesh.points[8]
            );
        }
    }

    #[test]
    fn vertex_extrusion_processes_each_selected_vertex_in_ascending_order() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let selection = vertex_selection(&[2, 0]); // IdSet 排序后为 [0, 2]。
        let params = ExtrudeParams {
            distance: 0.5,
            ..ExtrudeParams::default()
        };
        let result = Extrude
            .apply_vertices(&mut mesh, &selection, &params)
            .unwrap();
        assert_eq!(mesh.vertex_count(), 10);
        assert_eq!(result.created_vertices, vec![8, 9]);
        assert_eq!(
            result.edges,
            vec![
                VertexExtrusionEdge { source: 0, copy: 8 },
                VertexExtrusionEdge { source: 2, copy: 9 }
            ]
        );
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn isolated_or_cancelling_vertex_is_skipped_and_reported() {
        // 0/1/2 构成一个面；顶点 3 是没有任何邻接面的孤立点，平均法线为零。
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [5.0, 5.0, 5.0],
            ],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        };
        let before = mesh.clone();
        let selection = vertex_selection(&[0, 3]);
        let params = ExtrudeParams {
            distance: 1.0,
            ..ExtrudeParams::default()
        };
        let result = Extrude
            .apply_vertices(&mut mesh, &selection, &params)
            .unwrap();

        // 顶点 0 正常挤出（副本号 4）；孤立点 3 被跳过，不产生重合副本。
        assert_eq!(result.created_vertices, vec![4]);
        assert_eq!(
            result.edges,
            vec![VertexExtrusionEdge { source: 0, copy: 4 }]
        );
        assert_eq!(result.skipped_vertices, vec![3]);
        assert_eq!(mesh.vertex_count(), 5);
        assert_eq!(mesh.face_count(), 1);
        crate::validate::validate(&mesh).unwrap();

        // 全部被跳过时网格与修订号都不变。
        let mut only_isolated = Mesh {
            points: before.points.clone(),
            face_vertex_counts: before.face_vertex_counts.clone(),
            face_vertex_indices: before.face_vertex_indices.clone(),
            orientation: before.orientation,
            ..Mesh::new()
        };
        let selection = vertex_selection(&[3]);
        let result = Extrude
            .apply_vertices(&mut only_isolated, &selection, &params)
            .unwrap();
        assert!(result.is_empty());
        assert_eq!(result.skipped_vertices, vec![3]);
        assert_eq!(only_isolated, before);
        assert_eq!(result.revision, before.revision);
    }

    #[test]
    fn fixed_direction_extrudes_even_isolated_vertices() {
        let mut mesh = Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            face_vertex_counts: vec![],
            face_vertex_indices: vec![],
            ..Mesh::new()
        };
        let selection = vertex_selection(&[0]);
        let params = ExtrudeParams {
            distance: 2.0,
            along_normal: false,
            direction: [0.0, 0.0, 1.0],
        };
        let result = Extrude
            .apply_vertices(&mut mesh, &selection, &params)
            .unwrap();
        assert_eq!(result.created_vertices, vec![2]);
        assert_eq!(mesh.points[2], [0.0, 0.0, 2.0]);
        assert!(result.skipped_vertices.is_empty());
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn generic_apply_on_vertices_directs_callers_to_the_edge_result_entry() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let before = mesh.clone();
        let selection = vertex_selection(&[0]);
        let params = ExtrudeParams {
            distance: 1.0,
            ..ExtrudeParams::default()
        };
        let error = Extrude.apply(&mut mesh, &selection, &params).unwrap_err();
        assert!(
            matches!(error, MeshError::InvalidParam(_)),
            "实际错误：{error:?}"
        );
        assert!(
            error.to_string().contains("apply_vertices"),
            "错误信息应指向专用入口：{error}"
        );
        assert_eq!(mesh, before, "失败时网格必须原样");
    }

    #[test]
    fn vertex_preview_validates_without_mutating() {
        let mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let before = mesh.clone();
        let selection = vertex_selection(&[0]);
        Extrude
            .preview(
                &mesh,
                &selection,
                &ExtrudeParams {
                    distance: 1.0,
                    ..ExtrudeParams::default()
                },
            )
            .unwrap();
        assert_eq!(mesh, before);
    }
}
