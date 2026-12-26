// 代码风格鸿蒙化
// USD 未涉及：切刀只改写 geom23_mesh 的内存网格、拓扑和属性，不负责 USD 序列化。
//! 切刀（`网格.md` §7）：在选定面上沿折线切割，支持顶点 / 边 / 中点吸附、多段折线和贯通切割。
//!
//! # 输入与算法口径
//!
//! - [`KnifeParams::cut_path`] 是网格坐标下的折线点；至少需要两个不重合点，坐标单位为米。
//! - [`KnifeParams::segments`] 表示**每个输入折线段的等分数**（不是折线点数）：`1` 时使用原折线，
//!   `2` 时每个输入区间再插入一个共线中点。因此折线路径本身已经是多段时，`segments` 是统一加密系数。
//! - `selection.faces` 是目标面。**选择面为空时一律返回 [`MeshError::EmptySelection`]**，
//!   即使 `cut_through=true` 也不改为自动处理全部面；调用方必须明确给出目标面。
//! - `cut_through=false` 只处理 `selection.faces` 指定的面；`cut_through=true` 时仍要求至少一个选中面被有效切开，
//!   同时处理折线路径实际穿过的其它面（用于切开薄壳的正、背两侧）。当前实现不延长输入线段，
//!   也不做无限射线外推：切线必须由真实路径点覆盖。
//! - 每个连续折线入出段必须从目标面的一条边进入、从另一条边离开。若折线终止在面内部、只擦过顶点或与边重合，
//!   扁平面网格没有独立边表承载“终止于面内的半条切边”，此时返回 [`MeshError::InvalidParam`]，不产生半截拓扑。
//! - 吸附只作用于路径与目标面边界的交点以及落在边界上的路径端点：
//!   `Vertex` 在约 `1e-6 * 边长` 的距离内吸附到端点；`Midpoint` 在同量级距离内吸附到边中点；
//!   `Edge` 将落点投影到所在边；`None` 只合并浮点误差范围内的端点，不做主动吸附。
//! - 本版支持非退化三角形和凸多边形的单条连续入出折线。凹多边形、多个互不相连的入出链或相交的多次切割
//!   需要更完整的多边形分区；遇到这些输入返回明确的 `InvalidParam`，不生成错误绕序的面。
//! - 新顶点、新边和新面分别按最终扁平网格的顶点顺序、面环顺序与紧凑边号回填；被替换的原面号进入
//!   `removed_faces`，除原面槽位外新增的面进入 `created_faces`。网格 `revision` 仅在确实发生拓扑修改时加一。
//! - 顶点域、面角域和均匀域属性随切分插值或复制；UV、法线、颜色、权重等不会留下长度不匹配的悬空数据。

use std::collections::{HashMap, HashSet};

use crate::error::{MeshError, Result};
use crate::vec3::{cross, dot, length, lerp, polygon_area, sub};
use crate::mesh::{
    Interpolation, Mesh, Primvar, PrimvarData, PrimvarValues,
};
use crate::select::Selection;
use crate::tool::{MeshTool, ToolPreview, ToolResult};

/// 切刀工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Knife;

/// 吸附目标。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KnifeSnap {
    /// 不主动吸附；仅合并数值误差内的重合端点。
    #[default]
    None,
    /// 吸附到最近的面边端点。
    Vertex,
    /// 投影到当前面边。
    Edge,
    /// 吸附到当前面边中点。
    Midpoint,
}

/// 切刀参数。
///
/// 路径点使用网格局部坐标；`Vec` 使该类型不再是 `Copy`。
#[derive(Clone, Debug, PartialEq)]
pub struct KnifeParams {
    /// 吸附方式。
    pub snap: KnifeSnap,
    /// 每个输入折线段的等分数；必须大于 `0`。
    pub segments: u32,
    /// `false` 只切选中面；`true` 同时切路径实际穿过的其它面。
    pub cut_through: bool,
    /// 按顺序连接的切线折线路径点（网格坐标，单位米）。
    pub cut_path: Vec<[f64; 3]>,
}

impl Default for KnifeParams {
    fn default() -> Self {
        Self {
            snap: KnifeSnap::None,
            segments: 1,
            cut_through: false,
            cut_path: Vec::new(),
        }
    }
}

/// 切刀预览结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnifePreview {
    /// 确认执行时将产生的拓扑变化和修订号。
    pub result: ToolResult,
}

impl ToolPreview for KnifePreview {
    fn is_empty(&self) -> bool {
        self.result.is_empty()
    }
}

/// 一个面角及其属性插值权重。
#[derive(Clone, Debug)]
struct Corner {
    /// 最终顶点编号。
    vertex: u32,
    /// 顶点域属性使用的原顶点编号与权重。
    vertex_weights: Vec<(usize, f64)>,
    /// 面角域属性使用的原面角序号与权重。
    corner_weights: Vec<(usize, f64)>,
}

/// 切分过程中的多边形环。
#[derive(Clone, Debug)]
struct Polygon {
    /// 按原绕序排列的面角。
    corners: Vec<Corner>,
}

impl Polygon {
    fn vertex_position(&self, vertex: u32) -> Option<usize> {
        self.corners.iter().position(|corner| corner.vertex == vertex)
    }

    fn contains_both(&self, first: u32, last: u32) -> bool {
        self.vertex_position(first).is_some() && self.vertex_position(last).is_some()
    }
}

/// 一个输出面及其来源原面。
#[derive(Clone, Debug)]
struct OutputFace {
    /// 切分后的面环。
    corners: Vec<Corner>,
    /// 来源原面编号。
    original_face: u32,
}

/// 路径与目标面的交点种子。
#[derive(Clone, Debug)]
enum EventSeed {
    /// 落在某条原面边上；`t` 是该边从起点到终点的插值参数。
    Edge { slot: usize, t: f64 },
    /// 位于面内部的折线拐点；同时保存顶点域和面角域权重。
    Interior {
        vertex_weights: Vec<(usize, f64)>,
        corner_weights: Vec<(usize, f64)>,
    },
}

/// 折线路径上的一个事件。
#[derive(Clone, Debug)]
struct PathEvent {
    /// 全局路径参数：第 `segment` 段的 `segment + t`。
    param: f64,
    /// 事件坐标。
    point: [f64; 3],
    /// 交点类型和插值数据。
    seed: EventSeed,
}

/// 新顶点和顶点域属性的构建器。
struct VertexBuilder {
    points: Vec<[f64; 3]>,
    exact: HashMap<(u64, u64, u64), u32>,
    edge_points: HashMap<(u32, u32), Vec<(f64, u32)>>,
    sources: Vec<Option<Vec<(usize, f64)>>>,
}

impl VertexBuilder {
    fn new(mesh: &Mesh) -> Self {
        let mut exact = HashMap::with_capacity(mesh.points.len());
        for (id, point) in mesh.points.iter().enumerate() {
            exact.insert(Self::key(*point), id as u32);
        }
        let sources = vec![None; mesh.points.len()];
        Self {
            points: mesh.points.clone(),
            exact,
            edge_points: HashMap::new(),
            sources,
        }
    }

    fn key(point: [f64; 3]) -> (u64, u64, u64) {
        (
            point[0].to_bits(),
            point[1].to_bits(),
            point[2].to_bits(),
        )
    }

    fn add_point(
        &mut self,
        point: [f64; 3],
        vertex_weights: Vec<(usize, f64)>,
    ) -> u32 {
        if let Some(id) = self.exact.get(&Self::key(point)) {
            return *id;
        }
        let id = self.points.len() as u32;
        self.points.push(point);
        self.exact.insert(Self::key(point), id);
        self.sources.push(Some(vertex_weights));
        id
    }

    fn edge_point(
        &mut self,
        a: u32,
        b: u32,
        t: f64,
        snap: KnifeSnap,
    ) -> (u32, Vec<(usize, f64)>) {
        let a_point = self.points[a as usize];
        let b_point = self.points[b as usize];
        let edge_length = length(sub(b_point, a_point));
        let snap_distance = 1e-6 * edge_length.max(1e-6);
        let mut t = t;

        match snap {
            KnifeSnap::Vertex => {
                let at_a = t * edge_length;
                let at_b = (1.0 - t) * edge_length;
                if at_a <= snap_distance || at_b <= snap_distance {
                    t = if at_a <= at_b { 0.0 } else { 1.0 };
                }
            }
            KnifeSnap::Midpoint => {
                if (t - 0.5).abs() * edge_length <= snap_distance {
                    t = 0.5;
                }
            }
            KnifeSnap::Edge | KnifeSnap::None => {}
        }

        let endpoint_eps = if snap == KnifeSnap::None {
            1e-10
        } else {
            (snap_distance / edge_length.max(1e-12)).max(1e-12)
        };
        if t <= endpoint_eps {
            t = 0.0;
        } else if t >= 1.0 - endpoint_eps {
            t = 1.0;
        }

        let key = if a <= b { (a, b) } else { (b, a) };
        let canonical_t = if a <= b { t } else { 1.0 - t };
        if let Some(cached) = self.edge_points.get(&key) {
            if let Some((_, id)) = cached
                .iter()
                .find(|(cached_t, _)| (*cached_t - canonical_t).abs() <= 1e-9)
            {
                return (*id, edge_weights(a, b, t));
            }
        }

        let point = lerp(a_point, b_point, t);
        let weights = edge_weights(a, b, t);
        let id = self.add_point(point, weights.clone());
        self.edge_points
            .entry(key)
            .or_default()
            .push((canonical_t, id));
        (id, weights)
    }
}

fn edge_weights(a: u32, b: u32, t: f64) -> Vec<(usize, f64)> {
    vec![(a as usize, 1.0 - t), (b as usize, t)]
}

/// 判断点是否在凸多边形内（含边界）。
fn point_in_convex(
    point: [f64; 3],
    points: &[[f64; 3]],
    normal: [f64; 3],
) -> bool {
    let count = points.len();
    for slot in 0..count {
        let a = points[slot];
        let b = points[(slot + 1) % count];
        let edge = sub(b, a);
        let to_point = sub(point, a);
        let tolerance = 1e-9 * length(edge) * length(to_point).max(1e-12);
        if dot(cross(edge, to_point), normal) < -tolerance {
            return false;
        }
    }
    true
}

/// 检查多边形是否为可直接按边界弧切分的凸多边形。
fn is_convex(points: &[[f64; 3]], normal: [f64; 3]) -> bool {
    let count = points.len();
    for slot in 0..count {
        let a = points[slot];
        let b = points[(slot + 1) % count];
        let next = points[(slot + 2) % count];
        let edge = sub(b, a);
        let next_edge = sub(next, b);
        let tolerance = 1e-9 * length(edge) * length(next_edge).max(1e-12);
        if dot(cross(edge, next_edge), normal) < -tolerance {
            return false;
        }
    }
    true
}

/// 求点到一条边的投影参数；超出数值容差时返回 `None`。
fn projection_on_edge(
    point: [f64; 3],
    a: [f64; 3],
    b: [f64; 3],
    snap: KnifeSnap,
) -> Option<f64> {
    let edge = sub(b, a);
    let edge_length_sq = dot(edge, edge);
    if edge_length_sq <= f64::EPSILON {
        return None;
    }
    let edge_length = edge_length_sq.sqrt();
    let raw_t = dot(sub(point, a), edge) / edge_length_sq;
    let t = raw_t.clamp(0.0, 1.0);
    let closest = lerp(a, b, t);
    let distance = length(sub(point, closest));
    let tolerance = if snap == KnifeSnap::None {
        1e-9 * edge_length.max(1e-6)
    } else {
        1e-6 * edge_length.max(1e-6)
    };
    (distance <= tolerance).then_some(t)
}

/// 三维线段相交；返回路径参数、面边参数和交点。
fn segment_intersection(
    path_a: [f64; 3],
    path_b: [f64; 3],
    edge_a: [f64; 3],
    edge_b: [f64; 3],
) -> Option<(f64, f64, [f64; 3])> {
    let direction = sub(path_b, path_a);
    let edge = sub(edge_b, edge_a);
    let cross_direction_edge = cross(direction, edge);
    let denominator = dot(cross_direction_edge, cross_direction_edge);
    let expected_scale = (length(direction) * length(edge)).powi(2);
    if denominator <= 1e-20 * expected_scale.max(f64::MIN_POSITIVE) {
        return None;
    }

    let offset = sub(edge_a, path_a);
    let t = dot(cross(offset, edge), cross_direction_edge) / denominator;
    let u = dot(cross(offset, direction), cross_direction_edge) / denominator;
    let tolerance = 1e-9;
    if !(-tolerance..=1.0 + tolerance).contains(&t)
        || !(-tolerance..=1.0 + tolerance).contains(&u)
    {
        return None;
    }

    let t = t.clamp(0.0, 1.0);
    let u = u.clamp(0.0, 1.0);
    Some((t, u, lerp(path_a, path_b, t)))
}

/// 求面内点相对凸多边形扇形三角化的重心权重。
fn barycentric_weights(
    point: [f64; 3],
    points: &[[f64; 3]],
) -> Option<Vec<(usize, f64)>> {
    let anchor = points[0];
    for slot in 1..points.len() - 1 {
        let v0 = sub(points[slot], anchor);
        let v1 = sub(points[slot + 1], anchor);
        let v2 = sub(point, anchor);

        let d00 = dot(v0, v0);
        let d01 = dot(v0, v1);
        let d11 = dot(v1, v1);
        let d20 = dot(v2, v0);
        let d21 = dot(v2, v1);
        let denominator = d00 * d11 - d01 * d01;
        if denominator.abs() <= 1e-20 {
            continue;
        }

        let mut v = (d11 * d20 - d01 * d21) / denominator;
        let mut w = (d00 * d21 - d01 * d20) / denominator;
        let mut u = 1.0 - v - w;
        let tolerance = 1e-9;
        if u < -tolerance || v < -tolerance || w < -tolerance {
            continue;
        }

        if u < 0.0 {
            u = 0.0;
        }
        if v < 0.0 {
            v = 0.0;
        }
        if w < 0.0 {
            w = 0.0;
        }
        let sum = u + v + w;
        if sum <= 0.0 {
            continue;
        }
        u /= sum;
        v /= sum;
        w /= sum;
        return Some(vec![(0, u), (slot, v), (slot + 1, w)]);
    }
    None
}

/// 把折线路径等分成统一密度的小线段。
fn subdivide_path(path: &[[f64; 3]], segments: u32) -> Vec<[f64; 3]> {
    let divisions = segments as usize;
    let mut result = Vec::with_capacity((path.len() - 1) * divisions + 1);
    for interval in 0..path.len() - 1 {
        let a = path[interval];
        let b = path[interval + 1];
        for step in 0..divisions {
            if interval > 0 && step == 0 {
                continue;
            }
            let t = step as f64 / divisions as f64;
            result.push(lerp(a, b, t));
        }
        result.push(b);
    }
    result
}

/// 收集一个面上的路径交点和折线拐点。
fn find_events(
    points: &[[f64; 3]],
    normal: [f64; 3],
    path: &[[f64; 3]],
    snap: KnifeSnap,
) -> Result<Vec<Vec<PathEvent>>> {
    let mut inside_segment = Vec::with_capacity(path.len() - 1);
    for segment in 0..path.len() - 1 {
        let midpoint = lerp(path[segment], path[segment + 1], 0.5);
        inside_segment.push(point_in_convex(midpoint, points, normal));
    }

    let mut events = Vec::new();
    for segment in 0..path.len() - 1 {
        for edge_slot in 0..points.len() {
            let edge_a = points[edge_slot];
            let edge_b = points[(edge_slot + 1) % points.len()];
            if let Some((path_t, edge_t, intersection)) = segment_intersection(
                path[segment],
                path[segment + 1],
                edge_a,
                edge_b,
            ) {
                events.push(PathEvent {
                    param: segment as f64 + path_t,
                    point: intersection,
                    seed: EventSeed::Edge {
                        slot: edge_slot,
                        t: edge_t,
                    },
                });
            }
        }
    }

    for (index, point) in path.iter().enumerate() {
        if !point_in_convex(*point, points, normal) {
            continue;
        }

        let mut boundary = None;
        for edge_slot in 0..points.len() {
            let edge_a = points[edge_slot];
            let edge_b = points[(edge_slot + 1) % points.len()];
            if let Some(t) = projection_on_edge(*point, edge_a, edge_b, snap) {
                boundary = Some((edge_slot, t));
                break;
            }
        }

        let seed = if let Some((slot, t)) = boundary {
            EventSeed::Edge { slot, t }
        } else {
            let barycentric = barycentric_weights(*point, points).ok_or_else(|| {
                MeshError::InvalidParam(
                    "knife：折点位于目标面内但无法计算面内插值权重（可能是非凸面或退化面）",
                )
            })?;
            EventSeed::Interior {
                vertex_weights: barycentric
                    .iter()
                    .map(|(slot, weight)| (*slot, *weight))
                    .collect(),
                corner_weights: barycentric,
            }
        };

        events.push(PathEvent {
            param: index as f64,
            point: *point,
            seed,
        });
    }

    events.sort_by(|a, b| {
        a.param
            .partial_cmp(&b.param)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut deduped: Vec<PathEvent> = Vec::new();
    let face_scale = points
        .iter()
        .enumerate()
        .map(|(i, point)| length(sub(*point, points[(i + 1) % points.len()])))
        .fold(1.0_f64, f64::max);
    for event in events {
        let merge = deduped.last_mut().and_then(|last| {
            let same_param = (last.param - event.param).abs() <= 1e-8;
            let same_point = length(sub(last.point, event.point))
                <= 1e-7 * face_scale.max(1e-6);
            (same_param && same_point).then_some(last)
        });
        if let Some(last) = merge {
            if matches!(last.seed, EventSeed::Interior { .. })
                && matches!(event.seed, EventSeed::Edge { .. })
            {
                *last = event;
            }
        } else {
            deduped.push(event);
        }
    }

    let mut groups: Vec<Vec<PathEvent>> = Vec::new();
    for event in deduped {
        let connected = match groups.last().and_then(|group| group.last()) {
            Some(previous) => {
                let start = previous.param.floor() as usize;
                let end = event.param.ceil() as usize;
                (start..end).all(|segment| {
                    inside_segment
                        .get(segment)
                        .copied()
                        .unwrap_or(false)
                })
            }
            None => true,
        };

        if connected {
            groups.last_mut().unwrap().push(event);
        } else {
            groups.push(vec![event]);
        }
    }

    let mut valid_groups = Vec::new();
    for group in groups {
        if group.len() < 2 {
            return Err(MeshError::InvalidParam(
                "knife：切线必须从目标面的一条边进入并从另一条边离开；终止在面内、只擦过顶点或与边重合的路径不能形成有效切面",
            ));
        }
        valid_groups.push(group);
    }
    Ok(valid_groups)
}

/// 把一个面的一组连续交点转成带属性权重的切刀顶点链。
fn build_chain(
    points: &[[f64; 3]],
    vertices: &[u32],
    events: &[PathEvent],
    snap: KnifeSnap,
    builder: &mut VertexBuilder,
) -> Result<Vec<Corner>> {
    let mut chain = Vec::with_capacity(events.len());
    for event in events {
        let corner = match &event.seed {
            EventSeed::Edge { slot, t } => {
                let b_slot = (slot + 1) % points.len();
                let a_id = vertices[*slot];
                let b_id = vertices[b_slot];
                let (vertex, vertex_weights) =
                    builder.edge_point(a_id, b_id, *t, snap);
                Corner {
                    vertex,
                    vertex_weights,
                    corner_weights: vec![(*slot, 1.0 - t), (b_slot, *t)],
                }
            }
            EventSeed::Interior {
                vertex_weights,
                corner_weights,
            } => {
                let source_weights = vertex_weights
                    .iter()
                    .map(|(vertex, weight)| (*vertex, *weight))
                    .collect();
                let vertex = builder.add_point(event.point, source_weights);
                Corner {
                    vertex,
                    vertex_weights: vertex_weights
                        .iter()
                        .map(|(vertex, weight)| (*vertex, *weight))
                        .collect(),
                    corner_weights: corner_weights.clone(),
                }
            }
        };
        chain.push(corner);
    }

    if chain.first().map(|corner| corner.vertex)
        == chain.last().map(|corner| corner.vertex)
    {
        return Err(MeshError::InvalidParam(
            "knife：切线起止点重合，不能形成有效分割",
        ));
    }
    Ok(chain)
}

/// 沿一条折线链切开当前多边形，返回两个保持原绕序的环。
fn split_polygon(
    polygon: &Polygon,
    chain: &[Corner],
    start: usize,
    end: usize,
) -> Result<Option<(Polygon, Polygon)>> {
    let count = polygon.corners.len();
    if chain.len() == 2
        && ((start + 1) % count == end || (end + 1) % count == start)
    {
        // 没有内部拐点且两端原本相邻：切线就是已有边，不产生新面。
        return Ok(None);
    }

    let mut first = polygon.corners[start..=end].to_vec();
    first.extend(chain[1..chain.len() - 1].iter().rev().cloned());

    let mut second = polygon.corners[end..].to_vec();
    second.extend(polygon.corners[..=start].iter().cloned());
    second.extend(chain[1..chain.len() - 1].iter().cloned());

    validate_ring(&first)?;
    validate_ring(&second)?;
    Ok(Some((Polygon { corners: first }, Polygon { corners: second })))
}

fn validate_ring(corners: &[Corner]) -> Result<()> {
    if corners.len() < 3 {
        return Err(MeshError::InvalidParam(
            "knife：切分后出现少于三个顶点的退化面",
        ));
    }
    let mut seen = HashSet::new();
    for corner in corners {
        if !seen.insert(corner.vertex) {
            return Err(MeshError::InvalidParam(
                "knife：切分后出现重复顶点，切线可能与原边重合或穿过同一个顶点",
            ));
        }
    }
    Ok(())
}

/// 处理一个原面；没有有效切分返回 `None`。
fn process_face(
    mesh: &Mesh,
    face_id: u32,
    normal: [f64; 3],
    path: &[[f64; 3]],
    snap: KnifeSnap,
    builder: &mut VertexBuilder,
) -> Result<Option<Vec<Polygon>>> {
    let vertices = mesh.face(face_id)?.to_vec();
    let points: Vec<[f64; 3]> = vertices
        .iter()
        .map(|id| mesh.point(*id).map_err(MeshError::from))
        .collect::<crate::error::MeshResult<_>>()?;

    if polygon_area(&points) <= 1e-12 {
        return Err(MeshError::DegenerateFace { face: face_id });
    }
    if !is_convex(&points, normal) {
        return Err(MeshError::InvalidParam(
            "knife：目标面是凹多边形或含异常回绕，当前版本只支持可按边界弧切分的凸面",
        ));
    }

    let groups = find_events(&points, normal, path, snap)?;
    if groups.is_empty() {
        return Ok(None);
    }

    let mut polygons = vec![Polygon {
        corners: vertices
            .iter()
            .enumerate()
            .map(|(slot, vertex)| Corner {
                vertex: *vertex,
                vertex_weights: vec![(*vertex as usize, 1.0)],
                corner_weights: vec![(slot, 1.0)],
            })
            .collect(),
    }];
    let mut split_count = 0;

    for events in groups {
        let chain = build_chain(&points, &vertices, &events, snap, builder)?;
        let first_vertex = chain.first().expect("非空切线链").vertex;
        let last_vertex = chain.last().expect("非空切线链").vertex;

        let polygon_index = polygons
            .iter()
            .position(|polygon| polygon.contains_both(first_vertex, last_vertex))
            .ok_or_else(|| {
                MeshError::InvalidParam(
                    "knife：切线端点不在同一个当前切片内，可能发生了相交切割",
                )
            })?;
        let start = polygons[polygon_index]
            .vertex_position(first_vertex)
            .expect("已确认起点存在");
        let end = polygons[polygon_index]
            .vertex_position(last_vertex)
            .expect("已确认终点存在");

        let Some((first, second)) =
            split_polygon(&polygons[polygon_index], &chain, start, end)?
        else {
            continue;
        };
        polygons[polygon_index] = first;
        polygons.insert(polygon_index + 1, second);
        split_count += 1;
    }

    Ok((split_count > 0).then_some(polygons))
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn original_edge_set(mesh: &Mesh) -> HashSet<(u32, u32)> {
    let mut edges = HashSet::new();
    for face in 0..mesh.face_count() as u32 {
        if let Ok(vertices) = mesh.face(face) {
            for slot in 0..vertices.len() {
                edges.insert(edge_key(
                    vertices[slot],
                    vertices[(slot + 1) % vertices.len()],
                ));
            }
        }
    }
    edges
}

fn final_edge_ids(faces: &[OutputFace]) -> HashMap<(u32, u32), u32> {
    let mut ids = HashMap::new();
    let mut next_id = 0;
    for face in faces {
        let vertices = &face.corners;
        for slot in 0..vertices.len() {
            let key = edge_key(
                vertices[slot].vertex,
                vertices[(slot + 1) % vertices.len()].vertex,
            );
            ids.entry(key).or_insert_with(|| {
                let id = next_id;
                next_id += 1;
                id
            });
        }
    }
    ids
}

/// 数值插值能力：顶点域按顶点编号，面角域按面角编号。
trait InterpolateValue: Copy {
    fn interpolate(values: &[Self], weights: &[(usize, f64)]) -> Self;
}

impl<const N: usize> InterpolateValue for [f64; N] {
    fn interpolate(values: &[Self], weights: &[(usize, f64)]) -> Self {
        let mut result = [0.0; N];
        for (index, weight) in weights {
            let value = values[*index];
            for axis in 0..N {
                result[axis] += value[axis] * weight;
            }
        }
        result
    }
}

impl InterpolateValue for [f32; 4] {
    fn interpolate(values: &[Self], weights: &[(usize, f64)]) -> Self {
        let mut result = [0.0_f32; 4];
        for (index, weight) in weights {
            let value = values[*index];
            for axis in 0..4 {
                result[axis] += value[axis] * (*weight as f32);
            }
        }
        result
    }
}

impl InterpolateValue for f64 {
    fn interpolate(values: &[Self], weights: &[(usize, f64)]) -> Self {
        weights
            .iter()
            .map(|(index, weight)| values[*index] * weight)
            .sum()
    }
}

impl InterpolateValue for i64 {
    fn interpolate(values: &[Self], weights: &[(usize, f64)]) -> Self {
        let value: f64 = weights
            .iter()
            .map(|(index, weight)| values[*index] as f64 * weight)
            .sum();
        value.round() as i64
    }
}

impl InterpolateValue for geom23_contracts::base::Color4 {
    fn interpolate(values: &[Self], weights: &[(usize, f64)]) -> Self {
        let mut result = Self::default();
        for (index, weight) in weights {
            let value = values[*index];
            let weight = *weight as f32;
            result.r += value.r * weight;
            result.g += value.g * weight;
            result.b += value.b * weight;
            result.a += value.a * weight;
        }
        result
    }
}

/// 按属性插值口径生成输出值。
fn map_domain<T: InterpolateValue>(
    values: &[T],
    interpolation: Interpolation,
    outputs: &[OutputFace],
    original_starts: &[usize],
    point_sources: &[Option<Vec<(usize, f64)>>],
) -> Result<Vec<T>> {
    match interpolation {
        Interpolation::Constant => {
            let value = values.first().copied().ok_or_else(|| {
                MeshError::CountMismatch {
                    context: "knife：constant 属性至少需要一个值",
                    expected: 1,
                    got: 0,
                }
            })?;
            Ok(vec![value])
        }
        Interpolation::Uniform => outputs
            .iter()
            .map(|face| {
                values
                    .get(face.original_face as usize)
                    .copied()
                    .ok_or_else(|| MeshError::CountMismatch {
                        context: "knife：uniform 属性长度与原面数不一致",
                        expected: outputs.len(),
                        got: values.len(),
                    })
            })
            .collect(),
        Interpolation::Vertex => point_sources
            .iter()
            .enumerate()
            .map(|(vertex, source)| match source {
                None => values.get(vertex).copied().ok_or_else(|| {
                    MeshError::CountMismatch {
                        context: "knife：vertex 属性长度与顶点数不一致",
                        expected: point_sources.len(),
                        got: values.len(),
                    }
                }),
                Some(weights) => Ok(T::interpolate(values, weights)),
            })
            .collect(),
        Interpolation::FaceVarying => {
            let mut result = Vec::new();
            for face in outputs {
                let start = original_starts[face.original_face as usize];
                for corner in &face.corners {
                    let weights: Vec<(usize, f64)> = corner
                        .corner_weights
                        .iter()
                        .map(|(slot, weight)| (start + slot, *weight))
                        .collect();
                    result.push(T::interpolate(values, &weights));
                }
            }
            Ok(result)
        }
        Interpolation::FaceVaryingLinear => Err(MeshError::InvalidParam(
            "knife：faceVaryingLinear 属性依赖细分基网格，当前切刀不支持该插值口径",
        )),
    }
}

fn map_typed_primvar<T: InterpolateValue>(
    original: &Primvar<T>,
    outputs: &[OutputFace],
    original_starts: &[usize],
    point_sources: &[Option<Vec<(usize, f64)>>],
) -> Result<Primvar<T>> {
    Ok(Primvar {
        name: original.name.clone(),
        values: map_domain(
            &original.values,
            original.interpolation,
            outputs,
            original_starts,
            point_sources,
        )?,
        interpolation: original.interpolation,
    })
}

fn map_primvar_data(
    original: &PrimvarData,
    outputs: &[OutputFace],
    original_starts: &[usize],
    point_sources: &[Option<Vec<(usize, f64)>>],
) -> Result<PrimvarData> {
    let values = match &original.values {
        PrimvarValues::Float(values) => PrimvarValues::Float(map_domain(
            values,
            original.interpolation,
            outputs,
            original_starts,
            point_sources,
        )?),
        PrimvarValues::Float2(values) => PrimvarValues::Float2(map_domain(
            values,
            original.interpolation,
            outputs,
            original_starts,
            point_sources,
        )?),
        PrimvarValues::Float3(values) => PrimvarValues::Float3(map_domain(
            values,
            original.interpolation,
            outputs,
            original_starts,
            point_sources,
        )?),
        PrimvarValues::Color(values) => PrimvarValues::Color(map_domain(
            values,
            original.interpolation,
            outputs,
            original_starts,
            point_sources,
        )?),
        PrimvarValues::Int(values) => PrimvarValues::Int(map_domain(
            values,
            original.interpolation,
            outputs,
            original_starts,
            point_sources,
        )?),
    };

    Ok(PrimvarData {
        name: original.name.clone(),
        interpolation: original.interpolation,
        values,
    })
}

/// 执行一次完整切分规划；失败时不修改输入网格。
fn plan(
    mesh: &Mesh,
    selection: &Selection,
    params: &KnifeParams,
) -> Result<(Mesh, ToolResult)> {
    crate::validate::validate(mesh)?;

    if params.segments == 0 {
        return Err(MeshError::InvalidParam(
            "knife：segments 必须大于 0；不需要加密时使用 1",
        ));
    }
    if params.cut_path.len() < 2 {
        return Err(MeshError::InvalidParam(
            "knife：切线路径至少需要两个点",
        ));
    }
    for point in &params.cut_path {
        if !point.iter().all(|component| component.is_finite()) {
            return Err(MeshError::InvalidParam(
                "knife：切线路径包含 NaN 或无穷坐标",
            ));
        }
    }
    for pair in params.cut_path.windows(2) {
        if length(sub(pair[1], pair[0])) <= 1e-12 {
            return Err(MeshError::InvalidParam(
                "knife：切线路径存在重合的相邻点，无法确定切线方向",
            ));
        }
    }

    if selection.faces.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let face_count = mesh.face_count();
    for face_id in selection.faces.iter() {
        if *face_id as usize >= face_count {
            return Err(MeshError::IndexOutOfBounds {
                context: "knife：selection.faces",
                index: *face_id as usize,
                len: face_count,
            });
        }
    }

    let path = subdivide_path(&params.cut_path, params.segments);
    let face_normals = crate::normal::face_normals(mesh)?;
    let original_edges = original_edge_set(mesh);
    let mut builder = VertexBuilder::new(mesh);
    let mut outputs = Vec::with_capacity(face_count);
    let mut removed_faces = Vec::new();
    let mut created_faces = Vec::new();
    let mut cut_face_count = 0;

    let selected_faces: HashSet<u32> = selection.faces.iter().copied().collect();

    for face_id in 0..face_count as u32 {
        let is_selected = selected_faces.contains(&face_id);
        if !params.cut_through && !is_selected {
            outputs.push(unchanged_face(mesh, face_id)?);
            continue;
        }

        match process_face(
            mesh,
            face_id,
            face_normals[face_id as usize],
            &path,
            params.snap,
            &mut builder,
        )? {
            None => outputs.push(unchanged_face(mesh, face_id)?),
            Some(polygons) => {
                cut_face_count += 1;
                removed_faces.push(face_id);
                let first_output = outputs.len() as u32;
                for polygon in polygons {
                    outputs.push(OutputFace {
                        corners: polygon.corners,
                        original_face: face_id,
                    });
                }
                for new_face in first_output + 1..outputs.len() as u32 {
                    created_faces.push(new_face);
                }
            }
        }
    }

    if cut_face_count == 0 {
        return Err(MeshError::InvalidParam(
            "knife：切线没有穿过任何可切分的目标面；请检查路径是否位于选中面的边界之间",
        ));
    }

    let created_vertices: Vec<u32> =
        (mesh.points.len() as u32..builder.points.len() as u32).collect();
    let final_edges = final_edge_ids(&outputs);
    let mut created_edges: Vec<u32> = final_edges
        .iter()
        .filter_map(|(key, edge_id)| {
            (!original_edges.contains(key)).then_some(*edge_id)
        })
        .collect();
    created_edges.sort_unstable();
    removed_faces.sort_unstable();
    removed_faces.dedup();
    created_faces.sort_unstable();

    let mut face_vertex_counts = Vec::with_capacity(outputs.len());
    let mut face_vertex_indices = Vec::new();
    for face in &outputs {
        face_vertex_counts.push(face.corners.len() as u32);
        face_vertex_indices.extend(face.corners.iter().map(|corner| corner.vertex));
    }

    let mut original_starts = Vec::with_capacity(face_count);
    let mut offset = 0_usize;
    for count in &mesh.face_vertex_counts {
        original_starts.push(offset);
        offset += *count as usize;
    }

    let point_sources = builder.sources;
    let normals = if mesh.normals.is_some() {
        Some(map_typed_primvar(
            mesh.normals.as_ref().expect("已确认法线存在"),
            &outputs,
            &original_starts,
            &point_sources,
        )?)
    } else {
        None
    };

    let uvs = if mesh.uvs.is_some() {
        Some(map_typed_primvar(
            mesh.uvs.as_ref().expect("已确认 UV 存在"),
            &outputs,
            &original_starts,
            &point_sources,
        )?)
    } else {
        None
    };

    let tangents = if let Some(tangents) = &mesh.tangents {
        if tangents.len() != mesh.points.len() {
            return Err(MeshError::CountMismatch {
                context: "knife：tangents 长度与顶点数不一致",
                expected: mesh.points.len(),
                got: tangents.len(),
            });
        }
        Some(map_domain(
            tangents,
            Interpolation::Vertex,
            &outputs,
            &original_starts,
            &point_sources,
        )?)
    } else {
        None
    };

    let mut primvars = Vec::with_capacity(mesh.primvars.len());
    for primvar in &mesh.primvars {
        primvars.push(map_primvar_data(
            primvar,
            &outputs,
            &original_starts,
            &point_sources,
        )?);
    }

    let mut new_mesh = Mesh {
        points: builder.points,
        face_vertex_counts,
        face_vertex_indices,
        orientation: mesh.orientation,
        normals,
        uvs,
        tangents,
        primvars,
        subdiv: mesh.subdiv.clone(),
        revision: mesh.revision,
    };
    crate::validate::validate(&new_mesh)?;
    let revision = new_mesh.touch();

    let result = ToolResult {
        created_vertices,
        created_edges,
        created_faces,
        removed_faces,
        revision,
        ..ToolResult::default()
    };
    Ok((new_mesh, result))
}

fn unchanged_face(mesh: &Mesh, face_id: u32) -> Result<OutputFace> {
    let vertices = mesh.face(face_id)?.to_vec();
    Ok(OutputFace {
        corners: vertices
            .iter()
            .enumerate()
            .map(|(slot, vertex)| Corner {
                vertex: *vertex,
                vertex_weights: vec![(*vertex as usize, 1.0)],
                corner_weights: vec![(slot, 1.0)],
            })
            .collect(),
        original_face: face_id,
    })
}

impl MeshTool for Knife {
    type Params = KnifeParams;
    type Preview = KnifePreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        let (_, result) = plan(mesh, selection, params)?;
        Ok(KnifePreview { result })
    }

    fn apply(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<ToolResult> {
        let (new_mesh, result) = plan(mesh, selection, params)?;
        if result.is_empty() {
            return Ok(result);
        }
        *mesh = new_mesh;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::surface_area;
    use crate::select::{SelectMode, SelectOp};

    fn quad() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 3, 2, 1],
            ..Mesh::new()
        }
    }

    fn triangle() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 2, 1],
            ..Mesh::new()
        }
    }

    fn selection(face: u32) -> Selection {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, SelectOp::Set, &[face]);
        selection
    }

    fn params(path: Vec<[f64; 3]>) -> KnifeParams {
        KnifeParams {
            cut_path: path,
            ..KnifeParams::default()
        }
    }

    fn midpoint_cut() -> Vec<[f64; 3]> {
        vec![[0.0, 0.0, 0.5], [1.0, 0.0, 0.5]]
    }

    #[test]
    fn default_params_have_one_segment_and_no_through_cut() {
        let params = KnifeParams::default();
        assert_eq!(params.snap, KnifeSnap::None);
        assert_eq!(params.segments, 1);
        assert!(!params.cut_through);
        assert!(params.cut_path.is_empty());
    }

    #[test]
    fn quad_midpoint_cut_adds_vertices_faces_and_preserves_area_and_winding() {
        let mut mesh = quad();
        let before_area = surface_area(&mesh).unwrap();
        let before_revision = mesh.revision;
        let result = Knife
            .apply(&mut mesh, &selection(0), &params(midpoint_cut()))
            .unwrap();

        assert_eq!(mesh.vertex_count(), 6);
        assert_eq!(mesh.face_count(), 2);
        assert_eq!(result.created_vertices, vec![4, 5]);
        assert_eq!(result.created_faces, vec![1]);
        assert_eq!(result.removed_faces, vec![0]);
        assert_eq!(result.created_edges.len(), 3);
        assert_eq!(mesh.revision, before_revision + 1);
        assert_eq!(result.revision, mesh.revision);
        assert!((surface_area(&mesh).unwrap() - before_area).abs() < 1e-9);
        crate::validate::validate(&mesh).unwrap();

        let normals = crate::normal::face_normals(&mesh).unwrap();
        assert_eq!(normals.len(), 2);
        for normal in normals {
            assert!((normal[1] - 1.0).abs() < 1e-9, "切面绕序应保持 +Y：{normal:?}");
        }
    }

    #[test]
    fn triangle_cut_from_edge_midpoint_to_opposite_vertex() {
        let mut mesh = triangle();
        let before_area = surface_area(&mesh).unwrap();
        let path = vec![[0.0, 0.0, 0.5], [1.0, 0.0, 0.0]];
        let result = Knife
            .apply(&mut mesh, &selection(0), &params(path))
            .unwrap();

        assert_eq!(mesh.vertex_count(), 4);
        assert_eq!(mesh.face_count(), 2);
        assert_eq!(result.created_vertices, vec![3]);
        assert_eq!(result.created_faces, vec![1]);
        assert!((surface_area(&mesh).unwrap() - before_area).abs() < 1e-9);
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn vertex_snap_reuses_nearby_endpoint() {
        let mut mesh = quad();
        let path = vec![[0.0, 0.0, 1e-7], [1.0, 0.0, 0.5]];
        let mut knife_params = params(path);
        knife_params.snap = KnifeSnap::Vertex;
        let result = Knife
            .apply(&mut mesh, &selection(0), &knife_params)
            .unwrap();

        assert_eq!(mesh.vertex_count(), 5);
        assert_eq!(result.created_vertices, vec![4]);
        assert_eq!(mesh.points[0], [0.0, 0.0, 0.0]);
    }

    #[test]
    fn midpoint_snap_moves_nearby_intersection_to_exact_midpoint() {
        let mut mesh = quad();
        let path = vec![[0.0, 0.0, 0.5 + 1e-8], [1.0, 0.0, 0.5]];
        let mut knife_params = params(path);
        knife_params.snap = KnifeSnap::Midpoint;
        Knife
            .apply(&mut mesh, &selection(0), &knife_params)
            .unwrap();

        let left = mesh
            .points
            .iter()
            .find(|point| {
                point[0] == 0.0 && (point[2] - 0.5).abs() < 1e-12
            })
            .expect("应吸附到左边中点");
        assert_eq!(*left, [0.0, 0.0, 0.5]);
    }

    #[test]
    fn cut_through_only_selected_face_when_disabled() {
        let mut mesh = two_parallel_quads();
        let before_area = surface_area(&mesh).unwrap();
        let result = Knife
            .apply(
                &mut mesh,
                &selection(0),
                &params(cut_through_path()),
            )
            .unwrap();

        assert_eq!(mesh.face_count(), 3);
        assert_eq!(result.removed_faces, vec![0]);
        assert_eq!(result.created_faces, vec![1]);
        assert!((surface_area(&mesh).unwrap() - before_area).abs() < 1e-9);
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn cut_through_processes_opposite_face_when_enabled() {
        let mut mesh = two_parallel_quads();
        let before_area = surface_area(&mesh).unwrap();
        let mut knife_params = params(cut_through_path());
        knife_params.cut_through = true;
        let result = Knife
            .apply(&mut mesh, &selection(0), &knife_params)
            .unwrap();

        assert_eq!(mesh.face_count(), 4);
        assert_eq!(result.removed_faces, vec![0, 1]);
        assert_eq!(result.created_faces, vec![1, 3]);
        assert!((surface_area(&mesh).unwrap() - before_area).abs() < 1e-9);
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn multi_segment_polyline_creates_bend_vertices() {
        let mut mesh = quad();
        let path = vec![
            [0.0, 0.0, 0.5],
            [0.5, 0.0, 0.2],
            [1.0, 0.0, 0.5],
        ];
        let result = Knife
            .apply(&mut mesh, &selection(0), &params(path))
            .unwrap();

        assert_eq!(mesh.vertex_count(), 7);
        assert_eq!(mesh.face_count(), 2);
        assert_eq!(result.created_vertices.len(), 3);
        assert_eq!(result.created_edges.len(), 4);
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn segments_subdivide_each_input_interval() {
        let mut mesh = quad();
        let path = vec![
            [0.0, 0.0, 0.5],
            [0.5, 0.0, 0.2],
            [1.0, 0.0, 0.5],
        ];
        let mut knife_params = params(path);
        knife_params.segments = 2;
        let result = Knife
            .apply(&mut mesh, &selection(0), &knife_params)
            .unwrap();

        // 两个边界点 + 每条输入区间一个额外折点/等分点，共 5 个新顶点。
        assert_eq!(result.created_vertices.len(), 5);
        assert_eq!(mesh.face_count(), 2);
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn preview_does_not_mutate_mesh() {
        let mesh = quad();
        let before = mesh.clone();
        let preview = Knife
            .preview(&mesh, &selection(0), &params(midpoint_cut()))
            .unwrap();

        assert!(!preview.is_empty());
        assert_eq!(mesh.face_count(), 1);
        assert_eq!(mesh.vertex_count(), 4);
        assert_eq!(mesh.revision, before.revision);
    }

    #[test]
    fn invalid_inputs_return_typed_errors_and_keep_mesh_unchanged() {
        let mut mesh = quad();
        let valid_path = midpoint_cut();

        let one_point = params(vec![valid_path[0]]);
        assert!(matches!(
            Knife.apply(&mut mesh, &selection(0), &one_point),
            Err(MeshError::InvalidParam(_))
        ));

        let mut zero_segments = params(valid_path.clone());
        zero_segments.segments = 0;
        assert!(matches!(
            Knife.apply(&mut mesh, &selection(0), &zero_segments),
            Err(MeshError::InvalidParam(_))
        ));

        assert!(matches!(
            Knife.apply(&mut mesh, &Selection::new(), &params(valid_path.clone())),
            Err(MeshError::EmptySelection)
        ));

        assert!(matches!(
            Knife.apply(&mut mesh, &selection(9), &params(valid_path.clone())),
            Err(MeshError::IndexOutOfBounds { .. })
        ));

        let outside = params(vec![[0.0, 0.0, 2.0], [1.0, 0.0, 2.0]]);
        let revision_before = mesh.revision;
        assert!(matches!(
            Knife.apply(&mut mesh, &selection(0), &outside),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(mesh.face_count(), 1);
        assert_eq!(mesh.vertex_count(), 4);
        assert_eq!(mesh.revision, revision_before);

        let ends_inside = params(vec![[0.0, 0.0, 0.5], [0.2, 0.0, 0.5]]);
        assert!(matches!(
            Knife.apply(&mut mesh, &selection(0), &ends_inside),
            Err(MeshError::InvalidParam(_))
        ));

        let non_finite = params(vec![
            [f64::NAN, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ]);
        assert!(matches!(
            Knife.apply(&mut mesh, &selection(0), &non_finite),
            Err(MeshError::InvalidParam(_))
        ));
    }

    fn two_parallel_quads() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [0.0, 2.0, 0.0],
                [1.0, 2.0, 0.0],
                [1.0, 2.0, 1.0],
                [0.0, 2.0, 1.0],
            ],
            face_vertex_counts: vec![4, 4],
            face_vertex_indices: vec![0, 3, 2, 1, 4, 7, 6, 5],
            ..Mesh::new()
        }
    }

    fn cut_through_path() -> Vec<[f64; 3]> {
        // 前片切线、厚度方向连接边、后片反向切线；路径本身不延长到网格外。
        vec![
            [0.0, 0.0, 0.5],
            [1.0, 0.0, 0.5],
            [1.0, 2.0, 0.5],
            [0.0, 2.0, 0.5],
        ]
    }
}
