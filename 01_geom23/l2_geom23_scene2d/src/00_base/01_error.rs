//! 本层内部错误；出 crate 统一转契约 [`ContractError`]。
//!
//! 口径与 `l1_geom23_image` / `l1_geom23_svg` / `l1_geom23_text` 一致：
//! 未接通的能力一律显式报错，**不静默降级**（`00_doc/00_契约.md` §7）。

use core::fmt;

use geom23_contracts::error::ContractError;

use crate::id::NodeId;

/// 本层结果别名（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。
pub type Scene2dResult<T> = core::result::Result<T, SceneError>;

/// crate 内简写；类型本体即公开的 [`Scene2dResult`]，公开签名不触发私有接口告警。
pub(crate) use Scene2dResult as Result;

/// 本层错误。
#[derive(Clone, Debug, PartialEq)]
pub enum SceneError {
    /// 能力尚未接通；内容写清归属与期次。
    Unsupported(&'static str),
    /// 节点号在场景里不存在（已删除或不属于本场景）。
    MissingNode(NodeId),
    /// 试图把根节点挂到别处 / 删除根节点。
    RootOperation(&'static str),
    /// 入参越界或自相矛盾。
    Invalid(&'static str),
    /// 显示树里引用了资源表里没有的蒙版 / 样式 / 调整参数（`2d场景.md` §8 第 2、3 步）。
    MissingResource(&'static str),
    /// 下层（图像 / 文字）返回的错误，带原文本便于定位。
    Lower(String),
}

impl SceneError {
    /// 构造 [`SceneError::Invalid`]。
    pub fn invalid(what: &'static str) -> Self {
        Self::Invalid(what)
    }
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "未接通：{what}"),
            Self::MissingNode(id) => write!(f, "节点不存在：{}", id.0),
            Self::RootOperation(what) => write!(f, "根节点操作非法：{what}"),
            Self::Invalid(what) => write!(f, "入参非法：{what}"),
            Self::MissingResource(what) => write!(f, "资源缺失：{what}（要先放进 SceneResources）"),
            Self::Lower(text) => write!(f, "下层错误：{text}"),
        }
    }
}

impl std::error::Error for SceneError {}

impl From<SceneError> for ContractError {
    fn from(error: SceneError) -> Self {
        match error {
            SceneError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<geom23_image::error::ImageError> for SceneError {
    fn from(error: geom23_image::error::ImageError) -> Self {
        Self::Lower(error.to_string())
    }
}

/// 文字层（取字形轮廓 / 查字体）的错误：未接通原样透传，其余收成 [`SceneError::Lower`]。
impl From<geom23_text::error::TextError> for SceneError {
    fn from(error: geom23_text::error::TextError) -> Self {
        match error {
            geom23_text::error::TextError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Lower(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_passes_through_contract() {
        let contract: ContractError = SceneError::Unsupported("布尔运算（期四）").into();
        assert!(matches!(
            contract,
            ContractError::Unsupported("布尔运算（期四）")
        ));
    }

    #[test]
    fn missing_node_names_the_id() {
        let text = SceneError::MissingNode(NodeId(7)).to_string();
        assert!(text.contains('7'));
    }

    #[test]
    fn lower_error_keeps_message() {
        let contract: ContractError = SceneError::Lower("混合要求线性空间".into()).into();
        match contract {
            ContractError::Backend(text) => assert!(text.contains("混合")),
            other => panic!("非预期变体：{other:?}"),
        }
    }
}
