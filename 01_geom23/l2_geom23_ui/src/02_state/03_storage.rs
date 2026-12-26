//! `AppStorage`：应用级共享数据（对应 ArkUI `AppStorage`），整个应用可访问。
//!
//! 只存「值 + 修订号」：键是字符串，值是四种基础量的联合。谁能改、什么时候落盘不在本层
//! （落盘走契约 `settings` + `fs`，由应用侧决定）。

use std::collections::BTreeMap;

/// 一条应用级数据的值。
#[derive(Clone, Debug, PartialEq)]
pub enum StoredValue {
    /// 布尔。
    Bool(bool),
    /// 整数。
    Int(i64),
    /// 浮点。
    Float(f64),
    /// 文本。
    Text(String),
}

impl StoredValue {
    /// 取布尔值。
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// 取浮点值（整数也按浮点读）。
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(value) => Some(*value),
            Self::Int(value) => Some(*value as f64),
            _ => None,
        }
    }

    /// 取文本值。
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Text(value) => Some(value),
            _ => None,
        }
    }
}

/// 应用级共享表。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppStorage {
    entries: BTreeMap<String, StoredValue>,
    revision: u64,
}

impl AppStorage {
    /// 空表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 读一条。
    pub fn get(&self, key: &str) -> Option<&StoredValue> {
        self.entries.get(key)
    }

    /// 写一条；值真的变了才返回 `true` 并累加 revision。
    pub fn set(&mut self, key: &str, value: StoredValue) -> bool {
        match self.entries.get(key) {
            Some(current) if *current == value => false,
            _ => {
                self.entries.insert(key.to_string(), value);
                self.revision += 1;
                true
            }
        }
    }

    /// 删一条；键不存在返回 `false`。
    pub fn remove(&mut self, key: &str) -> bool {
        let removed = self.entries.remove(key).is_some();
        if removed {
            self.revision += 1;
        }
        removed
    }

    /// 所有键，字典序（`BTreeMap` 的顺序，跨帧稳定）。
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// 变化次数。
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// 条数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否空表。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_bump_revision_only_on_change() {
        let mut storage = AppStorage::new();
        assert!(storage.set("theme", StoredValue::Text("dark".into())));
        assert!(!storage.set("theme", StoredValue::Text("dark".into())));
        assert_eq!(storage.revision(), 1);
        assert_eq!(storage.get("theme").unwrap().as_str(), Some("dark"));
    }

    #[test]
    fn keys_are_sorted_and_removal_counts() {
        let mut storage = AppStorage::new();
        storage.set("b", StoredValue::Int(2));
        storage.set("a", StoredValue::Bool(true));
        assert_eq!(storage.keys().collect::<Vec<_>>(), vec!["a", "b"]);
        assert_eq!(storage.len(), 2);

        assert!(storage.remove("a"));
        assert!(!storage.remove("a"));
        assert_eq!(storage.revision(), 3);
        assert_eq!(storage.get("b").unwrap().as_f64(), Some(2.0));
    }
}
