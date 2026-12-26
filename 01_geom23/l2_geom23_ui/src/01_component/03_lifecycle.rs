//! 组件生命周期（`ui.md` §6.1 末条）：对照 ArkUI 的 `aboutToAppear` / `aboutToDisappear`
//! 与前后台切换回调。
//!
//! [`LifecycleEvent`] 是事件形状，[`Lifecycle`] 是组件侧回调，[`LifecycleDispatcher`]
//! 负责把事件真正派发到挂载中的组件：
//! - [`LifecycleDispatcher::sync`] 与组件树对账：新出现的节点按前序派发 `Appear`，
//!   被摘掉的节点按逆序派发 `Disappear` 并回收回调；
//! - [`LifecycleDispatcher::dispatch`] / [`LifecycleDispatcher::foreground`] /
//!   [`LifecycleDispatcher::background`] 向当前存活节点派发前后台事件。
//!
//! 派发器只保存「句柄 → 回调」，不自建定时器、不触碰窗口；何时调用 `sync` /
//! 前后台事件由帧调度或产品壳决定。

use std::collections::HashMap;

use crate::id::NodeId;
use crate::tree::ComponentTree;

/// 生命周期事件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleEvent {
    /// 组件即将挂到树上。
    Appear,
    /// 组件即将从树上摘掉。
    Disappear,
    /// 窗口 / 页面回到前台。
    Foreground,
    /// 窗口 / 页面退到后台。
    Background,
}

impl LifecycleEvent {
    /// 对应的 ArkUI 回调名，用于文档与并排验收时逐条对照（`ui.md` §15-2）。
    pub const fn arkui_name(self) -> &'static str {
        match self {
            Self::Appear => "aboutToAppear",
            Self::Disappear => "aboutToDisappear",
            Self::Foreground => "onPageShow",
            Self::Background => "onPageHide",
        }
    }

    /// 是否「上屏前」的事件（`Appear` / `Foreground`），派发方可以据此决定要不要先排布。
    pub const fn is_entering(self) -> bool {
        matches!(self, Self::Appear | Self::Foreground)
    }
}

/// 组件侧接生命周期回调。
///
/// 默认空实现：只关心其中一两个事件的组件不必写全部四个。
pub trait Lifecycle {
    /// 收到一条生命周期事件；默认不做事，只关心部分事件的组件覆写这里。
    fn on_lifecycle(&mut self, _event: LifecycleEvent) {}
}

/// 生命周期派发器：按组件树挂载关系把事件送到各组件的 [`Lifecycle`] 回调。
///
/// 回调按节点号登记；`sync` 负责根据树集合变化派发 `Appear` / `Disappear`，
/// `dispatch` 负责前后台等全局事件。派发顺序稳定：挂载按前序（父先子后），
/// 卸载按逆序（子先父后）。
#[derive(Default)]
pub struct LifecycleDispatcher {
    handlers: HashMap<NodeId, Box<dyn Lifecycle>>,
    live: Vec<NodeId>,
}

impl LifecycleDispatcher {
    /// 新建空派发器。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 为组件登记生命周期回调；重复登记会替换旧回调。
    ///
    /// 节点是否已挂载由下一次 [`Self::sync`] 与组件树对账决定。
    pub fn attach(&mut self, node: NodeId, handler: Box<dyn Lifecycle>) {
        self.handlers.insert(node, handler);
    }

    /// 移除某组件的回调（不再收到后续事件）。
    pub fn detach(&mut self, node: NodeId) -> bool {
        self.handlers.remove(&node).is_some()
    }

    /// 是否登记了该组件的回调。
    #[must_use]
    pub fn contains(&self, node: NodeId) -> bool {
        self.handlers.contains_key(&node)
    }

    /// 已登记回调数。
    #[must_use]
    pub fn handler_count(&self) -> usize {
        self.handlers.len()
    }

    /// 已与组件树对账的存活节点数。
    #[must_use]
    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    /// 与组件树对账并派发挂载 / 卸载事件。
    ///
    /// 返回本次实际派发的事件清单（按派发顺序）：先按旧存活顺序的逆序给出
    /// `Disappear`，再按当前树前序给出 `Appear`。没有登记回调的节点只更新存活表，
    /// 不产生事件；已摘掉节点的回调在派发 `Disappear` 后回收。
    pub fn sync(&mut self, tree: &ComponentTree) -> Vec<(NodeId, LifecycleEvent)> {
        let current = preorder(tree);
        let mut events = Vec::new();
        for &node in self.live.iter().rev() {
            if current.contains(&node) {
                continue;
            }
            if let Some(handler) = self.handlers.get_mut(&node) {
                handler.on_lifecycle(LifecycleEvent::Disappear);
                events.push((node, LifecycleEvent::Disappear));
            }
        }
        self.handlers.retain(|node, _| current.contains(node));
        for &node in &current {
            if self.live.contains(&node) {
                continue;
            }
            if let Some(handler) = self.handlers.get_mut(&node) {
                handler.on_lifecycle(LifecycleEvent::Appear);
                events.push((node, LifecycleEvent::Appear));
            }
        }
        self.live = current;
        events
    }

    /// 向当前树里的存活节点派发一条全局事件（如前后台切换），返回送达的回调数。
    ///
    /// 按树前序派发；只送给登记过回调且已存活的节点（[`Self::sync`] 前存活表为空）。
    pub fn dispatch(&mut self, tree: &ComponentTree, event: LifecycleEvent) -> usize {
        let current = preorder(tree);
        let mut delivered = 0usize;
        for node in current {
            if !self.live.contains(&node) {
                continue;
            }
            if let Some(handler) = self.handlers.get_mut(&node) {
                handler.on_lifecycle(event);
                delivered += 1;
            }
        }
        delivered
    }

    /// 向当前存活组件派发 `Foreground`（`onPageShow`）。
    pub fn foreground(&mut self, tree: &ComponentTree) -> usize {
        self.dispatch(tree, LifecycleEvent::Foreground)
    }

    /// 向当前存活组件派发 `Background`（`onPageHide`）。
    pub fn background(&mut self, tree: &ComponentTree) -> usize {
        self.dispatch(tree, LifecycleEvent::Background)
    }
}

/// 组件树前序节点号（根按声明顺序，父先子后）。
fn preorder(tree: &ComponentTree) -> Vec<NodeId> {
    let mut out = Vec::new();
    for &root in tree.roots() {
        tree.walk(root, &mut |node| out.push(node.id));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::tree::NodeKind;

    struct Counter(u32);

    impl Lifecycle for Counter {
        fn on_lifecycle(&mut self, _event: LifecycleEvent) {
            self.0 += 1;
        }
    }

    struct Recorder {
        log: Rc<RefCell<Vec<LifecycleEvent>>>,
    }

    impl Lifecycle for Recorder {
        fn on_lifecycle(&mut self, event: LifecycleEvent) {
            self.log.borrow_mut().push(event);
        }
    }

    #[test]
    fn events_map_to_arkui_names() {
        assert_eq!(LifecycleEvent::Appear.arkui_name(), "aboutToAppear");
        assert_eq!(LifecycleEvent::Disappear.arkui_name(), "aboutToDisappear");
        assert_eq!(LifecycleEvent::Foreground.arkui_name(), "onPageShow");
        assert_eq!(LifecycleEvent::Background.arkui_name(), "onPageHide");
        assert!(LifecycleEvent::Foreground.is_entering());
        assert!(!LifecycleEvent::Background.is_entering());
    }

    #[test]
    fn handler_sees_each_event() {
        let mut counter = Counter(0);
        for event in [
            LifecycleEvent::Appear,
            LifecycleEvent::Foreground,
            LifecycleEvent::Background,
            LifecycleEvent::Disappear,
        ] {
            counter.on_lifecycle(event);
        }
        assert_eq!(counter.0, 4);
    }

    #[test]
    fn dispatcher_syncs_appear_and_disappear_with_tree_changes() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let child = tree.insert(Some(root), NodeKind::Text).unwrap();
        let mut dispatcher = LifecycleDispatcher::new();
        let root_log = Rc::new(RefCell::new(Vec::new()));
        let child_log = Rc::new(RefCell::new(Vec::new()));
        dispatcher.attach(
            root,
            Box::new(Recorder {
                log: root_log.clone(),
            }),
        );
        dispatcher.attach(
            child,
            Box::new(Recorder {
                log: child_log.clone(),
            }),
        );
        assert_eq!(
            dispatcher.sync(&tree),
            vec![(root, LifecycleEvent::Appear), (child, LifecycleEvent::Appear)]
        );
        assert_eq!(dispatcher.live_count(), 2);
        assert_eq!(*root_log.borrow(), vec![LifecycleEvent::Appear]);
        assert_eq!(*child_log.borrow(), vec![LifecycleEvent::Appear]);
        assert_eq!(dispatcher.sync(&tree), Vec::new(), "无变化不重复派发");

        // 挂载新兄弟：只有新节点收到 Appear。
        let sibling = tree.insert(Some(root), NodeKind::Text).unwrap();
        let sibling_log = Rc::new(RefCell::new(Vec::new()));
        dispatcher.attach(
            sibling,
            Box::new(Recorder {
                log: sibling_log.clone(),
            }),
        );
        assert_eq!(
            dispatcher.sync(&tree),
            vec![(sibling, LifecycleEvent::Appear)]
        );
        assert_eq!(*sibling_log.borrow(), vec![LifecycleEvent::Appear]);

        // 摘掉整棵子树：逆序给 Disappear 并回收回调。
        assert!(tree.remove(root));
        assert_eq!(
            dispatcher.sync(&tree),
            vec![
                (sibling, LifecycleEvent::Disappear),
                (child, LifecycleEvent::Disappear),
                (root, LifecycleEvent::Disappear),
            ]
        );
        assert_eq!(dispatcher.live_count(), 0);
        assert_eq!(dispatcher.handler_count(), 0);
        assert_eq!(
            *root_log.borrow(),
            vec![LifecycleEvent::Appear, LifecycleEvent::Disappear]
        );
    }

    #[test]
    fn foreground_and_background_only_reach_live_nodes_in_preorder() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let child = tree.insert(Some(root), NodeKind::Text).unwrap();
        let mut dispatcher = LifecycleDispatcher::new();
        let log = Rc::new(RefCell::new(Vec::new()));
        dispatcher.attach(
            root,
            Box::new(Recorder {
                log: log.clone(),
            }),
        );
        dispatcher.attach(
            child,
            Box::new(Recorder {
                log: log.clone(),
            }),
        );
        // 未 sync 前存活表为空，全局事件不送。
        assert_eq!(dispatcher.foreground(&tree), 0);
        dispatcher.sync(&tree);
        log.borrow_mut().clear();
        assert_eq!(dispatcher.foreground(&tree), 2);
        assert_eq!(dispatcher.background(&tree), 2);
        assert_eq!(
            *log.borrow(),
            vec![
                LifecycleEvent::Foreground,
                LifecycleEvent::Foreground,
                LifecycleEvent::Background,
                LifecycleEvent::Background,
            ],
            "每条事件先父后子，两种事件各送达两份"
        );
    }
}