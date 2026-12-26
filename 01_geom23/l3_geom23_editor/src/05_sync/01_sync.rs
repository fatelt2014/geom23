// 代码风格鸿蒙化
// USD 未涉及：本模块只记录编辑类别版本号与按版本更新游标，不处理 USD 数据。
//! 编辑同步：五类变化的版本号、接收方游标与「只重算变化类」的更新协议（`编辑.md` §8、§14-6）。
//!
//! # 数据流向
//!
//! 命令在 [`crate::context::EditContext::mark_changed`] 中调用
//! [`ChangeVersions::mark_changed`]；场景、UI 等接收方保存 [`ChangeCursor`]，
//! 每帧或每次提交后用 [`ChangeCursor::update`] 取得本周期真正增长的类别。
//!
//! 版本号是单调递增的 u64；打开或新建文档时可通过
//! [`ChangeVersions::reset`] 回到零。游标发现版本变小（换文档）时，会把全部类别
//! 报告为变化，避免沿用旧文档的增量范围。

use crate::context::{Changed, ChangeSink};

/// 五类编辑变化的版本号集合。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeVersions {
    versions: [u64; 5],
}

impl Default for ChangeVersions {
    fn default() -> Self {
        Self { versions: [0; 5] }
    }
}

impl ChangeVersions {
    /// 新建一组全部为零的版本号。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 某一类变化发生一次，版本号加一。
    pub fn mark_changed(&mut self, what: Changed) {
        let index = what.index();
        self.versions[index] = self.versions[index].saturating_add(1);
    }

    /// 读取某一类的当前版本号。
    #[must_use]
    pub const fn version(&self, what: Changed) -> u64 {
        self.versions[what.index()]
    }

    /// 全部版本归零；用于打开 / 新建文档后重建同步基线。
    pub fn reset(&mut self) {
        self.versions = [0; 5];
    }

    /// 生成一个接收方初始游标。
    #[must_use]
    pub fn cursor(&self) -> ChangeCursor {
        ChangeCursor::from_versions(self)
    }
}

impl ChangeSink for ChangeVersions {
    fn mark_changed(&mut self, what: Changed) {
        Self::mark_changed(self, what);
    }
}

/// 接收方记录的上次版本号。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeCursor {
    versions: [u64; 5],
}

impl ChangeCursor {
    /// 从当前版本集合建立游标。
    #[must_use]
    pub const fn from_versions(versions: &ChangeVersions) -> Self {
        Self {
            versions: versions.versions,
        }
    }

    /// 读取游标中某一类的版本号。
    #[must_use]
    pub const fn version(&self, what: Changed) -> u64 {
        self.versions[what.index()]
    }

    /// 比较游标与当前版本，返回需要更新的类别。
    ///
    /// 正常情况下只有版本号增加的类别会被返回；若当前版本小于游标（换文档或重置），
    /// 所有类别都作为「需要重建」返回。比较后游标前进到当前版本。
    pub fn update(&mut self, current: &ChangeVersions) -> Vec<Changed> {
        let mut changed = Vec::new();
        for what in [
            Changed::Document,
            Changed::Layers,
            Changed::Objects,
            Changed::Selection,
            Changed::Tool,
        ] {
            let index = what.index();
            let next = current.versions[index];
            let previous = self.versions[index];
            if next != previous {
                changed.push(what);
                self.versions[index] = next;
            }
        }
        changed
    }

    /// 只计算变化类别，不推进游标；用于测试和需要先查看差异的调用方。
    #[must_use]
    pub fn changed_since(&self, current: &ChangeVersions) -> Vec<Changed> {
        let mut changed = Vec::new();
        for what in [
            Changed::Document,
            Changed::Layers,
            Changed::Objects,
            Changed::Selection,
            Changed::Tool,
        ] {
            let index = what.index();
            if current.versions[index] != self.versions[index] {
                changed.push(what);
            }
        }
        changed
    }
}

/// 按变化类别增量重算的接收方协议。
///
/// 场景、图层合成器、UI 面板等实现该 trait；[`Self::poll_changes`] 会先推进游标，
/// 再把本周期变化的类别交给 [`Self::apply_changes`]。
pub trait ChangeReceiver {
    /// 接收方保存的版本游标。
    fn change_cursor_mut(&mut self) -> &mut ChangeCursor;

    /// 只处理发生变化的类别。
    fn apply_changes(&mut self, changed: &[Changed]);

    /// 比较版本并派发变化。
    fn poll_changes(&mut self, versions: &ChangeVersions) {
        let changed = self.change_cursor_mut().update(versions);
        if !changed.is_empty() {
            self.apply_changes(&changed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_class_has_its_own_monotonic_version() {
        let mut versions = ChangeVersions::new();
        assert_eq!(versions.version(Changed::Document), 0);
        assert_eq!(versions.version(Changed::Layers), 0);

        versions.mark_changed(Changed::Document);
        versions.mark_changed(Changed::Document);
        versions.mark_changed(Changed::Layers);

        assert_eq!(versions.version(Changed::Document), 2);
        assert_eq!(versions.version(Changed::Layers), 1);
        assert_eq!(versions.version(Changed::Objects), 0);
        assert_eq!(versions.version(Changed::Selection), 0);
        assert_eq!(versions.version(Changed::Tool), 0);
    }

    #[test]
    fn cursor_only_reports_classes_whose_version_changed() {
        let mut versions = ChangeVersions::new();
        let mut cursor = versions.cursor();

        versions.mark_changed(Changed::Layers);
        versions.mark_changed(Changed::Tool);
        assert_eq!(
            cursor.changed_since(&versions),
            vec![Changed::Layers, Changed::Tool]
        );

        let first = cursor.update(&versions);
        assert_eq!(first, vec![Changed::Layers, Changed::Tool]);
        assert!(cursor.update(&versions).is_empty(), "推进后不应重复报告");

        versions.mark_changed(Changed::Layers);
        assert_eq!(cursor.update(&versions), vec![Changed::Layers]);
    }

    #[test]
    fn reset_reports_every_class_as_rebuilt() {
        let mut versions = ChangeVersions::new();
        versions.mark_changed(Changed::Objects);
        let mut cursor = versions.cursor();

        versions.reset();
        assert_eq!(
            cursor.update(&versions),
            vec![
                Changed::Document,
                Changed::Layers,
                Changed::Objects,
                Changed::Selection,
                Changed::Tool,
            ]
        );
    }

    /// 记录实际收到的变化类别，验证重算入口只被变化类调用。
    #[derive(Default)]
    struct RecomputeCounter {
        cursor: ChangeCursor,
        calls: Vec<Vec<Changed>>,
    }

    impl ChangeReceiver for RecomputeCounter {
        fn change_cursor_mut(&mut self) -> &mut ChangeCursor {
            &mut self.cursor
        }

        fn apply_changes(&mut self, changed: &[Changed]) {
            self.calls.push(changed.to_vec());
        }
    }

    #[test]
    fn receiver_is_polled_only_for_changed_ranges() {
        let mut versions = ChangeVersions::new();
        let mut receiver = RecomputeCounter::default();

        receiver.poll_changes(&versions);
        versions.mark_changed(Changed::Layers);
        receiver.poll_changes(&versions);
        versions.mark_changed(Changed::Selection);
        versions.mark_changed(Changed::Selection);
        receiver.poll_changes(&versions);

        assert_eq!(receiver.calls, vec![
            vec![Changed::Layers],
            vec![Changed::Selection],
        ]);
    }
}
