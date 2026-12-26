//! 仲裁器：实现契约 `input_capture::InputArbiter`。
//!
//! 契约把「谁先拿事件、拖动时事件归谁、键盘焦点在谁、模态层挡不挡」四件事的**类型**
//! 给全了，但把**状态**留给实现方（契约原话：「内核每帧向它问一次去向，
//! 不自己维护捕获状态」）。这里就是那份状态：
//!
//! * 捕获表：一个指针一条记录，重复捕获以后者为准；
//! * 焦点：至多一个持有者，带「是否需要文本输入」（为真时平台侧才起 IME）；
//! * 模态栈：非空时栈顶之外的所有方都收不到输入。
//!
//! 判定顺序固定为 **捕获 → 模态 → 命中**（与契约注释的三条规则一致）：
//! 已捕获的指针，后续事件直达捕获方，不再走命中测试。

use geom23_contracts::input::PointerId;
use geom23_contracts::input_capture::{
    InputArbiter, InputRoute, KeyboardFocus, ModalLayer, OwnerId, PointerCapture,
};

use crate::priority::Claim;

/// 输入仲裁器。
#[derive(Clone, Debug, Default)]
pub struct Arbiter {
    captures: Vec<PointerCapture>,
    focus: Option<KeyboardFocus>,
    modals: Vec<ModalLayer>,
}

impl Arbiter {
    /// 空仲裁器：无捕获、无焦点、无模态。
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前捕获条数。
    pub fn capture_count(&self) -> usize {
        self.captures.len()
    }

    /// 模态栈深度。
    pub fn modal_depth(&self) -> usize {
        self.modals.len()
    }

    /// 栈顶模态层。
    pub fn top_modal(&self) -> Option<ModalLayer> {
        self.modals.last().copied()
    }

    /// 栈顶模态层声明了「Esc 等同取消」时，返回它的归属方。
    pub fn dismiss_on_escape(&self) -> Option<OwnerId> {
        self.modals
            .last()
            .filter(|layer| layer.dismiss_on_escape)
            .map(|layer| layer.owner)
    }

    /// 清空全部状态（窗口重建、应用切后台时用）。
    pub fn clear(&mut self) {
        self.captures.clear();
        self.focus = None;
        self.modals.clear();
    }

    /// 某个归属方是否正被捕获、或持有焦点、或在模态栈里。
    pub fn is_engaged(&self, owner: OwnerId) -> bool {
        self.captures.iter().any(|entry| entry.owner == owner)
            || self.focus.is_some_and(|focus| focus.owner == owner)
            || self.modals.iter().any(|layer| layer.owner == owner)
    }

    /// 当前所有捕获（按建立顺序）。
    pub fn captures(&self) -> &[PointerCapture] {
        &self.captures
    }

    /// 某个归属方消失时（视图卸载、面板关闭）清掉它留下的状态：
    /// 释放它的捕获、清掉它的焦点、从模态栈里摘掉它的层。
    ///
    /// 不清的话，指针会被一个已经不存在的方一直捕获 —— 拖动就再也点不到别处。
    pub fn release_owner(&mut self, owner: OwnerId) -> bool {
        let before = self.captures.len() + self.modals.len() + usize::from(self.focus.is_some());
        self.captures.retain(|entry| entry.owner != owner);
        if self.focus.is_some_and(|focus| focus.owner == owner) {
            self.focus = None;
        }
        self.modals.retain(|layer| layer.owner != owner);
        let after = self.captures.len() + self.modals.len() + usize::from(self.focus.is_some());
        before != after
    }

    /// 按「候选分层」定指针去向：没有捕获、也没有模态时，谁在更靠前的层谁拿。
    ///
    /// 候选由调用方按命中顺序给出（本层按 `z` 升序），同层先给者胜（契约「小的先拿」）。
    pub fn route_claims(&self, pointer: PointerId, claims: &[Claim]) -> InputRoute {
        let top_claim = claim_pick(claims);
        self.route_pointer(pointer, top_claim.map(|claim| claim.owner))
    }
}

/// 从候选里挑先拿的一方（转 [`priority::pick_claim`](crate::priority::pick_claim)）。
fn claim_pick(claims: &[Claim]) -> Option<Claim> {
    crate::priority::pick_claim(claims)
}

impl InputArbiter for Arbiter {
    fn capture(&mut self, pointer: PointerId, owner: OwnerId) {
        match self
            .captures
            .iter_mut()
            .find(|entry| entry.pointer == pointer)
        {
            Some(entry) => entry.owner = owner,
            None => self.captures.push(PointerCapture { pointer, owner }),
        }
    }

    fn release(&mut self, pointer: PointerId) {
        self.captures.retain(|entry| entry.pointer != pointer);
    }

    fn capture_of(&self, pointer: PointerId) -> Option<OwnerId> {
        self.captures
            .iter()
            .find(|entry| entry.pointer == pointer)
            .map(|entry| entry.owner)
    }

    fn set_focus(&mut self, focus: Option<KeyboardFocus>) {
        self.focus = focus;
    }

    fn focus(&self) -> Option<KeyboardFocus> {
        self.focus
    }

    fn push_modal(&mut self, layer: ModalLayer) {
        self.modals.push(layer);
    }

    fn pop_modal(&mut self) {
        self.modals.pop();
    }

    fn route_pointer(&self, pointer: PointerId, hit: Option<OwnerId>) -> InputRoute {
        let captured = self.capture_of(pointer);
        if let Some(top) = self.modals.last() {
            return match captured {
                // 模态自己拖东西时照常直达
                Some(owner) if owner == top.owner => InputRoute::Captured(owner),
                _ => InputRoute::Blocked(top.owner),
            };
        }
        if let Some(owner) = captured {
            return InputRoute::Captured(owner);
        }
        match hit {
            Some(owner) => InputRoute::Hit(owner),
            None => InputRoute::Unhandled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer(raw: u32) -> PointerId {
        PointerId(raw)
    }

    #[test]
    fn capture_takes_the_latest_owner_and_release_clears_it() {
        let mut arbiter = Arbiter::new();
        arbiter.capture(pointer(1), OwnerId(10));
        arbiter.capture(pointer(1), OwnerId(11));
        assert_eq!(arbiter.capture_of(pointer(1)), Some(OwnerId(11)));
        assert_eq!(arbiter.capture_count(), 1, "同一指针只留一条");
        arbiter.release(pointer(1));
        assert_eq!(arbiter.capture_of(pointer(1)), None);
        assert_eq!(arbiter.capture_count(), 0);
    }

    #[test]
    fn route_prefers_capture_then_modal_then_hit() {
        let mut arbiter = Arbiter::new();
        // 1. 无捕获：按命中
        assert_eq!(
            arbiter.route_pointer(pointer(1), Some(OwnerId(5))),
            InputRoute::Hit(OwnerId(5))
        );
        assert_eq!(
            arbiter.route_pointer(pointer(1), None),
            InputRoute::Unhandled
        );
        // 2. 有捕获：直达捕获方，命中结果被忽略
        arbiter.capture(pointer(1), OwnerId(7));
        assert_eq!(
            arbiter.route_pointer(pointer(1), Some(OwnerId(5))),
            InputRoute::Captured(OwnerId(7))
        );
        // 3. 模态压栈：栈顶之外一律拦下
        arbiter.push_modal(ModalLayer {
            owner: OwnerId(9),
            dismiss_on_escape: true,
        });
        assert_eq!(
            arbiter.route_pointer(pointer(1), Some(OwnerId(5))),
            InputRoute::Blocked(OwnerId(9))
        );
        // 模态自己捕获的指针照常直达
        arbiter.capture(pointer(2), OwnerId(9));
        assert_eq!(
            arbiter.route_pointer(pointer(2), None),
            InputRoute::Captured(OwnerId(9))
        );
        // 弹栈后恢复
        arbiter.pop_modal();
        assert_eq!(arbiter.modal_depth(), 0);
        assert_eq!(
            arbiter.route_pointer(pointer(1), Some(OwnerId(5))),
            InputRoute::Captured(OwnerId(7))
        );
    }

    #[test]
    fn release_owner_drops_capture_focus_and_modal_of_that_owner_only() {
        let mut arbiter = Arbiter::new();
        arbiter.capture(pointer(1), OwnerId(4));
        arbiter.capture(pointer(2), OwnerId(5));
        arbiter.set_focus(Some(KeyboardFocus {
            owner: OwnerId(4),
            text_input: false,
        }));
        arbiter.push_modal(ModalLayer {
            owner: OwnerId(4),
            dismiss_on_escape: true,
        });
        arbiter.push_modal(ModalLayer {
            owner: OwnerId(6),
            dismiss_on_escape: false,
        });
        assert!(arbiter.release_owner(OwnerId(4)));
        assert_eq!(arbiter.capture_of(pointer(1)), None, "捕获被清");
        assert_eq!(
            arbiter.capture_of(pointer(2)),
            Some(OwnerId(5)),
            "别人不受影响"
        );
        assert_eq!(arbiter.focus(), None, "焦点被清");
        assert_eq!(arbiter.modal_depth(), 1, "只摘掉它那一层");
        assert_eq!(
            arbiter.top_modal().map(|layer| layer.owner),
            Some(OwnerId(6))
        );
        assert_eq!(arbiter.captures().len(), 1);
        assert!(!arbiter.release_owner(OwnerId(4)), "已无状态可清");
    }

    #[test]
    fn route_claims_lets_the_earliest_layer_take_it() {
        let mut arbiter = Arbiter::new();
        let claims = [
            Claim::of_kind(crate::view::ViewKind::Canvas2D, OwnerId(1)),
            Claim::new(crate::priority::TOOL, OwnerId(2)),
        ];
        assert_eq!(
            arbiter.route_claims(pointer(1), &claims),
            InputRoute::Hit(OwnerId(2))
        );
        assert_eq!(arbiter.route_claims(pointer(1), &[]), InputRoute::Unhandled);
        arbiter.capture(pointer(1), OwnerId(3));
        assert_eq!(
            arbiter.route_claims(pointer(1), &claims),
            InputRoute::Captured(OwnerId(3)),
            "捕获优先于分层"
        );
    }

    #[test]
    fn focus_and_escape_helpers() {
        let mut arbiter = Arbiter::new();
        assert_eq!(arbiter.focus(), None);
        arbiter.set_focus(Some(KeyboardFocus {
            owner: OwnerId(3),
            text_input: true,
        }));
        assert_eq!(
            arbiter.focus(),
            Some(KeyboardFocus {
                owner: OwnerId(3),
                text_input: true
            })
        );
        assert!(arbiter.is_engaged(OwnerId(3)));

        assert_eq!(arbiter.dismiss_on_escape(), None, "没有模态就没有 Esc 语义");
        arbiter.push_modal(ModalLayer {
            owner: OwnerId(8),
            dismiss_on_escape: false,
        });
        assert_eq!(arbiter.dismiss_on_escape(), None);
        arbiter.push_modal(ModalLayer {
            owner: OwnerId(9),
            dismiss_on_escape: true,
        });
        assert_eq!(arbiter.dismiss_on_escape(), Some(OwnerId(9)));
        assert_eq!(
            arbiter.top_modal().map(|layer| layer.owner),
            Some(OwnerId(9))
        );

        arbiter.set_focus(None);
        arbiter.clear();
        assert_eq!(arbiter.modal_depth(), 0);
        assert_eq!(arbiter.focus(), None);
        assert_eq!(arbiter.capture_count(), 0);
        assert!(!arbiter.is_engaged(OwnerId(9)));
    }
}
