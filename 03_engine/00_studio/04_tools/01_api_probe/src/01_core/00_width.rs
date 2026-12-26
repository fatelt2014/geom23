//! 终端显示宽度：中文占两列，`{:<28}` 按字符数补空格会整体左偏。
//!
//! 只认「宽 / 窄」两档，够终端表格用；不做 Unicode 组合字符与 emoji 的精细处理。

/// 按显示宽度补空格到 `width` 列（中文算 2）。
pub fn pad(text: &str, width: usize) -> String {
    let mut out = String::from(text);
    for _ in disp_width(text)..width {
        out.push(' ');
    }
    out
}

/// 字符串在终端上的显示宽度。
pub fn disp_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// 单个字符的显示宽度：CJK / 全角算 2，其余算 1。
fn char_width(c: char) -> usize {
    let u = c as u32;
    let wide = matches!(
        u,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
    );
    if wide {
        2
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::{disp_width, pad};

    #[test]
    fn cjk_counts_as_two_columns() {
        assert_eq!(disp_width("库"), 2);
        assert_eq!(disp_width("耗时"), 4);
        assert_eq!(disp_width("ab"), 2);
        assert_eq!(disp_width("a库"), 3);
    }

    #[test]
    fn pad_fills_to_display_width_not_char_count() {
        // 「库」占 2 列，补到 6 需要 4 个空格。
        assert_eq!(pad("库", 6), "库    ");
        assert_eq!(pad("math", 6), "math  ");
        // 已经够宽不动。
        assert_eq!(pad("contracts", 6), "contracts");
    }
}
