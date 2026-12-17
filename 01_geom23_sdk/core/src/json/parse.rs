// USD 符合性待核：未过契约 §21 三闸
//! 是什么：JSON 解析器：字节输入、深度上限 128、错误带行列。
//! 参数和返回：parse(&str) 与 parse_bytes(&[u8]) -> Result<Value, ParseError>；ParseError { line, col, kind }。
//! 一般用法：拿到响应体字节后一次解析，失败时展示行列而不是笼统的解析失败。
//! 用在案例：暂无

use core::fmt;

use crate::diag::warning::{Code, Level, Warning};
use crate::json::value::{Num, Object, Value};

/// 递归深度上限。超过立即报 [`Kind::TooDeep`]，绝不继续递归。
pub const MAX_DEPTH: u32 = 128;

/// 「JSON 重复键」告警代码（工程文档段 `0x4xxx`）。
pub const CODE_DUPLICATE_KEY: Code = Code::new(0x4001);

/// 解析失败的原因。不含任何响应内容（可能含用户数据）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 输入不是合法 UTF-8。
    InvalidUtf8,
    /// 期待一个值却遇到了别的字符。
    ExpectedValue,
    /// 对象里期待一个字符串键。
    ExpectedKey,
    /// 期待 `:`。
    ExpectedColon,
    /// 期待 `,` 或 `}` / `]`。
    ExpectedCommaOrEnd,
    /// 输入意外结束。
    UnexpectedEof,
    /// 数字语法非法（前导零、`1.`、`.5`、`+1` 等）。
    BadNumber,
    /// 数字超出 `i64`/`u64` 范围。
    NumberRange,
    /// 非法转义。
    BadEscape,
    /// `\u` 后面不是 4 位十六进制。
    BadUnicodeEscape,
    /// 孤立的 UTF-16 代理项（无法生成合法 UTF-8）。
    LoneSurrogate,
    /// 字符串里有裸控制字符（`< 0x20`）。
    ControlCharInString,
    /// 嵌套超过 [`MAX_DEPTH`]。
    TooDeep,
    /// 值解析完后还有非空白内容（`{"a":1}{"b":2}` 这类拼接）。
    TrailingContent,
    /// 空白以外的字符不在 JSON 语法内。
    UnexpectedChar,
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidUtf8 => "输入不是合法 UTF-8",
            Self::ExpectedValue => "期待一个值",
            Self::ExpectedKey => "期待对象的键（字符串）",
            Self::ExpectedColon => "期待 ':'",
            Self::ExpectedCommaOrEnd => "期待 ',' 或闭合括号",
            Self::UnexpectedEof => "输入意外结束",
            Self::BadNumber => "数字格式非法",
            Self::NumberRange => "数字超出 i64/u64 范围",
            Self::BadEscape => "非法转义",
            Self::BadUnicodeEscape => "\\u 后必须是 4 位十六进制",
            Self::LoneSurrogate => "孤立的 UTF-16 代理项",
            Self::ControlCharInString => "字符串里有裸控制字符",
            Self::TooDeep => "嵌套过深（上限 128 层）",
            Self::TrailingContent => "值之后还有多余内容",
            Self::UnexpectedChar => "非法字符",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 解析错误。`offset` 是字节偏移（可用来切片），`line`/`col` 给人看。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub offset: usize,
    /// 1 起。
    pub line: u32,
    /// 1 起，按**字符**计（不是字节）。
    pub col: u32,
    pub kind: Kind,
}

impl ParseError {
    fn new(src: &str, offset: usize, kind: Kind) -> Self {
        let offset = offset.min(src.len());
        let prefix = &src[..offset];
        let line = 1 + prefix.bytes().filter(|b| *b == b'\n').count() as u32;
        // 最后一行的字符数（不按字节，中文与 emoji 才算 1 列）。
        let line_start = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let col = 1 + prefix[line_start..].chars().count() as u32;
        Self {
            offset,
            line,
            col,
            kind,
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "JSON 解析失败（第 {} 行第 {} 列，偏移 {}）：{}",
            self.line, self.col, self.offset, self.kind
        )
    }
}

impl std::error::Error for ParseError {}

/// 解析一个完整的 JSON 文档。值之后只允许空白。
pub fn parse(src: &str) -> Result<Value, ParseError> {
    let mut p = Parser::new(src);
    let value = p.parse_value()?;
    p.skip_ws();
    if p.pos != p.src.len() {
        return Err(ParseError::new(p.src, p.pos, Kind::TrailingContent));
    }
    Ok(value)
}

/// 先校验 UTF-8 再解析。非 UTF-8 输入报 [`Kind::InvalidUtf8`]，
/// 而不是宽松替换成 U+FFFD（那会让错误位置指向完全无关的地方）。
pub fn parse_bytes(bytes: &[u8]) -> Result<Value, ParseError> {
    match core::str::from_utf8(bytes) {
        Ok(s) => parse(s),
        Err(e) => Err(ParseError {
            offset: e.valid_up_to(),
            line: 1,
            col: 1,
            kind: Kind::InvalidUtf8,
        }),
    }
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: u32,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn err(&self, kind: Kind) -> ParseError {
        ParseError::new(self.src, self.pos, kind)
    }

    fn err_at(&self, offset: usize, kind: Kind) -> ParseError {
        ParseError::new(self.src, offset, kind)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn parse_value(&mut self) -> Result<Value, ParseError> {
        self.skip_ws();
        let Some(b) = self.peek() else {
            return Err(self.err(Kind::UnexpectedEof));
        };
        match b {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => Ok(Value::Str(self.parse_string()?)),
            b't' => self.parse_literal("true", Value::Bool(true)),
            b'f' => self.parse_literal("false", Value::Bool(false)),
            b'n' => self.parse_literal("null", Value::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(self.err(Kind::ExpectedValue)),
        }
    }

    fn parse_literal(&mut self, text: &str, value: Value) -> Result<Value, ParseError> {
        if self.src[self.pos..].starts_with(text) {
            self.pos += text.len();
            Ok(value)
        } else {
            Err(self.err(Kind::ExpectedValue))
        }
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err(Kind::TooDeep));
        }
        Ok(())
    }

    fn parse_object(&mut self) -> Result<Value, ParseError> {
        self.enter()?;
        self.pos += 1; // '{'
        let mut obj = Object::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Value::Obj(obj));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(self.err(if self.peek().is_none() {
                    Kind::UnexpectedEof
                } else {
                    Kind::ExpectedKey
                }));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.err(Kind::ExpectedColon));
            }
            self.pos += 1;
            let value = self.parse_value()?;

            if obj.contains_key(&key) {
                // 后者覆盖前者的值，但保留前者的位置；同时记一条告警，
                // 不静默吞掉（见 json/mod.rs 的差异表）。
                crate::diag::collect::emit(
                    Warning::new(Level::Notice, CODE_DUPLICATE_KEY, "JSON 对象存在重复键，后者覆盖前者")
                        .with_subject(&key),
                );
            }
            obj.insert(key, value);

            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Value::Obj(obj));
                }
                Some(_) => return Err(self.err(Kind::ExpectedCommaOrEnd)),
                None => return Err(self.err(Kind::UnexpectedEof)),
            }
        }
    }

    fn parse_array(&mut self) -> Result<Value, ParseError> {
        self.enter()?;
        self.pos += 1; // '['
        let mut arr = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Value::Arr(arr));
        }
        loop {
            let value = self.parse_value()?;
            arr.push(value);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Value::Arr(arr));
                }
                Some(_) => return Err(self.err(Kind::ExpectedCommaOrEnd)),
                None => return Err(self.err(Kind::UnexpectedEof)),
            }
        }
    }

    /// 解析字符串（`pos` 必须在开引号上）。处理转义与代理对。
    fn parse_string(&mut self) -> Result<String, ParseError> {
        debug_assert_eq!(self.peek(), Some(b'"'));
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(b) = self.peek() else {
                return Err(self.err(Kind::UnexpectedEof));
            };
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    self.parse_escape(&mut out)?;
                }
                0x00..=0x1F => return Err(self.err(Kind::ControlCharInString)),
                _ => {
                    // 直接把一个完整 UTF-8 字符搬过来（`src` 已保证合法 UTF-8）。
                    let start = self.pos;
                    let ch = self.src[start..].chars().next().expect("non-empty");
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    fn parse_escape(&mut self, out: &mut String) -> Result<(), ParseError> {
        let Some(b) = self.peek() else {
            return Err(self.err(Kind::UnexpectedEof));
        };
        self.pos += 1;
        match b {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{8}'),
            b'f' => out.push('\u{c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let hi = self.parse_hex4()?;
                let ch = if (0xD800..=0xDBFF).contains(&hi) {
                    // 高位代理：必须紧跟 `\uDC00-\uDFFF`。
                    if self.bytes.get(self.pos) != Some(&b'\\')
                        || self.bytes.get(self.pos + 1) != Some(&b'u')
                    {
                        return Err(self.err(Kind::LoneSurrogate));
                    }
                    self.pos += 2;
                    let lo = self.parse_hex4()?;
                    if !(0xDC00..=0xDFFF).contains(&lo) {
                        return Err(self.err(Kind::LoneSurrogate));
                    }
                    let code = 0x1_0000 + ((hi - 0xD800) << 10) + (lo - 0xDC00);
                    char::from_u32(code).ok_or_else(|| self.err(Kind::LoneSurrogate))?
                } else if (0xDC00..=0xDFFF).contains(&hi) {
                    return Err(self.err(Kind::LoneSurrogate));
                } else {
                    char::from_u32(hi).ok_or_else(|| self.err(Kind::LoneSurrogate))?
                };
                out.push(ch);
            }
            _ => return Err(self.err(Kind::BadEscape)),
        }
        Ok(())
    }

    fn parse_hex4(&mut self) -> Result<u32, ParseError> {
        let start = self.pos;
        if start + 4 > self.bytes.len() {
            return Err(self.err_at(start, Kind::UnexpectedEof));
        }
        let mut value = 0u32;
        for i in 0..4 {
            let b = self.bytes[start + i];
            let digit = match b {
                b'0'..=b'9' => (b - b'0') as u32,
                b'a'..=b'f' => (b - b'a' + 10) as u32,
                b'A'..=b'F' => (b - b'A' + 10) as u32,
                _ => return Err(self.err_at(start, Kind::BadUnicodeEscape)),
            };
            value = value * 16 + digit;
        }
        self.pos += 4;
        Ok(value)
    }

    /// 严格按 RFC 8259：`-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?`。
    fn parse_number(&mut self) -> Result<Value, ParseError> {
        let start = self.pos;
        let mut i = self.pos;
        let bytes = self.bytes;

        if bytes.get(i) == Some(&b'-') {
            i += 1;
        }
        match bytes.get(i) {
            Some(b'0') => i += 1,
            Some(b'1'..=b'9') => {
                i += 1;
                while matches!(bytes.get(i), Some(b'0'..=b'9')) {
                    i += 1;
                }
            }
            _ => return Err(self.err_at(start, Kind::BadNumber)),
        }
        let mut is_float = false;
        if bytes.get(i) == Some(&b'.') {
            is_float = true;
            i += 1;
            if !matches!(bytes.get(i), Some(b'0'..=b'9')) {
                return Err(self.err_at(start, Kind::BadNumber));
            }
            while matches!(bytes.get(i), Some(b'0'..=b'9')) {
                i += 1;
            }
        }
        if matches!(bytes.get(i), Some(b'e') | Some(b'E')) {
            is_float = true;
            i += 1;
            if matches!(bytes.get(i), Some(b'+') | Some(b'-')) {
                i += 1;
            }
            if !matches!(bytes.get(i), Some(b'0'..=b'9')) {
                return Err(self.err_at(start, Kind::BadNumber));
            }
            while matches!(bytes.get(i), Some(b'0'..=b'9')) {
                i += 1;
            }
        }

        let text = &self.src[start..i];
        self.pos = i;

        if is_float {
            return text
                .parse::<f64>()
                .map(|v| Value::Num(Num::F64(v)))
                .map_err(|_| self.err_at(start, Kind::BadNumber));
        }
        if text.starts_with('-') {
            text.parse::<i64>()
                .map(|v| Value::Num(Num::I64(v)))
                .map_err(|_| self.err_at(start, Kind::NumberRange))
        } else {
            text.parse::<u64>()
                .map(|v| Value::Num(Num::U64(v)))
                .map_err(|_| self.err_at(start, Kind::NumberRange))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::write::to_string;

    #[test]
    fn parses_basic_document() {
        let v = parse(r#"{"a":1,"b":[true,false,null],"c":"x"}"#).unwrap();
        assert_eq!(v.get("a").and_then(|v| v.as_u64()), Some(1));
        assert_eq!(v.get("b").and_then(|v| v.as_arr()).map(|a| a.len()), Some(3));
        assert_eq!(v.get("c").and_then(|v| v.as_str()), Some("x"));
    }

    #[test]
    fn number_three_state() {
        let v = parse("[0,-1,18446744073709551615,1.5,1e3,-0]").unwrap();
        let arr = v.as_arr().unwrap();
        assert_eq!(arr[0], Value::Num(Num::U64(0)));
        assert_eq!(arr[1], Value::Num(Num::I64(-1)));
        assert_eq!(arr[2], Value::Num(Num::U64(u64::MAX)));
        assert_eq!(arr[3], Value::Num(Num::F64(1.5)));
        assert_eq!(arr[4], Value::Num(Num::F64(1000.0))); // 1e3 是浮点语义
        assert_eq!(arr[5], Value::Num(Num::I64(0))); // -0 的符号不保留
    }

    #[test]
    fn rejects_illegal_numbers() {
        for bad in ["01", ".5", "1.", "+1", "-", "1e", "1e+", "0x10"] {
            assert!(parse(bad).is_err(), "{bad} 应当被拒绝");
        }
    }

    #[test]
    fn rejects_overflowing_integers() {
        // 超过 u64::MAX：报错而不是近似。
        let err = parse("18446744073709551616").unwrap_err();
        assert_eq!(err.kind, Kind::NumberRange);
        let err = parse("-9223372036854775809").unwrap_err();
        assert_eq!(err.kind, Kind::NumberRange);
    }

    #[test]
    fn depth_limit_prevents_stack_overflow() {
        let deep = "[".repeat(MAX_DEPTH as usize + 1);
        let err = parse(&deep).unwrap_err();
        // 要么遇到 TooDeep（够深），要么因为没闭合先报 EOF——两者都不能 panic。
        assert!(matches!(err.kind, Kind::TooDeep | Kind::UnexpectedEof));

        let ok = format!("{}{}", "[".repeat(MAX_DEPTH as usize), "]".repeat(MAX_DEPTH as usize));
        assert!(parse(&ok).is_ok());
    }

    #[test]
    fn surrogate_pairs_are_combined() {
        let v = parse(r#""\uD83D\uDE00""#).unwrap();
        assert_eq!(v.as_str(), Some("😀"));
        // 孤立代理项必须报错，而不是替换成 U+FFFD。
        assert_eq!(parse(r#""\uD83D""#).unwrap_err().kind, Kind::LoneSurrogate);
        assert_eq!(parse(r#""\uDE00""#).unwrap_err().kind, Kind::LoneSurrogate);
        assert_eq!(
            parse(r#""\uD83Dx""#).unwrap_err().kind,
            Kind::LoneSurrogate
        );
    }

    #[test]
    fn escapes_are_handled() {
        let v = parse(r#""a\"b\\c\/d\be\ff\ng\rh\ti""#).unwrap();
        assert_eq!(v.as_str(), Some("a\"b\\c/d\u{8}e\u{c}f\ng\rh\ti"));
        assert_eq!(parse(r#""\q""#).unwrap_err().kind, Kind::BadEscape);
        // 被截断的 `\u12` 属于输入结束，而不是「不是十六进制」。
        assert_eq!(parse(r#""\u12""#).unwrap_err().kind, Kind::UnexpectedEof);
        assert_eq!(parse(r#""\u12zz""#).unwrap_err().kind, Kind::BadUnicodeEscape);
    }

    #[test]
    fn control_chars_in_strings_are_rejected() {
        assert_eq!(
            parse("\"a\nb\"").unwrap_err().kind,
            Kind::ControlCharInString
        );
    }

    #[test]
    fn utf8_validation_happens_first() {
        let err = parse_bytes(b"{\"a\":\"\xD6\xD0\"}").unwrap_err();
        assert_eq!(err.kind, Kind::InvalidUtf8);
        // 合法 UTF-8 中文正常解析。
        let v = parse_bytes("{\"name\":\"中文\"}".as_bytes()).unwrap();
        assert_eq!(v.get("name").and_then(|v| v.as_str()), Some("中文"));
    }

    #[test]
    fn error_carries_offset_line_and_char_column() {
        let src = "{\n  \"a\": 1,\n  \"b\": }\n}";
        let err = parse(src).unwrap_err();
        assert_eq!(err.kind, Kind::ExpectedValue);
        assert_eq!(err.line, 3);
        // 列按字符计：`  "b": }` 里 `}` 是第 8 个字符。
        assert_eq!(err.col, 8);
        assert!(err.to_string().contains("第 3 行"));
    }

    #[test]
    fn trailing_content_is_rejected() {
        assert_eq!(
            parse("{\"a\":1}{\"b\":2}").unwrap_err().kind,
            Kind::TrailingContent
        );
        assert_eq!(
            parse("1 2").unwrap_err().kind,
            Kind::TrailingContent
        );
        // 只有尾随空白是允许的。
        assert!(parse("  {\"a\":1}  \n").is_ok());
    }

    #[test]
    fn duplicate_keys_last_wins_and_warns() {
        crate::diag::collect::clear();
        let v = parse(r#"{"a":1,"b":2,"a":3}"#).unwrap();
        assert_eq!(v.get("a").and_then(|v| v.as_u64()), Some(3));
        // 位置保持首次出现处。
        assert_eq!(
            v.as_obj().unwrap().keys().collect::<Vec<_>>(),
            vec!["a", "b"]
        );
        let warnings = crate::diag::collect::drain();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, CODE_DUPLICATE_KEY);
        assert_eq!(warnings[0].subject.as_str(), "a");
    }

    #[test]
    fn round_trip_through_writer() {
        let src = r#"{"a":[1,2,{"b":null}],"c":true}"#;
        let v = parse(src).unwrap();
        assert_eq!(to_string(&v).unwrap(), src);
    }

    #[test]
    fn empty_object_and_array() {
        assert_eq!(parse("{}").unwrap(), Value::Obj(Object::new()));
        assert_eq!(parse("[]").unwrap(), Value::Arr(Vec::new()));
        assert_eq!(parse(" [[ ]] ").unwrap().as_arr().unwrap().len(), 1);
    }

    #[test]
    fn structural_errors_have_precise_kinds() {
        assert_eq!(parse("").unwrap_err().kind, Kind::UnexpectedEof);
        assert_eq!(parse("{").unwrap_err().kind, Kind::UnexpectedEof);
        assert_eq!(parse(r#"{"a" 1}"#).unwrap_err().kind, Kind::ExpectedColon);
        assert_eq!(parse("{a:1}").unwrap_err().kind, Kind::ExpectedKey);
        assert_eq!(parse("[1 2]").unwrap_err().kind, Kind::ExpectedCommaOrEnd);
        assert_eq!(parse(r#"{"a":1,}"#).unwrap_err().kind, Kind::ExpectedKey);
        assert_eq!(parse("[1,]").unwrap_err().kind, Kind::ExpectedValue);
        assert_eq!(parse("tru").unwrap_err().kind, Kind::ExpectedValue);
    }
}