// USD 符合性待核：未过契约 §21 三闸
//! 是什么：命令收集与帧末一次性提交。
//! 参数和返回：FrameContext 的 push 与 commit；CommitReport；commit_now 为逃生舱。
//! 一般用法：帧内只 push，帧末 commit 一次。
//! 用在案例：暂无

use crate::model::snapshot::Version;

/// 一条命令应用后的结果。由调用方（`apply` 闭包）给出。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ApplyOutcome {
    /// 应用成功但没有改变模型（如「选中」这类纯 UI 语义）。
    Unchanged,
    /// 应用成功且改变了模型。这一帧的 `version` 会推进一次。
    Changed,
    /// 应用失败（目标已不存在、参数越界）。继续下一条，不计入撤销栈。
    Failed,
}

/// 折叠键：同类型 + 同目标的命令共用一个键。
///
/// 具体怎么算由调用方决定（通常是「命令种类 `<< 32 | 目标 id`」），
/// 本模块只做相等比较。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CmdKey(pub u64);

/// 一次提交的结果。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CommitReport {
    /// 成功应用的条数（含 `Unchanged`）。
    pub applied: u32,
    pub failed: u32,
    /// 是否有命令真的改变了模型。决定 `version` 是否推进。
    pub changed_model: bool,
    /// 这次提交是否来自逃生舱 [`FrameContext::commit_now`]。
    pub forced: bool,
}

impl CommitReport {
    /// 全部成功且至少有一条生效——正常情况下每帧就应该是这个样子。
    pub const fn is_clean(&self) -> bool {
        self.failed == 0 && self.applied > 0
    }

    /// 有没有任何动静（失败也算动静）。
    pub const fn is_noop(&self) -> bool {
        self.applied == 0 && self.failed == 0
    }
}

/// 一帧的命令收集器 + 提交点。
#[derive(Clone, Debug)]
pub struct FrameContext<C> {
    queue: Vec<C>,
    version: Version,
    /// 上一条入队命令的折叠键。`None` 表示上一条不可折叠，或队列刚被清空。
    last_key: Option<CmdKey>,
    forced_commits: u32,
    diagnostics: Vec<&'static str>,
}

impl<C> FrameContext<C> {
    pub fn new(version: Version) -> Self {
        Self {
            queue: Vec::new(),
            version,
            last_key: None,
            forced_commits: 0,
            diagnostics: Vec::new(),
        }
    }

    pub const fn version(&self) -> Version {
        self.version
    }

    /// 队列里排着多少条。
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// 入队，仅收集不执行。**不可折叠**。
    pub fn push(&mut self, cmd: C) {
        self.queue.push(cmd);
        self.last_key = None;
    }

    /// 入队，且允许与「上一条同键命令」折叠——折叠时上一条被替换掉。
    ///
    /// 只在紧邻的同键命令之间生效；中间插了别的 key 或用了 `push`，就不再折叠。
    pub fn push_coalescing(&mut self, cmd: C, key: CmdKey) {
        if self.last_key == Some(key)
            && let Some(last) = self.queue.last_mut()
        {
            *last = cmd;
            return;
        }
        self.queue.push(cmd);
        self.last_key = Some(key);
    }

    /// 帧末唯一写点。按 FIFO 逐条应用，应用完清空队列。
    pub fn commit(&mut self, mut apply: impl FnMut(&C) -> ApplyOutcome) -> CommitReport {
        let mut report = CommitReport::default();
        let pending = core::mem::take(&mut self.queue);
        self.last_key = None;

        for cmd in &pending {
            match apply(cmd) {
                ApplyOutcome::Changed => {
                    report.applied += 1;
                    report.changed_model = true;
                }
                ApplyOutcome::Unchanged => report.applied += 1,
                ApplyOutcome::Failed => report.failed += 1,
            }
        }

        if report.changed_model {
            self.version = self.version.next();
        }
        // 失败的命令不留在队列里重试：目标已经不存在，重试只会一直失败。
        report
    }

    /// 逃生舱：帧中立即提交。
    ///
    /// 它会立刻应用队列并推进版本，**让本帧剩余部分的读一致性承诺失效**，
    /// 并留下一条诊断。诊断要可被统计：如果它频繁出现，说明设计有问题，
    /// 而不是说明这个 API 好用。
    pub fn commit_now(
        &mut self,
        apply: impl FnMut(&C) -> ApplyOutcome,
        reason: &'static str,
    ) -> CommitReport {
        let mut report = self.commit(apply);
        report.forced = true;
        self.forced_commits += 1;
        self.diagnostics.push(reason);
        report
    }

    /// 累计的破例次数与原因。调用方在帧末取走并记日志 / 上报遥测。
    pub fn forced_commits(&self) -> u32 {
        self.forced_commits
    }

    pub fn take_diagnostics(&mut self) -> Vec<&'static str> {
        core::mem::take(&mut self.diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, PartialEq, Eq, Debug)]
    enum Cmd {
        SetPos(u64, i32),
        Delete(u64),
        Select(u64),
        Broken,
    }

    fn apply(cmd: &Cmd) -> ApplyOutcome {
        match cmd {
            Cmd::SetPos(..) => ApplyOutcome::Changed,
            Cmd::Delete(_) => ApplyOutcome::Changed,
            // 「选中」改了视图态但没改文档模型。
            Cmd::Select(_) => ApplyOutcome::Unchanged,
            Cmd::Broken => ApplyOutcome::Failed,
        }
    }

    #[test]
    fn version_advances_once_per_frame_not_once_per_command() {
        let mut ctx = FrameContext::new(Version::ZERO);
        for i in 0..100 {
            ctx.push(Cmd::SetPos(1, i));
        }
        let report = ctx.commit(apply);
        assert_eq!(report.applied, 100);
        assert!(report.changed_model);
        assert_eq!(
            ctx.version(),
            Version::new(1),
            "一帧只推进一版，否则帧间判定失效"
        );
    }

    #[test]
    fn pure_ui_commands_do_not_advance_version() {
        let mut ctx = FrameContext::new(Version::new(3));
        ctx.push(Cmd::Select(7));
        let report = ctx.commit(apply);
        assert_eq!(report.applied, 1);
        assert!(!report.changed_model);
        assert_eq!(ctx.version(), Version::new(3));
    }

    #[test]
    fn failure_does_not_stop_the_batch() {
        let mut ctx = FrameContext::new(Version::ZERO);
        ctx.push(Cmd::Delete(1));
        ctx.push(Cmd::Broken);
        ctx.push(Cmd::Delete(2));
        let report = ctx.commit(apply);
        assert_eq!((report.applied, report.failed), (2, 1));
        assert!(report.changed_model);
        assert!(ctx.is_empty(), "失败的命令不留队重试");
        assert!(!report.is_clean());
    }

    #[test]
    fn commit_keeps_fifo_order() {
        use std::cell::RefCell;
        let seen = RefCell::new(Vec::new());
        let mut ctx = FrameContext::new(Version::ZERO);
        ctx.push(Cmd::SetPos(1, 0));
        ctx.push(Cmd::Select(2));
        ctx.push(Cmd::Delete(3));
        ctx.commit(|c| {
            seen.borrow_mut().push(c.clone());
            apply(c)
        });
        assert_eq!(
            seen.into_inner(),
            vec![Cmd::SetPos(1, 0), Cmd::Select(2), Cmd::Delete(3)]
        );
    }

    #[test]
    fn coalescing_folds_only_consecutive_same_key() {
        let mut ctx = FrameContext::new(Version::ZERO);
        let key = CmdKey(0xA);
        ctx.push_coalescing(Cmd::SetPos(1, 1), key);
        ctx.push_coalescing(Cmd::SetPos(1, 2), key);
        ctx.push_coalescing(Cmd::SetPos(1, 3), key);
        assert_eq!(ctx.pending(), 1, "同键连续三条只留最后一条");

        // 换个 key 就不折。
        ctx.push_coalescing(Cmd::SetPos(2, 9), CmdKey(0xB));
        assert_eq!(ctx.pending(), 2);

        // 用普通 push 打断连续性，之后再同键也不折回上一条。
        ctx.push(Cmd::Select(5));
        ctx.push_coalescing(Cmd::SetPos(1, 4), key);
        assert_eq!(ctx.pending(), 4);

        use std::cell::RefCell;
        let seen = RefCell::new(Vec::new());
        ctx.commit(|c| {
            seen.borrow_mut().push(c.clone());
            apply(c)
        });
        assert_eq!(
            seen.into_inner(),
            vec![
                Cmd::SetPos(1, 3),
                Cmd::SetPos(2, 9),
                Cmd::Select(5),
                Cmd::SetPos(1, 4),
            ]
        );
    }

    #[test]
    fn failed_command_does_not_block_coalescing_of_same_key() {
        // 折叠发生在入队阶段，与上一帧的失败无关；这条测的是「同一帧里折叠不会
        // 把失败信息吞掉」——失败的命令要么没折，要么折掉后只剩最后一次尝试。
        let mut ctx = FrameContext::new(Version::ZERO);
        let key = CmdKey(1);
        ctx.push_coalescing(Cmd::SetPos(1, 1), key);
        ctx.push_coalescing(Cmd::Broken, key);
        assert_eq!(ctx.pending(), 1);
        let report = ctx.commit(apply);
        assert_eq!(report.failed, 1);
        assert!(!report.changed_model);
    }

    #[test]
    fn commit_now_is_counted_and_explained() {
        let mut ctx = FrameContext::new(Version::ZERO);
        ctx.push(Cmd::SetPos(1, 1));
        let report = ctx.commit_now(apply, "胜负判定后再决定是否关闭窗口");
        assert!(report.forced);
        assert_eq!(ctx.forced_commits(), 1);
        assert_eq!(ctx.take_diagnostics(), vec!["胜负判定后再决定是否关闭窗口"]);
        assert!(ctx.take_diagnostics().is_empty(), "诊断取走即清空");
        assert_eq!(ctx.version(), Version::new(1));
    }

    #[test]
    fn empty_commit_is_noop() {
        let mut ctx = FrameContext::new(Version::new(2));
        let report = ctx.commit(apply);
        assert!(report.is_noop());
        assert_eq!(ctx.version(), Version::new(2));
    }
}
