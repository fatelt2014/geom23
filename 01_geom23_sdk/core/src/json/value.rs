// USD 符合性待核：未过契约 §21 三闸
//! 是什么：JSON 值模型 Value 与数字三态，对象保持插入顺序。
//! 参数和返回：enum Value；enum Num{I64,U64,F64}；Object(Vec<(String,Value)>)；get/as_str/as_i64 等取用方法。
//! 一般用法：解析结果直接 match，数字优先按整数读，避免 id 被浮点吃掉精度。
//! 用在案例：暂无

use core::fmt;

use crate::json::query::Seg;

/// 数字三态。整数走 `I64`/`U64`，带小数点或指数才走 `F64`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Num {
    I64(i64),
    U64(u64),
    F64(f64),
}

impl Num {
    /// 统一转 `f64`（可能丢精度，见模块文档）。
    pub fn as_f64(self) -> f64 {
        match self {
            Self::I64(v) => v as f64,
            Self::U64(v) => v as f64,
            Self::F64(v) => v,
        }
    }

    /// 转 `i64`。`F64` 只有整数值且在范围内才成功，避免静默截断。
    pub fn as_i64(self) -> Option<i64> {
        match self {
            Self::I64(v) => Some(v),
            Self::U64(v) => i64::try_from(v).ok(),
            Self::F64(v) => {
                if v.fract() == 0.0 && v >= i64::MIN as f64 && v <= i64::MAX as f64 {
                    Some(v as i64)
                } else {
                    None
                }
            }
        }
    }

    /// 转 `u64`。负数返回 `None`。
    pub fn as_u64(self) -> Option<u64> {
        match self {
            Self::U64(v) => Some(v),
            Self::I64(v) => u64::try_from(v).ok(),
            Self::F64(v) => {
                if v.fract() == 0.0 && v >= 0.0 && v <= u64::MAX as f64 {
                    Some(v as u64)
                } else {
                    None
                }
            }
        }
    }

    /// 是否是整数（`F64` 的整数值也算）。
    pub fn is_integer(self) -> bool {
        match self {
            Self::I64(_) | Self::U64(_) => true,
            Self::F64(v) => v.fract() == 0.0 && v.is_finite(),
        }
    }
}

impl fmt::Display for Num {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::I64(v) => write!(f, "{v}"),
            Self::U64(v) => write!(f, "{v}"),
            Self::F64(v) => write!(f, "{v}"),
        }
    }
}

impl From<i64> for Num {
    fn from(v: i64) -> Self {
        Self::I64(v)
    }
}

impl From<u64> for Num {
    fn from(v: u64) -> Self {
        Self::U64(v)
    }
}

impl From<u32> for Num {
    fn from(v: u32) -> Self {
        Self::U64(v as u64)
    }
}

impl From<i32> for Num {
    fn from(v: i32) -> Self {
        Self::I64(v as i64)
    }
}

impl From<usize> for Num {
    fn from(v: usize) -> Self {
        Self::U64(v as u64)
    }
}

impl From<f64> for Num {
    fn from(v: f64) -> Self {
        Self::F64(v)
    }
}

impl From<f32> for Num {
    fn from(v: f32) -> Self {
        Self::F64(v as f64)
    }
}

/// 保序对象。`Vec` 而不是 `HashMap`：字段数十个以内，线性查找更快，
/// 输出稳定，且没有哈希随机化（见模块文档）。
#[derive(Debug, Default, PartialEq)]
pub struct Object(Vec<(String, Value)>);

impl Object {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self(Vec::with_capacity(capacity))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.0
            .iter_mut()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// 插入一个键值。键已存在时**替换值但保留原位置**，返回旧值。
    pub fn insert(&mut self, key: impl Into<String>, value: Value) -> Option<Value> {
        let key = key.into();
        if let Some(slot) = self.0.iter_mut().find(|(k, _)| *k == key) {
            return Some(core::mem::replace(&mut slot.1, value));
        }
        self.0.push((key, value));
        None
    }

    /// 只在键不存在时插入，返回是否插入。
    pub fn entry_or_insert(&mut self, key: impl Into<String>, value: Value) -> bool {
        let key = key.into();
        if self.contains_key(&key) {
            return false;
        }
        self.insert(key, value);
        true
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let index = self.0.iter().position(|(k, _)| k == key)?;
        Some(self.0.remove(index).1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> + '_ {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> + '_ {
        self.0.iter().map(|(k, _)| k.as_str())
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl From<Vec<(String, Value)>> for Object {
    fn from(pairs: Vec<(String, Value)>) -> Self {
        let mut out = Self::with_capacity(pairs.len());
        for (k, v) in pairs {
            out.insert(k, v);
        }
        out
    }
}

/// JSON 值。
///
/// 不实现 `Clone`（见模块文档）：需要持有子树时用 [`Value::take_in`] 移出。
#[derive(Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Num(Num),
    Str(String),
    Arr(Vec<Value>),
    Obj(Object),
}

impl Value {
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<Num> {
        match self {
            Self::Num(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        self.as_num().map(Num::as_f64)
    }

    pub fn as_i64(&self) -> Option<i64> {
        self.as_num().and_then(Num::as_i64)
    }

    pub fn as_u64(&self) -> Option<u64> {
        self.as_num().and_then(Num::as_u64)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[Value]> {
        match self {
            Self::Arr(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_arr_mut(&mut self) -> Option<&mut Vec<Value>> {
        match self {
            Self::Arr(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<&Object> {
        match self {
            Self::Obj(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_obj_mut(&mut self) -> Option<&mut Object> {
        match self {
            Self::Obj(v) => Some(v),
            _ => None,
        }
    }

    /// 对象取值。非对象返回 `None`（不区分「不是对象」与「没有这个键」，
    /// 需要区分时用 [`crate::json::query`]）。
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_obj()?.get(key)
    }

    /// 数组按下标取值。
    pub fn get_index(&self, index: usize) -> Option<&Value> {
        self.as_arr()?.get(index)
    }

    /// 把 `path` 指向的子树**移出**，原位置变成 `Null`。
    ///
    /// 这是「不实现 `Clone`」的配套出口：解析出的 `Value` 只读一遍就被翻译成
    /// 领域类型，需要长期持有某个子树时把它搬走，而不是深拷贝整棵树。
    pub fn take_in(&mut self, path: &[Seg]) -> Option<Value> {
        let mut current = self;
        for seg in path {
            current = match seg {
                Seg::Key(k) => current.as_obj_mut()?.get_mut(k)?,
                Seg::Index(i) => current.as_arr_mut()?.get_mut(*i)?,
            };
        }
        Some(core::mem::replace(current, Value::Null))
    }

    /// 类型名（用于错误信息）。
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::Num(_) => "number",
            Self::Str(_) => "string",
            Self::Arr(_) => "array",
            Self::Obj(_) => "object",
        }
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Self::Str(v.to_string())
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

impl<T: Into<Num>> From<T> for Value {
    fn from(v: T) -> Self {
        Self::Num(v.into())
    }
}

impl From<Vec<Value>> for Value {
    fn from(v: Vec<Value>) -> Self {
        Self::Arr(v)
    }
}

impl From<Object> for Value {
    fn from(v: Object) -> Self {
        Self::Obj(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_keeps_insertion_order_and_position_on_overwrite() {
        let mut o = Object::new();
        o.insert("b", Value::from(1u64));
        o.insert("a", Value::from(2u64));
        let old = o.insert("b", Value::from(3u64));
        assert_eq!(old, Some(Value::from(1u64)));
        assert_eq!(o.keys().collect::<Vec<_>>(), vec!["b", "a"]);
        assert_eq!(o.get("b"), Some(&Value::from(3u64)));
    }

    #[test]
    fn num_three_state_conversions() {
        assert_eq!(Num::U64(u64::MAX).as_u64(), Some(u64::MAX));
        assert_eq!(Num::U64(u64::MAX).as_i64(), None);
        assert_eq!(Num::I64(-1).as_u64(), None);
        assert_eq!(Num::F64(2.0).as_u64(), Some(2));
        assert_eq!(Num::F64(2.5).as_u64(), None);
        assert!(Num::F64(2.0).is_integer());
        assert!(!Num::F64(2.5).is_integer());
    }

    #[test]
    fn accessors_are_type_strict() {
        let v = Value::from("123");
        assert_eq!(v.as_str(), Some("123"));
        assert_eq!(v.as_u64(), None); // 不做字符串→数字的隐式转换
        assert_eq!(Value::from(123u64).as_u64(), Some(123));
        assert_eq!(Value::Null.as_str(), None);
    }

    #[test]
    fn take_in_moves_subtree_out() {
        let mut v = Value::Obj(Object::from(vec![(
            "data".to_string(),
            Value::Arr(vec![Value::from(1u64), Value::from(2u64)]),
        )]));

        let taken = v
            .take_in(&[Seg::Key("data"), Seg::Index(1)])
            .expect("path exists");
        assert_eq!(taken, Value::from(2u64));
        // 原位置变成 Null，其余不动。
        assert_eq!(
            v.get("data").and_then(|d| d.get_index(0)),
            Some(&Value::from(1u64))
        );
        assert_eq!(
            v.get("data").and_then(|d| d.get_index(1)),
            Some(&Value::Null)
        );
        // 路径不存在时返回 None 且不 panic。
        assert!(v.take_in(&[Seg::Key("nope")]).is_none());
    }

    #[test]
    fn type_name_covers_all_variants() {
        assert_eq!(Value::Null.type_name(), "null");
        assert_eq!(Value::Bool(true).type_name(), "bool");
        assert_eq!(Value::from(1u64).type_name(), "number");
        assert_eq!(Value::from("x").type_name(), "string");
        assert_eq!(Value::Arr(Vec::new()).type_name(), "array");
        assert_eq!(Value::Obj(Object::new()).type_name(), "object");
    }

    #[test]
    fn object_entry_or_insert_and_remove() {
        let mut o = Object::new();
        assert!(o.entry_or_insert("k", Value::from(1u64)));
        assert!(!o.entry_or_insert("k", Value::from(2u64)));
        assert_eq!(o.get("k"), Some(&Value::from(1u64)));
        assert_eq!(o.remove("k"), Some(Value::from(1u64)));
        assert!(o.is_empty());
    }
}