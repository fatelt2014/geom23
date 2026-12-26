//! 变更订阅与派发（`usd.md` §5 `notify` §8）。
//!
//! 汇总 → 去重 → 一次性派发：外部改完场景后由 stage 把变更喂进 [`Notifier::emit`]，
//! 调用方在合适的时机 [`Notifier::take_batch`] 一次，订阅者才收到。

use crate::change::{Change, ChangeBatch, ChangeHandle};

/// 订阅回调。
type Callback = Box<dyn Fn(Change)>;

/// 变更通知中心。
///
/// 不派生 `Debug`：内部装着回调闭包。
#[derive(Default)]
pub struct Notifier {
    next_handle: u64,
    subscribers: Vec<(ChangeHandle, Callback)>,
    pending: ChangeBatch,
}

impl Notifier {
    /// 空的通知中心。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 订阅变更，返回句柄。
    pub fn subscribe(&mut self, callback: Callback) -> ChangeHandle {
        self.next_handle = self.next_handle.wrapping_add(1);
        let handle = ChangeHandle::from_raw(self.next_handle);
        self.subscribers.push((handle, callback));
        handle
    }

    /// 取消订阅，返回该句柄是否存在。
    pub fn unsubscribe(&mut self, handle: ChangeHandle) -> bool {
        let before = self.subscribers.len();
        self.subscribers.retain(|(existing, _)| *existing != handle);
        self.subscribers.len() != before
    }

    /// 当前订阅者数量。
    #[must_use]
    pub fn subscriber_count(&self) -> usize {
        self.subscribers.len()
    }

    /// 记录一条变更（去重交给 [`ChangeBatch`]）。
    pub fn emit(&mut self, change: Change) {
        self.pending.push(change);
    }

    /// 尚未派发的变更条数。
    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// 派发并交出累积的变更：先通知订阅者，再把批次还给调用方。
    pub fn take_batch(&mut self) -> ChangeBatch {
        let batch = core::mem::take(&mut self.pending);
        for change in batch.iter() {
            for (_, callback) in &self.subscribers {
                callback(change.clone());
            }
        }
        batch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::{parse, SdfPath};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn subscribers_receive_one_batch_per_flush() {
        let mut notifier = Notifier::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        let handle = notifier.subscribe(Box::new(move |change| {
            sink.borrow_mut().push(change);
        }));
        assert_eq!(notifier.subscriber_count(), 1);
        assert_eq!(handle.value(), 1);

        let world = parse("/World").unwrap();
        let cube = parse("/World/Cube").unwrap();
        notifier.emit(Change::Added(world.clone()));
        notifier.emit(Change::Added(world.clone()));
        notifier.emit(Change::Added(cube.clone()));
        assert_eq!(notifier.pending_len(), 2, "同一批重复项只留一条");
        assert!(seen.borrow().is_empty(), "派发前不回调");

        let batch = notifier.take_batch();
        assert_eq!(batch.len(), 2);
        assert_eq!(seen.borrow().len(), 2);
        assert_eq!(notifier.pending_len(), 0);

        // 第二批只派发新内容
        notifier.emit(Change::Removed(cube));
        let second = notifier.take_batch();
        assert_eq!(second.len(), 1);
        assert_eq!(seen.borrow().len(), 3);
    }

    #[test]
    fn unsubscribe_stops_delivery() {
        let mut notifier = Notifier::new();
        let hits = Rc::new(RefCell::new(0usize));
        let counter = Rc::clone(&hits);
        let handle = notifier.subscribe(Box::new(move |_| {
            *counter.borrow_mut() += 1;
        }));

        notifier.emit(Change::Added(SdfPath::root()));
        notifier.take_batch();
        assert_eq!(*hits.borrow(), 1);

        assert!(notifier.unsubscribe(handle));
        assert!(!notifier.unsubscribe(handle));
        assert_eq!(notifier.subscriber_count(), 0);

        notifier.emit(Change::Added(SdfPath::root()));
        notifier.take_batch();
        assert_eq!(*hits.borrow(), 1);
    }
}
