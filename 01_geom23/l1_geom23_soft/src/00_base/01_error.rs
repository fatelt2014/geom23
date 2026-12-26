//! CPU 基线内部错误（`软光栅.md` §2：出 crate 前统一转契约错误）。
//!
//! 内部错误只为定位服务；跨 crate 交换一律走
//! `geom23_contracts::error::ContractError`（[`From`] 已实现，`Unsupported` 原样透传）。

use core::fmt;

use geom23_contracts::error::ContractError;

/// `geom23_soft` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoftError {
    /// 该能力本期未接通；口径必须写清楚，**禁止静默降级**。
    Unsupported(&'static str),
    /// 目标尺寸有零边（空视口没有像素可画）。
    ZeroExtent,
    /// 像素坐标越界。
    OutOfBounds {
        /// X 像素坐标。
        x: u32,
        /// Y 像素坐标。
        y: u32,
    },
    /// 颜色目标与深度目标尺寸不一致，不能一起光栅化。
    TargetMismatch,
    /// 三角形有顶点落在摄像机后方（`w <= 0`）：近平面裁剪是上游的事，这里不兜。
    BehindCamera,
    /// 分带参数非法（`band_rows == 0`）。
    BadBandRows,
    /// 还没有完成任何一轮累积，无法解析出图。
    NoRounds,
}

impl fmt::Display for SoftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::ZeroExtent => write!(f, "target has a zero edge"),
            Self::OutOfBounds { x, y } => write!(f, "pixel ({x}, {y}) is out of bounds"),
            Self::TargetMismatch => write!(f, "color and depth targets differ in size"),
            Self::BehindCamera => write!(f, "a vertex lies behind the camera (w <= 0)"),
            Self::BadBandRows => write!(f, "band_rows must be at least 1"),
            Self::NoRounds => write!(f, "no accumulation round has completed yet"),
        }
    }
}

impl std::error::Error for SoftError {}

/// 本层对外结果别名：`Result` 这一名词的真值在 `geom23_contracts::error`，
/// 本库不再导出一个自称 `Result` 的公开别名（`00_契约.md` §10-12 一名词一处定义，
/// 看板 `## geom23_contracts` 的 Result 口径裁定）。
///
/// 对外签名一律写 [`SoftResult`]；crate 内为省字，`lib.rs` 有一条
/// `pub(crate) use SoftResult as Result;` 的内部简写，不出 crate。
pub type SoftResult<T> = core::result::Result<T, SoftError>;

impl From<SoftError> for ContractError {
    /// `Unsupported` 原样透传，空目标折成同一档 `Unsupported`（是"没有可画的视口"，
    /// 不是后端坏了），其余折成 `Backend`。
    fn from(err: SoftError) -> Self {
        match err {
            SoftError::Unsupported(what) => Self::Unsupported(what),
            SoftError::ZeroExtent => Self::Unsupported("soft: 目标尺寸有零边"),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_is_passed_through_verbatim() {
        let contract: ContractError = SoftError::Unsupported("双向反射未接").into();
        assert!(matches!(
            contract,
            ContractError::Unsupported(what) if what == "双向反射未接"
        ));
    }

    #[test]
    fn zero_extent_is_unsupported_not_a_backend_fault() {
        let contract: ContractError = SoftError::ZeroExtent.into();
        assert!(
            matches!(contract, ContractError::Unsupported(message) if message.contains("零边"))
        );
    }

    #[test]
    fn other_errors_flatten_to_backend() {
        let contract: ContractError = SoftError::OutOfBounds { x: 1, y: 2 }.into();
        assert!(matches!(contract, ContractError::Backend(message) if message.contains("(1, 2)")));
    }

    #[test]
    fn the_public_alias_is_named_soft_result_not_result() {
        // 看板 `## geom23_contracts` 的 Result 口径裁定：`Result` 只在契约里定义一次，
        // 本库对外只能用带库名的别名；这条锚点锁住别名的指向与命名。
        let ok: SoftResult<u32> = Ok(3);
        assert!(ok.is_ok(), "SoftResult 必须能承载 Ok");
        assert_eq!(
            core::any::type_name::<SoftResult<u32>>(),
            "core::result::Result<u32, geom23_soft::error::SoftError>",
            "SoftResult 必须就是本库内部错误的 Result，不得改指契约错误"
        );
    }
}
