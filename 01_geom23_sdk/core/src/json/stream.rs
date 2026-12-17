// USD 符合性待核：未过契约 §21 三闸
//! 是什么：增量分帧器：从分块字节流里切出一个个完整的 JSON 值。
//! 参数和返回：push(chunk) -> Result<(), FrameError>；next_value() -> Option<Result<Value, ParseError>>；pending_bytes()。
//! 一般用法：收到一块就 push，再循环 next_value 取已完整的值，残片留在缓冲里。
//! 用在案例：暂无

use core::fmt;

use crate::json::parse::{ParseError, parse};
use crate::json::value::Value;

/// 默认缓冲上限：8MB。
pub const DEFAULT_MAX_BYTES: usize = 8 * 1024 * 1024;

/// 分帧错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// 累积缓冲超过上限（对端一直发不闭合的值）。
    TooLarge { limit: usize },
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { limit } => write!(f, "JSON 分帧缓冲超过上限 {limit} 字节"),
        }
    }
}

impl std::error::Error for FrameError {}

/// 从字节流里切出完整 JSON 值。
///
/// 三个状态（`in_str` / `esc` / `depth`）都能跨块延续；
/// 字节先攒够，再整体 `str::from_utf8`（绝不逐块解码）。
pub struct Framer {
    buf: Vec<u8>,
    max_bytes: usize,
    /// 扫描进度。
    scan: usize,
    /// 当前值的起始偏移（`started` 为真时有效）。
    start: usize,
    started: bool,
    in_str: bool,
    esc: bool,
    /// 容器深度（`{`/`[` 加，`}`/`]` 减）。
    depth: u32,
    /// 顶层标量（数字 / true / false / null）：需要空白或换行做终止符。
    scalar: bool,
}

impl Default for Framer {
    fn default() -> Self {
        Self::new()
    }
}

impl Framer {
    pub fn new() -> Self {
        Self::with_limit(DEFAULT_MAX_BYTES)
    }

    pub fn with_limit(max_bytes: usize) -> Self {
        Self {
            buf: Vec::new(),
            max_bytes,
            scan: 0,
            start: 0,
            started: false,
            in_str: false,
            esc: false,
            depth: 0,
            scalar: false,
        }
    }

    /// 追加一块数据。超过上限时清空缓冲并报错（`scan` 状态一并复位）。
    pub fn push(&mut self, chunk: &[u8]) -> Result<(), FrameError> {
        self.buf.extend_from_slice(chunk);
        if self.buf.len() > self.max_bytes {
            self.reset_state();
            self.buf.clear();
            return Err(FrameError::TooLarge {
                limit: self.max_bytes,
            });
        }
        Ok(())
    }

    /// 缓冲中尚未构成完整值的字节数。
    pub fn pending_bytes(&self) -> usize {
        self.buf.len()
    }

    /// 是否还有未输出完的数据。
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    fn reset_state(&mut self) {
        self.scan = 0;
        self.start = 0;
        self.started = false;
        self.in_str = false;
        self.esc = false;
        self.depth = 0;
        self.scalar = false;
    }

    /// 取出 `start..end` 解析并从缓冲里移除。
    fn take(&mut self, start: usize, end: usize) -> Result<Value, ParseError> {
        let parsed = match core::str::from_utf8(&self.buf[start..end]) {
            Ok(text) => parse(text),
            Err(e) => Err(ParseError {
                offset: start + e.valid_up_to(),
                line: 1,
                col: 1,
                kind: crate::json::parse::Kind::InvalidUtf8,
            }),
        };
        self.buf.drain(..end);
        self.reset_state();
        parsed
    }

    /// 切出下一个完整值。缓冲里没有完整值时返回 `None`（需要继续 `push`）。
    pub fn next_value(&mut self) -> Option<Result<Value, ParseError>> {
        let mut i = self.scan;
        while i < self.buf.len() {
            let b = self.buf[i];

            if !self.started {
                if is_ws(b) {
                    i += 1;
                    continue;
                }
                self.started = true;
                self.start = i;
                match b {
                    b'{' | b'[' => self.depth = 1,
                    b'"' => self.in_str = true,
                    _ => self.scalar = true,
                }
                i += 1;
                continue;
            }

            if self.in_str {
                if self.esc {
                    self.esc = false;
                } else if b == b'\\' {
                    self.esc = true;
                } else if b == b'"' {
                    self.in_str = false;
                    if self.depth == 0 {
                        // 顶层字符串标量：闭合引号即结束。
                        return Some(self.take(self.start, i + 1));
                    }
                }
            } else {
                match b {
                    b'"' => self.in_str = true,
                    b'{' | b'[' => self.depth += 1,
                    b'}' | b']' => {
                        if self.depth > 0 {
                            self.depth -= 1;
                            if self.depth == 0 {
                                return Some(self.take(self.start, i + 1));
                            }
                        }
                        // 深度为 0 时的孤立闭括号交给 `parse` 报错。
                    }
                    _ if self.depth == 0 && is_ws(b) => {
                        // 顶层标量遇到空白即结束（空白本身不属于值）。
                        return Some(self.take(self.start, i));
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        self.scan = i;
        None
    }
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用给定的切块方式喂入，收集所有解析结果（`Ok` 的紧凑串 / `Err` 的文案）。
    fn run(chunks: &[&[u8]]) -> Vec<String> {
        let mut framer = Framer::new();
        let mut out = Vec::new();
        for chunk in chunks {
            framer.push(chunk).expect("within limit");
            while let Some(value) = framer.next_value() {
                out.push(match value {
                    Ok(v) => crate::json::write::to_string(&v).unwrap(),
                    Err(e) => format!("ERR {}", e.kind),
                });
            }
        }
        out
    }

    #[test]
    fn splits_multiple_values() {
        let out = run(&[br#"{"a":1} {"b":2}"#]);
        assert_eq!(out, vec![r#"{"a":1}"#, r#"{"b":2}"#]);
    }

    #[test]
    fn brace_inside_string_does_not_confuse_the_scanner() {
        let out = run(&[br#"{"a":"}}}"} {"b":1}"#]);
        assert_eq!(out, vec![r#"{"a":"}}}"}"#, r#"{"b":1}"#]);
        // 转义的引号也不算字符串结束。
        let out = run(&[br#"{"a":"\"}{\" "} "#]);
        assert_eq!(out, vec![r#"{"a":"\"}{\" "}"#]);
    }

    #[test]
    fn chunking_does_not_change_results() {
        let stream = b"{\"a\":[\"x}\",1]} {\"b\":\"\xe4\xb8\xad\"} 42 null \"s\"".to_vec();
        let whole = run(&[&stream]);

        // 逐字节切。
        let byte_chunks: Vec<&[u8]> = stream.chunks(1).collect();
        assert_eq!(run(&byte_chunks), whole);

        // 不规则切块。
        let mut sizes = [3usize, 1, 7, 2, 5].iter().cycle();
        let mut pos = 0;
        let mut irregular = Vec::new();
        while pos < stream.len() {
            let n = (*sizes.next().unwrap()).min(stream.len() - pos);
            irregular.push(&stream[pos..pos + n]);
            pos += n;
        }
        assert_eq!(run(&irregular), whole);
    }

    #[test]
    fn utf8_split_across_chunks_is_handled() {
        // 「中」= E4 B8 AD，故意在字节中间切开。
        let mut framer = Framer::new();
        framer.push(b"{\"k\":\"\xe4\xb8").unwrap();
        assert!(framer.next_value().is_none());
        framer.push(b"\xad\"}").unwrap();
        let v = framer.next_value().unwrap().unwrap();
        assert_eq!(v.get("k").and_then(|v| v.as_str()), Some("中"));
        assert!(framer.is_empty());
    }

    #[test]
    fn incomplete_value_is_buffered() {
        let mut framer = Framer::new();
        framer.push(br#"{"a":[1,2"#).unwrap();
        assert!(framer.next_value().is_none());
        assert_eq!(framer.pending_bytes(), 9);
        framer.push(b"]}").unwrap();
        assert!(framer.next_value().unwrap().is_ok());
        assert_eq!(framer.pending_bytes(), 0);
    }

    #[test]
    fn limit_errors_and_clears() {
        let mut framer = Framer::with_limit(8);
        framer.push(b"{\"a\":").unwrap();
        let err = framer.push(b"1234567890").unwrap_err();
        assert_eq!(err, FrameError::TooLarge { limit: 8 });
        assert_eq!(framer.pending_bytes(), 0);
        // 清空后可以继续用。
        framer.push(b"{}").unwrap();
        assert!(framer.next_value().unwrap().is_ok());
    }

    #[test]
    fn scalars_at_top_level_need_a_terminator() {
        let mut framer = Framer::new();
        framer.push(b"12").unwrap();
        // 「12」可能是「123」的前缀，所以等终止符。
        assert!(framer.next_value().is_none());
        framer.push(b"3 ").unwrap();
        let v = framer.next_value().unwrap().unwrap();
        assert_eq!(v.as_u64(), Some(123));
    }

    #[test]
    fn invalid_json_is_reported_not_panicking() {
        let out = run(&[b"{oops}"]);
        assert_eq!(out.len(), 1);
        assert!(out[0].starts_with("ERR"));
    }
}