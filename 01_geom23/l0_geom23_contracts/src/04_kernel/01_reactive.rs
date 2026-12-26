//! 响应式契约（Provisional，`00_doc/00_契约.md` §6 内核边界）。
//!
//! 要点：编译期强制文档只在 UI 线程写；跨线程写经通道在 `FlushSignals` 阶段 apply。
//!
//! TODO(Provisional)：`UiSignal` 的读写 API 由 `geom23_ui` 落地后回填，
//! 契约只固定「UI 线程独占」这一条类型约束。

use core::marker::PhantomData;

/// UI 线程独占的信号。
///
/// `!Send` 是设计而非疏忽：跨线程写必须走 [`SignalWriteTx`]。
#[derive(Debug)]
pub struct UiSignal<T> {
    value: T,
    /// 让 `!Send` 成立，同时不引入 `PhantomData<*const ()>` 之外的开销。
    not_send: PhantomData<*const ()>,
}

impl<T> UiSignal<T> {
    /// 新建信号，只能在 UI 线程。
    pub fn new(value: T) -> Self {
        Self {
            value,
            not_send: PhantomData,
        }
    }

    /// 只读访问。
    pub fn get(&self) -> &T {
        &self.value
    }

    /// UI 线程内写。
    pub fn set(&mut self, value: T) {
        self.value = value;
    }
}

/// 可跨线程传递的信号快照。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignalSnapshot<T>(pub T);

/// 跨线程写入端：发送后不立即生效，等 `FlushSignals` 阶段合并。
#[derive(Debug)]
pub struct SignalWriteTx<T> {
    tx: std::sync::mpsc::Sender<T>,
}

impl<T> SignalWriteTx<T> {
    /// 由通道发送端构造。
    pub fn new(tx: std::sync::mpsc::Sender<T>) -> Self {
        Self { tx }
    }

    /// 提交一次写入；失败表示 UI 线程侧已销毁，调用方应放弃该次更新。
    pub fn send(&self, value: T) -> bool {
        self.tx.send(value).is_ok()
    }
}

/// 信号仓库：在 `FlushSignals` 阶段把所有待合并写入按序 apply。
pub trait SignalStore {
    /// 合并本帧所有跨线程写入；返回实际应用条数。
    fn flush(&mut self) -> usize;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn ui_signal_reads_and_writes() {
        let mut signal = UiSignal::new(1u32);
        assert_eq!(*signal.get(), 1);
        signal.set(5);
        assert_eq!(*signal.get(), 5);
    }

    #[test]
    fn write_tx_round_trips_in_order() {
        let (tx, rx) = mpsc::channel::<u32>();
        let writer = SignalWriteTx::new(tx);
        assert!(writer.send(7));
        assert!(writer.send(9));
        assert_eq!(rx.try_recv().unwrap(), 7);
        assert_eq!(rx.try_recv().unwrap(), 9);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn write_tx_reports_closed_receiver() {
        let (tx, rx) = mpsc::channel::<u32>();
        let writer = SignalWriteTx::new(tx);
        drop(rx);
        // UI 线程已销毁：调用方应放弃本次更新，而不是 panic
        assert!(!writer.send(1));
    }
}
