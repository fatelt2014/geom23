//! 六种状态（`ui.md` §6.2）：页面内状态、单向传值、双向绑定、跨层共享、对象内部字段、应用级共享。
//!
//! 共同点：每种状态都带一个 `revision`（变化次数）。刷新调度（[`crate::dirty`]）只问
//! 「revision 变了没有」，不逐个比对值，与 ArkUI「改了就标脏、下一帧合并刷新」一致。
//!
//! 页面内状态底层是契约 `reactive::UiSignal`：类型上就保证只在 UI 线程写
//! （`00_doc/00_契约.md` §6 `reactive`）。应用级共享见 [`crate::storage::AppStorage`]。

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use geom23_contracts::reactive::UiSignal;

/// `@State`：页面内状态，本组件内修改，关联界面自动刷新。
#[derive(Debug)]
pub struct State<T> {
    signal: UiSignal<T>,
    revision: u64,
}

impl<T: PartialEq> State<T> {
    /// 由初值构造。
    pub fn new(value: T) -> Self {
        Self {
            signal: UiSignal::new(value),
            revision: 0,
        }
    }

    /// 只读访问。
    pub fn get(&self) -> &T {
        self.signal.get()
    }

    /// 改写；值真的变了才返回 `true` 并累加 revision。
    pub fn set(&mut self, value: T) -> bool {
        if *self.signal.get() == value {
            return false;
        }
        self.signal.set(value);
        self.revision += 1;
        true
    }

    /// 变化次数。
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// `@Prop`：父传子，子组件内可本地修改，但不同步回父。
#[derive(Clone, Debug, PartialEq)]
pub struct Prop<T> {
    value: T,
}

impl<T> Prop<T> {
    /// 由父给的值构造。
    pub fn new(value: T) -> Self {
        Self { value }
    }

    /// 只读访问。
    pub fn get(&self) -> &T {
        &self.value
    }

    /// 本地修改；父组件下一帧传新值时会被覆盖（单向传值的定义）。
    pub fn set(&mut self, value: T) {
        self.value = value;
    }

    /// 取出所有权，转交下一层。
    pub fn into_inner(self) -> T {
        self.value
    }
}

/// `@Link`：父子共享同一份数据，任一方向改动都算一次变更。
///
/// 一次 `new` 之后用 [`Link::bind`] 给子组件，父子拿到的是同一个单元。
#[derive(Clone, Debug)]
pub struct Link<T> {
    shared: Rc<RefCell<T>>,
    revision: Rc<Cell<u64>>,
}

impl<T: Clone + PartialEq> Link<T> {
    /// 由初值构造。
    pub fn new(value: T) -> Self {
        Self {
            shared: Rc::new(RefCell::new(value)),
            revision: Rc::new(Cell::new(0)),
        }
    }

    /// 读一份拷贝（`RefCell` 不能把借用借出去）。
    pub fn get(&self) -> T {
        self.shared.borrow().clone()
    }

    /// 改写；值真的变了才返回 `true`。
    pub fn set(&self, value: T) -> bool {
        let mut slot = self.shared.borrow_mut();
        if *slot == value {
            return false;
        }
        *slot = value;
        drop(slot);
        self.revision.set(self.revision.get() + 1);
        true
    }

    /// 变化次数，父子两边读到的是同一个计数。
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    /// 给子组件的句柄：同一个共享单元，不是拷贝。
    pub fn bind(&self) -> Self {
        self.clone()
    }
}

/// `@Provide`：祖先提供的数据，后代不必层层传递。
#[derive(Clone, Debug, PartialEq)]
pub struct Provide<T> {
    value: Rc<T>,
}

impl<T> Provide<T> {
    /// 由祖先构造。
    pub fn new(value: T) -> Self {
        Self {
            value: Rc::new(value),
        }
    }

    /// 只读访问。
    pub fn get(&self) -> &T {
        &self.value
    }

    /// 给后代一份 [`Consume`] 句柄。
    pub fn consume(&self) -> Consume<T> {
        Consume {
            value: Rc::clone(&self.value),
        }
    }
}

/// `@Consume`：后代使用祖先提供的数据。
#[derive(Clone, Debug, PartialEq)]
pub struct Consume<T> {
    value: Rc<T>,
}

impl<T> Consume<T> {
    /// 只读访问。
    pub fn get(&self) -> &T {
        &self.value
    }
}

/// `@Observed`：对象内部字段变化也能触发刷新。
#[derive(Clone, Debug, PartialEq)]
pub struct Observed<T> {
    value: T,
    revision: u64,
}

impl<T: PartialEq> Observed<T> {
    /// 由初值构造。
    pub fn new(value: T) -> Self {
        Self { value, revision: 0 }
    }

    /// 只读访问。
    pub fn get(&self) -> &T {
        &self.value
    }

    /// 整体改写。
    pub fn set(&mut self, value: T) -> bool {
        if self.value == value {
            return false;
        }
        self.value = value;
        self.revision += 1;
        true
    }

    /// 字段被就地改动后由调用方上报一次：本层无法拦截字段写，
    /// 与 ArkUI `@Observed` 只观察一层属性的口径一致。
    pub fn touch(&mut self) {
        self.revision += 1;
    }

    /// 变化次数。
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// `@ObjectLink`：引用一个 [`Observed`] 对象。
#[derive(Clone, Debug)]
pub struct ObjectLink<T> {
    cell: Rc<RefCell<Observed<T>>>,
}

impl<T: Clone + PartialEq> ObjectLink<T> {
    /// 接一个被观察对象。
    pub fn new(observed: Observed<T>) -> Self {
        Self {
            cell: Rc::new(RefCell::new(observed)),
        }
    }

    /// 读一份拷贝。
    pub fn get(&self) -> T {
        self.cell.borrow().get().clone()
    }

    /// 整体改写；值真的变了才返回 `true`。
    pub fn set(&self, value: T) -> bool {
        self.cell.borrow_mut().set(value)
    }

    /// 字段就地改动后上报一次。
    pub fn touch(&self) {
        self.cell.borrow_mut().touch();
    }

    /// 变化次数。
    pub fn revision(&self) -> u64 {
        self.cell.borrow().revision()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_revision_only_moves_on_real_change() {
        let mut state = State::new(1u32);
        assert_eq!(*state.get(), 1);
        assert!(!state.set(1), "写回同值不算一次变化");
        assert_eq!(state.revision(), 0);
        assert!(state.set(2));
        assert_eq!(state.revision(), 1);
    }

    #[test]
    fn prop_is_one_way() {
        let mut prop = Prop::new("父".to_string());
        prop.set("子本地改动".to_string());
        assert_eq!(prop.get(), "子本地改动");
        assert_eq!(prop.into_inner(), "子本地改动");
    }

    #[test]
    fn link_shares_value_and_revision_between_parent_and_child() {
        let parent = Link::new(1u32);
        let child = parent.bind();
        assert!(child.set(5));
        assert_eq!(parent.get(), 5);
        assert_eq!(parent.revision(), 1);
        assert_eq!(child.revision(), 1);
        assert!(!parent.set(5));
    }

    #[test]
    fn provide_and_consume_share_one_cell() {
        let provide = Provide::new(vec![1, 2, 3]);
        let consume = provide.consume();
        assert_eq!(consume.get().len(), 3);
        assert_eq!(provide.get(), consume.get());
    }

    #[test]
    fn observed_tracks_field_writes() {
        let mut observed = Observed::new(("a".to_string(), 1u32));
        assert!(observed.set(("a".to_string(), 2)));
        assert_eq!(observed.revision(), 1);
        observed.touch(); // 字段就地改动
        assert_eq!(observed.revision(), 2);

        let link = ObjectLink::new(observed);
        assert_eq!(link.get(), ("a".to_string(), 2));
        link.touch();
        assert_eq!(link.revision(), 3);
        assert!(link.set(("b".to_string(), 2)));
        assert_eq!(link.revision(), 4);
    }
}
