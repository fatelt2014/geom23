//! 路径布尔运算（`2d场景.md` §7 第 3 行）。
//!
//! 五种：并集、差集、交集、异或、排除。做法（平面多边形布尔）：
//!
//! 1. 两条路径按 `BOOLEAN_STEPS` 展平成环；
//! 2. 两条路径的边互相求交，按交点切成子边；
//! 3. 每条子边用中点判「在对方里面吗」，按运算决定**保留 + 方向**
//!    （并 = 只在外面、交 = 只在里面、差 = A 在外 + B 在内反向、异或 / 排除 = 全部但内部反向）；
//! 4. 按端点接环，输出一条多环路径（环之间靠坐标跳变分隔，`NonZero` 填充）。
//!
//! 已知边界：结果是折线（曲线已被展平）。重合边界（两条路径共用一段边）按子边对齐后判方向：
//! 同向（两侧内部在同一边）保留给并 / 交、反向保留给差集。**带洞输入保洞**：环集先按
//! [`oriented`] 规整成「实心边界正向、洞边界反向」的 `NonZero` 语义，再做布尔——
//! 反向环不再被翻正、洞不会被填成实体（协作看板 2026-12-25 裁定）。

use geom23_contracts::base::Point2D;
use geom23_contracts::curve::{FillRule, PathDesc};
use geom23_math::vec2::lerp;

use crate::error::{Result, SceneError};
use crate::rings::{edges, from_rings, inside, nearly_equal, rings, signed_area, EPSILON};

/// 布尔前展平曲线的采样段数（每条曲线段）。
pub const BOOLEAN_STEPS: usize = 24;

/// 布尔运算种类（§7）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BooleanOp {
    /// 并集：两路径的并。
    Union,
    /// 差集：前者减后者。
    Subtract,
    /// 交集。
    Intersect,
    /// 异或：只在其中一条内。
    Xor,
    /// 排除：重叠部分被挖空（与异或同义，Photoshop 的「排除重叠形状」）。
    Exclude,
}

impl BooleanOp {
    /// 标签，与文档表格同名。
    pub fn tag(self) -> &'static str {
        match self {
            Self::Union => "union",
            Self::Subtract => "subtract",
            Self::Intersect => "intersect",
            Self::Xor => "xor",
            Self::Exclude => "exclude",
        }
    }

    /// 是否可交换（并 / 交 / 异或与顺序无关，差与排除有关）。
    pub fn is_commutative(self) -> bool {
        matches!(self, Self::Union | Self::Intersect | Self::Xor)
    }
}

/// 对两条路径做布尔运算，返回一条多环路径（`NonZero` 填充）。
pub fn combine(a: &PathDesc, b: &PathDesc, op: BooleanOp) -> Result<PathDesc> {
    combine_paths(std::slice::from_ref(a), std::slice::from_ref(b), op)
}

/// 对两个**路径集**做布尔运算，返回一条多环路径（`NonZero` 填充）。
///
/// 「一个形状 = 若干 `PathDesc`」：调用方不必自己按环归属拼洞——本函数把每个形状的
/// 全部 `PathDesc` 展平成环集，按该形状的填充规则统一判「实心边界 / 洞边界」（规则取形状内
/// 第一条的 `fill`，同形状内混用填充规则显式 `Invalid`），再做平面多边形布尔。
/// 于是「带洞图形做布尔」「多条子路径的图形做布尔」不再需要调用方先拆环。
pub fn combine_paths(a: &[PathDesc], b: &[PathDesc], op: BooleanOp) -> Result<PathDesc> {
    let rings_a = shape_rings(a, "前者")?;
    let rings_b = shape_rings(b, "后者")?;
    combine_rings(&rings_a, &rings_b, op)
}

/// 一个形状（若干 `PathDesc`）→ 方向规整后的环集。
fn shape_rings(paths: &[PathDesc], which: &'static str) -> Result<Vec<Vec<Point2D>>> {
    let Some(first) = paths.first() else {
        return Err(SceneError::Invalid(match which {
            "前者" => "布尔运算的前者路径集不能为空",
            _ => "布尔运算的后者路径集不能为空",
        }));
    };
    let fill = first.fill;
    let mut flat: Vec<Vec<Point2D>> = Vec::new();
    for path in paths {
        if path.segments.is_empty() {
            return Err(SceneError::Invalid("布尔运算的每条路径都不能为空"));
        }
        if path.fill != fill {
            return Err(SceneError::Invalid(
                "布尔运算同一形状内的填充规则必须一致（洞的归属靠同一规则判定）",
            ));
        }
        flat.extend(rings(path, BOOLEAN_STEPS));
    }
    if flat.is_empty() {
        return Err(SceneError::Invalid("布尔运算的路径集展平后没有环"));
    }
    // 洞按**整个形状**判：只按单条 `PathDesc` 判，跨 desc 的洞会被当成实体。
    Ok(oriented(flat, fill))
}

fn combine_rings(
    rings_a: &[Vec<Point2D>],
    rings_b: &[Vec<Point2D>],
    op: BooleanOp,
) -> Result<PathDesc> {
    if rings_a.is_empty() || rings_b.is_empty() {
        return Err(SceneError::Invalid("布尔运算的路径展平后没有环"));
    }
    let all_a = edges(rings_a);
    let all_b = edges(rings_b);
    // 先互相切：交点 + 「对方的端点落在本边上」都要切开，
    // 否则重合边界无法对齐成同一段子边（并集 / 交集都会漏边）。
    let sub_a = split(&all_a, &all_b);
    let sub_b = split(&all_b, &all_a);
    let coincident = coincident_index(&sub_b);
    let mut used_b = vec![false; sub_b.len()];
    let mut selected: Vec<(Point2D, Point2D)> = Vec::new();
    let mut free_a: Vec<(Point2D, Point2D)> = Vec::new();
    for (start, end) in &sub_a {
        match coincident.get(&edge_key(*start, *end)) {
            Some((index, other_start)) => {
                used_b[*index] = true;
                let same_direction = snap(*start) == *other_start;
                // 重合边归属：同向 = 两侧内部在同一边，
                // 并 / 交 时它是结果边界（同向保留）、差集时被减掉那侧已无内容（同向丢弃）；
                // 反向 = 两侧内部相对，并 / 交无边界意义，差集它仍是 A 的边界（保留）。
                let keep_edge = match op {
                    BooleanOp::Union | BooleanOp::Intersect => same_direction,
                    BooleanOp::Subtract => !same_direction,
                    BooleanOp::Xor | BooleanOp::Exclude => false,
                };
                if keep_edge {
                    selected.push((*start, *end));
                }
            }
            None => free_a.push((*start, *end)),
        }
    }
    let free_b: Vec<(Point2D, Point2D)> = sub_b
        .iter()
        .zip(&used_b)
        .filter(|(_, used)| !**used)
        .map(|(edge, _)| *edge)
        .collect();

    let edges_a = free_a;
    let edges_b = free_b;
    match op {
        BooleanOp::Union => {
            keep(
                &mut selected,
                &edges_a,
                rings_b,
                FillRule::NonZero,
                false,
                false,
            );
            keep(
                &mut selected,
                &edges_b,
                rings_a,
                FillRule::NonZero,
                false,
                false,
            );
        }
        BooleanOp::Intersect => {
            keep(
                &mut selected,
                &edges_a,
                rings_b,
                FillRule::NonZero,
                true,
                false,
            );
            keep(
                &mut selected,
                &edges_b,
                rings_a,
                FillRule::NonZero,
                true,
                false,
            );
        }
        BooleanOp::Subtract => {
            keep(
                &mut selected,
                &edges_a,
                rings_b,
                FillRule::NonZero,
                false,
                false,
            );
            keep(
                &mut selected,
                &edges_b,
                rings_a,
                FillRule::NonZero,
                true,
                true,
            );
        }
        BooleanOp::Xor | BooleanOp::Exclude => {
            // 全部边都参与：在对方外面保持方向，在对方里面反向（形成洞）。
            keep_all(&mut selected, &edges_a, rings_b, FillRule::NonZero);
            keep_all(&mut selected, &edges_b, rings_a, FillRule::NonZero);
        }
    }

    let stitched = stitch(&selected);
    if stitched.is_empty() {
        return Err(SceneError::Invalid("布尔结果为空：两路径无交集或完全重合"));
    }
    Ok(from_rings(&stitched, true, FillRule::NonZero, None))
}

/// 重合边索引：把无向边按 1e-4 网格取键，值里记「方向是否与规范化起点一致」。
type EdgeKey = ((i64, i64), (i64, i64));

/// 把一条路径的环集规整成「`NonZero` 语义下方向正确」：**实心边界给正面积、洞边界给负面积**。
///
/// 与 [`crate::rings::normalize`]（一律翻正、会把洞填成实体）相反，这里保留洞的符号：
/// 之后的判断统一按 `NonZero` 绕数做，绕数在洞内回到 0，洞就不会被当成实体区
/// （协作看板 2026-12-25 裁定「布尔必须保洞」）。
fn oriented(flat: Vec<Vec<Point2D>>, fill: FillRule) -> Vec<Vec<Point2D>> {
    if flat.len() < 2 {
        return flat;
    }
    let holes = hole_flags(&flat, fill);
    let mut out = Vec::with_capacity(flat.len());
    for (mut ring, hole) in flat.into_iter().zip(holes) {
        let positive = signed_area(&ring) > 0.0;
        if positive == hole {
            ring.reverse();
        }
        out.push(ring);
    }
    out
}

/// 洞环标记：`true` 表示这个环是「挖空」的边界。
fn hole_flags(flat: &[Vec<Point2D>], fill: FillRule) -> Vec<bool> {
    match fill {
        // 非零绕数：导出器把外环与洞写成相反绕向，故与「主环（面积绝对值最大）」反号者为洞。
        FillRule::NonZero => {
            let mut main = 0usize;
            for (index, ring) in flat.iter().enumerate() {
                if signed_area(ring).abs() > signed_area(&flat[main]).abs() {
                    main = index;
                }
            }
            let main_positive = signed_area(&flat[main]) > 0.0;
            flat.iter()
                .map(|ring| (signed_area(ring) > 0.0) != main_positive)
                .collect()
        }
        // 偶奇：被奇数个其它环的包围盒套住 → 洞（常规「外框 + 洞」形态，与方向无关）。
        FillRule::EvenOdd => {
            let boxes: Vec<(f64, f64, f64, f64)> = flat.iter().map(|ring| bbox(ring)).collect();
            (0..flat.len())
                .map(|index| {
                    boxes
                        .iter()
                        .enumerate()
                        .filter(|(other, outer)| *other != index && encloses(**outer, boxes[index]))
                        .count()
                        % 2
                        == 1
                })
                .collect()
        }
    }
}

fn bbox(ring: &[Point2D]) -> (f64, f64, f64, f64) {
    let mut out = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for point in ring {
        out.0 = out.0.min(point.x);
        out.1 = out.1.min(point.y);
        out.2 = out.2.max(point.x);
        out.3 = out.3.max(point.y);
    }
    out
}

fn encloses(outer: (f64, f64, f64, f64), inner: (f64, f64, f64, f64)) -> bool {
    outer.0 <= inner.0 && outer.1 <= inner.1 && outer.2 >= inner.2 && outer.3 >= inner.3
}

fn snap(point: Point2D) -> (i64, i64) {
    const GRID: f64 = 1e4;
    (
        (point.x * GRID).round() as i64,
        (point.y * GRID).round() as i64,
    )
}

fn edge_key(a: Point2D, b: Point2D) -> EdgeKey {
    let ka = snap(a);
    let kb = snap(b);
    if ka <= kb {
        (ka, kb)
    } else {
        (kb, ka)
    }
}

fn coincident_index(
    edges: &[(Point2D, Point2D)],
) -> std::collections::HashMap<EdgeKey, (usize, (i64, i64))> {
    let mut map = std::collections::HashMap::new();
    for (index, (a, b)) in edges.iter().enumerate() {
        // 值里存这条边自己的**起点**（取整后），用来判断另一侧边是不是同向。
        map.entry(edge_key(*a, *b)).or_insert((index, snap(*a)));
    }
    map
}

/// 按「中点是否在 `other` 内」筛边：`keep_inside` 决定留内的还是留外的，
/// `reverse` 决定保留下来的边是否反向（差集的减数、异或的内边界要反向才能成洞）。
fn keep(
    out: &mut Vec<(Point2D, Point2D)>,
    edges: &[(Point2D, Point2D)],
    other: &[Vec<Point2D>],
    rule: FillRule,
    keep_inside: bool,
    reverse: bool,
) {
    for (a, b) in edges {
        let contained = inside(midpoint(*a, *b), other, rule);
        if contained == keep_inside {
            push_directed(out, *a, *b, reverse);
        }
    }
}

/// 全部保留：在外面保持方向、在里面反向。
fn keep_all(
    out: &mut Vec<(Point2D, Point2D)>,
    edges: &[(Point2D, Point2D)],
    other: &[Vec<Point2D>],
    rule: FillRule,
) {
    for (a, b) in edges {
        let contained = inside(midpoint(*a, *b), other, rule);
        push_directed(out, *a, *b, contained);
    }
}

fn push_directed(out: &mut Vec<(Point2D, Point2D)>, a: Point2D, b: Point2D, reverse: bool) {
    if nearly_equal(a, b) {
        return;
    }
    if reverse {
        out.push((b, a));
    } else {
        out.push((a, b));
    }
}

fn midpoint(a: Point2D, b: Point2D) -> Point2D {
    Point2D {
        x: (a.x + b.x) * 0.5,
        y: (a.y + b.y) * 0.5,
    }
}

/// 把 `edges` 在与 `others` 的交点处切开。
///
/// 两类切点都要收：两条边真交叉的交点，以及**对方的端点落在本边内部**（顶点搭在边上）。
/// 少收第二类，重合边界就会错位成不等长的子边，接环必然断。
fn split(edges: &[(Point2D, Point2D)], others: &[(Point2D, Point2D)]) -> Vec<(Point2D, Point2D)> {
    let mut result = Vec::with_capacity(edges.len());
    for (start, end) in edges {
        let mut cuts = vec![0.0_f64, 1.0_f64];
        for (other_start, other_end) in others {
            if let Some(t) = intersect_parameter(*start, *end, *other_start, *other_end) {
                if t > EPSILON && t < 1.0 - EPSILON {
                    cuts.push(t);
                }
            }
            for point in [*other_start, *other_end] {
                if let Some(t) = on_edge_parameter(point, *start, *end) {
                    cuts.push(t);
                }
            }
        }
        cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
        cuts.dedup_by(|a, b| (*a - *b).abs() <= EPSILON);
        for pair in cuts.windows(2) {
            let a = lerp(*start, *end, pair[0]);
            let b = lerp(*start, *end, pair[1]);
            if !nearly_equal(a, b) {
                result.push((a, b));
            }
        }
    }
    result
}

/// 点落在边内部时的参数（端点与容差内重合都不算）。
fn on_edge_parameter(point: Point2D, a: Point2D, b: Point2D) -> Option<f64> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length_squared = dx * dx + dy * dy;
    if length_squared <= EPSILON {
        return None;
    }
    let t = ((point.x - a.x) * dx + (point.y - a.y) * dy) / length_squared;
    if t <= EPSILON || t >= 1.0 - EPSILON {
        return None;
    }
    let projected = Point2D {
        x: a.x + dx * t,
        y: a.y + dy * t,
    };
    if nearly_equal(projected, point) {
        Some(t)
    } else {
        None
    }
}

/// 两线段交点在线段 `a` 上的参数（只返回落在两条线段内部的情形）。
fn intersect_parameter(a0: Point2D, a1: Point2D, b0: Point2D, b1: Point2D) -> Option<f64> {
    let da = Point2D {
        x: a1.x - a0.x,
        y: a1.y - a0.y,
    };
    let db = Point2D {
        x: b1.x - b0.x,
        y: b1.y - b0.y,
    };
    let denominator = da.x * db.y - da.y * db.x;
    if denominator.abs() <= EPSILON {
        return None;
    }
    let delta = Point2D {
        x: b0.x - a0.x,
        y: b0.y - a0.y,
    };
    let t = (delta.x * db.y - delta.y * db.x) / denominator;
    let u = (delta.x * da.y - delta.y * da.x) / denominator;
    if (EPSILON..=1.0 - EPSILON).contains(&u) && t > 0.0 && t < 1.0 {
        Some(t)
    } else {
        None
    }
}

/// 有向边接成闭环：每条边只用一次，端点在容差内相接。
fn stitch(edges: &[(Point2D, Point2D)]) -> Vec<Vec<Point2D>> {
    let mut unused: Vec<Option<(Point2D, Point2D)>> = edges.iter().map(|e| Some(*e)).collect();
    let mut result = Vec::new();
    for seed in 0..unused.len() {
        let Some((start, next)) = unused[seed].take() else {
            continue;
        };
        let mut ring = vec![start, next];
        let mut cursor = next;
        let mut closed = false;
        for _ in 0..unused.len() {
            if nearly_equal(cursor, start) {
                closed = true;
                break;
            }
            let mut found = None;
            for (index, slot) in unused.iter().enumerate() {
                if let Some((from, to)) = slot {
                    if nearly_equal(*from, cursor) {
                        found = Some((index, *to));
                        break;
                    }
                }
            }
            match found {
                Some((index, to)) => {
                    unused[index] = None;
                    ring.push(to);
                    cursor = to;
                }
                None => break,
            }
        }
        if closed && ring.len() >= 4 {
            ring.pop();
            result.push(ring);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::curve::Segment;

    fn square(x: f64, y: f64, size: f64) -> PathDesc {
        let a = Point2D { x, y };
        let b = Point2D { x: x + size, y };
        let c = Point2D {
            x: x + size,
            y: y + size,
        };
        let d = Point2D { x, y: y + size };
        PathDesc {
            segments: vec![
                Segment::Line { a, b },
                Segment::Line { a: b, b: c },
                Segment::Line { a: c, b: d },
                Segment::Line { a: d, b: a },
            ],
            closed: true,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    fn contains(path: &PathDesc, x: f64, y: f64) -> bool {
        let rings = rings(path, 8);
        inside(Point2D { x, y }, &rings, FillRule::NonZero)
    }

    fn overlapping() -> (PathDesc, PathDesc) {
        (square(0.0, 0.0, 10.0), square(5.0, 0.0, 10.0))
    }

    #[test]
    fn commutativity_matches_doc_table() {
        assert!(BooleanOp::Union.is_commutative());
        assert!(BooleanOp::Intersect.is_commutative());
        assert!(BooleanOp::Xor.is_commutative());
        assert!(!BooleanOp::Subtract.is_commutative());
        assert!(!BooleanOp::Exclude.is_commutative());
    }

    #[test]
    fn union_keeps_both_halves() {
        let (a, b) = overlapping();
        let out = combine(&a, &b, BooleanOp::Union).expect("并集");
        assert!(contains(&out, 2.0, 5.0), "只在 A 内的点应保留");
        assert!(contains(&out, 12.0, 5.0), "只在 B 内的点应保留");
        assert!(contains(&out, 7.0, 5.0), "重叠区仍是并集的一部分");
        assert!(!contains(&out, 17.0, 5.0));
    }

    #[test]
    fn intersect_keeps_only_the_overlap() {
        let (a, b) = overlapping();
        let out = combine(&a, &b, BooleanOp::Intersect).expect("交集");
        assert!(contains(&out, 7.0, 5.0), "重叠区应保留");
        assert!(!contains(&out, 2.0, 5.0), "只在 A 内的点不该留");
        assert!(!contains(&out, 12.0, 5.0), "只在 B 内的点不该留");
    }

    #[test]
    fn subtract_removes_the_overlap_from_the_first() {
        let (a, b) = overlapping();
        let out = combine(&a, &b, BooleanOp::Subtract).expect("差集");
        assert!(contains(&out, 2.0, 5.0));
        assert!(!contains(&out, 7.0, 5.0), "重叠区被减掉");
        assert!(!contains(&out, 12.0, 5.0), "B 独有的部分不该出现");
    }

    #[test]
    fn xor_and_exclude_leave_the_overlap_hollow() {
        let (a, b) = overlapping();
        for op in [BooleanOp::Xor, BooleanOp::Exclude] {
            let out = combine(&a, &b, op).expect("异或");
            assert!(contains(&out, 2.0, 5.0), "{} 的 A 独有区", op.tag());
            assert!(contains(&out, 12.0, 5.0), "{} 的 B 独有区", op.tag());
            assert!(!contains(&out, 7.0, 5.0), "{} 的重叠区应挖空", op.tag());
        }
    }

    #[test]
    fn disjoint_union_keeps_two_rings() {
        let a = square(0.0, 0.0, 4.0);
        let b = square(20.0, 20.0, 4.0);
        let out = combine(&a, &b, BooleanOp::Union).expect("并集");
        assert_eq!(rings(&out, 8).len(), 2);
        assert!(contains(&out, 2.0, 2.0) && contains(&out, 22.0, 22.0));
    }

    fn ring_square(x: f64, y: f64, size: f64, reversed: bool) -> Vec<Point2D> {
        let mut points = vec![
            Point2D { x, y },
            Point2D { x: x + size, y },
            Point2D {
                x: x + size,
                y: y + size,
            },
            Point2D { x, y: y + size },
        ];
        if reversed {
            points.reverse();
        }
        points
    }

    fn holed_square(hole_reversed: bool, fill: FillRule) -> PathDesc {
        from_rings(
            &[
                ring_square(0.0, 0.0, 20.0, false),
                ring_square(5.0, 5.0, 10.0, hole_reversed),
            ],
            true,
            fill,
            None,
        )
    }

    #[test]
    fn union_keeps_the_hole_of_the_first_path() {
        let a = holed_square(true, FillRule::NonZero);
        let b = square(30.0, 0.0, 10.0);
        let out = combine(&a, &b, BooleanOp::Union).expect("带洞并集");
        assert!(contains(&out, 2.0, 2.0), "框体仍在");
        assert!(!contains(&out, 10.0, 10.0), "洞必须保住，不能被填成实体");
        assert!(contains(&out, 35.0, 5.0), "并进来的那段也在");
    }

    #[test]
    fn even_odd_holes_survive_boolean() {
        // 偶奇填充下洞与外框同向书写，方向本身不表达洞——按嵌套层数判定。
        let a = holed_square(false, FillRule::EvenOdd);
        let b = square(30.0, 0.0, 10.0);
        let out = combine(&a, &b, BooleanOp::Union).expect("偶奇带洞并集");
        assert!(contains(&out, 2.0, 2.0));
        assert!(!contains(&out, 10.0, 10.0), "偶奇的洞也必须保住");
    }

    #[test]
    fn subtract_can_open_a_hole() {
        let a = square(0.0, 0.0, 20.0);
        let b = square(6.0, 6.0, 8.0);
        let out = combine(&a, &b, BooleanOp::Subtract).expect("差集挖洞");
        assert!(contains(&out, 1.0, 1.0));
        assert!(!contains(&out, 10.0, 10.0), "被减掉的是洞");
    }

    #[test]
    fn hole_in_the_second_path_stays_hollow_for_union() {
        let a = square(0.0, 0.0, 4.0);
        let b = holed_square(true, FillRule::NonZero);
        let out = combine(&a, &b, BooleanOp::Union).expect("并集");
        assert!(!contains(&out, 10.0, 10.0), "B 的洞不因并集被填");
        assert!(contains(&out, 2.0, 2.0));
    }

    #[test]
    fn empty_input_is_invalid() {
        let (a, _) = overlapping();
        let empty = PathDesc {
            segments: Vec::new(),
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        };
        assert!(matches!(
            combine(&empty, &a, BooleanOp::Union),
            Err(SceneError::Invalid(_))
        ));
    }

    /// 一个形状拆成「外框 desc + 洞 desc」（洞反向书写，`NonZero` 语义）。
    fn holed_shape_in_two_descs() -> Vec<PathDesc> {
        vec![
            from_rings(
                &[ring_square(0.0, 0.0, 20.0, false)],
                true,
                FillRule::NonZero,
                None,
            ),
            from_rings(
                &[ring_square(5.0, 5.0, 10.0, true)],
                true,
                FillRule::NonZero,
                None,
            ),
        ]
    }

    #[test]
    fn combine_paths_unions_a_multi_desc_holed_shape() {
        // 带洞矩形（两个 desc）∪ 位移矩形：洞必须保住，不许被填成实体。
        let a = holed_shape_in_two_descs();
        let b = vec![square(30.0, 0.0, 10.0)];
        let out = combine_paths(&a, &b, BooleanOp::Union).expect("带洞并集");
        assert!(contains(&out, 2.0, 2.0), "框体仍在");
        assert!(!contains(&out, 10.0, 10.0), "跨 desc 的洞必须保住");
        assert!(contains(&out, 35.0, 5.0), "并进来的那段也在");
        assert_eq!(rings(&out, 8).len(), 3, "外框 + 洞 + 位移矩形");
    }

    #[test]
    fn combine_paths_ring_minus_rect_cuts_the_frame_and_keeps_the_hole() {
        // 环形（外框 + 洞两个 desc）− 右侧位移矩形。
        let ring = holed_shape_in_two_descs();
        let cut = vec![square(15.0, -5.0, 20.0)];
        let out = combine_paths(&ring, &cut, BooleanOp::Subtract).expect("环形减矩形");
        assert!(contains(&out, 2.0, 2.0), "左侧框体保留");
        assert!(!contains(&out, 10.0, 10.0), "洞仍在");
        assert!(!contains(&out, 18.0, 10.0), "被减掉的右段不出现");
    }

    #[test]
    fn combine_paths_rejects_empty_sets_and_mixed_fill_rules() {
        let a = holed_shape_in_two_descs();
        assert!(matches!(
            combine_paths(&[], &a, BooleanOp::Union),
            Err(SceneError::Invalid(_))
        ));
        let mut mixed = holed_shape_in_two_descs();
        mixed[0].fill = FillRule::NonZero;
        mixed[1].fill = FillRule::EvenOdd;
        let b = vec![square(30.0, 0.0, 10.0)];
        assert!(matches!(
            combine_paths(&mixed, &b, BooleanOp::Union),
            Err(SceneError::Invalid(_))
        ));
        // 单条 `combine` 与路径集入口同源。
        let (single_a, single_b) = overlapping();
        let via_combine = combine(&single_a, &single_b, BooleanOp::Intersect).expect("交集");
        let via_paths =
            combine_paths(&[single_a], &[single_b], BooleanOp::Intersect).expect("交集");
        for point in [(7.0, 5.0), (2.0, 5.0), (12.0, 5.0)] {
            assert_eq!(
                contains(&via_combine, point.0, point.1),
                contains(&via_paths, point.0, point.1),
                "两个入口结果一致：{point:?}"
            );
        }
    }
}
