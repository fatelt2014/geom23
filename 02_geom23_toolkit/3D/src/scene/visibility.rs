// USD 符合性待核：未过契约 §21 三闸
//! 是什么：可见性与用途（USD `visibility` / `purpose`）：有效值沿父链求。
//! 参数和返回：`effective_visible(stage, time)` / `is_visible(stage, id, time)`。
//! 一般用法：有效可见 = 父链与（V1 / 6.1）；不可见节点仍求变换（6.3）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§6（V1–V5）、§17 J12。

use geom23_usd::{ForwardCache, NodeId, Stage};

/// 全舞台在 `time` 的有效可见性（与 `stage.nodes` 同长）。
pub fn effective_visible(stage: &Stage, time: f64) -> Vec<bool> {
    let mut cache = ForwardCache::new(stage.nodes.len());
    cache.update(&stage.nodes, time);
    cache.visible
}

/// 单个节点的有效可见性；越界返回 `false`。
pub fn is_visible(stage: &Stage, id: NodeId, time: f64) -> bool {
    let mut cache = ForwardCache::new(stage.nodes.len());
    cache.update(&stage.nodes, time);
    cache.visible.get(id.index()).copied().unwrap_or(false)
}
