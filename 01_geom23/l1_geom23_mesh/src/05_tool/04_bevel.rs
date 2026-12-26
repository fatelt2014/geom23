// 代码风格鸿蒙化
// USD 未涉及：倒角产生的是网格编辑后的派生拓扑，USD 真值仍是 Prim 的面/顶点数据
//! 倒角（`网格.md` §7）：顶点倒角、边倒角；分段数、宽度方式、轮廓形状；角落无破面。
//!
//! # 实现口径（落到 V3 [`HalfedgeMesh`] 的扇区遍历 + 契约 `Mesh` 上）
//!
//! ## 顶点倒角（`target = Vertices`）
//! - 取 `selection.vertices`；对每个被选顶点 `v`，沿它的每条邻边 `(v,u)` 在距 `v` 处取一个切点：
//!   `Offset` 模式 t = min(width / |u−v|, 0.45)，`Percent` 模式 t = min(width, 0.45)（45% 上限防两侧切点撞车）；
//!   切点按 `(v,u)` 建——两端都被选时同一条边上会有两个不同切点（各自靠近自己的端点），几何正确；
//! - 每个含 `v` 的面角 `(F, v)`：`v` 被替换成「从入边切点到出边切点的点链」；
//!   `segments = 1` 时链就是两个切点；`segments > 1` 时链上是二次 Bézier 中间点
//!   `q_k = (1−t)²·P₀ + 2(1−t)t·C + t²·P₁`（`t = k/segments`），控制点 `C = v + (−2·profile)·(mid − v)`：
//!   `profile = 0` 时 `C = v`（弧线过原顶点 = 圆角）、`profile > 0` 外凸、`profile < 0` 内凹（压平）；
//! - 被选顶点处的洞（角盖）：按 `twin(prev(h))` 绕 `v` 的扇区顺序把各面角的点链反转拼接成边界环：
//!   环长 2（边界顶点只有一个面角）不补盖；`segments = 1` 补一个 n 边面；`segments > 1` 以原顶点 `v` 槽位为中心
//!   扇形三角化；
//! - 原顶点槽位：`segments = 1` 时不补盖时点链仍引用切点、原顶点 `v` 变成孤立点（保留在 `points` 里，不被引用）；
//!   `segments > 1` 时 `v` 槽位复用为角盖中心点。
//!
//! ## 边倒角（`target = Edges`）
//! - 取 `selection.edges`；`segments` 是倒角截面的段数：`segments = 1` 为单段直切，
//!   `segments > 1` 时每条被选边在两个端点各生成 `segments - 1` 个截面中间点，
//!   相邻截面点之间是一片沿原边方向贯通的四边条带（共 `segments` 片）；
//! - `profile` 只在 `segments > 1` 时改变截面形状，边倒角取值范围固定为 `[0, 1]`：
//!   `0` 是连接两侧角点的直弦（中间点共线），`0.5` 是二次 Bézier 对圆弧的近似
//!   （控制点 `C = 2·mid − v`），`1` 外凸最大；统一公式
//!   `C = mid + 2·profile·(mid − v)`、`q_k = (1−t)²·P₀ + 2(1−t)t·C + t²·P₁`
//!   （`t = k/segments`）。越界按 `InvalidParam` 拒绝；`segments = 1` 时没有中间点，
//!   `profile` 不影响几何，但仍做范围校验；
//! - 每条被选边必须是恰有两个相邻面的内部边，且两端点都是内部顶点（不落在边界上），否则 `InvalidParam`；
//! - 逐端点把每个面角拆成一个「角点」（绕 `v` 按出边扇区顺序 `h_{k+1} = twin(prev(h_k))`，面 `F_k` 夹在出边 `h_k`
//!   与入边 `h_{k+1}` 之间；偏移线 = 面内垂直边、距边有效宽度 `w_v` 的直线，内法向 `cross(面法线, 沿面边方向)`）：
//!   - 该面角的两条边都选中 → 两条偏移线的交点（立方体 3 面角落：切相邻两条边时角点落在底面内 `(w,w)`）；
//!   - 只选中一条 → 该边偏移线与另一条未选边的交点，即落在未选边上距 `v` 为 `w_v / sin θ` 处（直角时就是 `w_v`）；
//!   - 两条都未选中 → 面角不动，由所在「未切面串」的链负责接两侧角点：串长 1 → 链 `[后一角点, 前一角点]`；
//!     串长 ≥ 2 → 新增扇区顶点 `x_S`（沿两侧角点方向之和的角平分线、距 `v` 为 `w_v`），首面 `[x_S, 前角点]`、
//!     末面 `[后一角点, x_S]`、中间面 `[x_S]`；
//!   - 同一端点上位置重合（≤ 1e-9）的角点共用一个顶点（直角角落里只切一条边时，两个相邻面的角点分别落在两条未选边上；
//!     切相邻两条边时，两个单切面的角点落在同一条未选边的同一点）；
//! - 倒角条带：每条被选边两端各有一条截面折线（起点端点 `A_j` 从 `F_b` 侧角点到 `F_a` 侧角点，
//!   终点端点 `B_j` 从 `F_a` 侧角点到 `F_b` 侧角点，绕原边方向相反），`segments = N` 时生成 N 片四边形
//!   `[A_{j+1}, A_j, B_{N−j}, B_{N−1−j}]`（`h = A→B` 在面 `F_a`，`twin(h)` 在面 `F_b`）；
//!   角点或截面点重合把某一端收成一个点时按相邻重复去重（立方体只切一条边且 `segments = 1`
//!   时倒角面在三度角落收成三角形）；
//! - 角落洞：被选边在 `v` 处的端边由单条扩成 `segments` 段截面折线（逐段入环），
//!   再与未切面两点链（反向）首尾相接；环上 ≥ 3 个顶点就补一个角盖面。
//!   `segments = 1` 时立方体 3 边同切得三角形，整个面环 4 边同切时每个角落只剩 2 个点、
//!   不补面（与 Blender 一致）；`segments > 1` 时单条被选边的端点洞是 `segments + 1` 边形
//!   （两端的原未切边仍是洞环的一条直边），多边交汇时角盖随截面点增多而加密；
//! - 角落无破面：每个端点的洞都被上面规则恰好封住（新面只共享已存在的边、共享边方向相反）。
//!
//! 输出不保留法线 / UV / 切线 / primvar；`width = 0` 时网格原样不动（空产物）。

use std::collections::{HashMap, HashSet};

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::vec3::{add, cross, dot, length, normalized, scale, sub};
use crate::select::{SelectMode, Selection};
use crate::tool::{EmptyPreview, MeshTool, ToolResult};
use crate::topology::HalfedgeMesh;

/// 倒角工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bevel;

/// 宽度方式（对齐 Blender 的 offset / percent）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BevelWidthMode {
    /// 按到原边的绝对距离量宽度（米）。
    #[default]
    Offset,
    /// 按相邻边长比例量宽度。
    Percent,
}

/// 倒角作用对象。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BevelTarget {
    /// 顶点倒角（点在选择集里）。
    #[default]
    Vertices,
    /// 边倒角（边在选择集里）。
    Edges,
}

/// 倒角参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BevelParams {
    /// 宽度值（含义随 [`BevelParams::width_mode`]）。
    pub width: f64,
    /// 分段数，1 为单段直切。
    pub segments: u32,
    /// 轮廓形状，0 为圆角，负值内凹，正值外凸（Blender profile 口径）。
    pub profile: f64,
    /// 宽度方式。
    pub width_mode: BevelWidthMode,
    /// 作用对象。
    pub target: BevelTarget,
}

impl Default for BevelParams {
    fn default() -> Self {
        Self {
            width: 0.0,
            segments: 1,
            profile: 0.5,
            width_mode: BevelWidthMode::Offset,
            target: BevelTarget::Vertices,
        }
    }
}

/// 多边形 Newell 法线（单位）；退化返回 `None`。
fn face_unit_normal(points: &[[f64; 3]], corners: &[u32]) -> Option<[f64; 3]> {
    let mut normal = [0.0; 3];
    let len = corners.len();
    for slot in 0..len {
        let a = points[corners[slot] as usize];
        let b = points[corners[(slot + 1) % len] as usize];
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    normalized(normal)
}

/// 绕 `vertex` 的出边半边的扇区顺序：`h_{k+1} = twin(prev(h_k))`。
fn vertex_fan(hmesh: &HalfedgeMesh, vertex: u32) -> Result<Vec<u32>> {
    let start = hmesh.halfedge_from(vertex).ok_or(MeshError::InvalidParam(
        "bevel：顶点没有任何面相连（孤立顶点），无法倒角",
    ))?;
    let mut fan = Vec::new();
    let mut current = start;
    loop {
        fan.push(current);
        let prev = hmesh
            .prev(current)
            .ok_or(MeshError::InvalidParam("bevel：半边结构缺 prev"))?;
        let next = hmesh
            .twin(prev)
            .ok_or(MeshError::InvalidParam("bevel：半边结构缺 twin"))?;
        current = next;
        if current == start {
            break;
        }
        if fan.len() > hmesh.halfedge_count() {
            return Err(MeshError::InvalidParam(
                "bevel：顶点出边扇区没有闭合（半边结构异常）",
            ));
        }
    }
    Ok(fan)
}

/// 拼装新网格：原面逐角替换（命中 `chains` 的角换成链），再追加 `extra` 里的新面。
fn assemble(
    mesh: &Mesh,
    points: Vec<[f64; 3]>,
    chains: &HashMap<(u32, u32), Vec<u32>>,
    extra: &[Vec<u32>],
) -> Result<Mesh> {
    let mut counts: Vec<u32> = Vec::with_capacity(mesh.face_count() + extra.len());
    let mut indices: Vec<u32> = Vec::with_capacity(mesh.face_vertex_indices.len());
    for face in 0..mesh.face_count() as u32 {
        let corners = mesh.face(face)?;
        let start = indices.len();
        for &vertex in corners {
            match chains.get(&(face, vertex)) {
                Some(chain) => indices.extend_from_slice(chain),
                None => indices.push(vertex),
            }
        }
        counts.push((indices.len() - start) as u32);
    }
    for face in extra {
        counts.push(face.len() as u32);
        indices.extend_from_slice(face);
    }
    let new_mesh = Mesh {
        points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&new_mesh)?;
    Ok(new_mesh)
}

/// 顶点倒角。
fn plan_vertices(
    mesh: &Mesh,
    selection: &Selection,
    params: &BevelParams,
) -> Result<(Mesh, ToolResult)> {
    let ids = selection.ids(SelectMode::Vertex);
    if ids.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let vertex_count = mesh.vertex_count();
    if let Some(&bad) = ids.iter().find(|&&id| id as usize >= vertex_count) {
        return Err(MeshError::IndexOutOfBounds {
            context: "bevel：顶点号越界",
            index: bad as usize,
            len: vertex_count,
        });
    }
    if params.width == 0.0 {
        return Ok((mesh.clone(), ToolResult::new(mesh.revision)));
    }
    let hmesh = HalfedgeMesh::build(mesh)?;
    let segments = params.segments as usize;
    let mut points = mesh.points.clone();
    // (v, u) → 切点
    let mut cut: HashMap<(u32, u32), u32> = HashMap::new();
    for &vertex in ids.as_slice() {
        let origin = mesh.points[vertex as usize];
        for neighbor in hmesh.one_ring(vertex) {
            let delta = sub(mesh.points[neighbor as usize], origin);
            let len = length(delta);
            if len < 1e-12 {
                return Err(MeshError::InvalidParam(
                    "bevel：被选顶点与邻点重合（零长边），无法确定倒角方向",
                ));
            }
            let t = match params.width_mode {
                BevelWidthMode::Offset => (params.width / len).min(0.45),
                BevelWidthMode::Percent => params.width.min(0.45),
            };
            let index = points.len() as u32;
            points.push(add(origin, scale(delta, t)));
            cut.insert((vertex, neighbor), index);
        }
    }
    let created_vertex_start = vertex_count as u32;

    let mut chains: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let mut caps: Vec<Vec<u32>> = Vec::new();
    for &vertex in ids.as_slice() {
        let vpos = mesh.points[vertex as usize];
        let fan = vertex_fan(&hmesh, vertex)?;
        let mut boundary: Vec<u32> = Vec::new();
        for &h in &fan {
            let Some(face) = hmesh.face_of(h) else {
                continue;
            };
            let next_vertex = hmesh
                .vertex_of(h)
                .ok_or(MeshError::InvalidParam("bevel：半边缺终点"))?;
            let prev_halfedge = hmesh
                .prev(h)
                .ok_or(MeshError::InvalidParam("bevel：半边缺 prev"))?;
            let prev_vertex = hmesh
                .origin_of(prev_halfedge)
                .ok_or(MeshError::InvalidParam("bevel：半边缺起点"))?;
            let start = *cut
                .get(&(vertex, prev_vertex))
                .ok_or(MeshError::InvalidParam(
                    "bevel：面角的入边切点缺失（边与顶点不匹配）",
                ))?;
            let end = *cut
                .get(&(vertex, next_vertex))
                .ok_or(MeshError::InvalidParam("bevel：面角的出边切点缺失"))?;
            let mut chain = vec![start];
            if segments > 1 {
                // 二次 Bézier：控制点 C = v + (−2·profile)·(mid − v)。
                let p0 = points[start as usize];
                let p1 = points[end as usize];
                let mid = scale(add(p0, p1), 0.5);
                let control = add(vpos, scale(sub(mid, vpos), -2.0 * params.profile));
                for k in 1..segments {
                    let t = k as f64 / segments as f64;
                    let one_minus = 1.0 - t;
                    let q = add(
                        add(
                            scale(p0, one_minus * one_minus),
                            scale(control, 2.0 * one_minus * t),
                        ),
                        scale(p1, t * t),
                    );
                    let index = points.len() as u32;
                    points.push(q);
                    chain.push(index);
                }
            }
            chain.push(end);
            // 角盖边界：点链反向拼接（去相邻重复）。
            for &vertex_in_chain in chain.iter().rev() {
                if boundary.last() != Some(&vertex_in_chain) {
                    boundary.push(vertex_in_chain);
                }
            }
            chains.insert((face, vertex), chain);
        }
        if boundary.len() > 1 && boundary.first() == boundary.last() {
            boundary.pop();
        }
        if boundary.len() >= 3 {
            if segments == 1 {
                caps.push(boundary);
            } else {
                // segments > 1：以原顶点槽位为中心扇形三角化。
                let total = boundary.len();
                for i in 0..total {
                    caps.push(vec![vertex, boundary[i], boundary[(i + 1) % total]]);
                }
            }
        }
    }

    let orig_face_count = mesh.face_count() as u32;
    let new_mesh = assemble(mesh, points, &chains, &caps)?;
    let result = ToolResult {
        created_vertices: (created_vertex_start..new_mesh.vertex_count() as u32).collect(),
        created_faces: (orig_face_count..new_mesh.face_count() as u32).collect(),
        revision: new_mesh.revision,
        ..ToolResult::default()
    };
    Ok((new_mesh, result))
}

/// 边倒角（单段直切）。
fn plan_edges(
    mesh: &Mesh,
    selection: &Selection,
    params: &BevelParams,
) -> Result<(Mesh, ToolResult)> {
    let ids = selection.ids(SelectMode::Edge);
    if ids.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let hmesh = HalfedgeMesh::build(mesh)?;
    let edge_count = hmesh.edge_count();
    if let Some(&bad) = ids.iter().find(|&&id| id as usize >= edge_count) {
        return Err(MeshError::IndexOutOfBounds {
            context: "bevel：边号越界",
            index: bad as usize,
            len: edge_count,
        });
    }
    let segments = params.segments as usize;
    if !(0.0..=1.0).contains(&params.profile) {
        return Err(MeshError::InvalidParam(
            "bevel：边倒角 profile 只支持 [0, 1]（0 为直弦截面，0.5 为近似圆弧，1 为最外凸）",
        ));
    }
    if params.width == 0.0 {
        return Ok((mesh.clone(), ToolResult::new(mesh.revision)));
    }
    let selected: HashSet<u32> = ids.iter().copied().collect();

    // 每条被选边：两条半边 + 两个相邻面。
    let mut edge_halfedges: Vec<(u32, u32, u32)> = Vec::new(); // (edge, halfedge, twin)
    for &edge in ids.as_slice() {
        let halfedge = hmesh
            .halfedge_of_edge(edge)
            .ok_or(MeshError::InvalidParam("bevel：边号越界"))?;
        let twin = hmesh
            .twin(halfedge)
            .ok_or(MeshError::InvalidParam("bevel：边缺对偶半边"))?;
        if hmesh.face_of(halfedge).is_none() || hmesh.face_of(twin).is_none() {
            return Err(MeshError::InvalidParam(
                "bevel：边倒角只支持恰有两个相邻面的内部边（边界边没有两侧面）",
            ));
        }
        edge_halfedges.push((edge, halfedge, twin));
    }

    // 端点扇区（内部顶点校验 + 每顶点最小邻边长）。
    let mut endpoints: Vec<u32> = Vec::new();
    let mut min_incident: HashMap<u32, f64> = HashMap::new();
    for &(_, halfedge, _) in &edge_halfedges {
        for vertex in [
            hmesh.origin_of(halfedge).unwrap_or(0),
            hmesh.vertex_of(halfedge).unwrap_or(0),
        ] {
            if endpoints.contains(&vertex) {
                continue;
            }
            endpoints.push(vertex);
            let fan = vertex_fan(&hmesh, vertex)?;
            if fan.iter().any(|&h| hmesh.face_of(h).is_none()) {
                return Err(MeshError::InvalidParam(
                    "bevel：边倒角的端点须为内部顶点（不落在边界上）",
                ));
            }
            let origin = mesh.points[vertex as usize];
            let mut min_len = f64::INFINITY;
            for &h in &fan {
                if let Some(neighbor) = hmesh.vertex_of(h) {
                    let len = length(sub(mesh.points[neighbor as usize], origin));
                    min_len = min_len.min(len);
                }
            }
            min_incident.insert(vertex, min_len);
        }
    }
    endpoints.sort_unstable();

    // 每顶点有效宽度：该点上各被选边的有效宽度（Offset = width，Percent = width × |e|）取最小，
    // 再按「0.45 × 最小邻边长」限幅，避免切点越过邻边。
    let mut width_of_vertex: HashMap<u32, f64> = HashMap::new();
    for &(_, halfedge, _) in &edge_halfedges {
        let a = hmesh.origin_of(halfedge).unwrap_or(0);
        let b = hmesh.vertex_of(halfedge).unwrap_or(0);
        let edge_length = length(sub(mesh.points[b as usize], mesh.points[a as usize]));
        if edge_length < 1e-12 {
            return Err(MeshError::InvalidParam("bevel：被选边长度为零，无法倒角"));
        }
        let width_abs = match params.width_mode {
            BevelWidthMode::Offset => params.width,
            BevelWidthMode::Percent => params.width * edge_length,
        };
        for vertex in [a, b] {
            let limit = 0.45 * min_incident.get(&vertex).copied().unwrap_or(edge_length);
            let width_v = width_abs.min(limit);
            width_of_vertex
                .entry(vertex)
                .and_modify(|w| *w = w.min(width_v))
                .or_insert(width_v);
        }
    }

    let mut points = mesh.points.clone();
    // 每个端点上已建的新点（位置，顶点号）：位置重合（≤ 1e-9）就共用一个顶点。
    let mut created_at: HashMap<u32, Vec<([f64; 3], u32)>> = HashMap::new();
    let add_point = |vertex: u32,
                     position: [f64; 3],
                     points: &mut Vec<[f64; 3]>,
                     created_at: &mut HashMap<u32, Vec<([f64; 3], u32)>>|
     -> u32 {
        let list = created_at.entry(vertex).or_default();
        if let Some((_, id)) = list
            .iter()
            .find(|(existing, _)| length(sub(*existing, position)) <= 1e-9)
        {
            return *id;
        }
        let id = points.len() as u32;
        points.push(position);
        list.push((position, id));
        id
    };
    let created_vertex_start = mesh.vertex_count() as u32;

    // 逐端点把面角拆成「角点」：面 F_k 夹在出边 h_k = fan[k] 与入边 h_{k+1} 之间（见 `vertex_fan`）。
    // - 两条边都选中 → 两条边的偏移线（面内垂直边、距边有效宽度 w_v）的交点；
    // - 只选中出边（或入边）→ 该边偏移线与另一条未选边的交点（落在未选边上）；
    // - 两条都未选中 → 面角不动，由所在的「未切面串」链负责把它接到两侧角点上；
    // 同一端点上的角点位置重合（≤1e-9）时共用一个顶点（立方体切相邻两条边时，两个单切面的角点落在同一条未选边的同一点）。
    let mut corner: HashMap<(u32, u32), u32> = HashMap::new(); // (端点, 面) → 角点
    let mut chains: HashMap<(u32, u32), Vec<u32>> = HashMap::new(); // (面, 端点) → 角链
    // (端点, 被选边) → 截面折线 [侧面角点 P0, 中间点…, 另一侧面角点 PN]；
    // 端点洞按它逐段入环，倒角条带按它逐段生成四边形，两处共用同一份顶点。
    let mut profile: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let mut hole_faces: Vec<Vec<u32>> = Vec::new();
    for &vertex in &endpoints {
        let fan = vertex_fan(&hmesh, vertex)?;
        let count = fan.len();
        let vpos = mesh.points[vertex as usize];
        let w_v = width_of_vertex
            .get(&vertex)
            .copied()
            .unwrap_or(params.width);
        let sel: Vec<bool> = fan
            .iter()
            .map(|&h| selected.contains(&hmesh.edge_of(h).unwrap_or(u32::MAX)))
            .collect();
        if !sel.iter().any(|&s| s) {
            continue;
        }
        // 每个扇区 k 的局部几何：出边方向 d_out（v → 出边邻点）、入边方向 d_in（v → 入边邻点）、
        // 出边 / 入边在面 F_k 内的内法向 n_out / n_in（= cross(面法线, 沿面边方向)，指向面内）。
        let mut face_of_k: Vec<u32> = Vec::with_capacity(count);
        let mut d_out: Vec<[f64; 3]> = Vec::with_capacity(count);
        let mut d_in: Vec<[f64; 3]> = Vec::with_capacity(count);
        let mut n_out: Vec<[f64; 3]> = Vec::with_capacity(count);
        let mut n_in: Vec<[f64; 3]> = Vec::with_capacity(count);
        for &h in &fan {
            let face = hmesh
                .face_of(h)
                .ok_or(MeshError::InvalidParam("bevel：边倒角端点落在边界上"))?;
            let corners = hmesh.face_vertices(face);
            let normal = face_unit_normal(&mesh.points, &corners).ok_or(
                MeshError::InvalidParam("bevel：相邻面退化（法线为零），无法定倒角方向"),
            )?;
            let out_neighbor = hmesh
                .vertex_of(h)
                .ok_or(MeshError::InvalidParam("bevel：半边缺终点"))?;
            let outgoing = normalized(sub(mesh.points[out_neighbor as usize], vpos)).ok_or(
                MeshError::InvalidParam("bevel：零长边无法定倒角方向（顶点与邻点重合）"),
            )?;
            let inward_out = normalized(cross(normal, outgoing)).ok_or(MeshError::InvalidParam(
                "bevel：面内方向与法线共线，无法定倒角方向",
            ))?;
            let prev = hmesh
                .prev(h)
                .ok_or(MeshError::InvalidParam("bevel：半边缺 prev"))?;
            let in_origin = hmesh
                .origin_of(prev)
                .ok_or(MeshError::InvalidParam("bevel：半边缺起点"))?;
            let incoming = normalized(sub(vpos, mesh.points[in_origin as usize])).ok_or(
                MeshError::InvalidParam("bevel：零长边无法定倒角方向（顶点与邻点重合）"),
            )?;
            // 入边半边方向指向 v（= incoming）；CCW 面（法线朝外）左侧为面内 → n_in = cross(normal, incoming)。
            let inward_in = normalized(cross(normal, incoming)).ok_or(MeshError::InvalidParam(
                "bevel：面内方向与法线共线，无法定倒角方向",
            ))?;
            face_of_k.push(face);
            d_out.push(outgoing);
            d_in.push(incoming);
            n_out.push(inward_out);
            n_in.push(inward_in);
        }
        // 1) 被切的面角 → 单个角点。
        for k in 0..count {
            let s_out = sel[k];
            let s_in = sel[(k + 1) % count];
            if !s_out && !s_in {
                continue;
            }
            let position = if s_out && s_in {
                // 解 v + w·n_out + a·d_out = v + w·n_in + b·d_in：
                // a·d_out − b·d_in = w·(n_in − n_out)；以 (d_out, n_out) 为正交基分解（n_out = cross(normal, d_out)）。
                let r = scale(sub(n_in[k], n_out[k]), w_v);
                let e_along = dot(d_in[k], d_out[k]);
                let e_right = dot(d_in[k], n_out[k]);
                if e_right.abs() < 1e-12 {
                    return Err(MeshError::InvalidParam(
                        "bevel：面角退化（两条边共线），无法定角点",
                    ));
                }
                let b = -dot(r, n_out[k]) / e_right;
                let a = dot(r, d_out[k]) + b * e_along;
                add(add(vpos, scale(n_out[k], w_v)), scale(d_out[k], a))
            } else if s_out {
                // 偏移线交入边（v + b·d_in）：b = w / (d_in·n_out)。
                let denom = dot(d_in[k], n_out[k]);
                if denom.abs() < 1e-12 {
                    return Err(MeshError::InvalidParam(
                        "bevel：面角退化（两条边平行），无法定角点",
                    ));
                }
                add(vpos, scale(d_in[k], w_v / denom))
            } else {
                // 偏移线交出边（v + a·d_out）：a = w / (d_out·n_in)。
                let denom = dot(d_out[k], n_in[k]);
                if denom.abs() < 1e-12 {
                    return Err(MeshError::InvalidParam(
                        "bevel：面角退化（两条边平行），无法定角点",
                    ));
                }
                add(vpos, scale(d_out[k], w_v / denom))
            };
            let id = add_point(vertex, position, &mut points, &mut created_at);
            corner.insert((vertex, face_of_k[k]), id);
            chains.insert((face_of_k[k], vertex), vec![id]);
        }
        // 2) 未切面串（两条边都未选中的连续面）：串长 1 → 链 [后一侧角点, 前一侧角点]；
        //    串长 ≥ 2 → 新增一个扇区顶点 x_S（沿两侧角点方向之和的角平分线、距 v 有效宽度），
        //    首面 [x_S, 前侧角点]、末面 [后一侧角点, x_S]、中间面 [x_S]。
        let cut: Vec<bool> = (0..count).map(|k| sel[k] || sel[(k + 1) % count]).collect();
        let mut visited = vec![false; count];
        for start in 0..count {
            if cut[start] || visited[start] {
                continue;
            }
            let mut run: Vec<usize> = Vec::new();
            let mut k = start;
            while !cut[k] && run.len() < count {
                visited[k] = true;
                run.push(k);
                k = (k + 1) % count;
            }
            let before = (start + count - 1) % count;
            let after = k;
            let prev_corner = *corner
                .get(&(vertex, face_of_k[before]))
                .ok_or(MeshError::InvalidParam("bevel：未切面串前侧角点缺失"))?;
            let next_corner = *corner
                .get(&(vertex, face_of_k[after]))
                .ok_or(MeshError::InvalidParam("bevel：未切面串后侧角点缺失"))?;
            if run.len() == 1 {
                chains.insert((face_of_k[run[0]], vertex), vec![next_corner, prev_corner]);
            } else {
                let dir_prev = sub(points[prev_corner as usize], vpos);
                let dir_next = sub(points[next_corner as usize], vpos);
                let dir = normalized(add(dir_prev, dir_next)).ok_or(MeshError::InvalidParam(
                    "bevel：扇区角平分线退化，无法定扇区顶点",
                ))?;
                let x_id = add_point(
                    vertex,
                    add(vpos, scale(dir, w_v)),
                    &mut points,
                    &mut created_at,
                );
                let first = run[0];
                let last = *run.last().unwrap_or(&first);
                chains.insert((face_of_k[first], vertex), vec![x_id, prev_corner]);
                chains.insert((face_of_k[last], vertex), vec![next_corner, x_id]);
                for &middle in run.iter().take(run.len() - 1).skip(1) {
                    chains.insert((face_of_k[middle], vertex), vec![x_id]);
                }
            }
        }
        // 3) 端点角落的洞：每条被选边在 v 处的端边扩成截面折线（多段时含中间点），
        //    再与未切面两点链（反向）拼接；首尾相接连成环，≥ 3 个顶点就补一个角盖面
        //    （2 个顶点说明只剩一条共享边，不补面）。
        let mut edges: Vec<(u32, u32)> = Vec::new();
        for k in 0..count {
            if !sel[k] {
                continue;
            }
            let prev_k = (k + count - 1) % count;
            let a = *corner
                .get(&(vertex, face_of_k[prev_k]))
                .ok_or(MeshError::InvalidParam("bevel：角点缺失"))?;
            let b = *corner
                .get(&(vertex, face_of_k[k]))
                .ok_or(MeshError::InvalidParam("bevel：角点缺失"))?;
            let edge_id = hmesh
                .edge_of(fan[k])
                .ok_or(MeshError::InvalidParam("bevel：半边缺边号"))?;
            let mut poly: Vec<u32> = vec![a];
            if segments > 1 && a != b {
                // 二次 Bézier 截面：中点弦 m、原端点 v；profile=0.5 时控制点 C=2m−v，
                // 即正交等宽角的四分之一圆二次近似。profile∈[0,1] 保证曲线在两侧角点的外凸侧。
                let p0 = points[a as usize];
                let p1 = points[b as usize];
                let mid = scale(add(p0, p1), 0.5);
                let control = add(mid, scale(sub(mid, vpos), 2.0 * params.profile));
                for j in 1..segments {
                    let t = j as f64 / segments as f64;
                    let one_minus = 1.0 - t;
                    let q = add(
                        add(
                            scale(p0, one_minus * one_minus),
                            scale(control, 2.0 * one_minus * t),
                        ),
                        scale(p1, t * t),
                    );
                    let id = add_point(vertex, q, &mut points, &mut created_at);
                    poly.push(id);
                }
            }
            poly.push(b);
            // 相邻重合点（宽度被限幅等退化情形）去重，保持与单段 `a == b` 时不产生零长边一致。
            let mut deduped: Vec<u32> = Vec::with_capacity(poly.len());
            for id in poly {
                if deduped.last() != Some(&id) {
                    deduped.push(id);
                }
            }
            for pair in deduped.windows(2) {
                edges.push((pair[0], pair[1]));
            }
            profile.insert((vertex, edge_id), deduped);
        }
        for (&(_, ve), chain) in &chains {
            if ve == vertex && chain.len() == 2 {
                edges.push((chain[1], chain[0]));
            }
        }
        let mut remaining = edges;
        while let Some(&(start_node, _)) = remaining.first() {
            let mut cycle = vec![start_node];
            let mut current = start_node;
            while let Some(pos) = remaining.iter().position(|&(from, _)| from == current) {
                let (_, to) = remaining.remove(pos);
                if to == start_node {
                    break;
                }
                cycle.push(to);
                current = to;
            }
            if cycle.len() >= 3 {
                hole_faces.push(cycle);
            }
        }
    }

    // 倒角条带：每条被选边按截面相邻点生成四边形
    // [终点 P_j, 起点 P_j, 起点 P_{j+1}, 终点 P_{j+1}]（j=0 时与单段直切绕序一致）；
    // 角点或截面点重合把某一段收成退化多边形时去重（例如立方体只切一条边且 segments=1 时，
    // 倒角面在三度角落收成三角形）。
    let mut extra: Vec<Vec<u32>> =
        Vec::with_capacity(edge_halfedges.len() * segments + hole_faces.len());
    for &(edge_id, halfedge, _twin) in &edge_halfedges {
        let origin = hmesh
            .origin_of(halfedge)
            .ok_or(MeshError::InvalidParam("bevel：半边缺起点"))?;
        let dest = hmesh
            .vertex_of(halfedge)
            .ok_or(MeshError::InvalidParam("bevel：半边缺终点"))?;
        let poly_a = profile
            .get(&(origin, edge_id))
            .ok_or(MeshError::InvalidParam("bevel：倒角条带起点截面缺失"))?;
        let poly_b = profile
            .get(&(dest, edge_id))
            .ok_or(MeshError::InvalidParam("bevel：倒角条带终点截面缺失"))?;
        // 两个端点的截面折线绕向相反：起点端点 `poly_a = [F_b 侧角点 … F_a 侧角点]`，
        // 终点端点 `poly_b = [F_a 侧角点 … F_b 侧角点]`（`h = A→B` 在面 `F_a`，`twin(h)` 在面 `F_b`）。
        // 第 j 片四边形按 `[A_{j+1}, A_j, B_{N-j}, B_{N-1-j}]` 绕序，四条外边分别与 F_a / F_b / 两端洞环反向配对。
        let strip_count = poly_a.len().min(poly_b.len()).saturating_sub(1);
        for j in 0..strip_count {
            let quad = vec![
                poly_a[j + 1],
                poly_a[j],
                poly_b[strip_count - j],
                poly_b[strip_count - 1 - j],
            ];
            let mut cleaned: Vec<u32> = Vec::new();
            for id in quad {
                if cleaned.last() != Some(&id) {
                    cleaned.push(id);
                }
            }
            if cleaned.len() > 1 && cleaned.first() == cleaned.last() {
                cleaned.pop();
            }
            if cleaned.len() >= 3 {
                extra.push(cleaned);
            }
        }
    }
    extra.extend(hole_faces);

    let orig_face_count = mesh.face_count() as u32;
    let new_mesh = assemble(mesh, points, &chains, &extra)?;
    let result = ToolResult {
        created_vertices: (created_vertex_start..new_mesh.vertex_count() as u32).collect(),
        created_faces: (orig_face_count..new_mesh.face_count() as u32).collect(),
        revision: new_mesh.revision,
        ..ToolResult::default()
    };
    Ok((new_mesh, result))
}

/// 按参数跑一遍倒角（不改入参）。
fn plan(mesh: &Mesh, selection: &Selection, params: &BevelParams) -> Result<(Mesh, ToolResult)> {
    if !params.width.is_finite() || params.width < 0.0 {
        return Err(MeshError::InvalidParam("bevel：width 须为有限且不小于 0"));
    }
    if !params.profile.is_finite() {
        return Err(MeshError::InvalidParam("bevel：profile 须为有限数"));
    }
    if params.segments == 0 {
        return Err(MeshError::InvalidParam("bevel：segments 至少为 1"));
    }
    match params.target {
        BevelTarget::Vertices => plan_vertices(mesh, selection, params),
        BevelTarget::Edges => plan_edges(mesh, selection, params),
    }
}

impl MeshTool for Bevel {
    type Params = BevelParams;
    type Preview = EmptyPreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        let _ = plan(mesh, selection, params)?;
        Ok(EmptyPreview)
    }

    fn apply(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<ToolResult> {
        let (mut new_mesh, mut result) = plan(mesh, selection, params)?;
        if result.is_empty() {
            result.revision = mesh.revision;
            return Ok(result);
        }
        let revision = new_mesh.touch();
        result.revision = revision;
        *mesh = new_mesh;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::SelectOp;

    fn cube() -> Mesh {
        crate::cube::build(&crate::cube::CubeSpec::default()).unwrap()
    }

    fn selection_of(mode: SelectMode, ids: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.apply(mode, SelectOp::Set, ids);
        selection
    }

    fn bevel(width: f64) -> BevelParams {
        BevelParams {
            width,
            ..BevelParams::default()
        }
    }

    fn edge_bevel(width: f64) -> BevelParams {
        BevelParams {
            width,
            target: BevelTarget::Edges,
            ..BevelParams::default()
        }
    }

    fn is_solid(mesh: &Mesh) -> bool {
        crate::manifold::check(&HalfedgeMesh::build(mesh).unwrap())
            .unwrap()
            .is_solid()
    }

    #[test]
    fn bevel_defaults_match_blender_profile() {
        let params = BevelParams::default();
        assert_eq!(params.segments, 1);
        assert_eq!(params.profile, 0.5);
        assert_eq!(params.width_mode, BevelWidthMode::Offset);
        assert_eq!(params.target, BevelTarget::Vertices);
    }

    // ---------- 顶点倒角 ----------

    #[test]
    fn vertex_bevel_of_a_cube_corner_adds_one_cap_and_stays_closed() {
        let mut mesh = cube();
        let result = Bevel
            .apply(
                &mut mesh,
                &selection_of(SelectMode::Vertex, &[0]),
                &bevel(0.1),
            )
            .unwrap();
        assert_eq!(mesh.face_count(), 7, "原 6 面 + 1 个角盖三角面");
        assert_eq!(mesh.vertex_count(), 11, "8 个原点 + 3 个切点");
        assert_eq!(result.created_faces, vec![6]);
        assert_eq!(result.created_vertices.len(), 3);
        assert!(result.created_vertices.iter().all(|&v| v >= 8));
        assert!(is_solid(&mesh), "角落无破面：倒角后仍闭合流形");
        crate::validate::validate(&mesh).unwrap();
        let volume = crate::measure::volume(&mesh).unwrap();
        assert!(volume < 1.0 && volume > 0.99, "体积 {volume}");
    }

    #[test]
    fn vertex_bevel_handles_a_boundary_corner_without_a_cap_face() {
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        };
        let result = Bevel
            .apply(
                &mut mesh,
                &selection_of(SelectMode::Vertex, &[0]),
                &bevel(0.25),
            )
            .unwrap();
        // 边界顶点只有 1 个面角：角盖边界退化成 2 个切点之间的共享边（不补面）。
        assert_eq!(mesh.face_count(), 1);
        assert_eq!(mesh.vertex_count(), 6);
        assert!(result.created_faces.is_empty());
        assert_eq!(mesh.face(0).unwrap().len(), 5, "四边面切一个角 → 五边面");
        crate::validate::validate(&mesh).unwrap();
        let report = crate::manifold::check(&HalfedgeMesh::build(&mesh).unwrap()).unwrap();
        assert!(report.is_manifold());
        assert_eq!(report.boundary_edges, 5);
    }

    #[test]
    fn multi_segment_vertex_bevel_fans_the_cap_around_the_original_vertex() {
        let mut mesh = cube();
        let result = Bevel
            .apply(
                &mut mesh,
                &selection_of(SelectMode::Vertex, &[0]),
                &BevelParams {
                    width: 0.1,
                    segments: 2,
                    profile: 0.0,
                    width_mode: BevelWidthMode::Offset,
                    target: BevelTarget::Vertices,
                },
            )
            .unwrap();
        // 3 个切点 + 每个面角 1 个 Bézier 中间点 = 6 个新点；角盖边界 6 个点 → 6 个扇面三角。
        assert_eq!(result.created_vertices.len(), 6);
        assert_eq!(result.created_faces.len(), 6);
        assert_eq!(mesh.face_count(), 12);
        assert!(is_solid(&mesh), "多段顶点倒角后仍闭合流形");
        // 原顶点槽位复用为角盖中心：顶点 0 仍被引用（被新三角面引用）。
        assert!(mesh.face(6).unwrap().contains(&0));
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn percent_matches_offset_at_unit_edge_length_and_profile_changes_the_arc() {
        let selection = selection_of(SelectMode::Vertex, &[0]);
        let mut by_offset = cube();
        Bevel
            .apply(&mut by_offset, &selection, &bevel(0.25))
            .unwrap();
        let mut by_percent = cube();
        Bevel
            .apply(
                &mut by_percent,
                &selection,
                &BevelParams {
                    width: 0.25,
                    width_mode: BevelWidthMode::Percent,
                    ..BevelParams::default()
                },
            )
            .unwrap();
        assert_eq!(
            by_offset.points, by_percent.points,
            "边长 1 时 25% 与 0.25 米一致"
        );

        // profile 不同 → 中间点不同（圆角 vs 外凸）。
        let mut round = cube();
        Bevel
            .apply(
                &mut round,
                &selection,
                &BevelParams {
                    width: 0.1,
                    segments: 3,
                    profile: 0.0,
                    width_mode: BevelWidthMode::Offset,
                    target: BevelTarget::Vertices,
                },
            )
            .unwrap();
        let mut bulged = cube();
        Bevel
            .apply(
                &mut bulged,
                &selection,
                &BevelParams {
                    width: 0.1,
                    segments: 3,
                    profile: 0.8,
                    width_mode: BevelWidthMode::Offset,
                    target: BevelTarget::Vertices,
                },
            )
            .unwrap();
        assert_ne!(round.points, bulged.points);
        assert!(is_solid(&round) && is_solid(&bulged));
    }

    // ---------- 边倒角 ----------

    #[test]
    fn edge_bevel_of_one_cube_edge_adds_one_quad_and_stays_closed() {
        let mut mesh = cube();
        let hmesh = HalfedgeMesh::build(&mesh).unwrap();
        assert!(hmesh.edge_count() >= 12);
        let result = Bevel
            .apply(
                &mut mesh,
                &selection_of(SelectMode::Edge, &[0]),
                &edge_bevel(0.1),
            )
            .unwrap();
        assert_eq!(
            mesh.vertex_count(),
            12,
            "每条被选边两端各生成 2 个侧点 → 4 个新点"
        );
        assert_eq!(mesh.face_count(), 7, "6 个原面 + 1 个倒角四边面");
        assert_eq!(result.created_vertices.len(), 4);
        assert_eq!(result.created_faces, vec![6]);
        assert!(is_solid(&mesh), "单边倒角后仍闭合流形");
        crate::validate::validate(&mesh).unwrap();
        let volume = crate::measure::volume(&mesh).unwrap();
        assert!(
            (volume - 0.995).abs() < 1e-9,
            "切掉截面 w²/2 的三棱柱 → 0.995，实际 {volume}"
        );
    }

    #[test]
    fn two_adjacent_edges_meet_at_a_shared_corner_point() {
        let mesh0 = cube();
        let hmesh = HalfedgeMesh::build(&mesh0).unwrap();
        let vertices = hmesh.edge_vertices(0).unwrap();
        let fan = vertex_fan(&hmesh, vertices.0).unwrap();
        let second = hmesh.edge_of(fan[1]).unwrap();
        let mut mesh = mesh0.clone();
        let result = Bevel
            .apply(
                &mut mesh,
                &selection_of(SelectMode::Edge, &[0, second]),
                &edge_bevel(0.1),
            )
            .unwrap();
        assert_eq!(
            mesh.vertex_count(),
            8 + 6,
            "公共端点 2 个角点（两切面相交的两边内角点 + 未选边上共用的 1 点）+ 两个另一端各 2 个边上点"
        );
        assert_eq!(mesh.face_count(), 6 + 2, "2 个倒角面，公共端点处不留角落洞");
        assert_eq!(result.created_faces.len(), 2);
        assert!(is_solid(&mesh), "相邻两边倒角后仍闭合流形");
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn beveling_all_three_edges_at_a_vertex_closes_with_a_triangle() {
        let mesh0 = cube();
        let hmesh = HalfedgeMesh::build(&mesh0).unwrap();
        let vertices = hmesh.edge_vertices(0).unwrap();
        let fan = vertex_fan(&hmesh, vertices.0).unwrap();
        let edges: Vec<u32> = fan.iter().map(|&h| hmesh.edge_of(h).unwrap()).collect();
        let mut mesh = mesh0.clone();
        let result = Bevel
            .apply(
                &mut mesh,
                &selection_of(SelectMode::Edge, &edges),
                &edge_bevel(0.1),
            )
            .unwrap();
        assert_eq!(
            mesh.vertex_count(),
            8 + 9,
            "公共端点 3 个新点（三条边各 1 个面内直角点，其余侧点两两重合共用）+ 三个另一端各 2 个边上点"
        );
        assert_eq!(mesh.face_count(), 6 + 3 + 1, "3 个倒角面 + 1 个角落三角面");
        assert_eq!(result.created_faces.len(), 4);
        let hole = mesh.face(*result.created_faces.last().unwrap()).unwrap();
        assert_eq!(
            hole.len(),
            3,
            "立方体直角角落三边同时倒角时角盖是三角形（与 Blender 一致）"
        );
        assert!(is_solid(&mesh), "三边交汇处倒角后仍闭合流形");
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn beveling_a_loop_of_four_edges_keeps_every_corner_closed() {
        let mesh0 = cube();
        let hmesh = HalfedgeMesh::build(&mesh0).unwrap();
        // 找一个面，把它的 4 条边都倒角。
        let face = 0u32;
        let mut h = hmesh.halfedge_of_face(face).unwrap();
        let mut edges = Vec::new();
        for _ in 0..4 {
            edges.push(hmesh.edge_of(h).unwrap());
            h = hmesh.next(h).unwrap();
        }
        let mut mesh = mesh0.clone();
        let result = Bevel
            .apply(
                &mut mesh,
                &selection_of(SelectMode::Edge, &edges),
                &edge_bevel(0.1),
            )
            .unwrap();
        assert_eq!(
            mesh.vertex_count(),
            8 + 8,
            "顶面每个角 2 个新点（顶面内角点 + 竖直边共用的 1 点），侧面角点与竖直边点共用"
        );
        assert_eq!(
            mesh.face_count(),
            6 + 4,
            "4 个倒角面，每个角落由两个倒角面 + 侧面共用竖直边上的点封住"
        );
        assert_eq!(result.created_faces.len(), 4);
        assert!(is_solid(&mesh), "环上一圈倒角后仍闭合流形");
        crate::validate::validate(&mesh).unwrap();
    }

    // ---------- 报错口径 ----------

    #[test]
    fn zero_width_is_a_no_op_and_bad_params_are_refused() {
        let mut mesh = cube();
        let before = mesh.revision;
        let selection = selection_of(SelectMode::Vertex, &[0]);
        let result = Bevel.apply(&mut mesh, &selection, &bevel(0.0)).unwrap();
        assert!(result.is_empty());
        assert_eq!(mesh.revision, before);

        let mut mesh = cube();
        assert!(matches!(
            Bevel.apply(&mut mesh, &selection, &bevel(-0.1)),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            Bevel.apply(&mut mesh, &selection, &bevel(f64::NAN)),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            Bevel.apply(
                &mut mesh,
                &selection,
                &BevelParams {
                    width: 0.1,
                    segments: 0,
                    ..BevelParams::default()
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            Bevel.apply(
                &mut mesh,
                &selection,
                &BevelParams {
                    width: 0.1,
                    profile: f64::INFINITY,
                    ..BevelParams::default()
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            Bevel.apply(&mut mesh, &Selection::new(), &bevel(0.1)),
            Err(MeshError::EmptySelection)
        ));
        assert!(matches!(
            Bevel.apply(
                &mut mesh,
                &selection_of(SelectMode::Vertex, &[99]),
                &bevel(0.1)
            ),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
        assert_eq!(mesh.vertex_count(), 8, "报错不改网格");
    }

    #[test]
    fn edge_bevel_refuses_boundary_edges_and_bad_profile() {
        // 单个四边面：四条边都是边界边。
        let mut quad = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        };
        assert!(matches!(
            Bevel.apply(
                &mut quad,
                &selection_of(SelectMode::Edge, &[0]),
                &edge_bevel(0.1)
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(quad.vertex_count(), 4);

        // 边倒角 profile 只允许 [0, 1]（非法值即使 segments=1 也拒绝）。
        let mut mesh = cube();
        for bad_profile in [-0.1_f64, 1.5] {
            assert!(
                matches!(
                    Bevel.apply(
                        &mut mesh,
                        &selection_of(SelectMode::Edge, &[0]),
                        &BevelParams {
                            width: 0.1,
                            segments: 2,
                            profile: bad_profile,
                            target: BevelTarget::Edges,
                            ..BevelParams::default()
                        }
                    ),
                    Err(MeshError::InvalidParam(_))
                ),
                "profile={bad_profile} 应被拒绝"
            );
        }
        assert_eq!(mesh.vertex_count(), 8, "报错不改网格");
        // preview 与 apply 同口径（单段合法参数）。
        Bevel
            .preview(
                &mesh,
                &selection_of(SelectMode::Edge, &[0]),
                &edge_bevel(0.1),
            )
            .unwrap();
    }

    #[test]
    fn multi_segment_edge_bevel_grows_quad_strips_and_end_caps() {
        let mut previous_volume: Option<f64> = None;
        for segments in [1u32, 2, 3] {
            let mut mesh = cube();
            let result = Bevel
                .apply(
                    &mut mesh,
                    &selection_of(SelectMode::Edge, &[0]),
                    &BevelParams {
                        width: 0.1,
                        segments,
                        profile: 0.5,
                        target: BevelTarget::Edges,
                        ..BevelParams::default()
                    },
                )
                .unwrap();
            // 每条边两端各 2 个侧面角点；segments>1 时每端再补 segments-1 个截面中间点。
            let new_vertices = 2 * segments as usize + 2;
            let strips = segments as usize;
            // 单段时端点洞退化为原未切面的一条共享边、不补面；多段时每端多出一个多边形端帽。
            let end_caps = if segments == 1 { 0 } else { 2 };
            assert_eq!(
                mesh.vertex_count(),
                8 + new_vertices,
                "segments={segments} 顶点数"
            );
            assert_eq!(
                mesh.face_count(),
                6 + strips + end_caps,
                "segments={segments} 面数"
            );
            assert_eq!(result.created_vertices.len(), new_vertices);
            assert_eq!(result.created_faces.len(), strips + end_caps);
            // 前 strips 个新面是沿原边的倒角条带，全部为四边形。
            for j in 0..strips {
                let face = mesh.face((6 + j) as u32).unwrap();
                assert_eq!(face.len(), 4, "segments={segments} 第 {j} 个条带面不是四边形");
            }
            assert!(is_solid(&mesh), "segments={segments} 倒角后须闭合流形");
            crate::validate::validate(&mesh).unwrap();
            let volume = crate::measure::volume(&mesh).unwrap();
            assert!(
                (0.98..1.0).contains(&volume),
                "segments={segments} 体积异常: {volume}"
            );
            if let Some(prev) = previous_volume {
                // profile=0.5 的截面随段数增加趋近外凸曲线，切掉的体积单调不减。
                assert!(
                    volume <= prev + 1e-9,
                    "segments={segments} 体积 {volume} 大于上一段 {prev}"
                );
            }
            previous_volume = Some(volume);
            // 倒角只向内切：所有点仍在原立方体包围盒内，三轴跨度保持 1。
            let bbox = crate::bbox::bounds(&mesh).unwrap();
            for value in [bbox.min.x, bbox.min.y, bbox.min.z] {
                assert!(value >= -0.5 - 1e-9, "包围盒下界越界 {value}");
            }
            for value in [bbox.max.x, bbox.max.y, bbox.max.z] {
                assert!(value <= 0.5 + 1e-9, "包围盒上界越界 {value}");
            }
        }
    }

    #[test]
    fn edge_bevel_profile_zero_is_straight_chord_and_more_bulge_cuts_more() {
        let volume_for = |profile: f64| {
            let mut mesh = cube();
            Bevel
                .apply(
                    &mut mesh,
                    &selection_of(SelectMode::Edge, &[0]),
                    &BevelParams {
                        width: 0.1,
                        segments: 3,
                        profile,
                        target: BevelTarget::Edges,
                        ..BevelParams::default()
                    },
                )
                .unwrap();
            assert!(is_solid(&mesh));
            crate::measure::volume(&mesh).unwrap()
        };
        // profile=0：控制点在弦中点，三个截面采样共线，体积与单段直切一致（切去 0.5·w²·边长）。
        let straight = volume_for(0.0);
        assert!((straight - 0.995).abs() < 1e-9, "直弦体积 {straight}");
        let round = volume_for(0.5);
        let bulged = volume_for(1.0);
        assert!(bulged < round && round < straight, "profile 外凸程度应单调影响体积");
    }

    #[test]
    fn multi_segment_three_edges_at_one_vertex_expands_the_corner_cap() {
        let mesh0 = cube();
        let hmesh = HalfedgeMesh::build(&mesh0).unwrap();
        let vertices = hmesh.edge_vertices(0).unwrap();
        let fan = vertex_fan(&hmesh, vertices.0).unwrap();
        let edges: Vec<u32> = fan.iter().map(|&h| hmesh.edge_of(h).unwrap()).collect();
        let mut mesh = mesh0.clone();
        let result = Bevel
            .apply(
                &mut mesh,
                &selection_of(SelectMode::Edge, &edges),
                &BevelParams {
                    width: 0.1,
                    segments: 2,
                    profile: 0.5,
                    target: BevelTarget::Edges,
                    ..BevelParams::default()
                },
            )
            .unwrap();
        // 3 条边 × 2 段 = 6 个四边条带；中心角盖由 3 角点 + 3 中间点扩成六边形。
        assert_eq!(result.created_faces.len(), 6 + 1 + 3, "3 个远端各有一个三角端帽");
        let central_cap = result
            .created_faces
            .iter()
            .find(|&&id| mesh.face(id).unwrap().len() == 6)
            .expect("应存在一个六边形中心角盖");
        assert_eq!(mesh.face(*central_cap).unwrap().len(), 6);
        assert!(is_solid(&mesh), "多段三边倒角后仍闭合流形");
        crate::validate::validate(&mesh).unwrap();
    }
}
