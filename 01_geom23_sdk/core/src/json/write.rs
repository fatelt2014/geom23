// USD 符合性待核：未过契约 §21 三闸
//! 是什么：JSON 序列化：最短往返浮点、五类必转义、NaN 直接报错。
//! 参数和返回：write(&Value, &mut String)；to_string(&Value) -> String；to_bytes(&Value) -> Vec<u8>。
//! 一般用法：发请求前调用 to_bytes 直接当 body；中文与斜杠不转义。
//! 用在案例：暂无

use core::fmt::{self, Write as _};

use crate::json::value::{Num, Value};

/// 序列化失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// `f64` 是 `NaN`：JSON 没有这个值。
    Nan,
    /// `f64` 是 `±Inf`：JSON 没有这个值。
    Infinite,
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nan => f.write_str("JSON 不能表示 NaN"),
            Self::Infinite => f.write_str("JSON 不能表示无穷大"),
        }
    }
}

impl std::error::Error for WriteError {}

/// 写入 `out`（追加，不清空）。失败时 `out` 可能已被写入一部分，
/// 调用方应丢弃整段而不是修补。
pub fn write(value: &Value, out: &mut String) -> Result<(), WriteError> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Num(n) => write_num(*n, out)?,
        Value::Str(s) => write_str(s, out),
        Value::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, out)?;
            }
            out.push(']');
        }
        Value::Obj(obj) => {
            out.push('{');
            for (i, (key, item)) in obj.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_str(key, out);
                out.push(':');
                write(item, out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn write_num(num: Num, out: &mut String) -> Result<(), WriteError> {
    match num {
        Num::I64(v) => {
            // 直接格式化到 `out`，不产生临时字符串。
            let _ = write!(out, "{v}");
        }
        Num::U64(v) => {
            let _ = write!(out, "{v}");
        }
        Num::F64(v) => {
            if v.is_nan() {
                return Err(WriteError::Nan);
            }
            if v.is_infinite() {
                return Err(WriteError::Infinite);
            }
            // Rust 的 `{}` 对 `f64` 永远输出十进制（`1e300` 会变成 301 位数字），
        // 所以超大/超小的量级改用指数形式。阈值取 1e21 / 1e-6：
        // 这是 JSON 生态（JavaScript `JSON.stringify`）的通行边界。
        let abs = v.abs();
        if abs == 0.0 || (1e-6..1e21).contains(&abs) {
            let start = out.len();
            let _ = write!(out, "{v}");
            // 整数值必须带 `.0`：JSON 里 `1` 是整数语义，`1.0` 才是浮点。
            let text = &out[start..];
            if !text.contains('.') {
                out.push_str(".0");
            }
        } else {
            // `{:e}` 给出 `1e300` / `1.5e-7` 这类最短指数形式，可直接作为 JSON 数字。
            let _ = write!(out, "{v:e}");
        }
        }
    }
    Ok(())
}

fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                // 其余控制字符统一 \u00XX。
                out.push_str("\\u00");
                let byte = c as u32;
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0xF) as usize] as char);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// 序列化到新 `String`，按 `estimate` 预留容量。
pub fn to_string(value: &Value) -> Result<String, WriteError> {
    let mut out = String::with_capacity(estimate(value));
    write(value, &mut out)?;
    Ok(out)
}

/// 序列化为字节，直接当请求体用。
pub fn to_bytes(value: &Value) -> Result<Vec<u8>, WriteError> {
    Ok(to_string(value)?.into_bytes())
}

/// 带缩进的多行输出，**只用于日志/调试**，绝不用于发送。
pub fn to_pretty(value: &Value) -> Result<String, WriteError> {
    let mut out = String::with_capacity(estimate(value) + 32);
    write_pretty(value, 0, &mut out)?;
    Ok(out)
}

fn write_pretty(value: &Value, indent: usize, out: &mut String) -> Result<(), WriteError> {
    match value {
        Value::Arr(items) if !items.is_empty() => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                push_indent(out, indent + 1);
                write_pretty(item, indent + 1, out)?;
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, indent);
            out.push(']');
        }
        Value::Obj(obj) if !obj.is_empty() => {
            out.push_str("{\n");
            let len = obj.len();
            for (i, (key, item)) in obj.iter().enumerate() {
                push_indent(out, indent + 1);
                write_str(key, out);
                out.push_str(": ");
                write_pretty(item, indent + 1, out)?;
                if i + 1 < len {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, indent);
            out.push('}');
        }
        other => write(other, out)?,
    }
    Ok(())
}

fn push_indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

/// 粗估输出长度：只为了避免反复扩容，不要求精确。
fn estimate(value: &Value) -> usize {
    match value {
        Value::Null => 4,
        Value::Bool(_) => 5,
        Value::Num(Num::F64(_)) => 24,
        Value::Num(_) => 20,
        Value::Str(s) => s.len() + 2,
        Value::Arr(items) => 2 + items.iter().map(estimate).sum::<usize>() + items.len(),
        Value::Obj(obj) => {
            2 + obj
                .iter()
                .map(|(k, v)| k.len() + 3 + estimate(v))
                .sum::<usize>()
                + obj.len()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse::parse;
    use crate::json::value::Object;

    #[test]
    fn integers_are_written_verbatim() {
        assert_eq!(to_string(&Value::from(-3i64)).unwrap(), "-3");
        assert_eq!(
            to_string(&Value::from(u64::MAX)).unwrap(),
            "18446744073709551615"
        );
        assert_eq!(to_string(&Value::from(0u64)).unwrap(), "0");
        assert_eq!(to_string(&Value::from(i64::MIN)).unwrap(), "-9223372036854775808");
    }

    #[test]
    fn floats_keep_the_decimal_point() {
        assert_eq!(to_string(&Value::from(1.0f64)).unwrap(), "1.0");
        assert_eq!(to_string(&Value::from(-0.0f64)).unwrap(), "-0.0");
        assert_eq!(to_string(&Value::from(1.5f64)).unwrap(), "1.5");
        // 大数用指数形式，不会输出 300 位数字。
        let big = to_string(&Value::from(1e300f64)).unwrap();
        assert!(big.len() < 10, "got {big}");
    }

    #[test]
    fn nan_and_infinity_are_rejected() {
        assert_eq!(
            to_string(&Value::from(f64::NAN)).unwrap_err(),
            WriteError::Nan
        );
        assert_eq!(
            to_string(&Value::from(f64::INFINITY)).unwrap_err(),
            WriteError::Infinite
        );
    }

    #[test]
    fn strings_escape_only_what_must_be_escaped() {
        let v = Value::from("a\"b\\c\nd\re\tf\u{1}g/中");
        assert_eq!(
            to_string(&v).unwrap(),
            "\"a\\\"b\\\\c\\nd\\re\\tf\\u0001g/中\""
        );
    }

    #[test]
    fn object_order_is_insertion_order() {
        let mut obj = Object::new();
        obj.insert("z", Value::from(1u64));
        obj.insert("a", Value::from(2u64));
        assert_eq!(to_string(&Value::Obj(obj)).unwrap(), r#"{"z":1,"a":2}"#);
    }

    #[test]
    fn pretty_output_is_multiline() {
        let v = parse(r#"{"a":[1,2],"b":{}}"#).unwrap();
        let pretty = to_pretty(&v).unwrap();
        assert!(pretty.contains("\n  \"a\": [\n    1,\n    2\n  ]"));
        // 空容器保持单行；紧凑输出不受影响。
        assert!(pretty.contains("\"b\": {}"));
        assert_eq!(to_string(&v).unwrap(), r#"{"a":[1,2],"b":{}}"#);
    }

    #[test]
    fn bytes_output_matches_string_output() {
        let v = parse(r#"{"a":1}"#).unwrap();
        assert_eq!(to_bytes(&v).unwrap(), br#"{"a":1}"#.to_vec());
    }
}