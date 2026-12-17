// USD 符合性待核：未过契约 §21 三闸
//! 是什么：告警收集器：限流、按 code 去重、同类聚合成「×N」。
//! 参数和返回：Collector::new(上限)；push(Warning)；drain() -> Vec<Warning>；dropped() -> usize。
//! 一般用法：一次导入可能产生上千条同类告警，聚合后再给界面，避免刷屏。
//! 用在案例：暂无

use std::cell::RefCell;

use super::warning::{Level, Warning};

/// 收集器上限。超过 500 条，用户不会逐条看，只会看汇总。
pub const MAX_WARNINGS: usize = 500;

/// 去重表槽位数（固定，无分配）。
const TABLE_SLOTS: usize = 1024;

const EMPTY: u32 = u32::MAX;

struct Collector {
    items: Vec<Warning>,
    /// 开放寻址表：槽位存 `items` 的下标。
    table: Vec<u32>,
    /// 因超过上限而被丢弃的条数。
    dropped: u32,
    enabled: bool,
}

impl Collector {
    fn new() -> Self {
        Self {
            items: Vec::with_capacity(64),
            table: vec![EMPTY; TABLE_SLOTS],
            dropped: 0,
            enabled: true,
        }
    }

    fn hash_key(code: u16, subject: &str) -> usize {
        // FNV-1a：够均匀、无随机源、可复现。
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in subject.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= code as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        (h as usize) % TABLE_SLOTS
    }

    /// 查找已存在的同键告警下标。表满或不存在时返回 `None`。
    fn find(&self, w: &Warning) -> Option<usize> {
        let mut slot = Self::hash_key(w.code.raw(), w.subject.as_str());
        for _ in 0..TABLE_SLOTS {
            match self.table[slot] {
                EMPTY => return None,
                idx => {
                    if self.items[idx as usize].same_issue(w) {
                        return Some(idx as usize);
                    }
                    slot = (slot + 1) % TABLE_SLOTS;
                }
            }
        }
        None
    }

    fn insert_slot(&mut self, w: &Warning, item_index: usize) -> bool {
        let mut slot = Self::hash_key(w.code.raw(), w.subject.as_str());
        for _ in 0..TABLE_SLOTS {
            if self.table[slot] == EMPTY {
                self.table[slot] = item_index as u32;
                return true;
            }
            slot = (slot + 1) % TABLE_SLOTS;
        }
        false
    }

    fn emit(&mut self, w: Warning) -> bool {
        if !self.enabled {
            return false;
        }
        if let Some(idx) = self.find(&w) {
            self.items[idx].merge(&w);
            return true;
        }
        if self.items.len() >= MAX_WARNINGS {
            self.dropped = self.dropped.saturating_add(w.count);
            return false;
        }
        let index = self.items.len();
        if !self.insert_slot(&w, index) {
            // 去重表满了：仍然保留告警，只是不再去重（下一轮 clear 会重置表）。
            self.dropped = self.dropped.saturating_add(0);
        }
        self.items.push(w);
        true
    }

    fn drain(&mut self) -> Vec<Warning> {
        let mut out = core::mem::take(&mut self.items);
        // 首次出现顺序已经是 `out` 的顺序；按级别降序做稳定排序，同级保持插入顺序。
        out.sort_by_key(|w| core::cmp::Reverse(w.level));
        self.table.iter_mut().for_each(|s| *s = EMPTY);
        self.dropped = 0;
        out
    }
}

thread_local! {
    static COLLECTOR: RefCell<Collector> = RefCell::new(Collector::new());
}

/// 记一条告警。返回是否被接受（被去重合并也算接受）。
///
/// 超过 [`MAX_WARNINGS`] 后返回 `false`，并把条数累加到溢出计数里。
pub fn emit(warning: Warning) -> bool {
    COLLECTOR.with(|c| c.borrow_mut().emit(warning))
}

/// 取走本线程收集到的全部告警（已按级别降序、同级保持首次出现顺序）。
///
/// **必须在产出告警的那个线程上调用**：收集器是线程局部的，
/// 任务跨线程时结果要随结果结构一起搬回主线程。
pub fn drain() -> Vec<Warning> {
    COLLECTOR.with(|c| c.borrow_mut().drain())
}

/// 把另一线程 drain 出来的告警合并进本线程收集器（保留去重与计数）。
pub fn merge(warnings: Vec<Warning>) {
    COLLECTOR.with(|c| {
        let mut c = c.borrow_mut();
        for w in warnings {
            c.emit(w);
        }
    });
}

/// 当前条数。
pub fn len() -> usize {
    COLLECTOR.with(|c| c.borrow().items.len())
}

pub fn is_empty() -> bool {
    len() == 0
}

/// 因超过上限被丢弃的条数。
pub fn dropped() -> u32 {
    COLLECTOR.with(|c| c.borrow().dropped)
}

/// 清空内容与去重表。**每个任务开始时调用**，否则上一次的告警会串到下一次。
pub fn clear() {
    COLLECTOR.with(|c| {
        let mut c = c.borrow_mut();
        c.items.clear();
        c.table.iter_mut().for_each(|s| *s = EMPTY);
        c.dropped = 0;
    });
}

/// 关闭后 `emit` 直接丢弃（用于性能敏感路径或测试）。
pub fn set_enabled(enabled: bool) {
    COLLECTOR.with(|c| c.borrow_mut().enabled = enabled);
}

pub fn is_enabled() -> bool {
    COLLECTOR.with(|c| c.borrow().enabled)
}

/// 最高级别（没有告警时返回 `None`）。
pub fn max_level() -> Option<Level> {
    COLLECTOR.with(|c| c.borrow().items.iter().map(|w| w.level).max())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::warning::Code;

    /// 收集器是线程局部的，测试之间会互相污染：每个用例开头先清。
    fn setup() {
        clear();
        set_enabled(true);
    }

    #[test]
    fn dedupe_merges_same_code_and_subject() {
        setup();
        for _ in 0..3 {
            emit(Warning::new(Level::Warning, Code::new(0x1001), "面索引越界").with_subject("a"));
        }
        assert_eq!(len(), 1);
        let out = drain();
        assert_eq!(out[0].count, 3);
    }

    #[test]
    fn different_subject_is_a_different_issue() {
        setup();
        emit(Warning::new(Level::Warning, Code::new(0x1001), "越界").with_subject("a"));
        emit(Warning::new(Level::Warning, Code::new(0x1001), "越界").with_subject("b"));
        assert_eq!(len(), 2);
    }

    #[test]
    fn sorted_by_level_then_insertion_order() {
        setup();
        emit(Warning::new(Level::Info, Code::new(0x0001), "info-1"));
        emit(Warning::new(Level::Error, Code::new(0x0002), "error-1"));
        emit(Warning::new(Level::Info, Code::new(0x0003), "info-2"));
        emit(Warning::new(Level::Warning, Code::new(0x0004), "warn-1"));

        let out = drain();
        let levels: Vec<Level> = out.iter().map(|w| w.level).collect();
        assert_eq!(
            levels,
            vec![Level::Error, Level::Warning, Level::Info, Level::Info]
        );
        assert_eq!(out[2].text.as_str(), "info-1");
        assert_eq!(out[3].text.as_str(), "info-2");
        assert_eq!(max_level_after(&out), Some(Level::Error));
    }

    fn max_level_after(items: &[Warning]) -> Option<Level> {
        items.iter().map(|w| w.level).max()
    }

    #[test]
    fn drain_clears_everything() {
        setup();
        emit(Warning::new(Level::Info, Code::new(0x0001), "x"));
        assert_eq!(drain().len(), 1);
        assert!(is_empty());
        assert!(drain().is_empty());
    }

    #[test]
    fn cap_limits_items_and_counts_dropped() {
        setup();
        for i in 0..(MAX_WARNINGS + 20) {
            emit(
                Warning::new(Level::Info, Code::new(0x0001), "spam").with_subject(&format!("s{i}")),
            );
        }
        assert_eq!(len(), MAX_WARNINGS);
        assert_eq!(dropped(), 20);
        let out = drain();
        assert_eq!(out.len(), MAX_WARNINGS);
        assert_eq!(dropped(), 0);
    }

    #[test]
    fn disabled_collector_ignores_warnings() {
        setup();
        set_enabled(false);
        assert!(!emit(Warning::new(Level::Warning, Code::new(1), "x")));
        assert!(is_empty());
        set_enabled(true);
        assert!(emit(Warning::new(Level::Warning, Code::new(1), "x")));
    }

    #[test]
    fn merge_preserves_counts() {
        setup();
        let mut a = Warning::new(Level::Warning, Code::new(0x1001), "越界");
        a.count = 5;
        merge(vec![a.clone(), a]);
        assert_eq!(len(), 1);
        assert_eq!(drain()[0].count, 10);
    }

    #[test]
    fn max_level_is_none_when_empty() {
        setup();
        assert_eq!(max_level(), None);
        emit(Warning::new(Level::Notice, Code::new(1), "x"));
        assert_eq!(max_level(), Some(Level::Notice));
    }
}