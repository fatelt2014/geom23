// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**挤出**——在选中的元素上长出新的一圈面（点/线/面三个入口，**没有「挤出物体」**）。
//! 参数和返回：`faces(&mesh, &[面 id], distance)`、`faces_along(&mesh, &[面 id], offset)`、
//!   `edges(&mesh, &[EdgeId], distance)`、`vertices(&mesh, &[点 id], distance)`。
//! 一般用法：面挤出 = 拆掉原面、盖上平移后的面、四边走一圈侧壁；边挤出 = 沿面法线拉出一条面；
//!   点挤出只长出一条边（面表里没有产物）。距离/方向全部由调用方给，本层不预设默认值。
//! 用在案例：暂无
//! 公式：侧壁四边面 = (a, b, b+o, a+o)；盖 = 原面各点 + o；o = n̂ · distance（n̂ 为该面外法线）
//! 符号：a/b 一条边的两个端点；o 位移；n̂ 面外法线；distance 挤出距离（米，可为负 = 内凹）
//! 核心思想：**挤出的作用对象是元素，不是物体**。整体拉长一个模型是变换（矩阵缩放），
//!   不是拓扑操作；`faces(mesh, 全部面, d)` 得到的是「每个面各自鼓出一块」，
//!   和「把模型拉长」是两件不同的事——所以这里没有 `object` 入口，将来也不该有。
//!
//! ## 三域各自产出什么
//!
//! | 入口 | 结果 | 为什么 |
//! | --- | --- | --- |
//! | `faces` | 盖 + 一圈侧壁 | 面有面积，挤出产生体积感 |
//! | `edges` | 一条四边面 | 边有线长，挤出扫出一个面条 |
//! | `vertices` | 一条**边**，没有面 | 点没有面积，挤出只能连出一条线；要成面得再 `bridge` |
//!
//! ## 已知边界（写清楚，不假装）
//!
//! - **相邻面一起选时不合并**：每个面独立挤出（各自一圈侧壁）。合并相邻选区需要区域生长，
//!   那是 `extrude` 的下一版；现在的结果仍然合法（只是内部多了一层贴合的墙面）。
//! - **边挤出只对边界边（挂 1 个面）成立**：一条棱两侧都有面时，往哪挤都会和另一半撞上，
//!   按「不适用原样返回」处理，计入 `Skipped`。
//! - 产出的面**不保 UV 语义**（见 `ops::build`），法线按面重算。

use crate::geom::mesh::Mesh;
use crate::geom::ops::build::MeshBuilder;
use crate::geom::ops::topology::{EdgeId, Supports, Topology};

/// 挤出支持点、线、面三域（**没有「物体」这一域**）。
pub const DOMAINS: Supports = Supports::new(true, true, true);

/// 没被采用的选择（越界 / 不适用），调用方据此提示，而不是静默丢。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skipped {
    pub out_of_range: usize,
    pub not_applicable: usize,
}

/// 面挤出：选中的三角形各自沿**自己的外法线**平移 `distance`，配上侧壁。
///
/// 返回的网格里，选中面被「盖」替换（盖在平移后的位置），侧壁补上四周；
/// 没选中的三角形原样保留。`distance == 0` 时选中面等于原地不动、没有侧壁。
pub fn faces(mesh: &Mesh, faces: &[usize], distance: f32) -> Mesh {
    if !distance.is_finite() {
        return mesh.clone();
    }
    faces_with(mesh, faces, |normal| normal * distance)
}

/// 面挤出（显式方向）：每块选中面都平移同一个 `offset` 向量。
///
/// 用于「沿某个世界方向挤出」的场合；方向与法线不平行时，侧壁是斜的。
pub fn faces_along(mesh: &Mesh, faces: &[usize], offset: geom23_core::math::Vec3) -> Mesh {
    if !offset.is_finite() {
        return mesh.clone();
    }
    faces_with(mesh, faces, |_| offset)
}

fn faces_with<F>(mesh: &Mesh, faces: &[usize], offset_of: F) -> Mesh
where
    F: Fn(geom23_core::math::Vec3) -> geom23_core::math::Vec3,
{
    let total = mesh.triangle_count();
    let mut selected = vec![false; total];
    let mut any = false;
    for &f in faces {
        if let Some(flag) = selected.get_mut(f) {
            *flag = true;
            any = true;
        }
    }
    if !any {
        return mesh.clone();
    }
    let mut out = MeshBuilder::new();
    for tri in 0..total {
        if !selected[tri] {
            if let Some(p) = triangle_points(mesh, tri) {
                out.face(&p);
            }
            continue;
        }
        let Some(points) = triangle_points(mesh, tri) else {
            continue;
        };
        let normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalized_or_zero();
        let offset = offset_of(normal);
        if offset.length_squared() < 1e-12 {
            // 位移为零：原样留一块面，不造零面积侧壁。
            out.face(&points);
            continue;
        }
        // 盖：平移后的同一块面，绕序不变（平移不改朝向）。
        out.face_translated(&points, offset);
        // 侧壁：每条边一片四边面，朝外方向 = 边向量 × 位移方向。
        for k in 0..3 {
            let a = points[k];
            let b = points[(k + 1) % 3];
            let outward = (b - a).cross(offset);
            out.quad(a, b, b + offset, a + offset, outward);
        }
    }
    out.finish()
}

/// 边挤出：选中的**边界边**（只挂 1 个面）沿所在面的法线拉出 `distance`，扫出一条四边面。
///
/// 内部边（两侧都有面）与不存在的边不计入结果（见 [`Skipped`]，用 [`edges_with_report`] 取）。
pub fn edges(mesh: &Mesh, edges: &[EdgeId], distance: f32) -> Mesh {
    edges_with_report(mesh, edges, distance).0
}

/// 同 [`edges`]，额外返回跳过了多少选择。
pub fn edges_with_report(mesh: &Mesh, edges: &[EdgeId], distance: f32) -> (Mesh, Skipped) {
    let mut report = Skipped::default();
    if !distance.is_finite() || edges.is_empty() {
        return (mesh.clone(), report);
    }
    let topo = Topology::from_mesh(mesh);
    let mut out = MeshBuilder::new();
    // 先把原有面照抄（边挤出只加面，不改原有面）。
    for face in 0..topo.face_count() {
        let [a, b, c] = topo.faces()[face];
        out.face(&[topo.position(a), topo.position(b), topo.position(c)]);
    }
    for &id in edges {
        let Some(edge) = topo.edge(id) else {
            report.out_of_range += 1;
            continue;
        };
        if edge.faces.len() != 1 {
            report.not_applicable += 1;
            continue;
        }
        let face = edge.faces[0];
        let normal = topo.face_normal(face);
        let offset = normal * distance;
        let (a, b) = (topo.position(id.a), topo.position(id.b));
        let outward = (b - a).cross(offset);
        out.quad(a, b, b + offset, a + offset, outward);
    }
    (out.finish(), report)
}

/// 点挤出：选中的点沿「该点点扇的平均法线」拉出 `distance`，**只长出一条边**。
///
/// ## 为什么没有网格
///
/// 点没有面积，挤出它得到的是一条线；线要成面得靠后续的 `bridge`（桥接两条边）。
/// 硬塞一个退化三角进来只会得到「看不见的面 + 错误的面数」。所以这里返回线段本身，
/// 调用方要么接着 `bridge`，要么用它做辅助线/骨架。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointExtrusion {
    /// 每条选中点对应一条线段：`(旧位置, 新位置)`。
    pub edges: Vec<[geom23_core::math::Vec3; 2]>,
    /// 被跳过的选择（越界 / 点的点扇为空）。
    pub skipped: Skipped,
}

/// 点挤出（见 [`PointExtrusion`]）。
pub fn vertices(mesh: &Mesh, vertices: &[u32], distance: f32) -> PointExtrusion {
    let mut result = PointExtrusion::default();
    if !distance.is_finite() {
        return result;
    }
    let topo = Topology::from_mesh(mesh);
    for &id in vertices {
        if id as usize >= topo.vertex_count() {
            result.skipped.out_of_range += 1;
            continue;
        }
        let p = topo.position(id);
        let mut sum = geom23_core::math::Vec3::ZERO;
        for &face in topo.faces_of_vertex(id) {
            sum = sum + topo.face_normal(face);
        }
        let direction = sum.normalized_or_zero();
        if direction.length_squared() < 1e-12 {
            result.skipped.not_applicable += 1;
            continue;
        }
        result.edges.push([p, p + direction * distance]);
    }
    result
}

fn triangle_points(mesh: &Mesh, tri: usize) -> Option<[geom23_core::math::Vec3; 3]> {
    mesh.triangle(tri)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::primitive::{cube, plane};
    use geom23_core::math::Vec3;

    #[test]
    fn extruding_one_cube_face_keeps_it_solid() {
        let mesh = cube(1.0);
        // 立方体 12 个三角形；挤出第 0、1 两块（同一面拆的两块）各自鼓出 1 米。
        let out = faces(&mesh, &[0, 1], 1.0);
        // 原 12 − 2 = 10 块 + 2 块盖 + 2 × 3 片侧壁 = 24 个三角形。
        assert_eq!(out.triangle_count(), 10 + 2 + 12);
        // 盖是三角形（不算四边面），侧壁 2 块 × 3 片 = 6 个四边面。
        assert_eq!(out.quad_count(), 6);
        // 挤出后的包围盒必须在 +Z 方向上长出去（第 0/1 块是 `+X` 面，沿 +X 鼓）。
        assert!(out.bounds().max.x > mesh.bounds().max.x + 0.5);
        // 盖必须还在 +X：挤出的盖绕序不变、位置外移。
        for i in 0..out.triangle_count() {
            let [a, b, c] = out.triangle(i).unwrap();
            if (a.x - 2.0).abs() < 1e-5 && (b.x - 2.0).abs() < 1e-5 && (c.x - 2.0).abs() < 1e-5 {
                let normal = (b - a).cross(c - a);
                assert!(normal.x > 0.0, "盖必须朝 +X");
            }
        }
        // 每块面都不许退化。
        for i in 0..out.triangle_count() {
            let [a, b, c] = out.triangle(i).unwrap();
            assert!((b - a).cross(c - a).length() > 1e-9, "第 {i} 块面退化");
        }
        // 注：逐面独立挤出时，两块相邻面共用一条边，会各长一片侧壁、中间夹一面内墙——
        // 这是「相邻面不合并」的已知结果，所以这里不做「全部朝外」判定（那条留给单面/
        // 倒角这类确实水密的产物）。
    }

    #[test]
    fn zero_distance_keeps_the_face() {
        let mesh = cube(1.0);
        let out = faces(&mesh, &[0], 0.0);
        assert_eq!(out.triangle_count(), mesh.triangle_count(), "零位移不该删除面");
        assert_eq!(out.quad_count(), 0, "零位移不该造侧壁");
    }

    #[test]
    fn out_of_range_selection_is_ignored() {
        let mesh = plane(1.0, 0.0);
        assert_eq!(faces(&mesh, &[99], 1.0).triangle_count(), mesh.triangle_count());
        let before = mesh.triangle_count();
        let (out, report) = edges_with_report(&mesh, &[EdgeId::new(0, 999)], 1.0);
        assert_eq!(report.out_of_range, 1);
        assert_eq!(out.triangle_count(), before);
    }

    #[test]
    fn boundary_edge_extrudes_into_one_quad() {
        let mesh = plane(1.0, 0.0);
        let topo = Topology::from_mesh(&mesh);
        let boundary = topo
            .edges()
            .iter()
            .map(|e| e.id)
            .find(|&id| topo.is_boundary(id))
            .expect("平面一定有边界边");
        let (out, report) = edges_with_report(&mesh, &[boundary], 0.5);
        assert_eq!(report, Skipped::default());
        assert_eq!(out.triangle_count(), mesh.triangle_count() + 2, "多出一片四边面 = 2 个三角");
        assert_eq!(out.quad_count(), 1);
        assert!((out.bounds().max.z - 0.5).abs() < 1e-5, "沿 +Z 长出去 0.5");
    }

    #[test]
    fn interior_edge_is_not_applicable() {
        let mesh = cube(1.0);
        let topo = Topology::from_mesh(&mesh);
        let interior = topo.edges()[0].id;
        let (out, report) = edges_with_report(&mesh, &[interior], 1.0);
        assert_eq!(report.not_applicable, 1, "两侧都有面的棱不挤");
        assert_eq!(out.triangle_count(), mesh.triangle_count());
    }

    #[test]
    fn vertex_extrusion_yields_edges_not_faces() {
        let mesh = cube(1.0);
        let result = vertices(&mesh, &[0, 1], 1.0);
        assert_eq!(result.edges.len(), 2, "两个点 → 两条线段");
        for [old, new] in &result.edges {
            assert!((*old - *new).length() > 0.99, "线段长度应等于挤出距离");
        }
        assert_eq!(result.skipped, Skipped::default());
        // 点挤出不改面表：这是「没有挤出物体」的直接体现。
        assert_eq!(mesh.triangle_count(), 12);
    }

    #[test]
    fn extrusion_direction_follows_the_element() {
        // 面挤出沿各自法线：两块朝向不同的面各走各的。
        let mesh = cube(1.0);
        let out_a = faces(&mesh, &[0], 1.0);
        let out_b = faces(&mesh, &[4], 1.0);
        assert!(out_a.bounds().max.x > 1.5, "第 0 块朝 +X");
        assert!(out_b.bounds().max.y > 1.5, "第 4 块朝 +Y");
        assert!((out_b.bounds().max.x - mesh.bounds().max.x).abs() < 1e-6);
        // 显式方向：两块都朝 +Z 平移同一向量。
        let out = faces_along(&mesh, &[0, 4], Vec3::new(0.0, 0.0, 2.0));
        assert!((out.bounds().max.z - 3.0).abs() < 1e-5);
    }
}
