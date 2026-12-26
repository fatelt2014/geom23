// 代码风格鸿蒙化
// USD 未涉及：只聚合「名字 + 毫秒 + 成败」三列读数
//! 原始读数聚合：应用侧每帧可打一行原始步骤读数（见 [`parse_line`]），
//! `step_log --stdin` 把它们按步骤名聚成一行：次数 / 中位数 / 均值 / 最小 / 最大 / 失败数。
//!
//! 口径沿用 V2 `bench_step_log.ps1`：单次读数噪声大，**逐步骤取中位数**才有参考价值。

/// 一个步骤的聚合结果。
#[derive(Clone, Debug, PartialEq)]
pub struct SampleSummary {
    /// 步骤名（含序号，如 `05 合成`）。
    pub name: String,
    /// 本步骤的全部耗时读数（毫秒，含失败读数）。
    pub values_ms: Vec<f64>,
    /// 失败次数。
    pub failures: u64,
}

impl SampleSummary {
    /// 读数条数（含失败）。
    pub fn count(&self) -> usize {
        self.values_ms.len()
    }

    /// 成功条数。
    pub fn ok_count(&self) -> usize {
        self.count().saturating_sub(self.failures as usize)
    }

    /// 中位数（毫秒；偶数条取中间两条的均值；没读数给 `None`）。
    pub fn median(&self) -> Option<f64> {
        if self.values_ms.is_empty() {
            return None;
        }
        let mut sorted = self.values_ms.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mid = sorted.len() / 2;
        if sorted.len() % 2 == 1 {
            Some(sorted[mid])
        } else {
            Some((sorted[mid - 1] + sorted[mid]) * 0.5)
        }
    }

    /// 均值（毫秒；没读数给 `None`）。
    pub fn mean(&self) -> Option<f64> {
        if self.values_ms.is_empty() {
            return None;
        }
        Some(self.values_ms.iter().sum::<f64>() / self.values_ms.len() as f64)
    }

    /// 最小读数（毫秒）。
    pub fn min(&self) -> Option<f64> {
        self.values_ms.iter().copied().reduce(f64::min)
    }

    /// 最大读数（毫秒）。
    pub fn max(&self) -> Option<f64> {
        self.values_ms.iter().copied().reduce(f64::max)
    }
}

/// 原始读数聚合器：按步骤名分桶，按首次出现顺序出表。
#[derive(Clone, Debug, Default)]
pub struct Aggregator {
    rows: Vec<SampleSummary>,
}

impl Aggregator {
    /// 空聚合器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 收一条读数。
    pub fn push(&mut self, name: &str, ms: f64, ok: bool) {
        let row = match self.rows.iter_mut().find(|row| row.name == name) {
            Some(row) => row,
            None => {
                self.rows.push(SampleSummary {
                    name: name.to_owned(),
                    values_ms: Vec::new(),
                    failures: 0,
                });
                self.rows.last_mut().expect("刚压入一行")
            }
        };
        if !ok {
            row.failures += 1;
        }
        row.values_ms.push(ms);
    }

    /// 吃一整段原始文本（每行一条读数），返回成功解析的行数（空行 / 坏行跳过）。
    pub fn extend_from_text(&mut self, text: &str) -> usize {
        let mut parsed = 0;
        for line in text.lines() {
            if let Some((name, ms, ok)) = parse_line(line) {
                self.push(&name, ms, ok);
                parsed += 1;
            }
        }
        parsed
    }

    /// 全部步骤（按首次出现顺序）。
    pub fn summaries(&self) -> &[SampleSummary] {
        &self.rows
    }

    /// 全部步骤的失败次数合计。
    pub fn total_failures(&self) -> u64 {
        self.rows.iter().map(|row| row.failures).sum()
    }
}

/// 解析一行原始读数。支持两种写法（列之间用制表符分隔）：
///
/// - `step_log<TAB>步骤名<TAB>毫秒<TAB>ok|fail`（应用带前缀的原始行）；
/// - `步骤名<TAB>毫秒<TAB>ok|fail`（第三列省略时按成功算）。
///
/// 名字为空、毫秒不是非负有限数、成败列认不出来 → `None`（坏行跳过）。
pub fn parse_line(line: &str) -> Option<(String, f64, bool)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let fields: Vec<&str> = trimmed.split('\t').map(str::trim).collect();
    let fields = if fields.first() == Some(&"step_log") {
        &fields[1..]
    } else {
        &fields[..]
    };
    if fields.len() < 2 {
        return None;
    }
    let name = fields[0];
    if name.is_empty() {
        return None;
    }
    let ms: f64 = fields[1].parse().ok()?;
    if !ms.is_finite() || ms < 0.0 {
        return None;
    }
    let ok = match fields.get(2).copied() {
        None | Some("") | Some("ok") | Some("true") | Some("1") => true,
        Some("fail") | Some("false") | Some("0") => false,
        Some(_) => return None,
    };
    Some((name.to_owned(), ms, ok))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prefixed_and_plain_lines() {
        assert_eq!(
            parse_line("step_log\t05 合成\t12.500\tok"),
            Some(("05 合成".to_owned(), 12.5, true))
        );
        assert_eq!(
            parse_line("06 编码\t0.4\tfail"),
            Some(("06 编码".to_owned(), 0.4, false))
        );
        assert_eq!(
            parse_line("07 上屏\t1.2"),
            Some(("07 上屏".to_owned(), 1.2, true))
        );
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("坏行没有制表符"), None);
        assert_eq!(parse_line("step_log\t名\t不是数\tok"), None);
        assert_eq!(parse_line("名\t-1\tok"), None, "负耗时是坏行");
    }

    #[test]
    fn median_and_mean_follow_the_v2_median_rule() {
        let mut agg = Aggregator::new();
        agg.push("05 合成", 10.0, true);
        agg.push("05 合成", 30.0, true);
        agg.push("05 合成", 20.0, true);
        agg.push("05 合成", 40.0, false);
        agg.push("06 编码", 1.0, true);

        let rows = agg.summaries();
        assert_eq!(rows.len(), 2, "按首次出现顺序");
        let compose = &rows[0];
        assert_eq!(compose.count(), 4);
        assert_eq!(compose.ok_count(), 3);
        assert_eq!(compose.failures, 1);
        assert_eq!(compose.median(), Some(25.0), "偶数条取中间两条均值");
        assert_eq!(compose.mean(), Some(25.0));
        assert_eq!(compose.min(), Some(10.0));
        assert_eq!(compose.max(), Some(40.0));
        assert_eq!(agg.total_failures(), 1);
    }

    #[test]
    fn extend_from_text_skips_bad_lines_and_reports_count() {
        let text = "step_log\t05 合成\t2.0\tok\n\n垃圾行\nstep_log\t05 合成\t4.0\tok\n";
        let mut agg = Aggregator::new();
        assert_eq!(agg.extend_from_text(text), 2);
        let row = &agg.summaries()[0];
        assert_eq!(row.count(), 2);
        assert_eq!(row.median(), Some(3.0));
    }
}
