// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §9 绑定（`material:binding` 关系）与求有效绑定。
//! 参数和返回：`Binding`；`resolve_binding(node, subset, stage, purpose)`。
//! 一般用法：绑定是关系不是字段；求法「先子集、再自身、再父链，同级取强度大的」。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§9（B1–B6 / 9.1–9.3）、§17 J16。

use crate::geom::Subset;
use crate::stage::{Node, Stage};
use crate::types::{MaterialId, Purpose};

/// 材质绑定（关系）。多个共存时按「用途 + 强度」择一（§9）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Binding {
    /// 目标材质。
    pub material: MaterialId,
    /// 生效用途。
    pub purpose: Purpose,
    /// 强度：1.0 = 强于后代，0.0 = 弱于后代。
    pub strength: f32,
}

impl Binding {
    /// 弱于后代（默认）。
    pub const fn weaker(material: MaterialId, purpose: Purpose) -> Self {
        Self {
            material,
            purpose,
            strength: 0.0,
        }
    }

    /// 强于后代。
    pub const fn stronger(material: MaterialId, purpose: Purpose) -> Self {
        Self {
            material,
            purpose,
            strength: 1.0,
        }
    }

    pub const fn with_strength(mut self, strength: f32) -> Self {
        self.strength = strength;
        self
    }
}

fn best_on_node(node: &Node, purpose: Purpose) -> Option<Binding> {
    node.bindings
        .iter()
        .filter(|b| b.purpose == purpose)
        // 同级取强度大的；相等时取先写的（稳定）。
        .fold(None, |acc: Option<Binding>, b| match acc {
            Some(cur) if cur.strength >= b.strength => Some(cur),
            _ => Some(*b),
        })
}

/// 求有效绑定：先子集、再自身、再父链；同级取强度大的（B5 / B6）。
/// 返回的材质一定存在于 `stage.materials`（J16 的运行时保护）；无绑定返回 `None`，
/// 调用方必须记 `usd.warn.material.missing`（9.1）。
pub fn resolve_binding(
    node: &Node,
    subset: Option<&Subset>,
    stage: &Stage,
    purpose: Purpose,
) -> Option<MaterialId> {
    // B5：子集上的绑定强于整体绑定。
    if let Some(m) = subset.and_then(|s| s.material) {
        if stage.materials.get(m.index()).is_some() {
            return Some(m);
        }
    }
    let mut best: Option<Binding> = best_on_node(node, purpose);
    let mut cursor = node.parent;
    while let Some(pi) = cursor {
        let Some(parent) = stage.nodes.get(pi as usize) else {
            break;
        };
        if let Some(b) = best_on_node(parent, purpose) {
            // 沿父链取最强：只有严格更强的祖先才覆盖（同级保持更近的）。
            if best.is_none_or(|cur| b.strength > cur.strength) {
                best = Some(b);
            }
            if b.strength >= 1.0 {
                break;
            }
        }
        cursor = parent.parent;
    }
    let b = best?;
    if stage.materials.get(b.material.index()).is_some() {
        Some(b.material)
    } else {
        None
    }
}
