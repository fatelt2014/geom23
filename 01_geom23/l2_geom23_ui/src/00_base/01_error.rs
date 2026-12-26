//! 界面层内部错误。
//!
//! 出 crate 时统一转契约错误（`00_doc/00_契约.md` §5 `error`）：未接通的能力转
//! `Unsupported`，节点号失效转 `Backend`；错误文本只写「谁的哪一步」，不带业务语义。

use geom23_contracts::error::ContractError;

/// 界面层内部错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiError {
    /// 节点号不存在：已被删除，或从未由本树分配。
    MissingNode(u64),
    /// 该节点不是容器，挂不上子组件（判据见 [`crate::tree::NodeKind::is_container`]）。
    NotAContainer(u64),
    /// 骨架期未接通的能力；字符串写明归属与期次，禁止静默降级。
    Unsupported(&'static str),
}

impl core::fmt::Display for UiError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingNode(raw) => write!(f, "ui: 节点号 {raw} 不存在"),
            Self::NotAContainer(raw) => write!(f, "ui: 节点号 {raw} 不是容器"),
            Self::Unsupported(what) => write!(f, "ui: 未接通 {what}"),
        }
    }
}

impl std::error::Error for UiError {}

impl From<UiError> for ContractError {
    fn from(error: UiError) -> Self {
        match error {
            UiError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

/// 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 实现库对外用独立别名，crate 内才简写成 `Result`）。
pub type UiResult<T> = core::result::Result<T, UiError>;

/// crate 内简写；类型本体即公开的 [`UiResult`]，公开函数签名不触发私有接口告警。
pub(crate) use UiResult as Result;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_map_onto_contract_error() {
        assert!(matches!(
            ContractError::from(UiError::Unsupported("软键盘（五期）")),
            ContractError::Unsupported("软键盘（五期）")
        ));
        assert!(matches!(
            ContractError::from(UiError::MissingNode(7)),
            ContractError::Backend(_)
        ));
    }
}
