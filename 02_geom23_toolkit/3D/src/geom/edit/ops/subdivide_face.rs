// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**`subdivide_face`（面内细分）**——把选中的四边面按 `cells × cells` 打格，格点是双线性插值。
//! 参数和返回：`available/counts/apply/PARAMS`；参数 `cells`（整数，2..8，默认 2）。
//! 一般用法：面模式选一块四边面 → 面板把「格数」调到 2 → 点 `面内细分`。
//!   立方体选 1 面、`cells = 2`：8 点 6 面 12 棱 → 13 点 9 面 20 棱。
//! 用在案例：`geom23-demo-editmod` 操作区 + 「格数」滑条
//! 公式：格点 `g(i,j) = (1−u)(1−v)·p0 + u(1−v)·p1 + u·v·p2 + (1−u)v·p3`，`u = i/cells`、`v = j/cells`
//!   （边上的格点用线段插值算，与双线性在边界上等价，且能和邻居面共用同一批点）
//!
//! ## 为什么必须动邻居的角表
//!
//! 只把这块面切成格子、邻居不管，就会在边上留下 **T 形接缝**：邻居那条 `c0 → c1` 的整条边
//! 与顶上被切出的两段短边**不是同一批顶点**，网格从组合上看已经不闭合（欧拉数会掉到 −2），
//! 线框会画出「穿过顶点的一条长边」。
//!
//! 所以本操作把边上的新点**插进邻居的角表**：邻居从四边面变成五边面，那条长边被替换成
//! 两段短边。这样 `V − E + F` 恒为 2（立方体选 1 面：`13 − 20 + 9 = 2`）。
//! 新点按「边」缓存（`splits`），所以两个面共用一条边时只会建一次点。
//!
//! ## 边界
//!
//! - 只吃四边面；三角形/五边以上的面记 `not_applicable`，原样保留（选区里没有四边面时按钮置灰）。
//! - **两个选中面共享一条边时整个操作置灰**：那条边要同时被两边切，插点方向会打架（`M3` 再解）。
//! - `cells = 1` 等于没做：参数下限就是 2（面板滑条夹得住），`apply` 里再挡一道写 `out_of_range`。

use std::collections::HashMap;

use geom23_core::math::Vec3;

use crate::geom::ops::extrude::Skipped;
use crate::geom::ops::topology::{EdgeId, Supports};

use super::super::params::{Counts, ParamSpec, Params};
use super::super::selection::Sel;
use super::super::sketch::Sketch;
use super::super::topology::{NONE_FACE, PolygonTopology};
use super::{FaceSink, faces_in_range, selected_faces};

/// 支持域：只吃面。
pub const DOMAINS: Supports = Supports::new(false, false, true);

/// 格数：整数、2..8。默认 2（文档验收数字用它）。
pub const PARAMS: &[ParamSpec] = &[ParamSpec::integer(ParamSpec::new(
    "cells", "格数", 2.0, 8.0, 2.0,
))];

/// 选中的面里**至少有一个四边面**、且这些四边面**两两不共享边**，才可点。
pub fn available(sketch: &Sketch, sel: &Sel) -> bool {
    if !faces_in_range(sel, sketch) {
        return false;
    }
    let quads: Vec<usize> = sel
        .faces()
        .iter()
        .map(|f| f.index())
        .filter(|&f| sketch.face(f).len() == 4)
        .collect();
    if quads.is_empty() {
        return false;
    }
    !shares_edge(&PolygonTopology::build(sketch), &quads)
}

pub fn counts(sketch: &Sketch, topo: &PolygonTopology, sel: &Sel, params: &Params) -> Counts {
    let mut counts = Counts::new(sketch.vertex_count(), sketch.face_count(), topo.edge_count());
    let k = params.int(0, PARAMS) as usize;
    if k < 2 {
        return counts;
    }
    for face in sel.faces() {
        if sketch.face(face.index()).len() != 4 {
            continue;
        }
        // 新点：内部 (k−1)² + 四边各 (k−1)。
        counts.vertices += (k + 1) * (k + 1) - 4;
        counts.faces += k * k - 1;
        // 新边：四条原边各换成 k 段（+k−1），内部 (k−1)×k × 2 条。
        counts.edges += 2 * k * (k + 1) - 4;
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
    let k = params.int(0, PARAMS) as usize;
    if chosen.is_empty() || k < 2 {
        skipped.out_of_range += 1;
        return (None, skipped);
    }
    let quads: Vec<usize> = chosen
        .iter()
        .copied()
        .filter(|&f| sketch.face(f).len() == 4)
        .collect();
    if quads.is_empty() {
        skipped.not_applicable += 1;
        return (None, skipped);
    }
    if shares_edge(topo, &quads) {
        skipped.not_applicable += quads.len();
        return (None, skipped);
    }
    let counts = counts(sketch, topo, sel, params);
    let corners = sketch.corner_count() + quads.len() * (4 * k * k + 4 * (k - 1) - 4);
    let mut sink = FaceSink::new(counts.vertices, counts.faces, corners);
    sink.copy_positions(sketch);

    // 边上新点：按无向边缓存，值 = 「沿 edge.a → edge.b 的点」+ 是否沿 a→b 存。
    let mut splits: HashMap<(u32, u32), (Vec<u32>, bool)> = HashMap::new();
    let mut interior: Vec<u32> = Vec::new();

    // 1) 先给每条被切的边建点（这样邻居插点、格子取点都引用同一批 id）。
    for &f in &quads {
        let c = sketch.face(f);
        for s in 0..4 {
            let a = c[s];
            let b = c[(s + 1) % 4];
            let key = EdgeId::new(a, b).key();
            if splits.contains_key(&key) {
                continue;
            }
            let pa = sketch.positions()[a as usize];
            let pb = sketch.positions()[b as usize];
            let forward = a <= b; // 存的顺序跟随 edge.a → edge.b
            let mut points: Vec<u32> = Vec::with_capacity(k - 1);
            for step in 1..k {
                let t = step as f32 / k as f32;
                let p = if forward {
                    pa + (pb - pa) * t
                } else {
                    pb + (pa - pb) * t
                };
                points.push(sink.push_point(p));
            }
            splits.insert(key, (points, forward));
        }
    }

    // 2) 非选中面：原样抄，但把插进边里的点补进角表（四边面 → 五边面）。
    for f in 0..sketch.face_count() {
        if chosen.binary_search(&f).is_ok() {
            continue;
        }
        let c = sketch.face(f);
        if c.len() < 3 {
            continue;
        }
        let mut ring: Vec<u32> = Vec::with_capacity(c.len() + 4);
        for s in 0..c.len() {
            let a = c[s];
            let b = c[(s + 1) % c.len()];
            ring.push(a);
            if let Some((points, forward)) = splits.get(&EdgeId::new(a, b).key()) {
                if *forward == (a <= b) {
                    ring.extend_from_slice(points);
                } else {
                    ring.extend(points.iter().rev());
                }
            }
        }
        sink.push_face(&ring);
    }

    // 3) 选中面：铺 k×k 格。
    let side = k + 1;
    let mut grid: Vec<u32> = vec![u32::MAX; side * side];
    for &f in &quads {
        let c = sketch.face(f);
        let p: [Vec3; 4] = [
            sketch.positions()[c[0] as usize],
            sketch.positions()[c[1] as usize],
            sketch.positions()[c[2] as usize],
            sketch.positions()[c[3] as usize],
        ];
        // 内部格点（1..k 平方区）先落点。
        interior.clear();
        for j in 1..k {
            for i in 1..k {
                let u = i as f32 / k as f32;
                let v = j as f32 / k as f32;
                interior.push(sink.push_point(bilerp(p, u, v)));
            }
        }
        for j in 0..=k {
            for i in 0..=k {
                let id = grid_id(c, &splits, &interior, k, i, j)
                    .expect("格点必须能取到：四条边都建过点");
                grid[j * side + i] = id;
            }
        }
        for j in 0..k {
            for i in 0..k {
                sink.push_face(&[
                    grid[j * side + i],
                    grid[j * side + i + 1],
                    grid[(j + 1) * side + i + 1],
                    grid[(j + 1) * side + i],
                ]);
            }
        }
    }
    (Some(sink.finish(sketch.next_revision())), skipped)
}

/// 第 `(i,j)` 个格点的 id：四角沿用原点，边上取 `splits`，内部取 `interior`。
///
/// 格点布局：`g(0,0)=c0`、`g(k,0)=c1`、`g(k,k)=c2`、`g(0,k)=c3`——
/// 所以左边是 `c0 → c3`、上边是 `c3 → c2`（这两个方向的「反向」由 `edge_point` 处理）。
fn grid_id(
    c: &[u32],
    splits: &HashMap<(u32, u32), (Vec<u32>, bool)>,
    interior: &[u32],
    k: usize,
    i: usize,
    j: usize,
) -> Option<u32> {
    Some(match (i, j) {
        (0, 0) => c[0],
        (i, 0) if i == k => c[1],
        (i, j) if i == k && j == k => c[2],
        (0, j) if j == k => c[3],
        (i, 0) => edge_point(splits, c[0], c[1], i - 1)?,
        (i, j) if i == k => edge_point(splits, c[1], c[2], j - 1)?,
        (i, j) if j == k => edge_point(splits, c[3], c[2], i - 1)?,
        (0, j) => edge_point(splits, c[0], c[3], j - 1)?,
        (i, j) => *interior.get((j - 1) * (k - 1) + (i - 1))?,
    })
}

/// 边 `a → b` 上的第 `index` 个插点（0 基，不含两端）。
fn edge_point(
    splits: &HashMap<(u32, u32), (Vec<u32>, bool)>,
    a: u32,
    b: u32,
    index: usize,
) -> Option<u32> {
    let (points, forward) = splits.get(&EdgeId::new(a, b).key())?;
    if *forward == (a <= b) {
        points.get(index).copied()
    } else {
        points.get(points.len().checked_sub(1 + index)?).copied()
    }
}

/// 两个选中面共享一条边？（这条边要同时被两边切，插点方向会打架，先不支持）
fn shares_edge(topo: &PolygonTopology, quads: &[usize]) -> bool {
    for &f in quads {
        let c = topo.face(f);
        for s in 0..c.len() {
            let Some(edge) = topo.edge_between(c[s], c[(s + 1) % c.len()]) else {
                continue;
            };
            let Some(e) = topo.edge(edge) else {
                continue;
            };
            for &other in &e.faces {
                if other != NONE_FACE
                    && other as usize != f
                    && quads.contains(&(other as usize))
                {
                    return true;
                }
            }
        }
    }
    false
}

fn bilerp(p: [Vec3; 4], u: f32, v: f32) -> Vec3 {
    let a = p[0] * ((1.0 - u) * (1.0 - v));
    let b = p[1] * (u * (1.0 - v));
    let c = p[2] * (u * v);
    let d = p[3] * ((1.0 - u) * v);
    a + b + c + d
}

#[cfg(test)]
mod tests {
    use super::super::tests::ok;
    use super::*;
    use crate::geom::edit::selection::ElemKind;

    fn params(k: f32) -> Params {
        Params::default().with(0, k)
    }

    #[test]
    fn two_cells_on_one_quad_gives_thirteen_points_nine_faces_twenty_edges() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        assert!(available(&sketch, &sel));

        let p = params(2.0);
        assert_eq!(counts(&sketch, &topo, &sel, &p), Counts::new(13, 9, 20));

        let (out, skipped) = ok(apply(&sketch, &topo, &sel, &p));
        assert_eq!(skipped, Skipped::default());
        assert_eq!(out.vertex_count(), 13);
        assert_eq!(out.face_count(), 9);
        let new_topo = PolygonTopology::build(&out);
        assert_eq!(new_topo.edge_count(), 20);
        // 闭合体：欧拉数 2（T 形接缝会让它掉到 −2）。
        assert_eq!(
            out.vertex_count() as i64 - new_topo.edge_count() as i64 + out.face_count() as i64,
            2
        );
        // 先抄非选中面（0..5：−Z 与四条侧面），再写四块子面（5..9）。
        // 四条侧面各被插进 1 个点 → 变五边面；−Z 不挨着被切的面，还是四边面。
        let pentagons = (0..5).filter(|&f| out.face(f).len() == 5).count();
        assert_eq!(pentagons, 4, "四条侧面各插进 1 个点");
        for f in 5..9 {
            assert_eq!(out.face(f).len(), 4);
            for &id in out.face(f) {
                assert!((out.positions()[id as usize].z - 0.5).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn triangle_faces_are_skipped_not_subdivided() {
        let sketch = triangle();
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        assert!(!available(&sketch, &sel), "三角形不能按四边面打格");
        let (out, skipped) = apply(&sketch, &topo, &sel, &params(2.0));
        assert!(out.is_none());
        assert_eq!(skipped.not_applicable, 1);
    }

    #[test]
    fn two_quads_sharing_an_edge_are_refused_for_now() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        sel.set(ElemKind::Face, 2, true); // 共边 5-6
        assert!(!available(&sketch, &sel), "共边要等 M3");
        let (out, skipped) = apply(&sketch, &topo, &sel, &params(2.0));
        assert!(out.is_none());
        assert_eq!(skipped.not_applicable, 2);
    }

    #[test]
    fn cells_below_two_clamp_to_two() {
        // 参数下限是 2：`cells = 0` 会被夹到 2，所以照样切 2×2。
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        let (out, _) = ok(apply(&sketch, &topo, &sel, &params(0.0)));
        assert_eq!(out.vertex_count(), 13);
    }

    /// 一块孤立的三角形面（没有四边面记录，`from_mesh` 也不会合成）。
    pub(super) fn triangle() -> Sketch {
        Sketch::from_parts(
            vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            &[vec![0, 1, 2]],
        )
        .unwrap()
    }
}
