// USD 符合性待核：未过契约 §21 三闸
//! 是什么：运行时资源唯一一本进出账，四数对账。
//! 参数和返回：Counts 的 created/live/retiring/freed 与 ZERO/is_consistent；Ledger 的 on_spawn/on_publish/on_remove/on_retire/check。
//! 一般用法：表每次增删记一笔，交付前 check() 断言，不看整机内存。
//! 用在案例：3D 案例 的账本读数与单测断言
//! 公式：不变量 created = live + retiring + freed；publish 时 live−1、retiring+1；回收时 retiring−1、freed+1
//! 符号：created 累计创建；live 在用；retiring 待回收；freed 已回收，单位都是条目（u64）
//! 核心思想：四数对账是唯一不变量，任何一次增删都必须让等式成立；check() 一旦不等就是生命周期实现有 bug，而不是「大概漏了一点」

use core::fmt;

/// 是什么：四个计数的一次快照。
/// 参数：无。
/// 返回：无。
/// 用在哪：`RuntimeTable::counts()` 的返回类型，也是 `readout::Readout` 的输入。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// `created`：只增不减，建过一次就记一辈子（身份不复用，blender.md:471）。
    pub created: u64,
    /// `live`：此刻在表里、未退场的条目。
    pub live: u64,
    /// `retiring`：已标记退场、值还没还的条目。
    pub retiring: u64,
    /// `freed`：已从表里移除（`end_frame` / `trim_gpu` 返回的那批），只增不减。
    pub freed: u64,
}

impl Counts {
    /// 是什么：四个计数全 0 的快照——新建账本的起手值，也是「还没记过任何事件」的基线。
    /// 返回：`Counts` 常量（`created` / `live` / `retiring` / `freed` 皆 0）。
    /// 用在哪：`Ledger::new()` 的初值；对账时作比较基线。
    pub const ZERO: Self = Self {
        created: 0,
        live: 0,
        retiring: 0,
        freed: 0,
    };

    /// 是什么：判不变量是否成立。
    /// 参数：无（读 `self`）。
    /// 返回：`true` 当且仅当 `created == live + retiring + freed`。
    /// 用在哪：`Ledger::check` 与单测断言。
    pub fn is_consistent(self) -> bool {
        self.created == self.live + self.retiring + self.freed
    }
}

impl fmt::Display for Counts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "created {} · live {} · retiring {} · freed {}",
            self.created, self.live, self.retiring, self.freed
        )
    }
}

/// 是什么：账目不符时的报告，带四个数。
/// 参数：无。
/// 返回：无。
/// 用在哪：`Ledger::check` 的 `Err` 载荷，也是 `ChecksumMismatch::Ledger` 的内层。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub counts: Counts,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "账目不符：created {} != live {} + retiring {} + freed {}",
            self.counts.created, self.counts.live, self.counts.retiring, self.counts.freed
        )
    }
}

/// 是什么：一本账；所有入口都是「记一笔」，不做判断——判断在 `check()`。
/// 参数：无。
/// 返回：无。
/// 用在哪：`RuntimeTable` 内部持有，对外只经 `counts()` 暴露。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    counts: Counts,
}

impl Ledger {
    /// 是什么：空账本——内部计数取 `Counts::ZERO`。
    /// 参数：无。
    /// 返回：`Ledger` 常量。
    /// 用在哪：`RuntimeTable` 建表时起手；此后只经 `on_spawn` / `on_publish` / `on_retire` / `on_freed` 递增。
    pub const fn new() -> Self {
        Self {
            counts: Counts::ZERO,
        }
    }

    /// 是什么：记一条新建（`Created`）。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：`RuntimeTable::spawn` 之后。
    pub fn on_spawn(&mut self) {
        self.counts.created += 1;
        self.counts.live += 1;
    }

    /// 是什么：记一次 `Created → Live`；`live` 的数不变，只是态变了。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：`RuntimeTable::publish` 成功之后；留这个入口只为让调用点读起来对称。
    pub fn on_publish(&mut self) {
        // live 已经在 `on_spawn` 里记过，这里不改数。
    }

    /// 是什么：记 `n` 条进入 `Retiring`。
    /// 参数：`n` 本次新标记的条目数（级联可能一次标多条）。
    /// 返回：无。
    /// 用在哪：`RuntimeTable::remove` 成功之后。
    pub fn on_retire(&mut self, n: u32) {
        let n = n as u64;
        debug_assert!(self.counts.live >= n, "retire more than live");
        self.counts.live = self.counts.live.saturating_sub(n);
        self.counts.retiring += n;
    }

    /// 是什么：记 `n` 条帧末回收（`Retiring → Freed`）。
    /// 参数：`n` 真正 `Freed` 的条目数。
    /// 返回：无。
    /// 用在哪：`RuntimeTable::flush` 之后。
    pub fn on_freed(&mut self, n: usize) {
        let n = n as u64;
        debug_assert!(self.counts.retiring >= n, "free more than retiring");
        self.counts.retiring = self.counts.retiring.saturating_sub(n);
        self.counts.freed += n;
    }

    /// 是什么：取四数快照。
    /// 参数：无。
    /// 返回：`Counts`。
    /// 用在哪：`RuntimeTable::counts` 与 `readout` 的输入。
    pub const fn counts(&self) -> Counts {
        self.counts
    }

    /// 是什么：可调用的对账，不变量破了就返回 `Err`。
    /// 参数：无。
    /// 返回：`Ok(())` 或 `Err(Mismatch)`（带四数）。
    /// 用在哪：生产路径与测试都用它；`debug` 下另有 `assert_consistent` 立即炸出。
    pub fn check(&self) -> Result<(), Mismatch> {
        if self.counts.is_consistent() {
            Ok(())
        } else {
            Err(Mismatch {
                counts: self.counts,
            })
        }
    }

    /// 是什么：`debug` 构建里直接断言不变量，`release` 里退化成忽略 `check()` 的返回值。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：`RuntimeTable` 每次改账之后（`debug` 下谁改坏了当场知道）。
    pub fn assert_consistent(&self) {
        debug_assert!(
            self.counts.is_consistent(),
            "{}",
            Mismatch {
                counts: self.counts
            }
        );
        let _ = self.check();
    }

    /// 是什么：「删 N 条 → `retiring` 涨 N、`live` 降 N」的读数断言工具（表格判据）。
    /// 参数：`before` 删前快照、`after` 删后快照、`removed` 本次标记数。
    /// 返回：`true` 四个数的变化与预期一致。
    /// 用在哪：`demo` 的第 3 步与单测；只比这四个数，**不看整机内存 / 显存**。
    pub fn check_removed(before: Counts, after: Counts, removed: u32) -> bool {
        let n = removed as u64;
        after.retiring == before.retiring + n
            && after.live == before.live.saturating_sub(n)
            && after.freed == before.freed
            && after.created == before.created
    }

    /// 是什么：「帧末回收 N 条 → `freed` 涨 N、`retiring` 降 N」的读数断言工具。
    /// 参数：`before` 回收前快照、`after` 回收后快照、`freed` 本帧真正 Freed 的数。
    /// 返回：`true` 四个数的变化与预期一致。
    /// 用在哪：`demo` 的第 4 步与单测。
    pub fn check_freed(before: Counts, after: Counts, freed: usize) -> bool {
        let n = freed as u64;
        after.freed == before.freed + n
            && after.retiring == before.retiring.saturating_sub(n)
            && after.live == before.live
            && after.created == before.created
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 账本对账——建 / 提 / 删 / 回收四步之后四个数自洽，且两条读数断言工具成立。
    #[test]
    fn s4_ledger_matches_counts() {
        let mut led = Ledger::new();
        led.on_spawn();
        led.on_spawn();
        led.on_spawn();
        led.on_publish();
        assert_eq!(
            led.counts(),
            Counts {
                created: 3,
                live: 3,
                retiring: 0,
                freed: 0
            }
        );

        let before = led.counts();
        led.on_retire(2);
        assert!(Ledger::check_removed(before, led.counts(), 2));
        assert!(led.check().is_ok());

        let before = led.counts();
        led.on_freed(2);
        assert!(Ledger::check_freed(before, led.counts(), 2));
        assert_eq!(
            led.counts(),
            Counts {
                created: 3,
                live: 1,
                retiring: 0,
                freed: 2
            }
        );
        led.assert_consistent();
    }
}
