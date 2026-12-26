//! 避头尾与标点挤压（`文本.md` §4 `layout` 的排版规则、§2 依据 Adobe、§7.2）。
//!
//! # 口径
//!
//! - **行首禁则**：这些字符不能出现在行首（`。、，）」』】` 等）；
//! - **行尾禁则**：这些字符不能出现在行尾（`（「『【` 等）；
//! - [`allows_break`] 把两者合起来，供 `layout` 在候选断点上做二次过滤；
//! - [`Mojikumi::squeeze`] 给标点两侧的挤压量（em 比例），
//!   **一期只给近似值**：Adobe 的完整标点挤压表（含行首 / 行中 / 行尾三档）随三期细化，
//!   数值改动只动本文件，`layout` 只消费返回值。

/// 避头尾档位。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kinsoku {
    /// 不处理（西文常用）。
    None,
    /// 基本：句号、逗号、顿号不进行首，左引号、左括号不留行尾。
    #[default]
    Basic,
    /// 严格：再加长音、中点、省略号、全角问号感叹号与各种收尾括号。
    Strict,
}

/// 标点挤压档位。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mojikumi {
    /// 不挤压。
    None,
    /// 常规：全角标点两侧各压 0.25 em。
    #[default]
    Normal,
    /// 严格：全角标点两侧各压 0.5 em。
    Strict,
}

/// 基本档的行首禁则集合。
const BASIC_START: &[char] = &['。', '、', '，', '．', ',', '.'];

/// 严格档追加的行首禁则。
const STRICT_START: &[char] = &[
    '）', '〕', '〉', '》', '」', '』', '】', '”', '’', '％', '‰', '°', '℃', '・', 'ー', '…', '‥',
    '々', '〆', '！', '？', '：', '；',
];

/// 基本档的行尾禁则集合。
const BASIC_END: &[char] = &['（', '〔', '〈', '《', '「', '『', '【'];

/// 严格档追加的行尾禁则。
const STRICT_END: &[char] = &['‘', '“'];

/// 是否行首禁则字符（**严格档合集**；`line_break` 用它给标点归类）。
pub fn is_line_start_prohibited(ch: char) -> bool {
    start_prohibited(Kinsoku::Strict, ch)
}

/// 是否行尾禁则字符（**严格档合集**）。
pub fn is_line_end_prohibited(ch: char) -> bool {
    end_prohibited(Kinsoku::Strict, ch)
}

fn start_prohibited(kinsoku: Kinsoku, ch: char) -> bool {
    match kinsoku {
        Kinsoku::None => false,
        Kinsoku::Basic => BASIC_START.contains(&ch),
        Kinsoku::Strict => BASIC_START.contains(&ch) || STRICT_START.contains(&ch),
    }
}

fn end_prohibited(kinsoku: Kinsoku, ch: char) -> bool {
    match kinsoku {
        Kinsoku::None => false,
        Kinsoku::Basic => BASIC_END.contains(&ch),
        Kinsoku::Strict => BASIC_END.contains(&ch) || STRICT_END.contains(&ch),
    }
}

/// 在 `prev` 与 `next` 之间是否允许断行：同时满足
/// 「`next` 不是行首禁则」与「`prev` 不是行尾禁则」。
pub fn allows_break(kinsoku: Kinsoku, prev: char, next: char) -> bool {
    !start_prohibited(kinsoku, next) && !end_prohibited(kinsoku, prev)
}

impl Mojikumi {
    /// 标点两侧的挤压量（左, 右），单位 em。
    pub fn squeeze(self, ch: char) -> (f64, f64) {
        let full_width = matches!(ch as u32, 0x3000..=0x303F | 0xFF00..=0xFF60);
        let half_punct = matches!(ch, ',' | '.' | ';' | ':' | '!' | '?');
        if !full_width && !half_punct {
            return (0.0, 0.0);
        }
        match self {
            Self::None => (0.0, 0.0),
            Self::Normal => (0.25, 0.25),
            Self::Strict => (0.5, 0.5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_punctuation_is_line_start_prohibited() {
        assert!(is_line_start_prohibited('。'));
        assert!(is_line_start_prohibited('」'));
        assert!(!is_line_start_prohibited('中'));
    }

    #[test]
    fn opening_punctuation_is_line_end_prohibited() {
        assert!(is_line_end_prohibited('（'));
        assert!(is_line_end_prohibited('『'));
        assert!(!is_line_end_prohibited('。'));
    }

    #[test]
    fn break_between_ideographs_is_allowed() {
        assert!(allows_break(Kinsoku::Basic, '中', '文'));
        assert!(!allows_break(Kinsoku::Basic, '中', '。'));
        assert!(!allows_break(Kinsoku::Basic, '「', '中'));
        assert!(allows_break(Kinsoku::None, '中', '。'));
    }

    #[test]
    fn mojikumi_squeezes_full_width_punctuation() {
        assert_eq!(Mojikumi::Normal.squeeze('。'), (0.25, 0.25));
        assert_eq!(Mojikumi::Strict.squeeze('。'), (0.5, 0.5));
        assert_eq!(Mojikumi::None.squeeze('。'), (0.0, 0.0));
        assert_eq!(Mojikumi::Normal.squeeze('中'), (0.0, 0.0));
        assert_eq!(Mojikumi::Normal.squeeze(','), (0.25, 0.25));
    }
}
