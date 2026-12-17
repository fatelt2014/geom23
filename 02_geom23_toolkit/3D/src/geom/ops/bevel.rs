// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**倒角**——把「棱」或「角」削掉一层，换成一条窄面（点/线两个入口，**没有「倒角面」**）。
//! 参数和返回：`vertices(&mesh, &[点 id], amount)`、`edges(&mesh, &[EdgeId], amount)`；
//!   `amount` 是沿相邻边缩进的宽度（米）。`*_with_report` 额外返回跳过计数。
//! 一般用法：点倒角 = 每个邻边缩进 `amount`，把点换成一个多边形补片；边倒角 = 两侧面各缩一条，
//!   中间补一片窄面，两端各补一个三角。
//! 用在案例：暂无
//! 公式：缩进点 = v + normalize(x − v) · amount；窄面 = (A₀, B₀, B₁, A₁)
//! 符号：v 被倒的点；x 相邻点；A/B 一条边两端在两侧面上的缩进点；下标 0/1 表示哪一侧的面
//! 核心思想：**倒角服务的是棱与角，不是面**。面本来就有面积，没有「棱」可削；把一个面削掉
//!   一圈变成环不是倒角，是 `inset`（内插面）——所以本模块没有 `faces`，将来也不该有。
//!
//! ## 三条边界（写清楚）
//!
//! - **只削、不补材质**：产出的窄面用平面法线（`ops::build` 的口径），不保 UV。
//! - **amount 建议小于最短邻边长**：超了会让缩进点越到对面去，结果仍然「合法但不合理」，
//!   本层不夹取（夹取等于替调用方决定几何）。
//! - **面是多边形时更漂亮**：本层跑在三角形面表上（`Mesh` 的口径），所以一次倒角切到的是
//!   与棱相邻的那块三角形，同面另一块三角形保持原样。整面倒角要先 `subdivide`/`weld`
//!   成多边形面，那是下一版。

use crate::geom::mesh::Mesh;
use crate::geom::ops::build::MeshBuilder;
use crate::geom::ops::extrude::Skipped;
use crate::geom::ops::topology::{EdgeId, Supports, Topology};
use geom23_core::math::Vec3;

/// 倒角支持点、线两域；**面域不存在**（见模块头）。
pub const DOMAINS: Supports = Supports::new(true, true, false);

/// 点倒角：把每个选中的点换成一个小多边形补片。
pub fn vertices(mesh: &Mesh, vertices: &[u32], amount: f32) -> Mesh {
    vertices_with_report(mesh, vertices, amount).0
}

/// 同 [`vertices`]，额外返回跳过计数。
pub fn vertices_with_report(mesh: &Mesh, vertices: &[u32], amount: f32) -> (Mesh, Skipped) {
    let mut report = Skipped::default();
    if !amount.is_finite() || amount <= 0.0 || vertices.is_empty() {
        return (mesh.clone(), report);
    }
    let topo = Topology::from_mesh(mesh);
    let mut selected = vec![false; topo.vertex_count()];
    for &id in vertices {
        match selected.get_mut(id as usize) {
            Some(flag) => *flag = true,
            None => report.out_of_range += 1,
        }
    }

    let mut out = MeshBuilder::new();
    for face in 0..topo.face_count() {
        let ids = topo.faces()[face];
        let normal = topo.face_normal(face);
        let mut points: Vec<Vec3> = Vec::with_capacity(6);
        for k in 0..3 {
            let v = ids[k];
            if !selected[v as usize] {
                points.push(topo.position(v));
                continue;
            }
            // 选中角 → 沿两条边各缩进 amount，原来的角被这两点替换。
            let prev = ids[(k + 2) % 3];
            let next = ids[(k + 1) % 3];
            points.push(inset(topo.position(v), topo.position(prev), amount));
            points.push(inset(topo.position(v), topo.position(next), amount));
        }
        out.polygon(&points, normal);
    }

    // 每个被倒的角补一片多边形：邻边上的缩进点按角度绕一圈。
    for v in 0..topo.vertex_count() {
        if !selected[v] {
            continue;
        }
        let mut patch: Vec<Vec3> = Vec::new();
        let mut outward = Vec3::ZERO;
        for &face in topo.faces_of_vertex(v as u32) {
            outward = outward + topo.face_normal(face);
            let ids = topo.faces()[face];
            for k in 0..3 {
                if ids[k] != v as u32 {
                    continue;
                }
                let prev = ids[(k + 2) % 3];
                let next = ids[(k + 1) % 3];
                for other in [prev, next] {
                    let p = inset(topo.position(v as u32), topo.position(other), amount);
                    if !patch.iter().any(|q| (*q - p).length() < 1e-6) {
                        patch.push(p);
                    }
                }
            }
        }
        if patch.len() < 3 {
            report.not_applicable += 1;
            continue;
        }
        out.polygon(&patch, outward.normalized_or_zero());
    }

    (out.finish(), report)
}

/// 边倒角：把每条选中的棱削成一条窄面。
pub fn edges(mesh: &Mesh, edges: &[EdgeId], amount: f32) -> Mesh {
    edges_with_report(mesh, edges, amount).0
}

/// 同 [`edges`]，额外返回跳过计数。
pub fn edges_with_report(mesh: &Mesh, edges: &[EdgeId], amount: f32) -> (Mesh, Skipped) {
    let mut report = Skipped::default();
    if !amount.is_finite() || amount <= 0.0 || edges.is_empty() {
        return (mesh.clone(), report);
    }
    let topo = Topology::from_mesh(mesh);

    // 每条边必须正好挂两个面，否则「两侧各缩一条」无从谈起。
    let mut usable: Vec<(EdgeId, usize, usize)> = Vec::new();
    for &id in edges {
        match topo.edge(id) {
            Some(edge) if edge.faces.len() == 2 => usable.push((id, edge.faces[0], edge.faces[1])),
            Some(_) => report.not_applicable += 1,
            None => report.out_of_range += 1,
        }
    }

    // 一个面同时被两条棱切，角上会打架：这种棱整条跳过（宁可不动，不造烂面）。
    let mut touched = vec![0u32; topo.face_count()];
    for &(_, f0, f1) in &usable {
        touched[f0] += 1;
        touched[f1] += 1;
    }
    let mut kept = Vec::new();
    for item in usable {
        let (_, f0, f1) = item;
        if touched[f0] > 1 || touched[f1] > 1 {
            report.not_applicable += 1;
            continue;
        }
        kept.push(item);
    }

    let mut replaced = vec![false; topo.face_count()];
    let mut out = MeshBuilder::new();
    // 先照抄没被切的面。
    for face in 0..topo.face_count() {
        if kept.iter().any(|&(_, f0, f1)| f0 == face || f1 == face) {
            replaced[face] = true;
            continue;
        }
        let ids = topo.faces()[face];
        out.face(&[
            topo.position(ids[0]),
            topo.position(ids[1]),
            topo.position(ids[2]),
        ]);
    }

    for &(id, f0, f1) in &kept {
        let (a, b) = (topo.position(id.a), topo.position(id.b));
        let c0 = topo.opposite(f0, id.a, id.b).map(|c| topo.position(c));
        let c1 = topo.opposite(f1, id.a, id.b).map(|c| topo.position(c));
        let (Some(c0), Some(c1)) = (c0, c1) else {
            report.not_applicable += 1;
            continue;
        };
        let n0 = topo.face_normal(f0);
        let n1 = topo.face_normal(f1);
        // 两侧各缩进 amount，剩下的三角形就是「被削过的面」。
        let a0 = inset(a, c0, amount);
        let b0 = inset(b, c0, amount);
        let a1 = inset(a, c1, amount);
        let b1 = inset(b, c1, amount);
        out.triangle(a0, b0, c0, n0);
        out.triangle(a1, b1, c1, n1);
        // 中间的窄面朝外：两侧法线的平均。
        let outward = (n0 + n1).normalized_or_zero();
        out.quad(a0, b0, b1, a1, outward);
        // 两端各补一个三角，把棱的端头收口。
        out.triangle(a, a0, a1, outward);
        out.triangle(b, b1, b0, outward);
    }

    (out.finish(), report)
}

/// 从 `v` 朝 `x` 缩进 `amount` 米（`x == v` 时原样返回）。
fn inset(v: Vec3, x: Vec3, amount: f32) -> Vec3 {
    let dir = x - v;
    let len = dir.length();
    if len < 1e-9 {
        return v;
    }
    v + dir * (amount.min(len * 0.99) / len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::primitive::{cube, plane};

    #[test]
    fn vertex_bevel_cuts_the_corner_into_a_patch() {
        let mesh = cube(1.0);
        let out = vertices(&mesh, &[0], 0.2);
        // 原 12 块三角；被削的点挂在 6 块三角上 → 每块少一块角 → 仍是 6 块（多边形拆三角后变多），
        // 外加一片补片。只钉两件能钉死的事：面的数量变多、包围盒没变大、全部朝外。
        assert!(out.triangle_count() > mesh.triangle_count());
        assert!(out.bounds().max.x <= mesh.bounds().max.x + 1e-5);
        let center = (out.bounds().min + out.bounds().max) * 0.5;
        for i in 0..out.triangle_count() {
            let [a, b, c] = out.triangle(i).unwrap();
            let cross = (b - a).cross(c - a);
            if cross.length() < 1e-9 {
                continue;
            }
            assert!(cross.dot((a + b + c) / 3.0 - center) > 0.0, "第 {i} 块面朝里");
        }
    }

    #[test]
    fn edge_bevel_adds_a_narrow_strip() {
        let mesh = cube(1.0);
        let topo = Topology::from_mesh(&mesh);
        let id = topo.edges()[0].id;
        let (out, report) = edges_with_report(&mesh, &[id], 0.2);
        assert_eq!(report, Skipped::default());
        // 两侧面各剩一块三角（2）+ 窄面（2）+ 两端三角（2）= 6，其余 10 块照抄。
        assert_eq!(out.triangle_count(), 10 + 6);
        assert_eq!(out.quad_count(), 1);
        // 窄面必须比原来的棱窄：包围盒不变（削的是棱，不往外长）。
        assert!((out.bounds().max.x - mesh.bounds().max.x).abs() < 1e-5);
    }

    #[test]
    fn boundary_edge_is_not_applicable() {
        let mesh = plane(1.0, 0.0);
        let topo = Topology::from_mesh(&mesh);
        let boundary = topo
            .edges()
            .iter()
            .map(|e| e.id)
            .find(|&id| topo.is_boundary(id))
            .unwrap();
        let (out, report) = edges_with_report(&mesh, &[boundary], 0.1);
        assert_eq!(report.not_applicable, 1, "边界棱没有两侧，倒不了");
        assert_eq!(out.triangle_count(), mesh.triangle_count());
    }

    #[test]
    fn zero_amount_keeps_the_mesh() {
        let mesh = cube(1.0);
        assert_eq!(vertices(&mesh, &[0], 0.0).triangle_count(), mesh.triangle_count());
        assert_eq!(edges(&mesh, &[EdgeId::new(0, 1)], 0.0).triangle_count(), mesh.triangle_count());
    }

    #[test]
    fn domain_table_has_no_face() {
        assert!(DOMAINS.vertex && DOMAINS.edge);
        assert!(!DOMAINS.face, "没有倒角面：面没有棱可削，那是 inset");
    }
}
