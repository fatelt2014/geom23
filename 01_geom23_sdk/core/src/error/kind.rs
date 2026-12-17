// USD 符合性待核：未过契约 §21 三闸
//! 是什么：错误分类 Kind 与可恢复性 Recovery，决定能不能重试、要不要打扰用户。
//! 参数和返回：Kind 为分类枚举；Recovery 为 Retry/Wait/User/Fatal。
//! 一般用法：fault 层按 Recovery 决定动作，调用方不要自己判断错误字符串。
//! 用在案例：暂无

use core::fmt;

use super::Error;

/// 错误类别：「这意味着什么」。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// 打不开、读不到、磁盘满。
    Io,
    /// 文件能打开但内容不合法（魔数错、版本不支持、数据截断）。
    Format,
    /// 内存、显存、句柄、文件描述符耗尽。
    Resource,
    /// 设备丢失、驱动重置、着色器编译失败。
    Graphics,
    /// 连接中断、超时、证书。
    Network,
    /// 无权限、只读、被占用。
    Permission,
    /// 用户或程序主动取消，**不是失败**。
    Cancelled,
    /// 不该发生的事发生了。
    Internal,
}

impl Kind {
    /// 默认恢复动作（见模块文档的映射表）。
    ///
    /// 带例外的场景（主文档损坏 → `Fatal`、连续掉卡 → `Fatal`）由调用方覆盖，
    /// 这里只给「最常见的那一档」。
    pub const fn default_recovery(self) -> Recovery {
        match self {
            Self::Io => Recovery::Retry,
            Self::Format => Recovery::Skip,
            Self::Resource => Recovery::Degrade,
            Self::Graphics => Recovery::Retry,
            Self::Network => Recovery::RetryLater,
            Self::Permission => Recovery::UserAction,
            Self::Cancelled => Recovery::Skip,
            Self::Internal => Recovery::Fatal,
        }
    }

    /// 是否可以静默处理（不弹错误提示）。
    ///
    /// 只有 `Cancelled` 是静默的：用户自己点取消，不该看到「加载失败」。
    pub const fn is_silent(self) -> bool {
        matches!(self, Self::Cancelled)
    }

    /// 稳定的短名，用于日志（不要用于 UI 文案）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Io => "io",
            Self::Format => "format",
            Self::Resource => "resource",
            Self::Graphics => "graphics",
            Self::Network => "network",
            Self::Permission => "permission",
            Self::Cancelled => "cancelled",
            Self::Internal => "internal",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 给调用方的**指令**，不是给用户看的文案。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Recovery {
    /// 原样重试可能成功（网络抖动、文件被短暂占用）。
    Retry,
    /// 需要等待（退避、等锁释放）。
    RetryLater,
    /// 降低质量继续（贴图降分辨率、跳过损坏的面）。
    Degrade,
    /// 跳过这个对象，继续处理其余的。
    Skip,
    /// 必须用户介入（换文件、给权限、关掉占用的程序）。
    UserAction,
    /// 无法继续。
    Fatal,
}

impl Recovery {
    /// 是否值得再试一次。
    pub const fn should_retry(self) -> bool {
        matches!(self, Self::Retry | Self::RetryLater)
    }

    /// 是否必须中断当前操作。
    pub const fn is_fatal(self) -> bool {
        matches!(self, Self::Fatal)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Retry => "retry",
            Self::RetryLater => "retry-later",
            Self::Degrade => "degrade",
            Self::Skip => "skip",
            Self::UserAction => "user-action",
            Self::Fatal => "fatal",
        }
    }
}

impl fmt::Display for Recovery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `Error` → `Kind` 的默认归类。
///
/// 这里只做「按错误变体」的粗归类；`Io` / `Format` 这类细分由各模块自己的
/// 子错误翻译上来（见 `Error` 的文档：变体保持少）。
pub const fn kind_of(error: Error) -> Kind {
    match error {
        Error::InvalidArgument => Kind::Internal,
        Error::Unsupported(_) => Kind::Internal,
        Error::OutOfMemory => Kind::Resource,
        Error::DeviceLost => Kind::Graphics,
        Error::Init(_) => Kind::Graphics,
        Error::NotImplemented => Kind::Internal,
    }
}

/// 跨 FFI 的稳定错误码（0 表示成功）。
///
/// 为什么单独给一张小表：Rust 枚举的 `as i32` 依赖变体顺序，加一个变体就会
/// 静默改变已有错误码，破坏已发布的 C 头文件。手写映射改起来显眼。
pub const fn error_code(error: Error) -> i32 {
    match error {
        Error::InvalidArgument => 1,
        Error::Unsupported(_) => 2,
        Error::OutOfMemory => 3,
        Error::DeviceLost => 4,
        Error::Init(_) => 5,
        Error::NotImplemented => 6,
    }
}

/// 错误码 → `Error`。未知码返回 `None`（调用方按 `Internal` 处理）。
pub const fn error_from_code(code: i32) -> Option<Error> {
    match code {
        1 => Some(Error::InvalidArgument),
        2 => Some(Error::Unsupported("platform")),
        3 => Some(Error::OutOfMemory),
        4 => Some(Error::DeviceLost),
        5 => Some(Error::Init("platform")),
        6 => Some(Error::NotImplemented),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_recovery_table() {
        assert_eq!(Kind::Io.default_recovery(), Recovery::Retry);
        assert_eq!(Kind::Format.default_recovery(), Recovery::Skip);
        assert_eq!(Kind::Resource.default_recovery(), Recovery::Degrade);
        assert_eq!(Kind::Graphics.default_recovery(), Recovery::Retry);
        assert_eq!(Kind::Network.default_recovery(), Recovery::RetryLater);
        assert_eq!(Kind::Permission.default_recovery(), Recovery::UserAction);
        assert_eq!(Kind::Internal.default_recovery(), Recovery::Fatal);
    }

    #[test]
    fn cancelled_is_silent_and_not_a_failure() {
        assert!(Kind::Cancelled.is_silent());
        assert!(!Kind::Cancelled.default_recovery().is_fatal());
        assert!(!Kind::Io.is_silent());
    }

    #[test]
    fn retry_and_fatal_flags() {
        assert!(Recovery::Retry.should_retry());
        assert!(Recovery::RetryLater.should_retry());
        assert!(!Recovery::UserAction.should_retry());
        assert!(Recovery::Fatal.is_fatal());
        assert!(!Recovery::Skip.is_fatal());
    }

    #[test]
    fn error_kind_mapping() {
        assert_eq!(kind_of(Error::OutOfMemory), Kind::Resource);
        assert_eq!(kind_of(Error::DeviceLost), Kind::Graphics);
        assert_eq!(kind_of(Error::InvalidArgument), Kind::Internal);
        assert_eq!(Error::OutOfMemory.kind(), Kind::Resource);
    }

    #[test]
    fn error_codes_are_stable_and_reversible() {
        let all = [
            Error::InvalidArgument,
            Error::Unsupported("x"),
            Error::OutOfMemory,
            Error::DeviceLost,
            Error::Init("y"),
            Error::NotImplemented,
        ];
        for e in all {
            let code = error_code(e);
            assert_ne!(code, 0);
            let back = error_from_code(code).expect("code must map back");
            assert_eq!(back.kind(), e.kind());
        }
        assert_eq!(error_from_code(0), None);
        assert_eq!(error_from_code(999), None);
        // 码值连续且不重复。
        assert_eq!(error_code(Error::InvalidArgument), 1);
        assert_eq!(error_code(Error::NotImplemented), 6);
    }

    #[test]
    fn kind_strings_are_log_friendly() {
        assert_eq!(Kind::Graphics.to_string(), "graphics");
        assert_eq!(Recovery::RetryLater.to_string(), "retry-later");
    }
}