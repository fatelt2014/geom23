//! hydra（`00_doc/00_契约.md` §7 §8：`HydraDelegate` 由 **3d** 实现）：把脏节点同步给渲染委托。
//!
//! 契约只承诺一件事——[`HydraDelegate::sync`]「把当前脏数据同步给委托」，不暴露 Hydra 类型。
//! 所以这里给两个东西：
//!
//! 1. [`SceneDelegate`]：脏集合（按路径去重、保序）+ 同步历史 + 可选外部回调；
//! 2. [`SceneDelegate::mark_specs`]：直接把 [`Document3d`](crate::Document3d) 的场景描述标脏，
//!    上层不用自己拼路径。
//!
//! 同步只搬「哪些节点变了」这一层事实（`usd.md` §8：变更通知只给路径与变化类型），
//! 具体拿数据由渲染侧按路径回 stage 取——这样委托不需要认识 USD 句柄，也不需要
//! 在每个 crate 之间传整份场景。

use std::collections::BTreeSet;

use geom23_contracts::error::Result as ContractResult;
use geom23_contracts::usd::HydraDelegate;
use geom23_scene3d::object::UsdNodeSpec;
use geom23_usd::path::SdfPath;

/// 外部回调：每次同步拿到这一批脏路径。
pub type SyncSink = Box<dyn FnMut(&[SdfPath])>;

/// 一次同步的记录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncRecord {
    /// 这次同步涉及的节点（去重、按路径排序）。
    pub prims: Vec<SdfPath>,
}

impl SyncRecord {
    /// 涉及节点数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.prims.len()
    }

    /// 没有节点。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.prims.is_empty()
    }
}

/// 脏节点同步器（契约 `HydraDelegate` 的实现体）。
///
/// 不派生 `Debug`：里面有回调闭包。
#[derive(Default)]
pub struct SceneDelegate {
    pending: BTreeSet<SdfPath>,
    history: Vec<SyncRecord>,
    sink: Option<SyncSink>,
}

impl SceneDelegate {
    /// 空委托。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 带外部回调的委托：每次 `sync` 把这一批路径交出去（渲染侧在这里拉数据）。
    #[must_use]
    pub fn with_sink(sink: SyncSink) -> Self {
        Self {
            sink: Some(sink),
            ..Self::default()
        }
    }

    /// 标脏一个节点。
    pub fn mark(&mut self, path: SdfPath) {
        self.pending.insert(path);
    }

    /// 标脏一批节点。
    pub fn mark_many(&mut self, paths: impl IntoIterator<Item = SdfPath>) {
        for path in paths {
            self.pending.insert(path);
        }
    }

    /// 按场景描述标脏（`Document3d::save_usd_specs` 的结果直接喂进来）。
    pub fn mark_specs(&mut self, specs: &[UsdNodeSpec]) {
        for spec in specs {
            self.pending.insert(spec.path.clone());
        }
    }

    /// 当前脏集合（排序后）。
    #[must_use]
    pub fn pending(&self) -> Vec<SdfPath> {
        self.pending.iter().cloned().collect()
    }

    /// 是否还有没同步的节点。
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        !self.pending.is_empty()
    }

    /// 历史同步记录。
    #[must_use]
    pub fn history(&self) -> &[SyncRecord] {
        &self.history
    }
}

impl HydraDelegate for SceneDelegate {
    /// 把攒下的脏节点交出去；没有脏数据时什么也不做（不产生空记录）。
    fn sync(&mut self) -> ContractResult<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let prims: Vec<SdfPath> = self.pending.iter().cloned().collect();
        self.pending.clear();
        if let Some(sink) = &mut self.sink {
            sink(&prims);
        }
        self.history.push(SyncRecord { prims });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> SdfPath {
        SdfPath::parse(text).unwrap()
    }

    #[test]
    fn marks_dedup_and_keep_order() {
        let mut delegate = SceneDelegate::new();
        assert!(!delegate.is_dirty());
        delegate.mark(path("/World/B"));
        delegate.mark(path("/World/A"));
        delegate.mark(path("/World/A"));
        assert_eq!(delegate.pending(), vec![path("/World/A"), path("/World/B")]);
        assert!(delegate.is_dirty());
    }

    #[test]
    fn sync_drains_into_history_once() {
        let mut delegate = SceneDelegate::new();
        delegate.mark(path("/World/Cube"));
        delegate.sync().unwrap();
        assert!(!delegate.is_dirty());
        assert_eq!(delegate.history().len(), 1);
        assert_eq!(delegate.history()[0].len(), 1);

        // 没有脏数据时同步不记空记录
        delegate.sync().unwrap();
        assert_eq!(delegate.history().len(), 1);
        assert!(!delegate.history()[0].is_empty());
    }

    #[test]
    fn sink_receives_the_batch() {
        let seen: std::rc::Rc<std::cell::RefCell<Vec<String>>> =
            std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink_view = std::rc::Rc::clone(&seen);
        let mut delegate = SceneDelegate::with_sink(Box::new(move |prims: &[SdfPath]| {
            for prim in prims {
                sink_view.borrow_mut().push(prim.to_string());
            }
        }));
        delegate.mark(path("/World/A"));
        delegate.mark(path("/World/B"));
        delegate.sync().unwrap();
        assert_eq!(
            *seen.borrow(),
            vec!["/World/A".to_string(), "/World/B".to_string()]
        );
    }

    #[test]
    fn specs_mark_their_paths() {
        let spec = UsdNodeSpec::new(path("/World/Geom"), "Xform");
        let mut delegate = SceneDelegate::new();
        delegate.mark_specs(&[spec]);
        assert_eq!(delegate.pending(), vec![path("/World/Geom")]);
    }
}
