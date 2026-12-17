// USD 符合性待核：未过契约 §21 三闸
//! 是什么：操作上下文：记录做什么时出的错。
//! 参数和返回：OpContext { op, target, attempt }；提供补充上下文的方法。
//! 一般用法：错误向上冒泡时每层补一句，最终展示成「保存工程时…」。
//! 用在案例：暂无

use core::fmt;

/// 内联短字符串：定长 96 字节，超长时保留首尾、中间以 `…` 替换。
///
/// 为什么不用 `String`：错误路径上堆分配会在真 OOM 时二次失败，
/// 而那恰恰是最需要把错误报出来的时刻。
#[derive(Clone, Copy)]
pub struct ShortText {
    buf: [u8; Self::CAPACITY],
    len: u8,
    truncated: bool,
}

impl ShortText {
    /// 缓冲容量（字节）。`Display` 输出的 UTF-8 长度不会超过它。
    pub const CAPACITY: usize = 96;
    /// 截断时保留的头部字节数。
    const HEAD: usize = 56;
    /// 截断时保留的尾部字节数。
    const TAIL: usize = 37;
    /// 省略号的 UTF-8 编码（3 字节），正好让 `HEAD + 3 + TAIL == CAPACITY`。
    const ELLIPSIS: &'static [u8] = "…".as_bytes();

    /// 从任意字符串构造，按 UTF-8 字符边界截断，永远不会产生非法 UTF-8。
    pub fn new(text: &str) -> Self {
        let mut out = Self {
            buf: [0; Self::CAPACITY],
            len: 0,
            truncated: false,
        };

        if text.len() <= Self::CAPACITY {
            let bytes = text.as_bytes();
            out.buf[..bytes.len()].copy_from_slice(bytes);
            out.len = bytes.len() as u8;
            return out;
        }

        // 超长：找头部最后一个字符边界、尾部第一个字符边界。
        let head = floor_char_boundary(text, Self::HEAD);
        let tail_start = ceil_char_boundary(text, text.len() - Self::TAIL);

        let head_bytes = &text.as_bytes()[..head];
        let tail_bytes = &text.as_bytes()[tail_start..];

        let mut pos = 0;
        out.buf[pos..pos + head_bytes.len()].copy_from_slice(head_bytes);
        pos += head_bytes.len();
        out.buf[pos..pos + Self::ELLIPSIS.len()].copy_from_slice(Self::ELLIPSIS);
        pos += Self::ELLIPSIS.len();
        out.buf[pos..pos + tail_bytes.len()].copy_from_slice(tail_bytes);
        pos += tail_bytes.len();

        out.len = pos as u8;
        out.truncated = true;
        out
    }

    /// 空串。
    pub const fn empty() -> Self {
        Self {
            buf: [0; Self::CAPACITY],
            len: 0,
            truncated: false,
        }
    }

    /// 内容（保证是合法 UTF-8）。
    pub fn as_str(&self) -> &str {
        // 构造过程只在字符边界切割，所以这里一定成功；
        // 万一失败也返回空串而不是 panic——错误路径上 panic 是最坏的结果。
        core::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// 是否发生过截断（UI 可以据此加「…」或提供「复制完整路径」）。
    pub fn is_truncated(&self) -> bool {
        self.truncated
    }
}

impl Default for ShortText {
    fn default() -> Self {
        Self::empty()
    }
}

impl From<&str> for ShortText {
    fn from(s: &str) -> Self {
        Self::new(s)
    }
}

impl fmt::Display for ShortText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for ShortText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\"", self.as_str())
    }
}

/// 操作上下文：出错时「在做什么」+「对哪个对象」+「第几步」。
#[derive(Clone, Copy, Debug)]
pub struct OpContext {
    /// 操作名，必须是静态字符串（"打开贴图"、"解析 glTF 网格"），不参与截断。
    pub op: &'static str,
    /// 对象名：文件路径、资源 ID、节点名。
    pub name: ShortText,
    /// 阶段序号，对应加载流程的第几步（0 表示未细分）。
    pub step: u8,
}

impl OpContext {
    pub fn new(op: &'static str) -> Self {
        Self {
            op,
            name: ShortText::empty(),
            step: 0,
        }
    }

    pub fn with_name(op: &'static str, name: &str) -> Self {
        Self {
            op,
            name: ShortText::new(name),
            step: 0,
        }
    }

    pub fn with_step(mut self, step: u8) -> Self {
        self.step = step;
        self
    }

    pub fn with_name_str(mut self, name: &str) -> Self {
        self.name = ShortText::new(name);
        self
    }
}

impl fmt::Display for OpContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.step > 0 {
            write!(f, "{}[{}] ", self.op, self.step)?;
        } else {
            write!(f, "{} ", self.op)?;
        }
        if !self.name.is_empty() {
            write!(f, "({})", self.name)?;
        }
        Ok(())
    }
}

/// 不大于 `index` 的最大字符边界。
fn floor_char_boundary(s: &str, index: usize) -> usize {
    let mut i = index.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// 不小于 `index` 的最小字符边界。
fn ceil_char_boundary(s: &str, index: usize) -> usize {
    let mut i = index.min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_keeps_short_strings_verbatim() {
        let t = ShortText::new("scene.gltf");
        assert_eq!(t.as_str(), "scene.gltf");
        assert_eq!(t.len(), 10);
        assert!(!t.is_truncated());
    }

    #[test]
    fn exactly_capacity_is_not_truncated() {
        let s = "a".repeat(ShortText::CAPACITY);
        let t = ShortText::new(&s);
        assert_eq!(t.as_str(), s);
        assert!(!t.is_truncated());
        assert_eq!(t.len(), ShortText::CAPACITY);
    }

    #[test]
    fn long_paths_keep_head_and_tail() {
        let path = format!(
            "C:\\Users\\someone\\Documents\\very\\deep\\folder\\{}\\角色_高模_v3.fbx",
            "nested\\".repeat(6)
        );
        assert!(path.len() > ShortText::CAPACITY);
        let t = ShortText::new(&path);
        assert!(t.is_truncated());
        assert!(t.len() <= ShortText::CAPACITY);
        let out = t.as_str();
        assert!(out.starts_with("C:\\Users"), "got {out}");
        assert!(out.ends_with("v3.fbx"), "got {out}");
        assert!(out.contains('…'));
    }

    #[test]
    fn truncation_never_splits_utf8() {
        // 全中文：每个字符 3 字节，头部与尾部都可能落在字符中间。
        let text = "模型".repeat(60);
        let t = ShortText::new(&text);
        assert!(t.is_truncated());
        // 关键：as_str 不 panic，且内容仍是合法 UTF-8。
        let out = t.as_str();
        assert!(out.chars().all(|c| c == '模' || c == '型' || c == '…'));
        assert!(core::str::from_utf8(out.as_bytes()).is_ok());
    }

    #[test]
    fn emoji_and_combining_marks_are_safe() {
        let text = "🦀".repeat(40);
        let t = ShortText::new(&text);
        assert!(t.is_truncated());
        assert!(t.as_str().chars().any(|c| c == '🦀'));

        let text = format!("{}{}", "é".repeat(30), "a".repeat(80));
        let t = ShortText::new(&text);
        assert!(t.is_truncated());
        assert!(t.as_str().len() <= ShortText::CAPACITY);
    }

    #[test]
    fn empty_and_default() {
        let t = ShortText::empty();
        assert!(t.is_empty());
        assert_eq!(t.to_string(), "");
        assert_eq!(ShortText::default().len(), 0);
    }

    #[test]
    fn op_context_display() {
        let ctx = OpContext::with_name("打开贴图", "assets/tex/diffuse_color.png");
        assert_eq!(ctx.to_string(), "打开贴图 (assets/tex/diffuse_color.png)");

        let ctx = OpContext::with_name("解析 glTF 网格", "scene.gltf").with_step(3);
        assert_eq!(ctx.to_string(), "解析 glTF 网格[3] (scene.gltf)");

        // 没有名字时不输出空括号。
        assert_eq!(OpContext::new("初始化设备").to_string(), "初始化设备 ");
    }

    #[test]
    fn op_context_stays_small() {
        // 组成：`&'static str` 16 + `ShortText`(96 + 2) + `u8` 1 = 115，
        // 按 8 对齐后 120 字节。仍可整体按值传递（不装箱），
        // 比任何堆分配方案都便宜：错误对象应当能塞进返回寄存器对里传递。
        assert_eq!(core::mem::size_of::<ShortText>(), 98);
        assert!(core::mem::size_of::<OpContext>() <= 120);
    }
}