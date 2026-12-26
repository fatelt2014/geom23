//! 偏好设置契约（Provisional，`00_doc/00_契约.md` §6 应用）。
//!
//! 要点：偏好键值 + schema。落盘格式与位置在实现方。

/// 一个偏好值。
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    /// 布尔。
    Bool(bool),
    /// 整数。
    Int(i64),
    /// 浮点。
    Float(f64),
    /// 文本。
    Text(String),
}

/// 偏好读写。
pub trait Settings {
    /// 读；缺失返回 `None`，由调用方用自己的缺省值。
    fn get(&self, key: &str) -> Option<SettingValue>;

    /// 写；不负责落盘时机。
    fn set(&mut self, key: &str, value: SettingValue);
}
