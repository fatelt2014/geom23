//! 输入优先级分层。
//!
//! 契约 `input_capture` 只给了载体 [`InputPriority`] 与一句口径：
//! 「**小的先拿**：工具层 < 场景层 < UI 覆盖层 < 模态」。本模块把这句话落成四个常量，
//! 并提供「多个候选里谁先拿」的选择函数。数值本身是本层约定，
//! 上一层（产品）可在自己的工具层里用更小的值插队 —— 只要仍比场景层小。

use geom23_contracts::input_capture::{InputPriority, OwnerId};

use crate::view::ViewKind;

/// 工具层：gizmo、笔刷、Overlay 手柄。最先生效。
pub const TOOL: InputPriority = InputPriority(100);
/// 场景层：Canvas2D 与 Viewport3D 的内容。
pub const SCENE: InputPriority = InputPriority(200);
/// UI 覆盖层：面板、按钮、输入框。
pub const UI: InputPriority = InputPriority(300);
/// 模态：非空时只有栈顶收输入（契约 `ModalLayer`）。
pub const MODAL: InputPriority = InputPriority(400);

/// 视图种类所在的分层。两种视图的内容都在场景层，UI 覆盖层由上层自己声明。
pub const fn of_kind(kind: ViewKind) -> InputPriority {
    match kind {
        ViewKind::Canvas2D | ViewKind::Viewport3D => SCENE,
    }
}

/// 一条候选归属：谁、在哪一层。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claim {
    /// 分层。
    pub priority: InputPriority,
    /// 归属方。
    pub owner: OwnerId,
}

impl Claim {
    /// 显式声明。
    pub const fn new(priority: InputPriority, owner: OwnerId) -> Self {
        Self { priority, owner }
    }

    /// 按视图种类声明：两种视图都落在场景层。
    pub const fn of_kind(kind: ViewKind, owner: OwnerId) -> Self {
        Self::new(of_kind(kind), owner)
    }
}

/// 从候选里挑先拿的一方：**优先级数值最小者**；同优先级按给定顺序取先出现的那个。
pub fn pick(candidates: &[(InputPriority, OwnerId)]) -> Option<OwnerId> {
    let mut best: Option<(InputPriority, OwnerId)> = None;
    for (priority, owner) in candidates {
        match best {
            Some((current, _)) if current <= *priority => {}
            _ => best = Some((*priority, *owner)),
        }
    }
    best.map(|(_, owner)| owner)
}

/// 从候选里挑先拿的一方（带层信息的版本），返回整条候选。
pub fn pick_claim(candidates: &[Claim]) -> Option<Claim> {
    let mut best: Option<Claim> = None;
    for claim in candidates {
        match best {
            Some(current) if current.priority <= claim.priority => {}
            _ => best = Some(*claim),
        }
    }
    best
}

/// 分层的可读名字，写日志用。
pub fn name(priority: InputPriority) -> &'static str {
    if priority == TOOL {
        "tool"
    } else if priority == SCENE {
        "scene"
    } else if priority == UI {
        "ui"
    } else if priority == MODAL {
        "modal"
    } else {
        "custom"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_are_ordered_tool_scene_ui_modal() {
        assert!(TOOL < SCENE && SCENE < UI && UI < MODAL);
        assert_eq!(name(TOOL), "tool");
        assert_eq!(name(SCENE), "scene");
        assert_eq!(name(UI), "ui");
        assert_eq!(name(MODAL), "modal");
        assert_eq!(name(InputPriority(7)), "custom");
    }

    #[test]
    fn both_view_kinds_are_scene_layer() {
        assert_eq!(of_kind(ViewKind::Canvas2D), SCENE);
        assert_eq!(of_kind(ViewKind::Viewport3D), SCENE);
    }

    #[test]
    fn pick_takes_the_smallest_and_keeps_order_on_ties() {
        let candidates = [(UI, OwnerId(1)), (TOOL, OwnerId(2)), (SCENE, OwnerId(3))];
        assert_eq!(pick(&candidates), Some(OwnerId(2)));
        // 同优先级：先出现者胜，不因「后挂的在上」而反过来
        let ties = [(SCENE, OwnerId(4)), (SCENE, OwnerId(5))];
        assert_eq!(pick(&ties), Some(OwnerId(4)));
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn claims_carry_the_layer_along_with_the_owner() {
        let claims = [
            Claim::of_kind(ViewKind::Viewport3D, OwnerId(1)),
            Claim::new(TOOL, OwnerId(2)),
        ];
        let chosen = pick_claim(&claims).expect("有候选");
        assert_eq!(chosen.owner, OwnerId(2), "工具层先拿");
        assert_eq!(chosen.priority, TOOL);
        // 同层时先出现者胜
        let ties = [Claim::new(UI, OwnerId(7)), Claim::new(UI, OwnerId(8))];
        assert_eq!(pick_claim(&ties).map(|claim| claim.owner), Some(OwnerId(7)));
        assert_eq!(pick_claim(&[]), None);
    }
}
