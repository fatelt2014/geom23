//! 排版特性开关（`文本.md` §5 `FontFeature`，§2 依据 OpenType `GSUB` / `GPOS`）。
//!
//! 只做「样式里写的那串开关」的解析与规范化，具体生效由 `shaping` 交给整形器；
//! 本文件不判断某个字体到底支持哪些特性（那要读 `GSUB` 特性表，一期随整形绑定一起做）。

use core::fmt;

use crate::error::{Result, TextError};

/// 四字节 OpenType 特性标签，如 `liga` / `kern` / `smcp`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureTag(pub [u8; 4]);

impl FeatureTag {
    /// 由字面量构造。
    pub const fn new(bytes: [u8; 4]) -> Self {
        Self(bytes)
    }

    /// 解析一个 4 字符标签；必须全为 ASCII 字母或数字。
    pub fn parse(text: &str) -> Result<Self> {
        let trimmed = text.trim();
        let bytes = trimmed.as_bytes();
        if bytes.len() != 4 || !bytes.iter().all(u8::is_ascii_alphanumeric) {
            return Err(TextError::invalid("特性标签必须是 4 个 ASCII 字母或数字"));
        }
        Ok(Self([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// 取原始字节。
    pub const fn as_bytes(&self) -> [u8; 4] {
        self.0
    }
}

impl fmt::Display for FeatureTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.0))
    }
}

/// 标准连字。
pub const LIGA: FeatureTag = FeatureTag::new(*b"liga");
/// 字距调整。
pub const KERN: FeatureTag = FeatureTag::new(*b"kern");
/// 小型大写字母。
pub const SMCP: FeatureTag = FeatureTag::new(*b"smcp");
/// 旧式数字。
pub const ONUM: FeatureTag = FeatureTag::new(*b"onum");
/// 表格数字。
pub const TNUM: FeatureTag = FeatureTag::new(*b"tnum");

/// 一条特性设置（`文本.md` §5）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontFeature {
    /// 特性标签。
    pub tag: FeatureTag,
    /// 取值；`1` 为开、`0` 为关，大于 1 表示 OpenType 的计数式特性。
    pub value: u32,
}

impl FontFeature {
    /// 打开某特性。
    pub const fn on(tag: FeatureTag) -> Self {
        Self { tag, value: 1 }
    }

    /// 关闭某特性。
    pub const fn off(tag: FeatureTag) -> Self {
        Self { tag, value: 0 }
    }

    /// 解析 `liga` / `liga=2` / `+liga` / `-liga` 四种写法。
    pub fn parse(text: &str) -> Result<Self> {
        let trimmed = text.trim();
        if let Some(rest) = trimmed.strip_prefix('-') {
            return Ok(Self::off(FeatureTag::parse(rest)?));
        }
        if let Some(rest) = trimmed.strip_prefix('+') {
            return Ok(Self::on(FeatureTag::parse(rest)?));
        }
        match trimmed.split_once('=') {
            Some((tag, value)) => {
                let tag = FeatureTag::parse(tag)?;
                let value = value
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| TextError::invalid("特性值必须是非负整数"))?;
                Ok(Self { tag, value })
            }
            None => Ok(Self::on(FeatureTag::parse(trimmed)?)),
        }
    }
}

/// 缺省开关：连字与字距调整打开（与浏览器默认一致）。
pub fn default_features() -> Vec<FontFeature> {
    vec![FontFeature::on(LIGA), FontFeature::on(KERN)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_four_forms() {
        assert_eq!(FontFeature::parse("liga").unwrap(), FontFeature::on(LIGA));
        assert_eq!(FontFeature::parse("liga=2").unwrap().value, 2);
        assert_eq!(FontFeature::parse("-kern").unwrap(), FontFeature::off(KERN));
        assert_eq!(FontFeature::parse("+smcp").unwrap(), FontFeature::on(SMCP));
    }

    #[test]
    fn rejects_bad_tags_and_values() {
        assert!(FontFeature::parse("li").is_err());
        assert!(FontFeature::parse("lig-").is_err());
        assert!(FontFeature::parse("liga=x").is_err());
    }

    #[test]
    fn tag_round_trips_and_displays() {
        assert_eq!(FeatureTag::parse("kern").unwrap().to_string(), "kern");
        assert_eq!(LIGA.as_bytes(), *b"liga");
        assert_eq!(default_features().len(), 2);
    }
}
