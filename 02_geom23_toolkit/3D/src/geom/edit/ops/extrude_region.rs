// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**`extrude_region`（挤出区域）**——把选中的面沿法线推出去，四周自动补侧壁。
//! 参数和返回：`available/counts/apply/PARAMS`；参数 `distance`（米，−1..2，默认 0.3）。
//! 一般用法：面模式选一块面 → 面板「挤出距离」调好 → 点 `挤出区域`。
//!   立方体选 1 面、`distance = 0.3`：8 点 6 面 12 棱 → 12 点 10 面 20 棱。
//! 用在案例：`geom23-demo-editmod` 操作区 + 「挤出距离」滑条
//! 公式：点 `v` 的位移方向 = 「含 `v` 的**选中面**法线的平均」（归一化），位移 = 方向 × `distance`
//! 边界：`|distance| < 1e-6` 记 `out_of_range`（等于没做）；位移方向为零（选中面法线互相抵消）的点原地不动

use geom23_core::math::Vec3;

use crate::geom::ops::extrude::Skipped;
use crate::geom::ops::topology::Supports;

use super::super::params::{Counts, ParamSpec, Params};
use super::super::selection::Sel;
use super::super::sketch::Sketch;
use super::super::topology::PolygonTopology;
use super::{FaceSink, faces_in_range, selected_faces};

/// 支持域：只吃面。
pub const DOMAINS: Supports = Supports::new(false, false, true);

/// 挤出距离（米）。负数 = 往法线反方向推（Blender 也允许）。
pub const PARAMS: &[ParamSpec] = &[ParamSpec::new(
    "distance",
    "挤出距离",
    -1.0,
    2.0,
    0.3,
)];

pub fn available(sketch: &Sketch, sel: &Sel) -> bool {
    faces_in_range(sel, sketch)
}

pub fn counts(sketch: &Sketch, topo: &PolygonTopology, sel: &Sel, params: &Params) -> Counts {
    let mut counts = Counts::new(sketch.vertex_count(), sketch.face_count(), topo.edge_count());
    if params.get(0).abs() < 1e-6 {
        return counts;
    }
    let affected = sel.affected_vertices(topo);
    let walls = wall_edges(sketch, topo, sel).len();
    counts.vertices += affected.len();
    counts.faces += walls;
    counts.edges += affected.len() + walls;
    counts
}

pub fn apply(
    sketch: &Sketch,
    topo: &PolygonTopology,
    sel: &Sel,
    params: &Params,
) -> (Option<Sketch>, Skipped) {
    let mut skipped = Skipped::default();
    let chosen = selected_faces(sel, sketch, &mut skipped);
    let distance = params.get(0);
    if chosen.is_empty() || distance.abs() < 1e-6 {
        if distance.abs() < 1e-6 {
            skipped.out_of_range += 1;
        }
        return (None, skipped);
    }
    let counts = counts(sketch, topo, sel, params);
    // 新点顺序 = 受影响点的升序；新面 = 非选中面 + 盖 + 侧壁。
    let mut sink = FaceSink::new(counts.vertices, counts.faces, sketch.corner_count() + counts.faces * 4);
    sink.copy_positions(sketch);

    // 每个受影响点的位移方向：含它的**选中面**法线之和。
    let mut map: Vec<u32> = vec![u32::MAX; sketch.vertex_count()];
    for v in sel.affected_vertices(topo) {
        let mut dir = Vec3::ZERO;
        for &f in topo.faces_of_vertex(v) {
            if chosen.binary_search(&(f as usize)).is_ok() {
                dir += sketch.face_normal(f as usize);
            }
        }
        let dir = dir.normalized_or_zero();
        let p = sketch.positions()[v as usize];
        map[v as usize] = sink.push_point(p + dir * distance);
    }

    // 1) 非选中面原样抄；选中面换成「位移后的盖」。
    for f in 0..sketch.face_count() {
        if chosen.binary_search(&f).is_err() {
            sink.copy_face(sketch, f);
            continue;
        }
        let c = sketch.face(f);
        sink.push_mapped_face(c, &map);
    }
    // 2) 盖的边界补侧壁：只在「这条边只有 1 个相邻面被选中」时补。
    for f in chosen.iter().copied() {
        let c = sketch.face(f);
        for k in 0..c.len() {
            let a = c[k];
            let b = c[(k + 1) % c.len()];
            let Some(edge) = topo.edge_between(a, b) else {
                continue;
            };
            if selected_sides(topo, edge, &chosen) != 1 {
                continue;
            }
            if map[a as usize] == u32::MAX || map[b as usize] == u32::MAX {
                continue;
            }
            // 绕序：原面里这条边是 a→b，侧壁 [a, b, b', a'] 的外法线朝面外（单测钉住）。
            sink.push_face(&[a, b, map[b as usize], map[a as usize]]);
        }
    }
    (Some(sink.finish(sketch.next_revision())), skipped)
}

/// 这条边两侧有几个面被选中（0/1/2；非流形按最多 2 算）。
fn selected_sides(topo: &PolygonTopology, edge: crate::geom::ops::topology::EdgeId, chosen: &[usize]) -> usize {
    let Some(e) = topo.edge(edge) else {
        return 0;
    };
    let mut n = 0;
    for face in e.faces {
        if face == super::super::topology::NONE_FACE {
            continue;
        }
        if chosen.binary_search(&(face as usize)).is_ok() {
            n += 1;
        }
    }
    n
}

/// 会被补侧壁的边（盖的边界）：只有一侧被选中的边。
fn wall_edges(
    sketch: &Sketch,
    topo: &PolygonTopology,
    sel: &Sel,
) -> Vec<crate::geom::ops::topology::EdgeId> {
    let mut chosen: Vec<usize> = Vec::with_capacity(sel.count());
    for face in sel.faces() {
        if face.index() < sketch.face_count() {
            chosen.push(face.index());
        }
    }
    topo.edges()
        .iter()
        .filter(|e| selected_sides(topo, e.id, &chosen) == 1)
        .map(|e| e.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::ok;
    use super::*;
    use crate::geom::edit::selection::ElemKind;

    fn params(d: f32) -> Params {
        Params::default().with(0, d)
    }

    #[test]
    fn extruding_one_face_gives_twelve_points_ten_faces_twenty_edges() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        assert!(available(&sketch, &sel));

        let p = params(0.3);
        assert_eq!(counts(&sketch, &topo, &sel, &p), Counts::new(12, 10, 20));

        let (out, skipped) = ok(apply(&sketch, &topo, &sel, &p));
        assert_eq!(skipped, Skipped::default());
        assert_eq!(out.vertex_count(), 12);
        assert_eq!(out.face_count(), 10);
        assert_eq!(PolygonTopology::build(&out).edge_count(), 20);
        // 盖在 z = 0.8（0.5 + 0.3），四个侧壁面把盖和原来的侧面连起来。
        let top = out.face(0);
        assert_eq!(top.len(), 4);
        for &id in top {
            assert!((out.positions()[id as usize].z - 0.8).abs() < 1e-5);
        }
        // 十个面全朝外（一个内部面都不许有）。
        let center = out.centroid();
        for f in 0..out.face_count() {
            assert!(
                out.face_normal(f).dot(out.face_centroid(f) - center) > 0.0,
                "第 {f} 个面朝内了"
            );
        }
    }

    #[test]
    fn two_adjacent_faces_share_no_wall() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        sel.set(ElemKind::Face, 2, true); // +Z 与 +X，共一条边 5-6
        let p = params(0.3);
        let counts = counts(&sketch, &topo, &sel, &p);
        assert_eq!(counts, Counts::new(14, 12, 24));
        let (out, _) = ok(apply(&sketch, &topo, &sel, &p));
        assert_eq!(out.vertex_count(), 14);
        assert_eq!(out.face_count(), 12);
        let center = out.centroid();
        for f in 0..out.face_count() {
            assert!(
                out.face_normal(f).dot(out.face_centroid(f) - center) > 0.01,
                "第 {f} 个面朝向不对（可能的内部侧壁）"
            );
        }
    }

    #[test]
    fn zero_distance_changes_nothing() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        let (out, skipped) = apply(&sketch, &topo, &sel, &params(0.0));
        assert!(out.is_none());
        assert_eq!(skipped.out_of_range, 1);
    }
}
