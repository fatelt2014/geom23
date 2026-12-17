// USD 符合性待核：未过契约 §21 三闸
//! 是什么：按字符而不是按字节的截断与省略号适配。
//! 参数和返回：truncate(s, max_chars) -> &str；fit(s, max_chars) -> Cow<str>，超长补省略号。
//! 一般用法：面板读数、列表项、状态栏文字超宽时用，中文与 emoji 不会被切坏。
//! 用在案例：暂无

use std::borrow::Cow;

/// 截断时补的省略号。ASCII 两个点，见模块文档。
pub const ELLIPSIS: &str = "..";

/// 字符数（不是字节数）。
pub fn char_count(s: &str) -> usize {
    s.chars().count()
}

/// 按字符数截断，超长时补 [`ELLIPSIS`]，结果总长不超过 `max_chars`。
pub fn truncate(s: &str, max_chars: usize) -> Cow<'_, str> {
    fit(s, max_chars, ELLIPSIS)
}

/// 按字符数截断，超长时补自定义 `tail`，结果总长不超过 `max_chars`。
pub fn fit<'a>(s: &'a str, max_chars: usize, tail: &str) -> Cow<'a, str> {
    if max_chars == 0 {
        return Cow::Borrowed("");
    }
    if char_count(s) <= max_chars {
        return Cow::Borrowed(s);
    }

    let tail_chars = char_count(tail);
    if tail_chars >= max_chars {
        // 预算装不下「省略号 + 正文」：只留 tail 的头几个字符。
        return Cow::Owned(tail.chars().take(max_chars).collect());
    }

    let keep = max_chars - tail_chars;
    let mut out: String = s.chars().take(keep).collect();
    out.push_str(tail);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_borrowed_without_copy() {
        let s = "hello";
        match truncate(s, 10) {
            Cow::Borrowed(v) => assert_eq!(v, "hello"),
            Cow::Owned(_) => panic!("没超长时不该复制"),
        }
        // 刚好等于预算也算「装得下」。
        assert!(matches!(truncate(s, 5), Cow::Borrowed("hello")));
    }

    #[test]
    fn long_ascii_text_is_truncated_to_exact_width() {
        assert_eq!(truncate("hello, world", 8), "hello,..");
        assert_eq!(char_count(&truncate("hello, world", 8)), 8);
        assert_eq!(truncate("hello", 0), "");
        assert_eq!(truncate("hello", 1), ".");
        assert_eq!(truncate("hello", 2), "..");
    }

    #[test]
    fn multibyte_chars_are_never_split() {
        let s = "中文标题很长很长";
        let out = truncate(s, 6);
        assert_eq!(out, "中文标题..");
        assert_eq!(char_count(&out), 6);
        // 结果必须是合法 UTF-8（截断只能发生在字符边界）。
        assert!(std::str::from_utf8(out.as_bytes()).is_ok());
    }

    #[test]
    fn emoji_counts_as_one_char() {
        let s = "😀😀😀😀😀";
        assert_eq!(char_count(s), 5);
        assert_eq!(truncate(s, 4), "😀😀..");
    }

    #[test]
    fn custom_tail_is_accounted_for() {
        assert_eq!(fit("abcdefgh", 5, "…"), "abcd…");
        assert_eq!(fit("abcdefgh", 5, ""), "abcde");
        // tail 自己就超预算：只留 tail 头部。
        assert_eq!(fit("abcdefgh", 2, "......"), "..");
    }

    #[test]
    fn char_count_matches_chars() {
        assert_eq!(char_count(""), 0);
        assert_eq!(char_count("abc"), 3);
        assert_eq!(char_count("中文"), 2);
        assert_eq!(char_count("a中😀"), 3);
    }
}