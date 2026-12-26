// 代码风格鸿蒙化
// USD 未涉及：编辑器错误类型不包含 USD 文档读写细节。
//! 本层错误。
//!
//! `编辑.md` §11 与 `lib.rs` 的口径：错误出 crate 一律转契约 `ContractError`，
//! 不静默降级、不自己吞。这里只定义本层自己的失败，错误的**转档**在
//! [`impl From<EditError> for ContractError`] 里一次做完。

use core::fmt;

use geom23_contracts::error::ContractError;

/// 编辑器层的失败。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    /// 选的项与当前选择模式不符（对象模式收到元素、元素模式收到对象）。
    ///
    /// `编辑.md` §5「对象模式下选图层或对象，点 / 线 / 面模式下选网格的元素」，
    /// 所以混着来是调用方的错，不悄悄丢掉也不悄悄收下。
    WrongMode {
        /// 当前模式名。
        mode: &'static str,
        /// 被拒项的类别名。
        item: &'static str,
    },
    /// 工具标识未登记。
    UnknownTool {
        /// 未找到的工具标识。
        id: String,
    },
    /// 工具标识重复登记。
    DuplicateTool {
        /// 重复的工具标识。
        id: String,
    },
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongMode { mode, item } => {
                write!(f, "selection item `{item}` does not fit mode `{mode}`")
            }
            Self::UnknownTool { id } => write!(f, "unknown editor tool `{id}`"),
            Self::DuplicateTool { id } => write!(f, "editor tool `{id}` is already registered"),
        }
    }
}

impl core::error::Error for EditError {}

impl From<EditError> for ContractError {
    fn from(value: EditError) -> Self {
        // 本层没有自己的契约错误档位（契约只有 StaleGeneration / Unsupported /
        // Backend / Io），按「带内容的实现失败」折进 `Backend`，文案保留原文。
        Self::Backend(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_mode_says_both_sides_and_folds_into_backend() {
        let err = EditError::WrongMode {
            mode: "object",
            item: "element",
        };
        assert_eq!(
            err.to_string(),
            "selection item `element` does not fit mode `object`"
        );
        match ContractError::from(err) {
            ContractError::Backend(detail) => assert!(detail.contains("does not fit mode")),
            other => panic!("应折进 Backend，实际 {other:?}"),
        }
    }
}
