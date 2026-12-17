// USD 符合性待核：未过契约 §21 三闸
//! 是什么：单条告警的数据类型与四级分级。
//! 参数和返回：Warning { level, code, message, source }；Level 为 Info/Notice/Warning/Error。
//! 一般用法：构造时 message 只写一句，code 留给文案表查，不要在代码里拼长句。
//! 用在案例：暂无

use core::fmt;

use crate::error::ShortText;

/// 严重度。由**产生方**决定，不做自动推断。
///
/// 四个级别而不是三个：`Notice` 表示「值得知道但不用管」的信息类提示
/// （例如「已自动合并 12 个重复材质」），它和 `Warning`（真的有问题）
/// 混在一起会让告警列表全是噪音。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// 纯信息，可忽略。
    Info,
    /// 提示：做了自动处理，值得知道。
    Notice,
    /// 告警：有问题但不影响继续。
    Warning,
    /// 错误：这一步失败了，但整体还能继续（真正致命走 `Error`）。
    Error,
}

impl Level {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Notice => "notice",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// 是否需要在 UI 上高亮（`Warning` 以上）。
    pub const fn needs_attention(self) -> bool {
        matches!(self, Self::Warning | Self::Error)
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 稳定的数字代码，按子系统分段。
///
/// ```text
/// 0x0001–0x0FFF  图像      0x1000–0x1FFF  模型
/// 0x2000–0x2FFF  字体      0x3000–0x3FFF  音视频
/// 0x4000–0x4FFF  工程文档   0x5000–0x5FFF  图形设备
/// ```
///
/// 代码一旦发布不改号，即使文案变了——否则用户搜到的帮助文档会对不上。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Code(pub u16);

impl Code {
    pub const IMAGE: u16 = 0x0000;
    pub const MODEL: u16 = 0x1000;
    pub const FONT: u16 = 0x2000;
    pub const MEDIA: u16 = 0x3000;
    pub const DOCUMENT: u16 = 0x4000;
    pub const GRAPHICS: u16 = 0x5000;

    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u16 {
        self.0
    }

    /// 所属子系统的段号（0 = 图像、1 = 模型 …）。不在任何段内返回 `None`。
    pub const fn subsystem(self) -> Option<&'static str> {
        match self.0 {
            0x0001..=0x0FFF => Some("image"),
            0x1000..=0x1FFF => Some("model"),
            0x2000..=0x2FFF => Some("font"),
            0x3000..=0x3FFF => Some("media"),
            0x4000..=0x4FFF => Some("document"),
            0x5000..=0x5FFF => Some("graphics"),
            _ => None,
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#06x}", self.0)
    }
}

/// 一条告警记录。
///
/// **按「代码 + 对象」去重**，`count` 记录被合并的次数。因此在批量导入时，
/// 「材质引用了缺失的贴图」不会刷出 368 条，而是一条 + 计数。
#[derive(Clone, Debug)]
pub struct Warning {
    pub level: Level,
    pub code: Code,
    /// 补充说明（不含变量部分；变量放 `subject`）。没有合适代码时也可以只靠它。
    pub text: ShortText,
    /// 出问题的对象：路径、节点名、材质名。空表示「整体性问题」。
    pub subject: ShortText,
    /// 同一 `code + subject` 出现的次数。
    pub count: u32,
}

impl Warning {
    pub fn new(level: Level, code: Code, text: &str) -> Self {
        Self {
            level,
            code,
            text: ShortText::new(text),
            subject: ShortText::empty(),
            count: 1,
        }
    }

    pub fn with_subject(mut self, subject: &str) -> Self {
        self.subject = ShortText::new(subject);
        self
    }

    /// 去重键：等级不参与（同一个问题不该因为等级不同而分成两条），
    /// 但 `code + subject` 参与。
    pub fn key(&self) -> (u16, &str) {
        (self.code.0, self.subject.as_str())
    }

    /// 合并一条同键告警：计数 +1（饱和），等级取更高的那个。
    pub fn merge(&mut self, other: &Warning) {
        self.count = self.count.saturating_add(other.count);
        if other.level > self.level {
            self.level = other.level;
        }
    }

    /// 便于单测与日志比较：不含 `count`。
    pub fn same_issue(&self, other: &Warning) -> bool {
        self.key() == other.key()
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {} {}", self.level, self.code, self.text)?;
        if !self.subject.is_empty() {
            write!(f, " ({})", self.subject)?;
        }
        if self.count > 1 {
            write!(f, " x{}", self.count)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_ordering_and_flags() {
        assert!(Level::Error > Level::Warning);
        assert!(Level::Warning > Level::Notice);
        assert!(Level::Notice > Level::Info);
        assert!(Level::Warning.needs_attention());
        assert!(!Level::Notice.needs_attention());
    }

    #[test]
    fn code_subsystems() {
        assert_eq!(Code::new(0x0001).subsystem(), Some("image"));
        assert_eq!(Code::new(0x1002).subsystem(), Some("model"));
        assert_eq!(Code::new(0x5003).subsystem(), Some("graphics"));
        assert_eq!(Code::new(0).subsystem(), None);
        assert_eq!(Code::new(0x9000).subsystem(), None);
        assert_eq!(Code::new(0x1002).to_string(), "0x1002");
    }

    #[test]
    fn dedupe_key_uses_code_and_subject() {
        let a = Warning::new(Level::Warning, Code::new(0x1001), "面索引越界").with_subject("mesh_a");
        let b = Warning::new(Level::Warning, Code::new(0x1001), "面索引越界").with_subject("mesh_a");
        let c = Warning::new(Level::Warning, Code::new(0x1001), "面索引越界").with_subject("mesh_b");
        let d = Warning::new(Level::Warning, Code::new(0x1002), "面索引越界").with_subject("mesh_a");

        assert!(a.same_issue(&b));
        assert!(!a.same_issue(&c));
        assert!(!a.same_issue(&d));
    }

    #[test]
    fn merge_counts_and_keeps_higher_level() {
        let mut a = Warning::new(Level::Notice, Code::new(0x1001), "索引越界");
        let b = Warning::new(Level::Error, Code::new(0x1001), "索引越界");
        a.merge(&b);
        assert_eq!(a.count, 2);
        assert_eq!(a.level, Level::Error);
    }

    #[test]
    fn count_saturates() {
        let mut a = Warning::new(Level::Info, Code::new(1), "x");
        a.count = u32::MAX;
        a.merge(&Warning::new(Level::Info, Code::new(1), "x"));
        assert_eq!(a.count, u32::MAX);
    }

    #[test]
    fn display_is_readable() {
        let w = Warning::new(Level::Warning, Code::new(0x4001), "缺少贴图")
            .with_subject("mat/wood");
        assert_eq!(w.to_string(), "[warning] 0x4001 缺少贴图 (mat/wood)");

        let mut w = w;
        w.count = 3;
        assert!(w.to_string().ends_with("x3"));
    }
}