// USD 符合性待核：未过契约 §21 三闸
//! 是什么：层级查询与遍历（USD Stage 的只读辅助）：祖先、子节点、深度、世界矩阵全表。
//! 参数和返回：`is_ancestor` / `ancestors` / `children` / `depth` / `world_matrices`。
//! 一般用法：树是节点表 + parent 下标（`parent < self`，J1），查询不建第二套树。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§4.1（N1/N2）、§5（T1/T2）、§17 J1。

use geom23_usd::{ForwardCache, NodeId, ScenePath, Stage};
use geom23_core::math::Mat4;

/// 路径 a 是否为 b 的祖先（段边界对齐，§1）。
pub fn is_ancestor(a: &ScenePath, b: &ScenePath) -> bool {
    a.is_ancestor_of(b)
}

/// 节点 i 的祖先链（从近到远，不含自身）。
pub fn ancestors(stage: &Stage, id: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut cursor = stage.nodes.get(id.index()).and_then(|n| n.parent);
    while let Some(p) = cursor {
        out.push(NodeId(p));
        cursor = stage.nodes.get(p as usize).and_then(|n| n.parent);
    }
    out
}

/// 直接子节点（按 `nodes` 顺序，§4.3.2）。
pub fn children(stage: &Stage, id: NodeId) -> Vec<NodeId> {
    stage
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.parent == Some(id.0))
        .map(|(i, _)| NodeId(i as u32))
        .collect()
}

/// 节点深度（根为 0）。
pub fn depth(stage: &Stage, id: NodeId) -> usize {
    ancestors(stage, id).len()
}

/// 全舞台在 `time` 的世界矩阵（一次前向遍历，§5.3 / §16.1）。与 `stage.nodes` 同长（J11）。
pub fn world_matrices(stage: &Stage, time: f64) -> Vec<Mat4> {
    let mut cache = ForwardCache::new(stage.nodes.len());
    cache.update(&stage.nodes, time);
    (0..stage.nodes.len())
        .map(|i| cache.xform.world(i as u32))
        .collect()
}
