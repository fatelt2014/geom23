// USD 符合性待核：未过契约 §21 三闸
//! 是什么：常量路径取值，区分「缺失」与「类型不符」。
//! 参数和返回：get(&Value, &[Seg]) -> Result<&Value, PathError>；get_opt；get_str/get_i64 等特化版。
//! 一般用法：get(&v, &[Seg::Key("data"), Seg::Index(0), Seg::Key("id")])，错误能指出断在哪一段。
//! 用在案例：暂无

use core::fmt;

use crate::json::value::{Num, Object, Value};

/// 路径的一段。用常量数组表达路径，把「字段名拼错」提前到编译期。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seg {
    Key(&'static str),
    Index(usize),
}

/// 取值失败的原因。三种结果不能合并成两种（见模块文档）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathError {
    /// 路径上某一段不存在。
    Missing { path: String },
    /// 路径存在但类型不对：`expected` 是想要的类型，`found` 是实际的。
    TypeMismatch {
        path: String,
        expected: &'static str,
        found: &'static str,
    },
}

impl PathError {
    pub fn path(&self) -> &str {
        match self {
            Self::Missing { path } | Self::TypeMismatch { path, .. } => path,
        }
    }
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing { path } => write!(f, "缺少字段：{path}"),
            Self::TypeMismatch {
                path,
                expected,
                found,
            } => write!(f, "字段类型不符：{path} 期望 {expected}，实际 {found}"),
        }
    }
}

impl std::error::Error for PathError {}

/// 把路径拼成 `data[0].id` 这样的可读串（只在出错时调用）。
fn join_path(path: &[Seg]) -> String {
    let mut out = String::new();
    for (i, seg) in path.iter().enumerate() {
        match seg {
            Seg::Key(k) => {
                if i > 0 {
                    out.push('.');
                }
                out.push_str(k);
            }
            Seg::Index(n) => {
                out.push('[');
                out.push_str(&n.to_string());
                out.push(']');
            }
        }
    }
    out
}

/// 必需字段取值：路径不存在或类型不符都返回 `Err`。
pub fn get<'v>(value: &'v Value, path: &[Seg]) -> Result<&'v Value, PathError> {
    let mut current = value;
    for (i, seg) in path.iter().enumerate() {
        let next = match seg {
            Seg::Key(k) => current.as_obj().and_then(|o| o.get(k)),
            Seg::Index(n) => current.as_arr().and_then(|a| a.get(*n)),
        };
        match next {
            Some(v) => current = v,
            None => {
                // 区分「键不在」与「当前不是对象/数组」。
                let (needed, is_ok) = match seg {
                    Seg::Key(_) => ("object", current.as_obj().is_some()),
                    Seg::Index(_) => ("array", current.as_arr().is_some()),
                };
                return Err(if is_ok {
                    PathError::Missing {
                        path: join_path(&path[..=i]),
                    }
                } else {
                    PathError::TypeMismatch {
                        path: join_path(&path[..=i]),
                        expected: needed,
                        found: current.type_name(),
                    }
                });
            }
        }
    }
    Ok(current)
}

/// 可选字段取值：任何一步失败都返回 `None`。
pub fn get_opt<'v>(value: &'v Value, path: &[Seg]) -> Option<&'v Value> {
    get(value, path).ok()
}

/// 取字符串。类型不符时报 `TypeMismatch`（不做数字→字符串的隐式转换）。
pub fn get_str<'v>(value: &'v Value, path: &[Seg]) -> Result<&'v str, PathError> {
    let v = get(value, path)?;
    v.as_str().ok_or_else(|| PathError::TypeMismatch {
        path: join_path(path),
        expected: "string",
        found: v.type_name(),
    })
}

/// 取数字并转 `u64`。负数、非整数、超出范围都算类型不符。
pub fn get_u64(value: &Value, path: &[Seg]) -> Result<u64, PathError> {
    let v = get(value, path)?;
    let as_u64 = match v {
        Value::Num(n) => n.as_u64(),
        _ => None,
    };
    as_u64.ok_or_else(|| PathError::TypeMismatch {
        path: join_path(path),
        expected: "u64（非负整数）",
        found: v.type_name(),
    })
}

/// 取数字并转 `i64`。
pub fn get_i64(value: &Value, path: &[Seg]) -> Result<i64, PathError> {
    let v = get(value, path)?;
    match v {
        Value::Num(Num::I64(n)) => Ok(*n),
        Value::Num(Num::U64(n)) => i64::try_from(*n).map_err(|_| PathError::TypeMismatch {
            path: join_path(path),
            expected: "i64",
            found: "u64（超出 i64 范围）",
        }),
        Value::Num(Num::F64(n)) => {
            Num::F64(*n).as_i64().ok_or_else(|| PathError::TypeMismatch {
                path: join_path(path),
                expected: "i64（整数值）",
                found: "f64（非整数）",
            })
        }
        _ => Err(PathError::TypeMismatch {
            path: join_path(path),
            expected: "number",
            found: v.type_name(),
        }),
    }
}

/// 取数字并转 `f64`。
pub fn get_f64(value: &Value, path: &[Seg]) -> Result<f64, PathError> {
    let v = get(value, path)?;
    v.as_f64().ok_or_else(|| PathError::TypeMismatch {
        path: join_path(path),
        expected: "number",
        found: v.type_name(),
    })
}

/// 取布尔。
pub fn get_bool(value: &Value, path: &[Seg]) -> Result<bool, PathError> {
    let v = get(value, path)?;
    v.as_bool().ok_or_else(|| PathError::TypeMismatch {
        path: join_path(path),
        expected: "bool",
        found: v.type_name(),
    })
}

/// 取数组。
pub fn get_arr<'v>(value: &'v Value, path: &[Seg]) -> Result<&'v [Value], PathError> {
    let v = get(value, path)?;
    v.as_arr().ok_or_else(|| PathError::TypeMismatch {
        path: join_path(path),
        expected: "array",
        found: v.type_name(),
    })
}

/// 取对象。
pub fn get_obj<'v>(value: &'v Value, path: &[Seg]) -> Result<&'v Object, PathError> {
    let v = get(value, path)?;
    v.as_obj().ok_or_else(|| PathError::TypeMismatch {
        path: join_path(path),
        expected: "object",
        found: v.type_name(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse::parse;

    fn sample() -> Value {
        parse(r#"{"data":[{"id":123,"name":"a"},{"id":18446744073709551615,"name":"b"}],"ok":true}"#)
            .unwrap()
    }

    const PATH_ID0: &[Seg] = &[Seg::Key("data"), Seg::Index(0), Seg::Key("id")];

    const PATH_ID1: &[Seg] = &[Seg::Key("data"), Seg::Index(1), Seg::Key("id")];

    #[test]
    fn gets_nested_values() {
        let v = sample();
        assert_eq!(get_u64(&v, PATH_ID0).unwrap(), 123);
        assert_eq!(get_u64(&v, PATH_ID1).unwrap(), u64::MAX);
        assert!(get_bool(&v, &[Seg::Key("ok")]).unwrap());
        assert_eq!(
            get_str(&v, &[Seg::Key("data"), Seg::Index(0), Seg::Key("name")]).unwrap(),
            "a"
        );
    }

    #[test]
    fn optional_lookup_never_errors() {
        let v = sample();
        assert!(get_opt(&v, &[Seg::Key("nope")]).is_none());
        assert!(get_opt(&v, &[Seg::Key("ok"), Seg::Key("deeper")]).is_none());
        assert!(get_opt(&v, PATH_ID0).is_some());
    }

    #[test]
    fn missing_and_type_mismatch_are_distinct() {
        let v = sample();

        let missing = get(&v, &[Seg::Key("data"), Seg::Index(0), Seg::Key("nope")]).unwrap_err();
        assert!(matches!(missing, PathError::Missing { .. }));
        assert_eq!(missing.path(), "data[0].nope");

        let out_of_range = get(&v, &[Seg::Key("data"), Seg::Index(9)]).unwrap_err();
        assert!(matches!(out_of_range, PathError::Missing { .. }));

        // 路径存在但类型不对。
        let mismatch = get_u64(&v, &[Seg::Key("ok")]).unwrap_err();
        match mismatch {
            PathError::TypeMismatch { path, expected, found } => {
                assert_eq!(path, "ok");
                assert_eq!(expected, "u64（非负整数）");
                assert_eq!(found, "bool");
            }
            other => panic!("expected TypeMismatch, got {other:?}"),
        }
        // 中间段不是容器。
        let err = get(&v, &[Seg::Key("ok"), Seg::Key("x")]).unwrap_err();
        assert!(matches!(err, PathError::TypeMismatch { .. }));
    }

    #[test]
    fn no_string_to_number_coercion() {
        let v = parse(r#"{"id":"123"}"#).unwrap();
        let err = get_u64(&v, &[Seg::Key("id")]).unwrap_err();
        assert!(matches!(err, PathError::TypeMismatch { .. }));
        // 但字符串本身能取出来。
        assert_eq!(get_str(&v, &[Seg::Key("id")]).unwrap(), "123");
    }

    #[test]
    fn signed_and_float_conversions() {
        let v = parse(r#"{"neg":-5,"big":18446744073709551615,"f":2.5,"i":2.0}"#).unwrap();
        assert_eq!(get_i64(&v, &[Seg::Key("neg")]).unwrap(), -5);
        assert_eq!(get_f64(&v, &[Seg::Key("f")]).unwrap(), 2.5);
        assert_eq!(get_f64(&v, &[Seg::Key("neg")]).unwrap(), -5.0);
        assert_eq!(get_i64(&v, &[Seg::Key("i")]).unwrap(), 2);
        // 超出 i64 的 u64。
        assert!(get_i64(&v, &[Seg::Key("big")]).is_err());
        // 非整数 f64 不能静默截断成 i64。
        assert!(get_i64(&v, &[Seg::Key("f")]).is_err());
    }

    #[test]
    fn error_display_includes_path() {
        let v = sample();
        let err = get(&v, &[Seg::Key("data"), Seg::Index(0), Seg::Key("nope")]).unwrap_err();
        assert_eq!(err.to_string(), "缺少字段：data[0].nope");
    }
}