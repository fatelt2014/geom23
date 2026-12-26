//! 渲染层内部错误（`渲染器内核.md` §2：出 crate 前统一转契约错误）。
//!
//! 内部错误只为定位服务；跨 crate 交换一律走
//! `geom23_contracts::error::ContractError`（[`From`] 已实现，`Unsupported` 原样透传）。

use core::fmt;

use geom23_contracts::error::ContractError;

/// `geom23_render` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// 该能力本期未接通；口径必须写清楚，**禁止静默降级**（与 `usd` / `image` 口径一致）。
    Unsupported(&'static str),
    /// 提交时看到的代次已过期（`SurfaceLease` 失效重建）。
    StaleGeneration {
        /// 提交携带的代次。
        seen: u64,
        /// 当前代次。
        current: u64,
    },
    /// 已经登记过同名 pass。
    DuplicatePass(String),
    /// 依赖了一个没登记的 pass。
    MissingPass(String),
    /// 依赖成环，`pass` 是首个卡住的 pass 名。
    GraphCycle(String),
    /// 缓冲字节数与布局描述对不上。
    Layout {
        /// 出错上下文（函数名或步骤名）。
        context: &'static str,
        /// 期望字节数。
        expected: usize,
        /// 实际字节数。
        got: usize,
    },
    /// 按句柄取不到像素（句柄无效 / 已释放 / 不是本帧的缓冲）。
    MissingImage(u64),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::StaleGeneration { seen, current } => {
                write!(f, "stale generation: submitted {seen}, current {current}")
            }
            Self::DuplicatePass(name) => write!(f, "pass already registered: {name}"),
            Self::MissingPass(name) => write!(f, "pass dependency not registered: {name}"),
            Self::GraphCycle(name) => write!(f, "render graph has a cycle at pass: {name}"),
            Self::Layout {
                context,
                expected,
                got,
            } => write!(
                f,
                "layout mismatch in {context}: expected {expected} bytes, got {got}"
            ),
            Self::MissingImage(handle) => {
                write!(
                    f,
                    "pixel buffer #{handle} not found (released or wrong frame)"
                )
            }
        }
    }
}

impl std::error::Error for RenderError {}

/// 本层对外结果别名：`Result` 这一名词的真值在 `geom23_contracts::error`，
/// 本库不再导出一个自称 `Result` 的公开别名（`00_契约.md` §10-12 一名词一处定义，
/// 看板 `## geom23_contracts` 的 Result 口径裁定）。
///
/// 对外签名一律写 [`RenderResult`]；crate 内为省字，`lib.rs` 有一条
/// `pub(crate) use RenderResult as Result;` 的内部简写，不出 crate。
pub type RenderResult<T> = core::result::Result<T, RenderError>;

impl From<RenderError> for ContractError {
    /// `Unsupported` 原样透传（口径不能被抹成一句后端错误），代次过期映射到契约同名变体，
    /// 其余折成 `Backend`。
    fn from(err: RenderError) -> Self {
        match err {
            RenderError::Unsupported(what) => Self::Unsupported(what),
            RenderError::StaleGeneration { .. } => Self::StaleGeneration,
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_is_passed_through_verbatim() {
        let contract: ContractError = RenderError::Unsupported("metal 通路未接").into();
        assert!(matches!(
            contract,
            ContractError::Unsupported(what) if what == "metal 通路未接"
        ));
    }

    #[test]
    fn stale_generation_maps_to_the_contract_variant() {
        let contract: ContractError = RenderError::StaleGeneration {
            seen: 1,
            current: 2,
        }
        .into();
        assert!(matches!(contract, ContractError::StaleGeneration));
    }

    #[test]
    fn other_errors_flatten_to_backend() {
        let contract: ContractError = RenderError::DuplicatePass("gbuffer".to_string()).into();
        assert!(matches!(contract, ContractError::Backend(message) if message.contains("gbuffer")));
    }

    #[test]
    fn the_public_alias_is_named_render_result_not_result() {
        // 看板 `## geom23_contracts` 的 Result 口径裁定：`Result` 只在契约里定义一次，
        // 本库对外只能用带库名的别名；这条锚点锁住别名的指向与命名。
        let ok: RenderResult<u32> = Ok(7);
        assert!(ok.is_ok(), "RenderResult 必须能承载 Ok");
        assert_eq!(
            core::any::type_name::<RenderResult<u32>>(),
            "core::result::Result<u32, geom23_render::error::RenderError>",
            "RenderResult 必须就是本库内部错误的 Result，不得改指契约错误"
        );
    }
}
