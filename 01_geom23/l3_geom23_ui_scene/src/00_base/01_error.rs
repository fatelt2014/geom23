//! 界面场景层内部错误。
//!
//! 出 crate 时统一转契约错误（`00_doc/00_契约.md` §5 `error`）：未接通的能力转
//! `Unsupported`，视图号 / 图层号失效转 `Backend`；错误文本只写「谁的哪一步」，
//! 不带业务语义。

use geom23_contracts::error::ContractError;

/// 界面场景层内部错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiSceneError {
    /// 视图号不存在：已被移除，或从未由本层分配。
    UnknownView(u64),
    /// 图层号不存在：已被卸载，或从未由本树挂载。
    UnknownLayer(u64),
    /// 父节点是叶，挂不了子节点。
    ///
    /// 契约 `LayerHost::mount` 的签名没有错误通道，故本层不 panic、也不静默丢弃：
    /// 该子树改挂到根列表，同时把这条错误记进宿主的问题表，由调用方 `take` 走。
    ParentIsLeaf(u64),
    /// 骨架期未接通的能力；字符串写明归属与期次，禁止静默降级。
    Unsupported(&'static str),
}

impl core::fmt::Display for UiSceneError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownView(raw) => write!(f, "ui_scene: 视图号 {raw} 不存在"),
            Self::UnknownLayer(raw) => write!(f, "ui_scene: 图层号 {raw} 不存在"),
            Self::ParentIsLeaf(raw) => write!(f, "ui_scene: 图层 {raw} 是叶，挂不上子节点"),
            Self::Unsupported(what) => write!(f, "ui_scene: 未接通 {what}"),
        }
    }
}

impl std::error::Error for UiSceneError {}

impl From<UiSceneError> for ContractError {
    fn from(error: UiSceneError) -> Self {
        match error {
            UiSceneError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

/// 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 实现库对外用独立别名，crate 内才简写成 `Result`）。
pub type UiSceneResult<T> = core::result::Result<T, UiSceneError>;

/// crate 内简写；类型本体即公开的 [`UiSceneResult`]，公开函数签名不触发私有接口告警。
pub(crate) use UiSceneResult as Result;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_names_the_actor_and_the_step() {
        assert_eq!(
            UiSceneError::UnknownView(7).to_string(),
            "ui_scene: 视图号 7 不存在"
        );
        assert_eq!(
            UiSceneError::ParentIsLeaf(3).to_string(),
            "ui_scene: 图层 3 是叶，挂不上子节点"
        );
    }

    #[test]
    fn unsupported_keeps_its_static_reason() {
        let converted: ContractError = UiSceneError::Unsupported("3D 拾取需相机").into();
        assert!(matches!(converted, ContractError::Unsupported(_)));
        let converted: ContractError = UiSceneError::UnknownLayer(1).into();
        assert!(matches!(converted, ContractError::Backend(_)));
    }
}
