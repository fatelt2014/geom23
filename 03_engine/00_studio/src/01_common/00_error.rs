// 代码风格鸿蒙化
//! 引擎统一错误：SDK 各层错误在引擎边界折成一句话中文说明（带失效点，不静默吞）。

use std::fmt;

/// 引擎错误（建画面 / 动画采样 / 合成 / 开窗 / 上屏 / 落盘）。
///
/// 各 SDK 层（`SceneError` / `Geom2dError` / `ContractError`…）的 Display 文本在边界处带上
/// 「哪一步失败」的上下文折进这里，案例侧只认这一个错误类型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioError(String);

impl StudioError {
    /// 一句话说明哪里失败。
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// 原始说明。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StudioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for StudioError {}

impl From<String> for StudioError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for StudioError {
    fn from(message: &str) -> Self {
        Self(String::from(message))
    }
}
