//! kernel 内部错误（`l3_geom23_kernel`）。
//!
//! 出 crate 一律折算成契约 [`ContractError`]（`00_doc/00_契约.md` §7）：
//! 能落进四档的落四档，带细节的进 `Backend(String)`，特性缺口进 `Unsupported(&'static str)`。
//!
//! `kernel.md` §7 / §9 的口径：
//! - 后台任务的错误**不存在内核里**，随 [`crate::job::TaskHandle`] 交给提交方
//!   （[`KernelError::TaskFailed`] 只在「任务系统自己坏了」时出现，比如依赖指向不存在的任务）；
//! - 取消是协作式的，任务正常退出后句柄状态是 `Cancelled`，**不是错误**。

use core::fmt;

use geom23_contracts::error::ContractError;

/// kernel 侧结果类型（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。
pub type KernelResult<T> = core::result::Result<T, KernelError>;

/// crate 内简写；类型本体即公开的 [`KernelResult`]，公开函数签名不触发私有接口告警。
pub(crate) use KernelResult as Result;

/// kernel 内部错误。
#[derive(Debug)]
pub enum KernelError {
    /// 登记的工作重名（`kernel.md` §6 的 `name` 是依赖引用的唯一键）。
    DuplicateWork {
        /// 重名的工作名。
        name: String,
    },

    /// 依赖指向了没有登记过的工作。
    UnknownDependency {
        /// 依赖方。
        work: String,
        /// 找不到的依赖。
        dependency: String,
    },

    /// 同一阶段内出现依赖环，排不出执行顺序。
    DependencyCycle {
        /// 涉及的阶段名（契约 `frame::StageKind`，如 `Layout` / `Composite`）。
        stage: &'static str,
        /// 环上的工作名（按发现顺序）。
        works: Vec<String>,
    },

    /// 任务在投递后、执行前被取消（协作取消的第一种落点）。
    TaskCancelled {
        /// 任务名。
        name: String,
    },

    /// 任务系统自身失败（任务里的业务错误走 `TaskHandle`，不走这里）。
    TaskFailed {
        /// 任务名。
        name: String,
        /// 失败原因。
        message: String,
    },

    /// 内核已停用（线程池已回收 / 帧循环已退出）。
    Shutdown,

    /// 内核执行期失败，带一句人能看的细节（工作 panic、通道提前关闭、闭包被占用）。
    ///
    /// 属于「内核自己坏了」，不是业务错误；业务错误一律走 [`crate::job::TaskHandle`]。
    Backend(String),

    /// 契约定死的失败原样带出。
    Contract(ContractError),

    /// 明确不支持：契约 / 文档还没给的能力，禁止静默降级。
    Unsupported(&'static str),
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateWork { name } => write!(f, "duplicate work registered: {name}"),
            Self::UnknownDependency { work, dependency } => {
                write!(f, "{work} depends on unknown work {dependency}")
            }
            Self::DependencyCycle { stage, works } => {
                write!(f, "dependency cycle in stage {stage}: {works:?}")
            }
            Self::TaskCancelled { name } => write!(f, "task cancelled: {name}"),
            Self::TaskFailed { name, message } => write!(f, "task failed: {name}: {message}"),
            Self::Shutdown => f.write_str("kernel is shut down"),
            Self::Backend(what) => f.write_str(what),
            Self::Contract(err) => write!(f, "contract: {err}"),
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
        }
    }
}

impl std::error::Error for KernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Contract(err) => Some(err),
            _ => None,
        }
    }
}

impl From<ContractError> for KernelError {
    fn from(err: ContractError) -> Self {
        Self::Contract(err)
    }
}

impl From<KernelError> for ContractError {
    /// 折算口径：`Contract` 原样透传（`StaleGeneration` 必须保持身份）、
    /// `Unsupported` 直传、`Backend` 与其余带上下文的细节走 `Backend(String)`。
    fn from(err: KernelError) -> Self {
        match err {
            KernelError::Contract(inner) => inner,
            KernelError::Unsupported(what) => Self::Unsupported(what),
            KernelError::Backend(what) => Self::Backend(what),
            other => Self::Backend(format!("kernel: {other}")),
        }
    }
}

/// 从 panic 载荷里捞一句人能看的话（工作体 panic 兜底上报用）。
pub(crate) fn panic_payload_text(payload: &(dyn core::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        return (*message).to_string();
    }
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    "未知载荷".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_generation_keeps_its_identity() {
        let err = KernelError::from(ContractError::StaleGeneration);
        assert!(matches!(
            ContractError::from(err),
            ContractError::StaleGeneration
        ));
    }

    #[test]
    fn the_public_alias_is_named_kernel_result_not_result() {
        // 看板 `## geom23_contracts` 的 Result 口径裁定：`Result` 只在契约里定义一次，
        // 本库对外只能用带库名的别名；这条锚点锁住别名的指向与命名。
        let ok: KernelResult<u32> = Ok(7);
        assert!(ok.is_ok(), "KernelResult 必须能承载 Ok");
        assert_eq!(
            core::any::type_name::<KernelResult<u32>>(),
            "core::result::Result<u32, geom23_kernel::error::KernelError>",
            "KernelResult 必须就是本库内部错误的 Result，不得改指契约错误"
        );
    }

    #[test]
    fn details_go_to_backend_but_unsupported_passes_through() {
        assert!(matches!(
            ContractError::from(KernelError::Unsupported("kernel: gpu timer")),
            ContractError::Unsupported("kernel: gpu timer")
        ));
        match ContractError::from(KernelError::UnknownDependency {
            work: "layout".into(),
            dependency: "scene".into(),
        }) {
            ContractError::Backend(text) => assert!(text.contains("layout")),
            other => panic!("unexpected: {other:?}"),
        }
    }
}
