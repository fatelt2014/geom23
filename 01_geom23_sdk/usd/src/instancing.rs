// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §22 实例与集合：`Instancing` / `Instancer` / `CollectionRef` / `Collection`。
//! 参数和返回：实例是语义不是优化；点实例器五条数组等长（J20）；集合是平铺数组、并集语义。
//! 一般用法：上万实例必须保留 instancer，禁止展平成 N 个 Mesh prim（22.9）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§22（22.1–22.20）、§17 J19–J22。

use crate::diag::Diagnostics;
use crate::stage::Stage;
use crate::types::{
    Animated, ColorLinear, NodeId, Point3, ScenePath, Token, Vector3,
};

/// 原型必须落在的根路径（22.1 / J19）。
pub const PROTOTYPES_ROOT: &str = "/World/Prototypes";

/// 实例化方式。两种形态 USD 都有标准表达；用「复制节点」代替是禁止的（§22）。
#[derive(Clone, Debug, PartialEq)]
pub enum Instancing {
    /// 单 prim 实例：`instanceable = true`，原型在同文件内。
    Prim {
        /// 原型路径，必须落在 `/World/Prototypes` 下。
        prototype: ScenePath,
    },
    /// 点实例器：一处声明 N 个实例。
    Instancer(InstancerId),
}

// 说明：`InstancerId` 在 `types` 里定义；这里用 `use` 引入。
use crate::types::InstancerId;

/// 点实例器。除 `invisible_ids` 外，所有数组等长 = 实例数（§22）。
#[derive(Clone, Debug, PartialEq)]
pub struct Instancer {
    pub path: ScenePath,
    /// 原型节点列表，次序即 `proto_indices` 的取值域。USD: `rel prototypes`。
    pub prototypes: Vec<NodeId>,
    /// 每个实例用哪个原型，值必须 `< prototypes.len()`。USD: `protoIndices`。
    pub proto_indices: Vec<u32>,
    /// 位置，实例器局部空间，米。USD: `positions`（`point3f[]`）。
    pub positions: Animated<Vec<Point3>>,
    /// 朝向，四元数 `(w, x, y, z)`，必须归一；缺省全为单位四元数。
    pub orientations: Animated<Vec<[f32; 4]>>,
    /// 缩放，缺省全 `(1,1,1)`。变换顺序：先缩放、再旋转、再平移。
    pub scales: Animated<Vec<Vector3>>,
    /// 稳定 id，缺省 = 下标且导出不写。USD: `ids`（`int64[]`）。
    pub ids: Option<Vec<i64>>,
    /// 被隐藏的实例 **id**（不是下标）。USD: `invisibleIds`（`int64[]`）。
    pub invisible_ids: Vec<i64>,
}

impl Instancer {
    /// 实例数：取 `proto_indices` 的长度（其余数组必须等长，J20）。
    pub fn instance_count(&self) -> usize {
        self.proto_indices.len()
    }

    /// 第 i 个实例的稳定 id：`ids` 缺省时为下标（22.7）。
    pub fn id_of(&self, i: usize) -> Option<i64> {
        match &self.ids {
            Some(v) => v.get(i).copied(),
            None => (i < self.instance_count()).then_some(i as i64),
        }
    }

    /// 取某条数组在给定时间的长度（`Animated::Samples` 用首个值，跨数组等长由 J20 约束）。
    fn len_of_positions(&self) -> usize {
        match &self.positions {
            Animated::Const(v) => v.len(),
            Animated::Samples { values, .. } => values.first().map_or(0, |v| v.len()),
        }
    }

    fn len_of_orientations(&self) -> usize {
        match &self.orientations {
            Animated::Const(v) => v.len(),
            Animated::Samples { values, .. } => values.first().map_or(0, |v| v.len()),
        }
    }

    fn len_of_scales(&self) -> usize {
        match &self.scales {
            Animated::Const(v) => v.len(),
            Animated::Samples { values, .. } => values.first().map_or(0, |v| v.len()),
        }
    }

    /// 校验 J20（五条数组等长 / proto_indices < prototypes.len()）、J21（invisible_ids 是 id 域）、
    /// J19（原型节点存在且位于 `/World/Prototypes` 下），以及 22.4（不等长 Fatal）。
    pub fn validate(&self, stage: &Stage, diags: &mut Diagnostics) -> bool {
        let mut ok = true;
        let path = self.path.as_str();
        let n = self.instance_count();
        if self.len_of_positions() != n
            || self.len_of_orientations() != n
            || self.len_of_scales() != n
            || self.ids.as_ref().is_some_and(|v| v.len() != n)
        {
            ok = false;
            diags.fatal(
                "usd.err.instance.arrays",
                path,
                format!(
                    "instancer arrays differ in length (proto={n}, pos={}, orient={}, scale={}, ids={})",
                    self.len_of_positions(),
                    self.len_of_orientations(),
                    self.len_of_scales(),
                    self.ids.as_ref().map_or(n, |v| v.len())
                ),
            );
        }
        if let Some(&bad) = self.proto_indices.iter().find(|&&i| i as usize >= self.prototypes.len()) {
            ok = false;
            diags.fatal(
                "usd.err.instance.proto_index",
                path,
                format!("proto index {bad} >= prototype count {}", self.prototypes.len()),
            );
        }
        for &pid in &self.prototypes {
            match stage.nodes.get(pid.index()) {
                None => {
                    ok = false;
                    diags.recoverable(
                        "usd.warn.instance.prototype_missing",
                        path,
                        format!("prototype node {} does not exist", pid.0),
                    );
                }
                Some(node) if !node.path.as_str().starts_with(PROTOTYPES_ROOT) => {
                    ok = false;
                    diags.recoverable(
                        "usd.err.instance.prototype_path",
                        path,
                        format!("prototype {} must live under {PROTOTYPES_ROOT}", node.path),
                    );
                }
                _ => {}
            }
        }
        // 22.5 零四元数按单位四元数处理 + 诊断；这里只校验长度与归一化提醒。
        if let Animated::Const(list) = &self.orientations {
            for (i, q) in list.iter().enumerate() {
                let len2 = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
                if len2 == 0.0 {
                    diags.recoverable(
                        "usd.warn.instance.orientation_zero",
                        path,
                        format!("instance {i} has zero quaternion; treated as identity"),
                    );
                } else if (len2 - 1.0).abs() > 1e-4 {
                    diags.recoverable(
                        "usd.warn.instance.orientation_unnormalized",
                        path,
                        format!("instance {i} quaternion is not normalized (len²={len2})"),
                    );
                }
            }
        }
        // J21 / 22.6：invisible_ids 是 id 域，不是下标。
        let ids: Vec<i64> = (0..n).filter_map(|i| self.id_of(i)).collect();
        for &inv in &self.invisible_ids {
            if !ids.contains(&inv) {
                ok = false;
                diags.recoverable(
                    "usd.err.instance.invisible_id",
                    path,
                    format!("invisibleIds entry {inv} is not any instance id"),
                );
            }
        }
        ok
    }

    /// 某实例是否可见（按 id 查 invisibleIds，22.6）。
    pub fn is_visible(&self, i: usize) -> bool {
        match self.id_of(i) {
            Some(id) => !self.invisible_ids.contains(&id),
            None => false,
        }
    }

    /// 22.8：组合顺序 `T(position) · R(orientation) · S(scale)`，局部矩阵。
    pub fn instance_matrix(&self, i: usize, time: f64) -> Option<geom23_core::math::Mat4> {
        let n = self.instance_count();
        if i >= n {
            return None;
        }
        let (pos, ori, scl) = match (&self.positions, &self.orientations, &self.scales) {
            (Animated::Const(p), Animated::Const(o), Animated::Const(s)) => {
                (p.get(i)?.0, *o.get(i)?, s.get(i)?.0)
            }
            _ => {
                let p = match &self.positions {
                    Animated::Const(v) => v.get(i)?.0,
                    Animated::Samples { values, .. } => values.first()?.get(i)?.0,
                };
                let o = match &self.orientations {
                    Animated::Const(v) => *v.get(i)?,
                    Animated::Samples { values, .. } => *values.first()?.get(i)?,
                };
                let s = match &self.scales {
                    Animated::Const(v) => v.get(i)?.0,
                    Animated::Samples { values, .. } => values.first()?.get(i)?.0,
                };
                ((p), o, s)
            }
        };
        let _ = time;
        // 四元数 (w, x, y, z) → 归一化；零四元数按单位处理（22.5）。
        let len2 = ori[0] * ori[0] + ori[1] * ori[1] + ori[2] * ori[2] + ori[3] * ori[3];
        let norm = if len2 > 0.0 { len2.sqrt() } else { 1.0 };
        let (w, x, y, z) = if len2 > 0.0 {
            (ori[0] / norm, ori[1] / norm, ori[2] / norm, ori[3] / norm)
        } else {
            (1.0, 0.0, 0.0, 0.0)
        };
        // 旋转矩阵（列向量约定）：core 的 `Quat::new` 是 (x, y, z, w)。
        let q = geom23_core::math::Quat::new(x, y, z, w);
        let r = geom23_core::math::Mat4::from_quat(q);
        let t = geom23_core::math::Mat4::translation(pos);
        let s = geom23_core::math::Mat4::scale_non_uniform(scl);
        Some(t * r * s)
    }
}

/// 集合成员。三种形态对应 USD 的三种 target（§22）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectionRef {
    /// 整个 prim。子树是否算成员由 `expand_includes` 决定。
    Prim(ScenePath),
    /// 属性路径（`prim.attr`）。
    Property(ScenePath),
    /// 元素级子集（我们只在材质绑定上用）。
    Subset { prim: ScenePath, subset: Token },
}

impl CollectionRef {
    /// 引用的 prim 路径（所有形态都指向一个 prim）。
    pub fn prim_path(&self) -> &ScenePath {
        match self {
            Self::Prim(p) => p,
            Self::Property(p) => p,
            Self::Subset { prim, .. } => prim,
        }
    }
}

/// 标准集合。`name` 同时是 `CollectionAPI` 的实例名（§22）。
#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    /// 实例名：`lightLink` / `shadowLink` / `materialBind` / `renderVisibility`。
    pub name: Token,
    /// 包含关系。**平铺路径数组，语义是并集**——不是矩阵、不是交集。
    pub includes: Vec<CollectionRef>,
    /// 排除关系，语义同上；最终成员 = 展开(includes) − 展开(excludes)。
    pub excludes: Vec<CollectionRef>,
    /// 是否把 `Prim` 引用递归展开到子 prim。USD: `expandIncludes`。
    pub expand_includes: bool,
    /// 是否把集合所有者自身算作成员。USD: `includeRoot`。
    pub include_root: bool,
}

impl Collection {
    pub fn new(name: &str) -> Self {
        Self {
            name: Token::intern(name),
            includes: Vec::new(),
            excludes: Vec::new(),
            expand_includes: false,
            include_root: false,
        }
    }

    /// 灯链接集合（22.16 / 22.17）。
    pub fn light_link() -> Self {
        Self::new("lightLink")
    }

    /// 校验成员路径存在（J22 / 22.20）；悬空成员剔除并记 `usd.warn.collection.stale`。
    /// 返回被剔除的成员数。
    pub fn prune_stale(&mut self, stage: &Stage, diags: &mut Diagnostics) -> usize {
        let mut removed = 0;
        let keeps = |r: &CollectionRef| stage.find_node(r.prim_path()).is_some();
        let before = self.includes.len() + self.excludes.len();
        for r in &self.includes {
            if !keeps(r) {
                diags.recoverable(
                    "usd.warn.collection.stale",
                    r.prim_path().as_str(),
                    format!("collection {} includes a missing prim", self.name),
                );
            }
        }
        for r in &self.excludes {
            if !keeps(r) {
                diags.recoverable(
                    "usd.warn.collection.stale",
                    r.prim_path().as_str(),
                    format!("collection {} excludes a missing prim", self.name),
                );
            }
        }
        self.includes.retain(keeps);
        self.excludes.retain(keeps);
        removed += before - (self.includes.len() + self.excludes.len());
        removed
    }

    /// 展开后的成员节点集合（含 `expand_includes` 的子树展开；`include_root` 由调用方传 owner）。
    /// 结果按 `stage.nodes` 顺序（22.20 幂等）。
    pub fn members(&self, stage: &Stage, owner: Option<NodeId>) -> Vec<NodeId> {
        let mut mark = vec![false; stage.nodes.len()];
        if self.include_root {
            if let Some(o) = owner {
                if let Some(node) = stage.nodes.get(o.index()) {
                    mark_subtree(stage, o, &mut mark);
                    let _ = node;
                }
            }
        }
        for r in &self.includes {
            for (i, node) in stage.nodes.iter().enumerate() {
                let match_prim = if self.expand_includes {
                    r.prim_path() == &node.path || r.prim_path().is_ancestor_of(&node.path)
                } else {
                    r.prim_path() == &node.path
                };
                if match_prim {
                    mark[i] = true;
                }
            }
        }
        for r in &self.excludes {
            for (i, node) in stage.nodes.iter().enumerate() {
                let match_prim = if self.expand_includes {
                    r.prim_path() == &node.path || r.prim_path().is_ancestor_of(&node.path)
                } else {
                    r.prim_path() == &node.path
                };
                if match_prim {
                    mark[i] = false;
                }
            }
        }
        mark.iter()
            .enumerate()
            .filter(|(_, m)| **m)
            .map(|(i, _)| NodeId(i as u32))
            .collect()
    }
}

fn mark_subtree(stage: &Stage, root: NodeId, mark: &mut [bool]) {
    let Some(node) = stage.nodes.get(root.index()) else {
        return;
    };
    for (i, n) in stage.nodes.iter().enumerate() {
        if &n.path == &node.path || node.path.is_ancestor_of(&n.path) {
            mark[i] = true;
        }
    }
}

/// 供外部快速构造一个默认 dome 颜色的辅助（没有贴在规范枚举里，放在这里只做测试/示例用）。
pub fn default_dome_color() -> ColorLinear {
    ColorLinear::new(0.0, 0.0, 0.0)
}
