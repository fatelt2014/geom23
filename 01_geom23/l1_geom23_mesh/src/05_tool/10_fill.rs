//! 填充（`网格.md` §7）：封闭边界上的洞。
//!
//! 实现口径（落到 V3 [`HalfedgeMesh`] + 契约 `Mesh` 上）：
//! 1. 边界半边（`face_of == None`）沿 `next` 串成边界环，长度 ≥ 3 的环就是一个洞；
//! 2. 补面的绕序取「边界半边的行进方向」本身：边界半边是周围面的对偶（方向相反），
//!    补面的半边与边界半边同向，正好与邻居成对（不把法线补反）；
//! 3. 三角化：`quad == false` 时按 `beauty` 选路——`beauty == true` 耳切（每次切掉「最小内角最大」的耳），
//!    `beauty == false` 扇形；`quad == true` 时走扇形并把相邻两个三角并成四边面（余一个三角就留三角）；
//! 4. `selected_only == true` 时只补「环上顶点全部在选择集里」的洞；
//! 5. 补出来的面追加在面表末尾，`created_faces` 记这些新面号；没有洞返回空产物、网格不动。

use crate::error::Result;
use crate::mesh::Mesh;
use crate::vec3::{cross, dot, sub};
use crate::select::Selection;
use crate::tool::{EmptyPreview, MeshTool, ToolResult};
use crate::topology::HalfedgeMesh;

/// 填充工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fill;

/// 填充参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillParams {
    /// 生成面时按最小内角优化拓扑（Blender `Beauty`）。
    pub beauty: bool,
    /// 同时把生成的三角面合成四边形。
    pub quad: bool,
    /// 只在选择集边界内填充（`false` 时填全网格所有洞）。
    pub selected_only: bool,
}

impl Default for FillParams {
    fn default() -> Self {
        Self {
            beauty: true,
            quad: false,
            selected_only: false,
        }
    }
}

/// 多边形 Newell 法线（单位）；退化返回 `None`。
fn newell_unit_normal(points: &[[f64; 3]], ring: &[u32]) -> Option<[f64; 3]> {
    let mut normal = [0.0; 3];
    for slot in 0..ring.len() {
        let a = *points.get(ring[slot] as usize)?;
        let b = *points.get(ring[(slot + 1) % ring.len()] as usize)?;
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

/// 二维点 `p` 是否落在逆时针三角形 `(a, b, c)` 内（边上也算）。
fn point_in_triangle(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let side =
        |u: [f64; 2], v: [f64; 2]| (v[0] - u[0]) * (p[1] - u[1]) - (v[1] - u[1]) * (p[0] - u[0]);
    let eps = 1e-12;
    side(a, b) >= -eps && side(b, c) >= -eps && side(c, a) >= -eps
}

/// 三角形的最小内角（弧度）。
fn min_interior_angle(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    let corner = |origin: [f64; 2], p: [f64; 2], q: [f64; 2]| -> f64 {
        let e1 = [p[0] - origin[0], p[1] - origin[1]];
        let e2 = [q[0] - origin[0], q[1] - origin[1]];
        let cross = e1[0] * e2[1] - e1[1] * e2[0];
        let dot = e1[0] * e2[0] + e1[1] * e2[1];
        cross.abs().atan2(dot)
    };
    corner(a, b, c).min(corner(b, c, a)).min(corner(c, a, b))
}

/// 耳切三角化：每次切掉「最小内角最大」的耳朵（Blender `Beauty` 思路）。
fn ear_clip(ring: &[u32], points: &[[f64; 3]]) -> Vec<[u32; 3]> {
    let k = ring.len();
    let mut tris = Vec::new();
    if k < 3 {
        return tris;
    }
    if let Some(normal) = newell_unit_normal(points, ring) {
        // 平面基：u 取第一条非零边方向，v = n × u。
        let origin = points[ring[0] as usize];
        let mut u = [0.0; 3];
        for &vertex in &ring[1..] {
            let d = sub(points[vertex as usize], origin);
            let len = dot(d, d).sqrt();
            if len > 1e-12 {
                u = [d[0] / len, d[1] / len, d[2] / len];
                break;
            }
        }
        let v = cross(normal, u);
        let project = |vertex: u32| -> [f64; 2] {
            let d = sub(points[vertex as usize], origin);
            [dot(d, u), dot(d, v)]
        };
        let proj: Vec<[f64; 2]> = ring.iter().map(|&vertex| project(vertex)).collect();
        let mut idx: Vec<usize> = (0..k).collect();
        while idx.len() > 3 {
            let m = idx.len();
            let mut best: Option<(usize, f64)> = None;
            for slot in 0..m {
                let ip = idx[(slot + m - 1) % m];
                let ic = idx[slot];
                let inx = idx[(slot + 1) % m];
                let (a, b, c) = (proj[ip], proj[ic], proj[inx]);
                // 凹角 / 共线不能当耳。
                let turn = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
                if turn <= 1e-15 {
                    continue;
                }
                let blocked = idx.iter().any(|&other| {
                    other != ip
                        && other != ic
                        && other != inx
                        && point_in_triangle(proj[other], a, b, c)
                });
                if blocked {
                    continue;
                }
                let score = min_interior_angle(a, b, c);
                if best.is_none_or(|(_, current)| score > current) {
                    best = Some((slot, score));
                }
            }
            let slot = best.map_or(0, |(slot, _)| slot);
            let m = idx.len();
            let ip = idx[(slot + m - 1) % m];
            let ic = idx[slot];
            let inx = idx[(slot + 1) % m];
            tris.push([ring[ip], ring[ic], ring[inx]]);
            idx.remove(slot);
        }
        if idx.len() == 3 {
            tris.push([ring[idx[0]], ring[idx[1]], ring[idx[2]]]);
        }
        if !tris.is_empty() {
            return tris;
        }
    }
    // 退化多边形兜底：扇形。
    for slot in 1..k - 1 {
        tris.push([ring[0], ring[slot], ring[slot + 1]]);
    }
    tris
}

/// 扇形三角化。
fn fan(ring: &[u32]) -> Vec<[u32; 3]> {
    (1..ring.len().saturating_sub(1))
        .map(|slot| [ring[0], ring[slot], ring[slot + 1]])
        .collect()
}

/// 填充后的新网格 + 工具产物。
struct Outcome {
    mesh: Mesh,
    result: ToolResult,
}

/// 按参数跑一遍填充（不改入参）。
fn plan(mesh: &Mesh, selection: &Selection, params: &FillParams) -> Result<Outcome> {
    let hmesh = HalfedgeMesh::build(mesh)?;
    let halfedge_count = hmesh.halfedge_count() as u32;

    // 1. 边界环：沿边界半边的 next 走一圈，记下出发顶点（按边界半边行进方向）。
    let mut visited = vec![false; halfedge_count as usize];
    let mut loops: Vec<Vec<u32>> = Vec::new();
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
        if ring.len() >= 3 {
            loops.push(ring);
        }
    }

    // 2. 逐个洞补面。
    let mut counts: Vec<u32> = Vec::with_capacity(mesh.face_count() + loops.len());
    let mut indices: Vec<u32> = Vec::new();
    for face in 0..mesh.face_count() as u32 {
        let corners = mesh.face(face)?;
        counts.push(corners.len() as u32);
        indices.extend_from_slice(corners);
    }
    let created_face_start = counts.len() as u32;
    for boundary in loops {
        if params.selected_only
            && !boundary
                .iter()
                .all(|vertex| selection.vertices.contains(*vertex))
        {
            continue;
        }
        // 补面绕序 = 边界半边行进方向本身（边界半边是周围面半边的对偶，同向即与邻居反向配对）。
        let ring = boundary;
        if params.quad {
            emit_quads(&ring, &mut counts, &mut indices);
        } else {
            emit_triangles(
                &ring,
                mesh.points.as_slice(),
                params,
                &mut counts,
                &mut indices,
            );
        }
    }

    if counts.len() as u32 == created_face_start {
        // 没有洞要补：网格原样不动。
        return Ok(Outcome {
            result: ToolResult::new(mesh.revision),
            mesh: mesh.clone(),
        });
    }
    let new_mesh = Mesh {
        points: mesh.points.clone(),
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&new_mesh)?;
    Ok(Outcome {
        result: ToolResult {
            created_faces: (created_face_start..new_mesh.face_count() as u32).collect(),
            revision: new_mesh.revision,
            ..ToolResult::default()
        },
        mesh: new_mesh,
    })
}

/// `quad == true`：扇形把相邻两三角并成四边面（余一个三角就留三角）。
fn emit_quads(ring: &[u32], counts: &mut Vec<u32>, indices: &mut Vec<u32>) {
    let mut slot = 1usize;
    while slot + 2 < ring.len() {
        counts.push(4);
        indices.extend_from_slice(&[ring[0], ring[slot], ring[slot + 1], ring[slot + 2]]);
        slot += 2;
    }
    if slot + 1 < ring.len() {
        counts.push(3);
        indices.extend_from_slice(&[ring[0], ring[slot], ring[slot + 1]]);
    }
}

/// `quad == false`：按 `beauty` 选耳切或扇形。
fn emit_triangles(
    ring: &[u32],
    points: &[[f64; 3]],
    params: &FillParams,
    counts: &mut Vec<u32>,
    indices: &mut Vec<u32>,
) {
    let tris = if params.beauty {
        ear_clip(ring, points)
    } else {
        fan(ring)
    };
    for tri in tris {
        counts.push(3);
        indices.extend_from_slice(&tri);
    }
}

impl MeshTool for Fill {
    type Params = FillParams;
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
    use crate::delete::{Delete, DeleteParams};
    use crate::select::{SelectMode, SelectOp};

    /// 去掉一个面的立方体（留一个四边形洞）。
    fn cube_with_hole() -> Mesh {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, SelectOp::Set, &[0]);
        Delete
            .apply(&mut mesh, &selection, &DeleteParams::default())
            .unwrap();
        mesh
    }

    #[test]
    fn fill_defaults_to_beauty_triangulation() {
        let params = FillParams::default();
        assert!(params.beauty);
        assert!(!params.quad);
        assert!(!params.selected_only);
    }

    #[test]
    fn filling_a_cube_hole_closes_the_solid_again() {
        let mut mesh = cube_with_hole();
        assert_eq!(mesh.face_count(), 5);
        let result = Fill
            .apply(&mut mesh, &Selection::new(), &FillParams::default())
            .unwrap();
        // 四边形洞耳切成 2 个三角面。
        assert_eq!(mesh.face_count(), 7);
        assert_eq!(result.created_faces.len(), 2);
        crate::validate::validate(&mesh).unwrap();
        let hmesh = HalfedgeMesh::build(&mesh).unwrap();
        assert!(
            crate::manifold::check(&hmesh).unwrap().is_solid(),
            "补完应闭合流形"
        );
        // 补面绕序正确（法线朝外）→ 体积仍为正的 1。
        let volume = crate::measure::volume(&mesh).unwrap();
        assert!((volume - 1.0).abs() < 1e-12, "体积 = {volume}");
    }

    #[test]
    fn quad_mode_merges_fan_triangles_into_quads() {
        let mut mesh = cube_with_hole();
        let params = FillParams {
            beauty: false,
            quad: true,
            selected_only: false,
        };
        Fill.apply(&mut mesh, &Selection::new(), &params).unwrap();
        // 四边形洞 → 1 个四边面（位置在最后）。
        assert_eq!(mesh.face_count(), 6);
        let last = mesh.face_count() as u32 - 1;
        assert_eq!(mesh.face(last).unwrap().len(), 4);
        crate::validate::validate(&mesh).unwrap();
        let volume = crate::measure::volume(&mesh).unwrap();
        assert!((volume - 1.0).abs() < 1e-12, "体积 = {volume}");
    }

    #[test]
    fn selected_only_fills_nothing_unless_the_whole_loop_is_selected() {
        let mut mesh = cube_with_hole();
        let before = mesh.clone();
        let result = Fill
            .apply(
                &mut mesh,
                &Selection::new(),
                &FillParams {
                    selected_only: true,
                    ..FillParams::default()
                },
            )
            .unwrap();
        assert!(result.is_empty());
        assert_eq!(mesh, before);

        // 把洞的四个顶点全选上 → 能补。
        let hmesh = HalfedgeMesh::build(&mesh).unwrap();
        let mut boundary_vertices: Vec<u32> = Vec::new();
        for halfedge in 0..hmesh.halfedge_count() as u32 {
            if hmesh.face_of(halfedge).is_none() {
                if let Some(origin) = hmesh.origin_of(halfedge) {
                    if !boundary_vertices.contains(&origin) {
                        boundary_vertices.push(origin);
                    }
                }
            }
        }
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, SelectOp::Set, &boundary_vertices);
        let result = Fill
            .apply(
                &mut mesh,
                &selection,
                &FillParams {
                    selected_only: true,
                    ..FillParams::default()
                },
            )
            .unwrap();
        assert_eq!(result.created_faces.len(), 2);
    }

    #[test]
    fn closed_or_empty_mesh_has_nothing_to_fill() {
        let mut cube = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let before = cube.clone();
        let result = Fill
            .apply(&mut cube, &Selection::new(), &FillParams::default())
            .unwrap();
        assert!(result.is_empty());
        assert_eq!(cube, before);

        let mut empty = Mesh::new();
        assert!(Fill
            .apply(&mut empty, &Selection::new(), &FillParams::default())
            .unwrap()
            .is_empty());
    }
}
