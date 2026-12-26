//! 编辑命令契约（Provisional，`00_doc/00_契约.md` §6 交互与文档）。
//!
//! 只有命令的形状；撤销栈本身不在契约（§9），由文档实现方持有。

use crate::error::Result;

/// 撤销栈合并策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergePolicy {
    /// 不合并。
    Never,
    /// 连续同类命令可合并成一步。
    Always,
    /// 目标相同时才合并。
    IfSameTarget,
}

/// 一条可撤销命令。
///
/// 命令自己持有改数据的手段（可变借用、句柄或闭包），因此 `apply`/`undo`
/// 不需要再传文档参数；执行顺序与失败回滚由撤销栈负责。
pub trait Command {
    /// 撤销栈上的显示名。
    fn label(&self) -> &str;

    /// 执行。
    ///
    /// 返回 `Err` 表示命令中途失败：撤销栈必须**不入栈**、`undo_count` 不变，
    /// 且不调用 [`Self::undo`]（`编辑.md` §14-3）。
    fn apply(&mut self) -> Result<()>;

    /// 回退；只在 `apply` 成功后被调用。
    fn undo(&mut self);

    /// 合并策略。
    fn merge_policy(&self) -> MergePolicy;

    /// 把紧随其后的同类命令并入自身：已并入返回 `true`（撤销栈不再入新条）。
    ///
    /// 默认不合并（`false`）；`MergePolicy::{Always, IfSameTarget}` 的执行入口在这里，
    /// 由撤销栈按 `merge_policy` 决定是否调用（`编辑.md` §7）。
    fn merge_from(&mut self, _next: &mut dyn Command) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ContractError;

    /// 最小命令：只记执行 / 回退 / 合并次数。
    #[derive(Default)]
    struct Counter {
        applied: u32,
        undone: u32,
        fail: bool,
    }

    impl Command for Counter {
        fn label(&self) -> &str {
            "counter"
        }

        fn apply(&mut self) -> Result<()> {
            if self.fail {
                return Err(ContractError::Backend("中途失败".to_string()));
            }
            self.applied += 1;
            Ok(())
        }

        fn undo(&mut self) {
            self.undone += 1;
        }

        fn merge_policy(&self) -> MergePolicy {
            MergePolicy::Always
        }
    }

    /// 可合并命令：把 `next` 的计数并进自身。
    #[derive(Default)]
    struct Mergeable {
        applied: u32,
    }

    impl Command for Mergeable {
        fn label(&self) -> &str {
            "mergeable"
        }

        fn apply(&mut self) -> Result<()> {
            self.applied += 1;
            Ok(())
        }

        fn undo(&mut self) {
            self.applied = self.applied.saturating_sub(1);
        }

        fn merge_policy(&self) -> MergePolicy {
            MergePolicy::IfSameTarget
        }

        fn merge_from(&mut self, next: &mut dyn Command) -> bool {
            self.applied += 1;
            let _ = next;
            true
        }
    }

    #[test]
    fn apply_reports_failure_through_result() {
        let mut cmd = Counter::default();
        assert!(cmd.apply().is_ok());
        assert_eq!(cmd.applied, 1);

        let mut failing = Counter {
            fail: true,
            ..Counter::default()
        };
        let err = failing.apply().unwrap_err();
        assert!(matches!(err, ContractError::Backend(_)));
        assert_eq!(failing.applied, 0);
    }

    #[test]
    fn merge_from_defaults_to_false_and_can_be_overridden() {
        let mut a = Counter::default();
        let mut b = Counter::default();
        assert!(!a.merge_from(&mut b), "默认不合并");

        let mut first = Mergeable::default();
        let mut second = Mergeable::default();
        assert!(first.merge_from(&mut second));
        assert_eq!(first.applied, 1, "并入后计数落到第一条命令上");
    }
}
