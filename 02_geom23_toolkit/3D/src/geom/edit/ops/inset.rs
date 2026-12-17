// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**`inset`（内插）**——把选中的面沿角平分线向内缩一圈，缩出来的那一圈成为新面。
//! 参数和返回：`available/counts/apply/PARAMS`；参数 `width`（米，0.001..1，默认 0.15）。
//! 一般用法：面模式选一块面 → 面板「内插宽度」调好 → 点 `内插`。
//!   立方体选 1 面、`width = 0.15`：8 点 6 面 12 棱 → 12 点 10 面 20 棱。
//! 用在案例：`geom23-demo-editmod` 操作区 + 「内插宽度」滑条
//! 公式：角 `i` 的两条边方向 `e₁ = (p_{i−1} − p_i)/|·|`、`e₂ = (p_{i+1} − p_i)/|·|`；
//!   角平分线 `b = (e₁ + e₂)/|e₁ + e₂|`；沿 `b` 前进 `t = w·|e₁ + e₂| / |e₁ × e₂|`
//!   ——`t·sin(θ/2) = w`，也就是**新边到原边的垂距恰好等于 `width`**（90° 角时 `t = w√2`）。
//! 边界：宽度 `<= 0` 记 `out_of_range`；退化面（法线为零）、180° 共线角、缩完**反了向**
//!   （内圈 Newell 法线与原面相反）的面记 `not_applicable`，原样保留。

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

/// 内插宽度（米）。
pub const PARAMS: &[ParamSpec] = &[ParamSpec::new("width", "内插宽度", 0.001, 1.0, 0.15)];

pub fn available(sketch: &Sketch, sel: &Sel) -> bool {
    faces_in_range(sel, sketch)
}

pub fn counts(sketch: &Sketch, topo: &PolygonTopology, sel: &Sel, params: &Params) -> Counts {
    let mut counts = Counts::new(sketch.vertex_count(), sketch.face_count(), topo.edge_count());
    if params.get(0) <= 0.0 {
        return counts;
    }
    for face in sel.faces() {
        let n = sketch.face(face.index()).len();
        if n < 3 {
            continue;
        }
        counts.vertices += n;
        counts.faces += n;
        counts.edges += 2 * n;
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
    let width = params.get(0);
    if chosen.is_empty() || width <= 0.0 {
        if width <= 0.0 {
            skipped.out_of_range += 1;
        }
        return (None, skipped);
    }
    let counts = counts(sketch, topo, sel, params);
    let corners = sketch.corner_count()
        + 4 * chosen.iter().map(|&f| sketch.face(f).len()).sum::<usize>();
    let mut sink = FaceSink::new(counts.vertices, counts.faces, corners);
    sink.copy_positions(sketch);

    let mut inner_points: Vec<Vec3> = Vec::with_capacity(8);
    let mut ids: Vec<u32> = Vec::with_capacity(8);
    let mut changed = false;
    for f in 0..sketch.face_count() {
        let c = sketch.face(f);
        if chosen.binary_search(&f).is_err() {
            sink.copy_face(sketch, f);
            continue;
        }
        let n = c.len();
        if n < 3 || inset_ring(sketch, f, width, &mut inner_points).is_none() {
            sink.copy_face(sketch, f);
            skipped.not_applicable += 1;
            continue;
        }
        // 把内圈点落到草图里（顺序即角序）。
        ids.clear();
        for p in &inner_points {
            ids.push(sink.push_point(*p));
        }
        // 环：第 k 条边 → 四边面 [c_k, c_k+1, inner_k+1, inner_k]。
        for k in 0..n {
            sink.push_face(&[c[k], c[(k + 1) % n], ids[(k + 1) % n], ids[k]]);
        }
        // 内面：角序与原面一致，所以法线朝同一侧。
        sink.push_face(&ids);
        changed = true;
    }
    if !changed {
        return (None, skipped);
    }
    (Some(sink.finish(sketch.next_revision())), skipped)
}

/// 算一圈内插点（写进 `points`）。退化/反向返回 `None`。
fn inset_ring(sketch: &Sketch, f: usize, width: f32, points: &mut Vec<Vec3>) -> Option<()> {
    points.clear();
    let c = sketch.face(f);
    let n = c.len();
    let normal = sketch.face_normal(f);
    if n < 3 || normal == Vec3::ZERO {
        return None;
    }
    let at = |i: usize| sketch.positions()[c[i] as usize];
    for i in 0..n {
        let cur = at(i);
        let e1 = (at((i + n - 1) % n) - cur).normalized_or_zero();
        let e2 = (at((i + 1) % n) - cur).normalized_or_zero();
        if e1 == Vec3::ZERO || e2 == Vec3::ZERO {
            return None;
        }
        let sum = e1 + e2;
        let sum_len = sum.length();
        let cross_len = e1.cross(e2).length();
        // 180° 共线（或重合边）：角平分线没有定义。
        if sum_len < 1e-6 || cross_len < 1e-6 {
            return None;
        }
        let t = width * sum_len / cross_len;
        points.push(cur + (sum / sum_len) * t);
    }
    // 缩完必须仍然「朝同一边」：内圈 Newell 法线与原面法线同向。
    let mut inner_normal = Vec3::ZERO;
    for k in 0..n {
        inner_normal += points[k].cross(points[(k + 1) % n]);
    }
    if inner_normal.dot(normal) <= 0.0 {
        return None;
    }
    // 环面不许翻（宽度大于半条边时，内圈会跑到外圈另一侧，环四边面变成蝴蝶结：
    // 两条边的走向相反）。Newell 面积对蝴蝶结不敏感，只能逐边比方向。
    for k in 0..n {
        let inner_step = points[(k + 1) % n] - points[k];
        let outer_step = at((k + 1) % n) - at(k);
        if inner_step.dot(outer_step) <= 0.0 {
            return None;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::ok;
    use super::*;
    use crate::geom::edit::selection::ElemKind;

    fn params(w: f32) -> Params {
        Params::default().with(0, w)
    }

    #[test]
    fn inset_of_one_quad_gives_twelve_points_ten_faces_twenty_edges() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        assert!(available(&sketch, &sel));

        let p = params(0.15);
        assert_eq!(counts(&sketch, &topo, &sel, &p), Counts::new(12, 10, 20));

        let (out, skipped) = ok(apply(&sketch, &topo, &sel, &p));
        assert_eq!(skipped, Skipped::default());
        assert_eq!(out.vertex_count(), 12);
        assert_eq!(out.face_count(), 10);
        assert_eq!(PolygonTopology::build(&out).edge_count(), 20);
        // 内面还是四边面、还在 z = 0.5 上，而且四个角都比原面小一圈。
        let inner = out.face(4);
        assert_eq!(inner.len(), 4);
        for &id in inner {
            let p = out.positions()[id as usize];
            assert!((p.z - 0.5).abs() < 1e-5);
            assert!(p.x.abs() < 0.5 - 0.01 && p.y.abs() < 0.5 - 0.01, "内插点没往里走");
        }
        // 十二个面全朝外。
        let center = out.centroid();
        for f in 0..out.face_count() {
            assert!(
                out.face_normal(f).dot(out.face_centroid(f) - center) > 0.0,
                "第 {f} 个面朝内了"
            );
        }
    }

    #[test]
    fn width_beyond_the_face_flips_and_is_refused() {
        // 面边长 1 米：宽 0.9 米会把内圈推到翻面 → 整块跳过，草图不变。
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        let (out, skipped) = apply(&sketch, &topo, &sel, &params(0.9));
        assert!(out.is_none(), "缩过头必须放弃，不许产出翻面的网格");
        assert_eq!(skipped.not_applicable, 1);
    }

    #[test]
    fn zero_width_is_out_of_range() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        let (out, skipped) = apply(&sketch, &topo, &sel, &params(0.0));
        assert!(out.is_none());
        assert_eq!(skipped.out_of_range, 1);
    }
}
