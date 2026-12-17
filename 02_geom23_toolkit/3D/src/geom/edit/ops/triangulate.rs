// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**`triangulate`（三角化）**——把每个选中的多边形面按扇形拆成三角形面（三角形不动）。
//! 参数和返回：`available/counts/apply/PARAMS`（形状见 `edit::ops` 模块文档）。
//! 一般用法：面模式选一块四边面 → 面板点 `三角化`。立方体选 1 面：8 点 6 面 12 棱 → 8 点 7 面 13 棱。
//! 用在案例：`geom23-demo-editmod` 操作区
//! 公式：n 边面 → `n − 2` 个三角形 `[c_0, c_k, c_{k+1}]`（k = 1..n−2），顶点不增减
//! 边界：已经是三角形的面记 `not_applicable`（**整个选区都是三角形时按钮置灰**）；退化面同样跳过

use crate::geom::ops::extrude::Skipped;
use crate::geom::ops::topology::Supports;

use super::super::params::{Counts, ParamSpec, Params};
use super::super::selection::Sel;
use super::super::sketch::Sketch;
use super::super::topology::PolygonTopology;
use super::{FaceSink, faces_in_range, selected_faces};

/// 支持域：只吃面。
pub const DOMAINS: Supports = Supports::new(false, false, true);

pub const PARAMS: &[ParamSpec] = &[];

/// 至少有一个选中面「不是三角形」才可点——否则点了也是空转（§4.2 否定规则第 2 条）。
pub fn available(sketch: &Sketch, sel: &Sel) -> bool {
    faces_in_range(sel, sketch) && sel.faces().iter().any(|f| sketch.face(f.index()).len() > 3)
}

pub fn counts(sketch: &Sketch, topo: &PolygonTopology, sel: &Sel, _params: &Params) -> Counts {
    let mut counts = Counts::new(sketch.vertex_count(), sketch.face_count(), topo.edge_count());
    for face in sel.faces() {
        let n = sketch.face(face.index()).len();
        if n > 3 {
            counts.faces += n - 3;
            counts.edges += n - 3;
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
    let chosen = selected_faces(sel, sketch, &mut skipped);
    if chosen.is_empty() {
        return (None, skipped);
    }
    let counts = counts(sketch, topo, sel, params);
    let mut sink = FaceSink::new(counts.vertices, counts.faces, sketch.corner_count());
    sink.copy_positions(sketch);

    let mut changed = false;
    for f in 0..sketch.face_count() {
        let c = sketch.face(f);
        if chosen.binary_search(&f).is_err() {
            sink.copy_face(sketch, f);
            continue;
        }
        if c.len() <= 3 {
            sink.copy_face(sketch, f);
            skipped.not_applicable += 1;
            continue;
        }
        for k in 1..(c.len() - 1) {
            sink.push_face(&[c[0], c[k], c[k + 1]]);
        }
        changed = true;
    }
    if !changed {
        return (None, skipped);
    }
    (Some(sink.finish(sketch.next_revision())), skipped)
}

#[cfg(test)]
mod tests {
    use super::super::tests::ok;
    use super::*;
    use crate::geom::edit::selection::ElemKind;

    #[test]
    fn triangulating_one_quad_adds_a_face_and_an_edge() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        assert!(available(&sketch, &sel));

        let counts = counts(&sketch, &topo, &sel, &Params::default());
        assert_eq!(counts, Counts::new(8, 7, 13));

        let (out, skipped) = ok(apply(&sketch, &topo, &sel, &Params::default()));
        assert_eq!(skipped, Skipped::default());
        assert_eq!(out.vertex_count(), 8);
        assert_eq!(out.face_count(), 7);
        assert_eq!(PolygonTopology::build(&out).edge_count(), 13);
        // 被三角化的面排在最前面（先写新面、其余面随后抄）：0、1 是两块三角形，绕序沿用原面（法线朝 +Z）。
        assert_eq!(out.face(0).len(), 3);
        assert_eq!(out.face(1).len(), 3);
        assert!(out.face_normal(0).z > 0.9);
        assert!(out.face_normal(1).z > 0.9);
    }

    #[test]
    fn already_triangular_selection_is_not_available() {
        // 先把一块面三角化，再选那块三角形面：按钮该置灰。
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        let (once, _) = ok(apply(&sketch, &topo, &sel, &Params::default()));
        let topo2 = PolygonTopology::build(&once);
        let mut sel2 = Sel::new();
        sel2.set(ElemKind::Face, 1, false);
        assert!(!available(&once, &sel2));
        let (again, skipped) = apply(&once, &topo2, &sel2, &Params::default());
        assert!(again.is_none());
        assert_eq!(skipped.not_applicable, 1);
    }
}
