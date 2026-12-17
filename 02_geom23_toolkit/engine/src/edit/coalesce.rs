// USD 符合性待核：未过契约 §21 三闸
//! 是什么：命令合并规则——同一目标、同一类操作在时间窗内连续出现，合并成一条撤销记录。
//! 参数和返回：[`CoalesceKey`]；[`MergeState`]；[`MergeState::should_merge`]。
//! 一般用法：拖拽期间每帧生成一条补丁，提交前问 `should_merge`；命中就并进上一条，不新开栈项。
//! 用在：engine 拖拽 / 连续数值输入的历史条目合并。

use std::time::{Duration, Instant};

/// 合并身份：命令类别 + 目标对象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoalesceKey {
    /// 命令类别（移动 / 改色 / 输入字符……）。
    pub kind: u32,
    /// 目标对象 id。
    pub target: u32,
}

/// 合并状态：记住上一条命令的身份与时间，供下一条判定是否合并。
#[derive(Clone, Debug)]
pub struct MergeState {
    last: Option<(CoalesceKey, Instant)>,
    window: Duration,
}

impl Default for MergeState {
    fn default() -> Self {
        Self::new(Duration::from_millis(400))
    }
}

impl MergeState {
    /// 建状态：`window` 是连续命令可合并的时间窗。
    pub fn new(window: Duration) -> Self {
        Self {
            last: None,
            window,
        }
    }

    /// 下一条命令是否该并进上一条：同身份且在时间窗内。
    pub fn should_merge(&mut self, key: CoalesceKey, now: Instant) -> bool {
        match self.last {
            Some((last_key, last_at)) => {
                let same = last_key == key;
                let fresh = now.duration_since(last_at) <= self.window;
                same && fresh
            }
            None => false,
        }
    }

    /// 记录一条已落栈的命令身份（合并或新开都要调）。
    pub fn record(&mut self, key: CoalesceKey, now: Instant) {
        self.last = Some((key, now));
    }

    /// 清状态（命令分支切换 / 失焦时调）。
    pub fn reset(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_key_within_window_merges() {
        let mut state = MergeState::default();
        let now = Instant::now();
        let key = CoalesceKey { kind: 1, target: 7 };
        state.record(key, now);
        assert!(state.should_merge(key, now + Duration::from_millis(120)));
    }

    #[test]
    fn different_key_or_stale_does_not_merge() {
        let mut state = MergeState::default();
        let now = Instant::now();
        let key = CoalesceKey { kind: 1, target: 7 };
        state.record(key, now);
        let other = CoalesceKey { kind: 1, target: 8 };
        assert!(!state.should_merge(other, now + Duration::from_millis(100)));
        assert!(!state.should_merge(key, now + Duration::from_millis(500)));
    }
}
