//! 选择集状态：两条产品线共用一份「现在选了什么」（`编辑.md` §5、§10）。
//!
//! # 规则（逐条对应 `编辑.md`）
//!
//! | 规则 | 出处 | 这里的落法 |
//! | --- | --- | --- |
//! | 模式切换清空选择集 | §5 | [`SelectionState::set_mode`] |
//! | 普通点击替换、Shift 加减、Ctrl 切换 | §5 | [`SelectionState::select`] 收契约 `SelectionMode` |
//! | 当前项 = 最后一项 | §5 | `active` 每次操作后取 `items.last()` |
//! | 选择集变化不进撤销栈 | §5、§10 | 期一没有撤销栈；期二 `command` 也不收选择集 |
//! | 对象模式选对象 / 元素模式选元素 | §5 | 不符的项报 [`EditError::WrongMode`]，不静默丢 |
//!
//! # 与契约 `SelectionSet` 的关系
//!
//! 契约 `SelectionSet` 是 `SelectId { instance, sub }` 的集合——**按实例**索引，
//! 给面板高亮与 gizmo 用；本层这份是**按文档节点**索引，给命令读。两者不互为真相：
//! 本层是唯一真相，[`SelectionState::as_contract_set`] 按调用方给的
//! 「节点 → 实例」映射现场折一份出去（对象没实例化就折不出来，那一项跳过）。

use geom23_contracts::hit::InstanceId;
use geom23_contracts::selection::{SelectId, SelectionMode, SelectionSet};

use crate::error::EditError;
use crate::selection::{ElementMode, NodeRef, SelectItem};

/// 选择集状态（`编辑.md` §5）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionState {
    mode: ElementMode,
    items: Vec<SelectItem>,
    active: Option<SelectItem>,
}

impl SelectionState {
    /// 空选择集，模式取默认（`Object`，§10）。
    pub const fn new() -> Self {
        Self {
            mode: ElementMode::Object,
            items: Vec::new(),
            active: None,
        }
    }

    /// 当前模式。
    pub const fn mode(&self) -> ElementMode {
        self.mode
    }

    /// 切换模式；模式真的变了就清空选择集（§5「切换后清空选择集」）。
    ///
    /// 返回被清掉的项数，供界面决定要不要重画高亮。
    pub fn set_mode(&mut self, mode: ElementMode) -> usize {
        if mode == self.mode {
            return 0;
        }
        let dropped = self.items.len();
        self.mode = mode;
        self.items.clear();
        self.active = None;
        dropped
    }

    /// 按 `op` 改选择集（§5 的四种点击行为），返回操作后的项数。
    ///
    /// - `Replace`：先清空再收这一批；
    /// - `Add`：已在集合里的跳过，其余追加；
    /// - `Remove`：这一批里已有的移掉；
    /// - `Toggle`：这一批里逐项反选。
    ///
    /// 任一项与当前模式不符即整体失败、集合保持原样（不半途改一半）。
    pub fn select<I>(&mut self, op: SelectionMode, items: I) -> Result<usize, EditError>
    where
        I: IntoIterator<Item = SelectItem>,
    {
        let batch: Vec<SelectItem> = items.into_iter().collect();
        if let Some(bad) = batch.iter().find(|item| !item.fits(self.mode)) {
            return Err(EditError::WrongMode {
                mode: self.mode.as_str(),
                item: bad.kind(),
            });
        }

        match op {
            SelectionMode::Replace => {
                self.items.clear();
                for item in batch {
                    if !self.items.contains(&item) {
                        self.items.push(item);
                    }
                }
            }
            SelectionMode::Add => {
                for item in batch {
                    if !self.items.contains(&item) {
                        self.items.push(item);
                    }
                }
            }
            SelectionMode::Remove => {
                self.items.retain(|x| !batch.contains(x));
            }
            SelectionMode::Toggle => {
                for item in batch {
                    match self.items.iter().position(|x| *x == item) {
                        Some(index) => {
                            self.items.remove(index);
                        }
                        None => self.items.push(item),
                    }
                }
            }
        }

        // §5：当前项 = 选择集中的最后一项（空集则无）。
        self.active = self.items.last().copied();
        Ok(self.items.len())
    }

    /// 清空选择集，模式不变。
    pub fn clear(&mut self) {
        self.items.clear();
        self.active = None;
    }

    /// 全部项（按加入顺序）。
    pub fn items(&self) -> &[SelectItem] {
        &self.items
    }

    /// 当前项：最后加入的那一项（§5，用于属性面板与对齐）。
    pub const fn active(&self) -> Option<SelectItem> {
        self.active
    }

    /// 项数。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 是否含某一项。
    pub fn contains(&self, item: SelectItem) -> bool {
        self.items.contains(&item)
    }

    /// 选中对象（对象模式下的图层 / 对象节点），按加入顺序。
    pub fn nodes(&self) -> Vec<NodeRef> {
        self.items.iter().map(SelectItem::node).collect()
    }

    /// 某个对象下被选中的元素号（元素模式下给网格工具读）。
    pub fn elements_of(&self, object: NodeRef) -> Vec<u32> {
        self.items
            .iter()
            .filter_map(|item| match item {
                SelectItem::Element { object: o, index } if *o == object => Some(*index),
                _ => None,
            })
            .collect()
    }

    /// 折成契约 `SelectionSet`（面板高亮 / gizmo 读这份）。
    ///
    /// `instance_of` 由上层给：`scene2d` / `scene3d` 每帧分配实例号，本层不持有。
    /// 映射不到实例的项（对象当前没实例化）跳过——高亮本来就只对实例生效。
    pub fn as_contract_set<F>(&self, instance_of: F) -> SelectionSet
    where
        F: Fn(NodeRef) -> Option<InstanceId>,
    {
        let mut set = SelectionSet::empty();
        for item in &self.items {
            if let Some(instance) = instance_of(item.node()) {
                let id: SelectId = item.contract_id(instance);
                set.insert(id);
            }
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::document::DocumentId;

    const DOC: DocumentId = DocumentId(1);

    fn node(n: u32) -> NodeRef {
        NodeRef::new(DOC, n)
    }

    fn obj(n: u32) -> SelectItem {
        SelectItem::Object(node(n))
    }

    fn elem(object: u32, index: u32) -> SelectItem {
        SelectItem::Element {
            object: node(object),
            index,
        }
    }

    #[test]
    fn replace_drops_the_previous_batch_and_keeps_order() {
        let mut state = SelectionState::new();
        assert_eq!(
            state.select(SelectionMode::Replace, [obj(1), obj(2)]),
            Ok(2)
        );
        assert_eq!(state.select(SelectionMode::Replace, [obj(3)]), Ok(1));
        assert_eq!(state.items(), &[obj(3)]);
        assert_eq!(state.active(), Some(obj(3)));
    }

    #[test]
    fn add_is_deduped_and_active_is_the_last_item() {
        let mut state = SelectionState::new();
        state.select(SelectionMode::Add, [obj(1)]).unwrap();
        assert_eq!(state.select(SelectionMode::Add, [obj(1), obj(2)]), Ok(2));
        assert_eq!(state.active(), Some(obj(2)));
        assert_eq!(state.items(), &[obj(1), obj(2)]);
    }

    #[test]
    fn remove_and_toggle_follow_blender_semantics() {
        let mut state = SelectionState::new();
        state
            .select(SelectionMode::Replace, [obj(1), obj(2), obj(3)])
            .unwrap();
        assert_eq!(state.select(SelectionMode::Remove, [obj(2)]), Ok(2));
        assert_eq!(state.items(), &[obj(1), obj(3)]);
        // 切到 toggle：3 已有 → 移掉；4 没有 → 加上
        assert_eq!(state.select(SelectionMode::Toggle, [obj(3), obj(4)]), Ok(2));
        assert_eq!(state.items(), &[obj(1), obj(4)]);
        assert_eq!(state.active(), Some(obj(4)));
    }

    #[test]
    fn switching_mode_clears_the_set_and_same_mode_keeps_it() {
        let mut state = SelectionState::new();
        state.select(SelectionMode::Replace, [obj(1)]).unwrap();
        assert_eq!(state.set_mode(ElementMode::Object), 0, "同模式不清空");
        assert_eq!(state.len(), 1);
        assert_eq!(state.set_mode(ElementMode::Edge), 1);
        assert!(state.is_empty());
        assert_eq!(state.active(), None);
        assert_eq!(state.mode(), ElementMode::Edge);
    }

    #[test]
    fn wrong_mode_is_rejected_without_touching_the_set() {
        let mut state = SelectionState::new();
        state.select(SelectionMode::Replace, [obj(1)]).unwrap();
        let err = state
            .select(SelectionMode::Add, [elem(1, 0)])
            .expect_err("对象模式不能收元素");
        assert_eq!(
            err,
            EditError::WrongMode {
                mode: "object",
                item: "element"
            }
        );
        assert_eq!(state.items(), &[obj(1)], "失败不改集合");

        // 元素模式下对象也不能混进来
        state.set_mode(ElementMode::Vertex);
        let err = state.select(SelectionMode::Add, [obj(2)]).unwrap_err();
        assert_eq!(
            err,
            EditError::WrongMode {
                mode: "vertex",
                item: "object"
            }
        );
    }

    #[test]
    fn elements_are_grouped_by_their_object() {
        let mut state = SelectionState::new();
        state.set_mode(ElementMode::Face);
        state
            .select(SelectionMode::Replace, [elem(1, 0), elem(1, 5), elem(2, 1)])
            .unwrap();
        assert_eq!(state.elements_of(node(1)), vec![0, 5]);
        assert_eq!(state.elements_of(node(2)), vec![1]);
        assert!(state.elements_of(node(3)).is_empty());
    }

    #[test]
    fn contract_set_maps_nodes_to_instances_and_skips_unrendered() {
        let mut state = SelectionState::new();
        state
            .select(SelectionMode::Replace, [obj(1), obj(2)])
            .unwrap();
        let set = state.as_contract_set(|n| (n.node == 1).then_some(InstanceId(11)));
        assert_eq!(set.len(), 1, "节点 2 没实例化 → 不折进契约集合");
        assert!(set.contains(SelectId::whole(InstanceId(11))));

        state.set_mode(ElementMode::Vertex);
        state
            .select(SelectionMode::Replace, [elem(3, 0), elem(3, 2)])
            .unwrap();
        let set = state.as_contract_set(|_| Some(InstanceId(4)));
        assert_eq!(
            set.len(),
            2,
            "两个元素各自成一项，不会因为 index=0 与「整体」相撞而被吞掉"
        );
        assert!(set.contains(SelectId {
            instance: InstanceId(4),
            sub: 1
        }));
        assert!(set.contains(SelectId {
            instance: InstanceId(4),
            sub: 3
        }));
    }
}
