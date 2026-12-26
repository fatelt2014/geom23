// 代码风格鸿蒙化
// USD 未涉及：终端表格排版，不认识任何场景对象
//! 终端打表：中文按两列宽估算，保证各列对齐（沿用 V2 `step_log` 的表形）。

use crate::log::Step;

/// 终端显示宽度（东亚宽字符按两列算）。
pub fn display_width(text: &str) -> usize {
    text.chars()
        .map(|c| if (c as u32) > 0x2E7F { 2 } else { 1 })
        .sum()
}

/// 按显示宽度把 `text` 右侧补空格到 `width` 列。
pub fn pad_right(text: &str, width: usize) -> String {
    let pad = width.saturating_sub(display_width(text));
    format!("{text}{}", " ".repeat(pad))
}

/// 把步骤表打到 stderr（`┌─ 步骤耗时：…` 表头 + 每步一行 + 合计）。
pub fn print_rows(label: &str, rows: &[Step]) {
    if rows.is_empty() {
        return;
    }
    let width = rows
        .iter()
        .map(|row| display_width(&row.name))
        .max()
        .unwrap_or(0)
        .max(12);
    let total: f32 = rows.iter().map(|row| row.ms.max(0.0)).sum();
    let failed = rows.iter().filter(|row| !row.ok).count();
    eprintln!(
        "┌─ 步骤耗时：{label} ── {}",
        if failed == 0 {
            "全部成功 ✅".to_owned()
        } else {
            format!("存在失败 ❌（{failed} 步）")
        }
    );
    for row in rows {
        let mark = if row.ok { "✅" } else { "❌" };
        let note = row
            .note
            .as_deref()
            .filter(|note| !note.is_empty())
            .map(|note| format!("  // {note}"))
            .unwrap_or_default();
        eprintln!(
            "│ {mark} {}  {:>8.2} ms{note}",
            pad_right(&row.name, width),
            row.ms
        );
    }
    eprintln!("└─ 合计 {:.2} ms（{} 步）", total, rows.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_characters_count_two_columns() {
        // `0` / `1` / 空格各 1 列，四个汉字各 2 列。
        assert_eq!(display_width("01 摊平网格"), 3 + 4 * 2);
        assert_eq!(display_width("ui"), 2);
        assert_eq!(pad_right("05 合成", 10), "05 合成   ");
    }
}
