// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**`edge_face_add`（由点成面）**——把 3～4 个选中的点按环序连成一个新面。
//! 参数和返回：`available/counts/apply/PARAMS`（形状见 `edit::ops` 模块文档）。
//! 一般用法：点模式选 3 或 4 个点 → 面板点 `由点成面`。共面的相邻点才会成面。
//! 用在案例：`geom23-demo-editmod` 操作区
//!
//! ## 与 Blender 的差异（写在前面，不假装一致）
//!
//! Blender 的 `mesh.edge_face_add`（`F`）有两种行为：3+ 点成面、2 点成**游离边**。
//! 我们的 `Sketch` 只有面表（CSR），**没有游离边**——边是从面的环序里派生的。
//! 所以在只有面表的表示里「2 点成边」无处安放，本操作窄化为「3～4 点成面」，
//! 2 点选择时按钮置灰。要支持游离边得先给 `Sketch` 加一张边表，那是 `M4` 的活。
//!
//! ## 环序怎么定
//!
//! 选区是**位图**，天然带不出「用户点击顺序」，所以不能靠顺序绕环。定序分两步：
//! 1. 用「离第一个点最远的点」+「离这条线最远的点」叉一架飞机，得到平面法线
//!    （取最远点是为了抗三点近共线）；
//! 2. 把点按「绕面心在平面内的角度」排序（`atan2(dot(d,v), dot(d,u))`）。
//!
//! 排序结果的法线一律是第 1 步那架法线的方向；最后按 §7.4 的朝外判据检查，
//! 朝内就整体反向——这样新面不会和邻居打架。

use geom23_core::math::Vec3;

use crate::geom::ops::extrude::Skipped;
use crate::geom::ops::topology::Supports;

use super::super::params::{Counts, ParamSpec, Params};
use super::super::selection::{ElemKind, Sel};
use super::super::sketch::Sketch;
use super::super::topology::PolygonTopology;
use super::FaceSink;

/// 支持域：只吃点。
pub const DOMAINS: Supports = Supports::new(true, false, false);

pub const PARAMS: &[ParamSpec] = &[];

/// 3～4 个点才可点（见模块文档「与 Blender 的差异」）。
pub fn available(sketch: &Sketch, sel: &Sel) -> bool {
    if sel.kind() != ElemKind::Vertex {
        return false;
    }
    let n = sel.count_of(ElemKind::Vertex);
    (3..=4).contains(&n) && sel.affected_vertices(&PolygonTopology::build(sketch)).len() == n
}

pub fn counts(sketch: &Sketch, topo: &PolygonTopology, sel: &Sel, _params: &Params) -> Counts {
    let mut counts = Counts::new(sketch.vertex_count(), sketch.face_count(), topo.edge_count());
    let ids = sel.affected_vertices(topo);
    if ids.len() < 3 {
        return counts;
    }
    counts.faces += 1;
    for k in 0..ids.len() {
        let a = ids[k];
        let b = ids[(k + 1) % ids.len()];
        if topo.edge_between(a, b).is_none() {
            counts.edges += 1;
        }
    }
    counts
}

pub fn apply(
    sketch: &Sketch,
    topo: &PolygonTopology,
    sel: &Sel,
    params: &Params,
) -> (Option<Sketch>, Skipped) {
    let mut skipped = Skipped::default();
    let ids = sel.affected_vertices(topo);
    if !(3..=4).contains(&ids.len()) {
        if !ids.is_empty() {
            skipped.not_applicable += 1;
        }
        return (None, skipped);
    }
    let Some(ordered) = order_ring(sketch, &ids) else {
        skipped.not_applicable += 1;
        return (None, skipped);
    };
    // 同一组点已经有一块面 = 无效操作。
    let mut key: Vec<u32> = ordered.clone();
    key.sort_unstable();
    for f in 0..sketch.face_count() {
        let mut existing: Vec<u32> = sketch.face(f).to_vec();
        existing.sort_unstable();
        if existing == key {
            skipped.not_applicable += 1;
            return (None, skipped);
        }
    }

    let counts = counts(sketch, topo, sel, params);
    let mut sink = FaceSink::new(
        counts.vertices,
        counts.faces,
        sketch.corner_count() + ordered.len(),
    );
    sink.copy_positions(sketch);
    for f in 0..sketch.face_count() {
        sink.copy_face(sketch, f);
    }
    sink.push_face(&ordered);
    (Some(sink.finish(sketch.next_revision())), skipped)
}

/// 把一组点排成环序（见模块文档「环序怎么定」）；共线/退化返回 `None`。
fn order_ring(sketch: &Sketch, ids: &[u32]) -> Option<Vec<u32>> {
    let pts: Vec<Vec3> = ids.iter().map(|&v| sketch.positions()[v as usize]).collect();
    let p0 = pts[0];
    // 1) 最远点 → 主方向；离这条线最远的点 → 平面法线。
    let mut far = 1;
    let mut far_d = 0.0;
    for (i, p) in pts.iter().enumerate().skip(1) {
        let d = (*p - p0).length_squared();
        if d > far_d {
            far_d = d;
            far = i;
        }
    }
    if far_d < 1e-12 {
        return None;
    }
    let dir = (pts[far] - p0).normalized_or_zero();
    let mut wide = 0;
    let mut wide_d = 0.0;
    for (i, p) in pts.iter().enumerate() {
        if i == far {
            continue;
        }
        let d = dir.cross(*p - p0).length();
        if d > wide_d {
            wide_d = d;
            wide = i;
        }
    }
    if wide_d < 1e-7 {
        return None;
    }
    let normal = dir.cross(pts[wide] - p0).normalized_or_zero();
    if normal == Vec3::ZERO {
        return None;
    }
    // 2) 平面内按角度绕一圈（绕**面心**，不是绕第一个点——绕第一个点会排出蝴蝶结）。
    let v_axis = normal.cross(dir);
    let mut center = Vec3::ZERO;
    for p in &pts {
        center += *p;
    }
    center *= 1.0 / pts.len() as f32;
    let mut ring: Vec<(f32, u32)> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let d = *p - center;
            (d.dot(v_axis).atan2(d.dot(dir)), ids[i])
        })
        .collect();
    ring.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut ordered: Vec<u32> = ring.into_iter().map(|(_, id)| id).collect();

    // 3) 朝外判据：法线朝内就整体反向（共面/无体积时不动）。
    let mut mesh_center = Vec3::ZERO;
    for p in sketch.positions() {
        mesh_center += *p;
    }
    if !sketch.positions().is_empty() {
        mesh_center *= 1.0 / sketch.positions().len() as f32;
    }
    let mut face_center = Vec3::ZERO;
    for &id in &ordered {
        face_center += sketch.positions()[id as usize];
    }
    face_center *= 1.0 / ordered.len() as f32;
    if normal.dot(face_center - mesh_center) < -1e-6 {
        ordered.reverse();
    }
    Some(ordered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::edit::selection::ElemKind;

    /// 一张开口的薄片：4 个共面点，只有一块三角面 0-1-2，点 3 还闲著。
    ///
    /// 用它而不是 `primitive::plane`，是因为平面自带四边面记录——四点成面会撞上「这块面已经有了」。
    fn open_sheet() -> Sketch {
        Sketch::from_parts(
            vec![
                Vec3::new(-1.0, -1.0, 0.0),
                Vec3::new(1.0, -1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(-1.0, 1.0, 0.0),
            ],
            &[vec![0, 1, 2]],
        )
        .unwrap()
    }

    #[test]
    fn four_points_can_form_a_new_quad() {
        let sketch = open_sheet();
        let topo = PolygonTopology::build(&sketch);
        assert_eq!(sketch.vertex_count(), 4);
        let mut sel = Sel::new();
        for v in 0..4 {
            sel.set(ElemKind::Vertex, v, true);
        }
        assert!(available(&sketch, &sel));

        let (out, skipped) = super::super::tests::ok(apply(&sketch, &topo, &sel, &Params::default()));
        assert_eq!(skipped, Skipped::default());
        assert_eq!(out.vertex_count(), 4, "不新增点");
        assert_eq!(out.face_count(), 2, "原来的三角面 + 一个新四边面");
        assert_eq!(out.face(1).len(), 4);
        // 新面是平的（四点在 z = 0 上）。薄片没有「里外」，只要求环序自洽、法线垂直于平面。
        assert!(out.face_normal(1).z.abs() > 0.9);
        for &id in out.face(1) {
            assert!(out.positions()[id as usize].z.abs() < 1e-6);
        }
    }

    #[test]
    fn two_points_are_not_enough() {
        let sketch = open_sheet();
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Vertex, 0, true);
        sel.set(ElemKind::Vertex, 1, true);
        assert!(!available(&sketch, &sel), "2 点成不了面");
        let (out, skipped) = apply(&sketch, &topo, &sel, &Params::default());
        assert!(out.is_none());
        assert_eq!(skipped.not_applicable, 1);
    }

    #[test]
    fn duplicating_an_existing_face_is_refused() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        for v in [4, 5, 6, 7] {
            sel.set(ElemKind::Vertex, v, true);
        }
        let (out, skipped) = apply(&sketch, &topo, &sel, &Params::default());
        assert!(out.is_none(), "+Z 面已经存在");
        assert_eq!(skipped.not_applicable, 1);
    }
}
