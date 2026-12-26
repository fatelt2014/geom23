//! 换行机会（`文本.md` §4 `break`、§2 依据 Unicode UAX #14）。
//!
//! # 已落地
//!
//! - 简化字符类：[`BreakClass`]，只保留排版真正用到的十类；
//! - 机会点：[`break_opportunities`] 给出「空格之后、CJK 逐字、连字符之后、
//!   零宽空格处、以及必须断处（换行符 / 串尾）」。
//!
//! # 未落地（三期 `文本.md` §13）
//!
//! - UAX #14 的完整成对规则（`LB7`…`LB31`）、区域指示符与表情序列；
//! - 行首 / 行尾禁则**不在本模块做**：那是 [`crate::kinsoku`] 与 `layout` 的职责，
//!   本模块只回答「可以断」，禁则再决定「允不允许用这个断点」。
//!
//! 模块名说明：`文本.md` §4 叫 `break`，`break` 是 Rust 关键字，对外模块名取
//! `line_break`（`lib.rs` 的 `#[path]` 只解耦物理路径，标识符仍要合法）。

/// 简化字符类（UAX #14 的子集）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakClass {
    /// 必须断：`\n` / `\r`。
    Mandatory,
    /// 空格类：空格、制表符。
    Space,
    /// 零宽空格（显式允许断）。
    Zwsp,
    /// 连字符（其后可断）。
    Hyphen,
    /// 中日韩表意字与假名、谚文：逐字可断。
    Ideograph,
    /// 行首禁则标点：`。、，）」` 等。
    ClosePunctuation,
    /// 行尾禁则标点：`（「『` 等。
    OpenPunctuation,
    /// 拉丁字母等一般文字。
    Alphabetic,
    /// 数字。
    Numeric,
    /// 其它（标点、符号、组合符）。
    Other,
}

/// 断点强度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakStrength {
    /// 可以断，也可以不断。
    Allowed,
    /// 必须断。
    Mandatory,
}

/// 一个换行机会：`offset` 是**断点之后的字节偏移**。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakPoint {
    /// 断点位置（字节偏移，落在字符边界上）。
    pub offset: u32,
    /// 强度。
    pub strength: BreakStrength,
}

/// 判定字符类。
pub fn class_of(ch: char) -> BreakClass {
    match ch {
        '\n' | '\r' => BreakClass::Mandatory,
        ' ' | '\t' => BreakClass::Space,
        '\u{200B}' => BreakClass::Zwsp,
        '-' => BreakClass::Hyphen,
        _ => {
            // 禁则标点优先于「表意字」：`。` / `「` 落在 CJK 标点区，但它们的断行语义是标点
            if crate::kinsoku::is_line_start_prohibited(ch) {
                BreakClass::ClosePunctuation
            } else if crate::kinsoku::is_line_end_prohibited(ch) {
                BreakClass::OpenPunctuation
            } else if is_ideograph(ch) {
                BreakClass::Ideograph
            } else if ch.is_ascii_digit() {
                BreakClass::Numeric
            } else if ch.is_ascii_alphabetic() {
                BreakClass::Alphabetic
            } else {
                BreakClass::Other
            }
        }
    }
}

fn is_ideograph(ch: char) -> bool {
    matches!(ch as u32,
        0x2E80..=0x2FDF   // 部首补充、康熙部首
        | 0x3000..=0x303F // CJK 符号与标点
        | 0x3040..=0x30FF // 平假名、片假名
        | 0x3400..=0x4DBF // 扩展 A
        | 0x4E00..=0x9FFF // 基本区
        | 0xAC00..=0xD7AF // 谚文
        | 0xF900..=0xFAFF // 兼容表意
        | 0xFF00..=0xFF60 // 全角形式
        | 0x20000..=0x3FFFF)
}

/// 找出全部换行机会（含串尾的强制断点）。
///
/// 只在**允许断**的位置出点：连续空格只在最后一个之后出点，避免行尾留一串空格。
pub fn break_opportunities(text: &str) -> Vec<BreakPoint> {
    let mut out = Vec::new();
    let mut iter = text.char_indices().peekable();
    while let Some((offset, ch)) = iter.next() {
        let end = (offset + ch.len_utf8()) as u32;
        match class_of(ch) {
            BreakClass::Mandatory => out.push(BreakPoint {
                offset: end,
                strength: BreakStrength::Mandatory,
            }),
            BreakClass::Space => {
                let next_is_space = iter
                    .peek()
                    .map(|(_, next)| class_of(*next) == BreakClass::Space)
                    .unwrap_or(false);
                if !next_is_space {
                    out.push(BreakPoint {
                        offset: end,
                        strength: BreakStrength::Allowed,
                    });
                }
            }
            BreakClass::Zwsp | BreakClass::Hyphen | BreakClass::Ideograph => out.push(BreakPoint {
                offset: end,
                strength: BreakStrength::Allowed,
            }),
            _ => {}
        }
    }
    if !text.is_empty() {
        out.push(BreakPoint {
            offset: text.len() as u32,
            strength: BreakStrength::Mandatory,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_breaks_after_spaces() {
        let points = break_opportunities("aa bb");
        assert_eq!(points[0].offset, 3);
        assert_eq!(points[0].strength, BreakStrength::Allowed);
        let last = points.last().unwrap();
        assert_eq!(last.offset, 5);
        assert_eq!(last.strength, BreakStrength::Mandatory);
    }

    #[test]
    fn ideographs_break_per_char() {
        // 每个汉字 3 字节
        let points = break_opportunities("中文");
        assert_eq!(points[0].offset, 3);
        assert_eq!(points[1].offset, 6);
    }

    #[test]
    fn consecutive_spaces_break_once() {
        let points = break_opportunities("a   b");
        assert_eq!(points[0].offset, 4);
        assert_eq!(points.len(), 2);
    }

    #[test]
    fn newline_forces_a_break() {
        let points = break_opportunities("a\nb");
        assert_eq!(points[0].offset, 2);
        assert_eq!(points[0].strength, BreakStrength::Mandatory);
    }

    #[test]
    fn classifies_punctuation_and_digits() {
        assert_eq!(class_of('。'), BreakClass::ClosePunctuation);
        assert_eq!(class_of('「'), BreakClass::OpenPunctuation);
        assert_eq!(class_of('5'), BreakClass::Numeric);
        assert_eq!(class_of('a'), BreakClass::Alphabetic);
        assert_eq!(class_of('\u{200B}'), BreakClass::Zwsp);
    }
}
