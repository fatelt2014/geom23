// 代码风格鸿蒙化
// USD 未涉及：JSON 只是外部模型文件（glTF / GLB 的 JSON 块）的读入工具，不碰 USD。
//! 最小 JSON 解析（零第三方依赖）：给 glTF 2.0 导入读 `.gltf` / GLB 的 JSON 块用。
//!
//! 只读不写：对象保持插入顺序（`Vec<(String, Json)>`，字段数十个以内线性查找更快、输出稳定），
//! 数字统一折成 `f64`；带 `\uXXXX`（含代理对）转义的字符串、科学计数法、嵌套数组 / 对象都支持。
//! 递归深度上限 [`MAX_DEPTH`]（128）：恶意深嵌套输入如实报错，不爆栈。
//!
//! 口径：解析失败返回 `Err(原因串)`（带字节偏移）；口径与 V2 `l0_geom23_core/core/src/json` 一致
//! （本文件只覆盖 glTF 需要的读入面，`query` / `write` 未迁）。

/// 最大嵌套深度（数组 / 对象层数）。
pub const MAX_DEPTH: usize = 128;

/// 一个 JSON 值。
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// `null`。
    Null,
    /// `true` / `false`。
    Bool(bool),
    /// 数字（统一折成 `f64`；整数值用 [`Json::as_u64`] 取）。
    Number(f64),
    /// 字符串（转义已解开）。
    String(String),
    /// 数组。
    Array(Vec<Json>),
    /// 对象（保持插入顺序）。
    Object(Vec<(String, Json)>),
}

impl Json {
    /// 对象取字段（非对象 / 没有该键 → `None`）。
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Object(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// 数组视图（非数组 → `None`）。
    #[must_use]
    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    /// 字符串视图（非字符串 → `None`）。
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// 数字转 `f64`（非数字 → `None`）。
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    /// 非负整数（整数值的数字 → `Some`；负数 / 小数 / 非数字 → `None`）。
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Number(value)
                if value.is_finite()
                    && *value >= 0.0
                    && value.fract() == 0.0
                    && *value <= 18_446_744_073_709_551_615.0 =>
            {
                Some(*value as u64)
            }
            _ => None,
        }
    }

    /// 非负整数转 `usize`（glTF 的下标 / 计数用）。
    #[must_use]
    pub fn as_usize(&self) -> Option<usize> {
        self.as_u64().and_then(|value| usize::try_from(value).ok())
    }

    /// 布尔视图（`true` / `false` → `Some`）。
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// 数字数组 → `Vec<f64>`（任一元素不是数字 → `None`）。
    #[must_use]
    pub fn as_f64_vec(&self) -> Option<Vec<f64>> {
        let items = self.as_array()?;
        items.iter().map(Json::as_f64).collect()
    }
}

/// 解析 JSON 文本。
///
/// # Errors
///
/// 语法非法 / 字符串未闭合 / 数字非法 / 嵌套超过 [`MAX_DEPTH`] 时返回带字节偏移的原因串。
pub fn parse(text: &str) -> Result<Json, String> {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        pos: 0,
        depth: 0,
    };
    parser.skip_ws();
    let value = parser.value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("JSON 尾部有多余内容（偏移 {}）", parser.pos));
    }
    Ok(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("JSON 期望 '{}'（偏移 {}）", byte as char, self.pos))
        }
    }

    fn literal(&mut self, word: &str) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(())
        } else {
            Err(format!("JSON 字面量非法（偏移 {}）", self.pos))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            None => Err("JSON 意外结束".to_owned()),
            Some(b'n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some(b't') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'"') => Ok(Json::String(self.string()?)),
            Some(b'[') => self.array(),
            Some(b'{') => self.object(),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(other) => Err(format!(
                "JSON 非法字符 '{}'（偏移 {}）",
                other as char, self.pos
            )),
        }
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(format!("JSON 嵌套超过 {MAX_DEPTH} 层"));
        }
        Ok(())
    }

    fn array(&mut self) -> Result<Json, String> {
        self.enter()?;
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("JSON 数组缺 ',' 或 ']'（偏移 {}）", self.pos)),
            }
        }
        self.depth -= 1;
        Ok(Json::Array(items))
    }

    fn object(&mut self) -> Result<Json, String> {
        self.enter()?;
        self.expect(b'{')?;
        let mut pairs: Vec<(String, Json)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Json::Object(pairs));
        }
        loop {
            self.skip_ws();
            let key = self.string()?;
            self.skip_ws();
            self.expect(b':')?;
            let value = self.value()?;
            pairs.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("JSON 对象缺 ',' 或 '}}'（偏移 {}）", self.pos)),
            }
        }
        self.depth -= 1;
        Ok(Json::Object(pairs))
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let byte = self.peek().ok_or("JSON 字符串未闭合")?;
            self.pos += 1;
            match byte {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self.peek().ok_or("JSON 转义截断")?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let unit = self.hex4()?;
                            let ch = if (0xD800..=0xDBFF).contains(&unit) {
                                // 高代理：后面必须跟 `\uDC00..\uDFFF` 低代理。
                                if self.peek() != Some(b'\\')
                                    || self.bytes.get(self.pos + 1) != Some(&b'u')
                                {
                                    return Err("JSON \\u 代理对缺低半".to_owned());
                                }
                                self.pos += 2;
                                let low = self.hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err("JSON \\u 低代理非法".to_owned());
                                }
                                let code = 0x1_0000
                                    + ((u32::from(unit) - 0xD800) << 10)
                                    + (u32::from(low) - 0xDC00);
                                char::from_u32(code).ok_or("JSON \\u 码点非法")?
                            } else {
                                char::from_u32(u32::from(unit)).ok_or("JSON \\u 码点非法")?
                            };
                            out.push(ch);
                        }
                        _ => return Err(format!("JSON 转义非法（偏移 {}）", self.pos)),
                    }
                }
                _ => {
                    // 多字节 UTF-8：按原始字节抄到临时缓冲再转 char（输入已是 &str，必为合法 UTF-8）。
                    let start = self.pos - 1;
                    let len = utf8_len(byte);
                    if len == 0 {
                        return Err(format!("JSON 字符串字节非法（偏移 {start}）"));
                    }
                    let end = start + len;
                    if end > self.bytes.len() {
                        return Err("JSON 字符串截断".to_owned());
                    }
                    let chunk = std::str::from_utf8(&self.bytes[start..end])
                        .map_err(|_| "JSON 字符串不是 UTF-8".to_owned())?;
                    out.push_str(chunk);
                    self.pos = end;
                }
            }
        }
    }

    fn hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("JSON \\u 转义截断".to_owned());
        }
        let mut value = 0u16;
        for _ in 0..4 {
            let b = self.bytes[self.pos];
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err("JSON \\u 转义含非十六进制字符".to_owned()),
            };
            value = (value << 4) | digit;
            self.pos += 1;
        }
        Ok(value)
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return Err(format!("JSON 数字非法（偏移 {start}）"));
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let frac_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == frac_start {
                return Err(format!("JSON 数字小数位缺失（偏移 {start}）"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return Err(format!("JSON 数字指数位缺失（偏移 {start}）"));
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "JSON 数字不是 ASCII".to_owned())?;
        let value = text
            .parse::<f64>()
            .map_err(|_| format!("JSON 数字解析失败（偏移 {start}）"))?;
        Ok(Json::Number(value))
    }
}

/// UTF-8 首字节 → 序列长度（非法首字节返回 0）。
fn utf8_len(byte: u8) -> usize {
    match byte {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_objects_arrays_numbers_and_escapes() {
        let value = parse(
            r#"{"a": [1, 2.5, -3e2, true, false, null], "b": "x\n\"y\"\u4e2d", "c": {"d": 7}}"#,
        )
        .expect("合法 JSON");
        assert_eq!(
            value.get("a").and_then(Json::as_array).map(<[Json]>::len),
            Some(6)
        );
        assert_eq!(value.get("b").and_then(Json::as_str), Some("x\n\"y\"中"));
        assert_eq!(
            value
                .get("c")
                .and_then(|c| c.get("d"))
                .and_then(Json::as_u64),
            Some(7)
        );
        assert_eq!(
            value
                .get("a")
                .and_then(|a| a.as_array())
                .and_then(|a| a[2].as_f64()),
            Some(-300.0)
        );
    }

    #[test]
    fn rejects_malformed_and_deeply_nested_input() {
        assert!(parse("{\"a\": }").is_err());
        assert!(parse("[1, 2").is_err());
        assert!(parse("123 trailing").is_err());
        let deep = format!(
            "{}1{}",
            "[".repeat(MAX_DEPTH + 5),
            "]".repeat(MAX_DEPTH + 5)
        );
        assert!(parse(&deep).is_err());
    }
}
