// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**`poke`（刺面）**——在每个选中的面中心加一个点，把该面拆成「角数」个三角形。
//! 参数和返回：`available/counts/apply/PARAMS`（形状见 `edit::ops` 模块文档）。
//! 一般用法：面模式下选一块面 → 面板点 `刺面`。立方体选 1 面：8 点 6 面 12 棱 → 9 点 9 面 16 棱。
//! 用在案例：`geom23-demo-editmod` 操作区第一格
//! 公式：新点 = 该面角的重心 `Σp_i / n`；新面 = `[c_k, c_k+1, 中心]`（绕序沿用原面，所以法线朝同一侧）
//! 边界：少于 3 个角的面、退化面（Newell 法线为零）跳过并记 `not_applicable`；越界面记 `out_of_range`

use crate::geom::ops::extrude::Skipped;
use crate::geom::ops::topology::Supports;

use super::super::params::{Counts, ParamSpec, Params};
use super::super::selection::Sel;
use super::super::sketch::Sketch;
use super::super::topology::PolygonTopology;
use super::{FaceSink, selected_faces};

/// 支持域：只吃面。
pub const DOMAINS: Supports = Supports::new(false, false, true);

/// 无参数。
pub const PARAMS: &[ParamSpec] = &[];

pub fn available(sketch: &Sketch, sel: &Sel) -> bool {
    super::faces_in_range(sel, sketch)
}

pub fn counts(sketch: &Sketch, topo: &PolygonTopology, sel: &Sel, _params: &Params) -> Counts {
    let mut counts = Counts::new(sketch.vertex_count(), sketch.face_count(), topo.edge_count());
    for face in sel.faces() {
        let n = sketch.face(face.index()).len();
        if n < 3 {
            continue;
        }
        counts.vertices += 1;
        counts.faces += n - 1;
        counts.edges += n;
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
    // 角总数：每个被刺的 n 边面变成 n 个三角面（3n 个角）。
    let corners = sketch.corner_count() + 2 * chosen.iter().map(|&f| sketch.face(f).len()).sum::<usize>();
    let mut sink = FaceSink::new(counts.vertices, counts.faces, corners);
    sink.copy_positions(sketch);

    let mut changed = false;
    for f in 0..sketch.face_count() {
        if chosen.binary_search(&f).is_err() {
            sink.copy_face(sketch, f);
            continue;
        }
        let c = sketch.face(f);
        if c.len() < 3 || sketch.face_normal(f) == geom23_core::math::Vec3::ZERO {
            sink.copy_face(sketch, f);
            skipped.not_applicable += 1;
            continue;
        }
        let center = sink.push_point(sketch.face_centroid(f));
        for k in 0..c.len() {
            sink.push_face(&[c[k], c[(k + 1) % c.len()], center]);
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
    use super::*;
    use crate::geom::edit::selection::ElemKind;

    fn cube() -> Sketch {
        Sketch::cube(0.5)
    }

    #[test]
    fn poking_one_face_gives_nine_points_nine_faces_sixteen_edges() {
        let sketch = cube();
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);

        let counts = counts(&sketch, &topo, &sel, &Params::default());
        assert_eq!(counts, Counts::new(9, 9, 16));

        let (out, skipped) = apply(&sketch, &topo, &sel, &Params::default());
        let out = out.expect("刺一个面必须成功");
        assert_eq!(skipped, Skipped::default());
        assert_eq!(out.vertex_count(), 9);
        assert_eq!(out.face_count(), 9);
        assert_eq!(out.revision(), sketch.revision() + 1);
        let new_topo = PolygonTopology::build(&out);
        assert_eq!(new_topo.edge_count(), 16);
        // 四个新三角形都朝外（法线与「面心 − 网格中心」同向）。
        let center = out.centroid();
        for f in 0..out.face_count() {
            assert!(
                out.face_normal(f).dot(out.face_centroid(f) - center) > 0.0,
                "第 {f} 个面朝内了"
            );
        }
    }

    #[test]
    fn nothing_selected_means_nothing_happens() {
        let sketch = cube();
        let topo = PolygonTopology::build(&sketch);
        let (out, _) = apply(&sketch, &topo, &Sel::new(), &Params::default());
        assert!(out.is_none());
    }

    #[test]
    fn input_is_not_touched() {
        let sketch = cube();
        let before = sketch.clone();
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 2, false);
        let _ = apply(&sketch, &topo, &sel, &Params::default());
        assert_eq!(sketch, before, "操作不许改输入");
    }
}
