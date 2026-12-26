//! 一次事件 → 最终去向。
//!
//! 仲裁器只回答「按当前状态该给谁」；这里补上**事件生命周期**的两条规则
//! （契约 `input_capture` 原话）：
//!
//! * 指针 `Up` / `Cancel` 之后必须释放捕获 —— 顺序是先定去向再释放，
//!   这样「抬起」这一下仍然直达原来的捕获方，不会因为释放而漏掉最后一次事件；
//! * 键盘只给焦点持有者，没有焦点就不投递；模态压在栈顶时，除模态自己之外一律拦下。

use geom23_contracts::input::{KeyCode, KeyEvent, KeyState, PointerEvent, PointerId, PointerKind};
use geom23_contracts::input_capture::{InputArbiter, InputRoute, OwnerId};

use crate::arbiter::Arbiter;
use crate::priority::{self, Claim};

/// Esc 的键码（契约 `input::KeyCode` 是裸 `u32`，这里沿用 DOM 键盘值）。
pub const KEY_ESCAPE: KeyCode = KeyCode(27);

/// 指针事件的去向 + 这一次是否顺带释放了捕获。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Routed {
    /// 出事的指针。
    pub pointer: PointerId,
    /// 最终去向。
    pub route: InputRoute,
    /// 本次是否调用了 `release`（`Up` / `Cancel` 且此前确有捕获）。
    pub released: bool,
}

/// 键盘事件的去向 + 这一次是否顺带关掉了模态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRoute {
    /// 最终去向。
    pub route: InputRoute,
    /// 本次是否弹掉了一层模态（Esc 且栈顶声明 `dismiss_on_escape`）。
    pub dismissed: bool,
}

/// 给一次指针事件定去向，并按需释放捕获。
///
/// 只有一条候选时用这个（调用方已经知道谁该拿）；多条候选走
/// [`pointer_claims`]，由分层决定先后。
pub fn pointer(arbiter: &mut Arbiter, event: &PointerEvent, hit: Option<OwnerId>) -> Routed {
    let claims: Vec<Claim> = hit
        .map(|owner| Claim::new(priority::SCENE, owner))
        .into_iter()
        .collect();
    pointer_claims(arbiter, event, &claims)
}

/// 同上，候选带分层：没有捕获、也没有模态时，交给最早的那一层。
pub fn pointer_claims(arbiter: &mut Arbiter, event: &PointerEvent, claims: &[Claim]) -> Routed {
    let ends = matches!(event.kind, PointerKind::Up | PointerKind::Cancel);
    let was_captured = arbiter.capture_of(event.pointer).is_some();
    let route = arbiter.route_claims(event.pointer, claims);
    let mut released = false;
    if ends && was_captured {
        arbiter.release(event.pointer);
        released = true;
    }
    Routed {
        pointer: event.pointer,
        route,
        released,
    }
}

/// 给一次键盘事件定去向：模态栈顶优先，其次焦点，最后无人接收。
///
/// Esc 按下且栈顶声明了 `dismiss_on_escape` 时，这一下**交给栈顶**并弹栈 ——
/// 弹栈放这里而不是上层，是因为「谁收到了这一下」和「弹了哪一层」必须由同一个人说，
/// 否则上层容易漏掉栈顶的那次 `Hit`。
pub fn key(arbiter: &mut Arbiter, event: &KeyEvent) -> KeyRoute {
    if event.key == KEY_ESCAPE && event.state == KeyState::Pressed {
        if let Some(owner) = arbiter.dismiss_on_escape() {
            arbiter.pop_modal();
            return KeyRoute {
                route: InputRoute::Hit(owner),
                dismissed: true,
            };
        }
    }

    let route = if let Some(top) = arbiter.top_modal() {
        let focused = arbiter.focus().map(|focus| focus.owner);
        if focused != Some(top.owner) {
            InputRoute::Blocked(top.owner)
        } else {
            InputRoute::Hit(top.owner)
        }
    } else {
        match arbiter.focus() {
            Some(focus) => InputRoute::Hit(focus.owner),
            None => InputRoute::Unhandled,
        }
    };
    KeyRoute {
        route,
        dismissed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;
    use geom23_contracts::input::{DeviceId, Modifiers};
    use geom23_contracts::input_capture::{KeyboardFocus, ModalLayer};

    fn pointer_event(kind: PointerKind) -> PointerEvent {
        PointerEvent {
            button: geom23_contracts::input::PointerButton::None,
            device: DeviceId(0),
            pointer: PointerId(1),
            kind,
            pos: Point2D { x: 5.0, y: 5.0 },
            pressure: 0.5,
            tilt: Point2D::default(),
            wheel_delta: Point2D::default(),
            time: 0.0,
        }
    }

    fn key_event(key: u32, state: KeyState) -> KeyEvent {
        KeyEvent {
            key: KeyCode(key),
            modifiers: Modifiers::default(),
            state,
            time: 0.0,
        }
    }

    #[test]
    fn up_releases_after_routing_so_the_last_event_still_reaches_the_captor() {
        let mut arbiter = Arbiter::new();
        arbiter.capture(PointerId(1), OwnerId(7));

        let routed = pointer(&mut arbiter, &pointer_event(PointerKind::Up), None);
        assert_eq!(routed.route, InputRoute::Captured(OwnerId(7)));
        assert!(routed.released);
        assert_eq!(arbiter.capture_of(PointerId(1)), None, "抬起后不该留着捕获");
    }

    #[test]
    fn move_never_releases_and_cancel_does() {
        let mut arbiter = Arbiter::new();
        arbiter.capture(PointerId(1), OwnerId(7));
        let routed = pointer(&mut arbiter, &pointer_event(PointerKind::Move), None);
        assert_eq!(routed.route, InputRoute::Captured(OwnerId(7)));
        assert!(!routed.released);

        let routed = pointer(&mut arbiter, &pointer_event(PointerKind::Cancel), None);
        assert_eq!(routed.route, InputRoute::Captured(OwnerId(7)));
        assert!(routed.released);

        // 没有捕获时 Up 不谎报释放
        let routed = pointer(
            &mut arbiter,
            &pointer_event(PointerKind::Up),
            Some(OwnerId(3)),
        );
        assert_eq!(routed.route, InputRoute::Hit(OwnerId(3)));
        assert!(!routed.released);
    }

    #[test]
    fn key_goes_to_focus_and_respects_modal() {
        let mut arbiter = Arbiter::new();
        let plain = key_event(65, KeyState::Pressed);
        assert_eq!(key(&mut arbiter, &plain).route, InputRoute::Unhandled);

        arbiter.set_focus(Some(KeyboardFocus {
            owner: OwnerId(3),
            text_input: false,
        }));
        assert_eq!(key(&mut arbiter, &plain).route, InputRoute::Hit(OwnerId(3)));

        // 模态压栈：焦点在别人身上就被拦下
        arbiter.push_modal(ModalLayer {
            owner: OwnerId(9),
            dismiss_on_escape: true,
        });
        assert_eq!(
            key(&mut arbiter, &plain).route,
            InputRoute::Blocked(OwnerId(9))
        );

        // 焦点搬到模态自己身上后恢复投递
        arbiter.set_focus(Some(KeyboardFocus {
            owner: OwnerId(9),
            text_input: true,
        }));
        assert_eq!(key(&mut arbiter, &plain).route, InputRoute::Hit(OwnerId(9)));
    }

    #[test]
    fn escape_dismisses_the_top_modal_and_tells_both_sides() {
        let mut arbiter = Arbiter::new();
        arbiter.push_modal(ModalLayer {
            owner: OwnerId(9),
            dismiss_on_escape: true,
        });
        arbiter.set_focus(Some(KeyboardFocus {
            owner: OwnerId(3),
            text_input: false,
        }));
        let routed = key(&mut arbiter, &key_event(27, KeyState::Pressed));
        assert_eq!(routed.route, InputRoute::Hit(OwnerId(9)), "Esc 交给模态");
        assert!(routed.dismissed);
        assert_eq!(arbiter.modal_depth(), 0, "栈被弹掉");

        // 弹完之后同一事件不再重复关
        let again = key(&mut arbiter, &key_event(27, KeyState::Pressed));
        assert!(!again.dismissed);
        assert_eq!(again.route, InputRoute::Hit(OwnerId(3)));

        // 栈顶没有声明 Esc 语义时只投递、不弹栈
        arbiter.push_modal(ModalLayer {
            owner: OwnerId(11),
            dismiss_on_escape: false,
        });
        let routed = key(&mut arbiter, &key_event(27, KeyState::Pressed));
        assert!(!routed.dismissed);
        assert_eq!(arbiter.modal_depth(), 1);
    }
}
