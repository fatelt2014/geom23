//! 事件下发（`ui.md` §8）：触摸与鼠标按「按下、移动、抬起」下发，先到最上层的组件，
//! 未被处理时向父组件传递——子组件优先，父组件默认不拦截。
//!
//! 事件形状直接复用契约 `input`（[`PointerEvent`] / [`KeyEvent`]）：本层不另造一套，
//! 坐标已是逻辑单位、Y 向下（`00_doc/00_契约.md` §5 `input`）。
//!
//! TODO(三期)：手势抢占（`PointerKind::Cancel`）、指针捕获与模态（契约 `input_capture`）
//! 要和 `l3_geom23_ui_scene` 的仲裁一起接，见 lib.rs 交接提醒第 4 条。

use geom23_contracts::input::{KeyEvent, PointerEvent, PointerKind};

use crate::id::NodeId;
use crate::tree::ComponentTree;

/// 下发结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dispatch {
    /// 被某个组件处理了。
    Handled(NodeId),
    /// 一路冒泡到根都没人要，落到默认行为（例如没人接的滚轮什么都不做）。
    Unhandled,
    /// 没有命中任何组件（点空白处）。
    Missed,
}

/// 组件侧接事件。
///
/// 返回 `true` 表示已处理，冒泡到此为止；返回 `false` 继续向父组件传。
pub trait UiHandler {
    /// 指针事件。
    fn pointer(&mut self, node: NodeId, event: &PointerEvent) -> bool;

    /// 按键事件。
    fn key(&mut self, node: NodeId, event: &KeyEvent) -> bool;
}

/// 事件分发器：记住当前悬停组件，负责「子优先 + 向上冒泡」。
#[derive(Clone, Debug, Default)]
pub struct Dispatcher {
    hover: Option<NodeId>,
}

impl Dispatcher {
    /// 新建。
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前悬停组件（鼠标 `Move` 落在谁身上）。
    pub fn hover(&self) -> Option<NodeId> {
        self.hover
    }

    /// 指针事件下发：从命中组件开始逐级向父，直到有人处理。
    pub fn pointer(
        &mut self,
        tree: &ComponentTree,
        target: Option<NodeId>,
        event: &PointerEvent,
        handler: &mut dyn UiHandler,
    ) -> Dispatch {
        if event.kind == PointerKind::Move && self.hover != target {
            self.hover = target;
        }
        let Some(mut current) = target else {
            return Dispatch::Missed;
        };
        loop {
            if handler.pointer(current, event) {
                return Dispatch::Handled(current);
            }
            match tree.parent(current) {
                Some(parent) => current = parent,
                None => return Dispatch::Unhandled,
            }
        }
    }

    /// 键盘事件下发：从焦点组件开始逐级向父（焦点在子，快捷键常在祖先）。
    pub fn key(
        &mut self,
        tree: &ComponentTree,
        focus: Option<NodeId>,
        event: &KeyEvent,
        handler: &mut dyn UiHandler,
    ) -> Dispatch {
        let Some(mut current) = focus else {
            return Dispatch::Missed;
        };
        loop {
            if handler.key(current, event) {
                return Dispatch::Handled(current);
            }
            match tree.parent(current) {
                Some(parent) => current = parent,
                None => return Dispatch::Unhandled,
            }
        }
    }
}

/// 按位置找最上层命中的组件：位置表是前序（子在后、更靠上），
/// 所以从后往前找第一个包含该点的最小节点。
pub fn hit_topmost(
    placements: &[crate::place::Placement],
    point: geom23_contracts::base::Point2D,
) -> Option<NodeId> {
    placements
        .iter()
        .rev()
        .find(|placement| placement.contains(point))
        .map(|placement| placement.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::{Point2D, Rect2D};
    use geom23_contracts::input::{DeviceId, Modifiers, PointerId};

    use crate::attr::CommonAttrs;
    use crate::flow::LayoutSpec;
    use crate::place::Placement;
    use crate::tree::{NodeKind, TextRun};

    /// 只接按钮、其余不接的处理器。
    struct ButtonOnly {
        seen: Vec<NodeId>,
    }

    impl UiHandler for ButtonOnly {
        fn pointer(&mut self, node: NodeId, _event: &PointerEvent) -> bool {
            self.seen.push(node);
            false
        }

        fn key(&mut self, node: NodeId, _event: &KeyEvent) -> bool {
            self.seen.push(node);
            false
        }
    }

    fn pointer_event(kind: PointerKind) -> PointerEvent {
        PointerEvent {
            button: geom23_contracts::input::PointerButton::None,
            device: DeviceId(0),
            pointer: PointerId(0),
            kind,
            pos: Point2D { x: 5.0, y: 5.0 },
            pressure: 0.5,
            tilt: Point2D::default(),
            wheel_delta: Point2D::default(),
            time: 0.0,
        }
    }

    fn key_event() -> KeyEvent {
        KeyEvent {
            key: geom23_contracts::input::KeyCode(9),
            modifiers: Modifiers::default(),
            state: geom23_contracts::input::KeyState::Pressed,
            time: 0.0,
        }
    }

    fn tree_with_children() -> (ComponentTree, NodeId, NodeId, NodeId) {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let row = tree.insert(Some(root), NodeKind::Row).unwrap();
        let text = tree
            .insert_with(
                Some(row),
                NodeKind::Text,
                CommonAttrs::default(),
                LayoutSpec::default(),
                Some(TextRun::new(
                    "一二",
                    geom23_contracts::text::TextStyle::new(10.0, 400),
                )),
            )
            .unwrap();
        (tree, root, row, text)
    }

    #[test]
    fn unhandled_pointer_bubbles_to_root() {
        let (tree, root, row, text) = tree_with_children();
        let mut dispatcher = Dispatcher::new();
        let mut handler = ButtonOnly { seen: Vec::new() };
        let result = dispatcher.pointer(
            &tree,
            Some(text),
            &pointer_event(PointerKind::Down),
            &mut handler,
        );
        assert_eq!(result, Dispatch::Unhandled);
        assert_eq!(handler.seen, vec![text, row, root]);
    }

    #[test]
    fn handled_stops_bubbling() {
        struct RowHandler;

        impl UiHandler for RowHandler {
            fn pointer(&mut self, node: NodeId, _event: &PointerEvent) -> bool {
                node.raw() == 1
            }

            fn key(&mut self, _node: NodeId, _event: &KeyEvent) -> bool {
                false
            }
        }

        let (tree, _, row, text) = tree_with_children();
        let mut dispatcher = Dispatcher::new();
        let result = dispatcher.pointer(
            &tree,
            Some(text),
            &pointer_event(PointerKind::Down),
            &mut RowHandler,
        );
        assert_eq!(result, Dispatch::Handled(row));
    }

    #[test]
    fn move_updates_hover_and_miss_is_reported() {
        let (tree, _, _, text) = tree_with_children();
        let mut dispatcher = Dispatcher::new();
        let mut handler = ButtonOnly { seen: Vec::new() };
        dispatcher.pointer(
            &tree,
            Some(text),
            &pointer_event(PointerKind::Move),
            &mut handler,
        );
        assert_eq!(dispatcher.hover(), Some(text));
        assert_eq!(
            dispatcher.pointer(&tree, None, &pointer_event(PointerKind::Down), &mut handler),
            Dispatch::Missed
        );
    }

    #[test]
    fn key_walks_up_from_focus() {
        let (tree, root, row, text) = tree_with_children();
        let mut dispatcher = Dispatcher::new();
        let mut handler = ButtonOnly { seen: Vec::new() };
        dispatcher.key(&tree, Some(text), &key_event(), &mut handler);
        assert_eq!(handler.seen, vec![text, row, root]);
    }

    #[test]
    fn topmost_hit_prefers_later_placements() {
        let placements = vec![
            Placement {
                id: NodeId::new(0),
                rect: Rect2D {
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 100.0,
                },
            },
            Placement {
                id: NodeId::new(1),
                rect: Rect2D {
                    x: 10.0,
                    y: 10.0,
                    width: 20.0,
                    height: 20.0,
                },
            },
        ];
        assert_eq!(
            hit_topmost(&placements, Point2D { x: 15.0, y: 15.0 }),
            Some(NodeId::new(1))
        );
        assert_eq!(
            hit_topmost(&placements, Point2D { x: 80.0, y: 80.0 }),
            Some(NodeId::new(0))
        );
        assert_eq!(hit_topmost(&placements, Point2D { x: -1.0, y: 0.0 }), None);
    }
}
