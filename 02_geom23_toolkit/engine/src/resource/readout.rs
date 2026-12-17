// USD 符合性待核：未过契约 §21 三闸
//! 是什么：数据块：字段到一行文字，只搬运不计算。
//! 参数和返回：Readout::new/with_counts/with_our_bytes；write_into(&mut String)/line()/console_line()。
//! 一般用法：面板与控制台共用同一个 line()，取不到写 `N/A`。
//! 用在案例：3D 案例 面板底部与控制台的那行账本读数

use core::fmt::Write as _;

use geom23_core::mem::bytes::format_size;

use super::ledger::Counts;

/// 是什么：一行读数的展示投影；字段全是 `Option`，「不知道」与「是 0」必须能分开。
/// 参数：无。
/// 返回：无。
/// 用在哪：案例面板与控制台共用的那一行。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Readout {
    /// 账本四计数；`None` = 账本没接，展示为 `N/A`。
    pub counts: Option<Counts>,
    /// 「我们的」显存字节（`Telemetry.gpu.our_bytes` 那一格）；`None` = 未接账本 → `OUR N/A`。
    ///
    /// 这不是整机显存（两个数字别混），也不许拿整机数顶替。
    pub our_bytes: Option<u64>,
}

impl Readout {
    /// 是什么：空读数——两个字段都是 `None`（账本没接、`our_bytes` 取不到），展示为 `N/A` 而不是 0。
    /// 参数：无。
    /// 返回：`Readout` 常量。
    /// 用在哪：案例起手建面板读数，之后用 `with_counts` / `with_our_bytes` 接真值。
    pub const fn new() -> Self {
        Self {
            counts: None,
            our_bytes: None,
        }
    }

    /// 是什么：接入账本四数。
    /// 参数：`counts` 账本快照。
    /// 返回：`self`（链式）。
    /// 用在哪：`RuntimeTable::counts()` 出来后立刻接上。
    pub const fn with_counts(mut self, counts: Counts) -> Self {
        self.counts = Some(counts);
        self
    }

    /// 是什么：接入「我们的」显存字节。
    /// 参数：`bytes` 本项目自己分配到的字节数（不是整机显存）。
    /// 返回：`self`（链式）。
    /// 用在哪：真实分配账本接上那天；本示范取不到真值，所以 `None` 才是正确读数。
    #[allow(dead_code)]
    pub const fn with_our_bytes(mut self, bytes: u64) -> Self {
        self.our_bytes = Some(bytes);
        self
    }

    /// 是什么：**唯一的格式化出口**，写进调用方给的缓冲，不新建 `String`。
    /// 参数：`out` 目标缓冲，按现有内容追加。
    /// 返回：无。
    /// 用在哪：`line()` / `console_line()` 都走它；面板热路径直接调它。
    pub fn write_into(&self, out: &mut String) {
        match self.counts {
            Some(c) => {
                let _ = write!(
                    out,
                    "LIVE {} | RETIRING {} | FREED {} | CREATED {}",
                    c.live, c.retiring, c.freed, c.created
                );
            }
            None => out.push_str("LIVE N/A | RETIRING N/A | FREED N/A | CREATED N/A"),
        }

        out.push_str(" | OUR ");
        match self.our_bytes {
            // 字节只经 `core::mem::bytes::format_size`，第二处格式化即违规。
            Some(b) => {
                let _ = write!(out, "{}", format_size(b));
            }
            None => out.push_str("N/A"),
        }
    }

    /// 是什么：面板一行（便捷版，内部新建 `String`）。
    /// 参数：无。
    /// 返回：`String` 一行文本。
    /// 用在哪：每帧热路径别调它，用 `write_into`；控制台与演示用它。
    pub fn line(&self) -> String {
        let mut out = String::new();
        self.write_into(&mut out);
        out
    }

    /// 是什么：控制台一行，与 `line()` 同源，不是第二段格式化。
    /// 参数：无。
    /// 返回：`String`，与 `line()` 逐字相同。
    /// 用在哪：日志与截图核对；与面板那一行必须逐字一致。
    pub fn console_line(&self) -> String {
        self.line()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 取不到写 `N/A`，不许写 0——`0%` 会被读成「确实没有」，与「不知道」是两件事。
    #[test]
    fn s22_missing_value_writes_na() {
        let r = Readout::new();
        let line = r.line();
        assert!(line.contains("LIVE N/A"), "{}", line);
        assert!(line.contains("CREATED N/A"), "{}", line);
        assert!(line.contains("OUR N/A"), "{}", line);
        // 不许把「不知道」写成 0
        assert!(!line.contains("LIVE 0"), "{}", line);
        assert!(!line.contains("OUR 0 B"), "{}", line);

        // 接上账本之后同一行结构不变，只是数字出现
        let r = Readout::new().with_counts(Counts {
            created: 3,
            live: 1,
            retiring: 1,
            freed: 1,
        });
        let line = r.line();
        assert!(line.contains("LIVE 1"), "{}", line);
        assert!(line.contains("FREED 1"), "{}", line);
        assert!(!line.contains("N/A | RETIRING"), "{}", line);
    }

    /// 面板与控制台逐字一致——同一格不许在两处各 `format!` 一次。
    #[test]
    fn s22_single_formatter() {
        let r = Readout::new()
            .with_counts(Counts {
                created: 4,
                live: 2,
                retiring: 1,
                freed: 1,
            })
            .with_our_bytes(2 * 1024 * 1024);
        assert_eq!(r.line(), r.console_line());

        // 字节那格确实走 `format_size`（1024 进制、两位小数），不是自己拼 "2 MB"
        assert!(r.line().contains("2.00 MB"), "{}", r.line());
    }
}
