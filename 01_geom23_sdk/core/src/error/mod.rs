// USD 符合性待核：未过契约 §21 三闸
//! 是什么：统一错误类型 Error 与 crate 级 Result 别名。
//! 参数和返回：enum Error；type Result<T> = core::result::Result<T, Error>。
//! 一般用法：函数签名统一写 -> Result<T>，各层不再自定义错误类型。
//! 用在案例：暂无

pub mod context;
pub mod kind;

pub use context::{OpContext, ShortText};
pub use kind::{Kind, Recovery, error_code, error_from_code, kind_of};

/// 统一错误枚举。
///
/// 注意变体里没有 `Io`、没有 `Parse`：这两类不属于「底层能力缺失」，
/// 而是在具体模块里被归到各自的细分错误后翻译上来。
/// 保持变体少，是为了让「这个错误该谁处理」一眼能看出。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// 参数越界、非有限浮点、尺寸为 0。属编程错误，不该出现在用户可见路径。
    InvalidArgument,
    /// 当前平台不具备该能力（如鸿蒙没有某个 Windows 专属 API）。
    Unsupported(&'static str),
    /// 显存 / 句柄 / 内存不足。
    OutOfMemory,
    /// 掉卡、上下文丢失。可恢复：重建设备并重传资源。
    DeviceLost,
    /// 初始化失败，带静态原因。
    Init(&'static str),
    /// 尚未实现。
    NotImplemented,
}

/// 项目统一 Result。
pub type Result<T> = core::result::Result<T, Error>;

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidArgument => f.write_str("参数不合法"),
            Self::Unsupported(what) => write!(f, "当前平台不支持：{what}"),
            Self::OutOfMemory => f.write_str("内存或显存不足"),
            Self::DeviceLost => f.write_str("图形设备已丢失，需要重建"),
            Self::Init(what) => write!(f, "初始化失败：{what}"),
            Self::NotImplemented => f.write_str("尚未实现"),
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    /// 这个错误属于哪一类（「这意味着什么」）。见 [`kind`] 模块。
    pub const fn kind(&self) -> Kind {
        kind_of(*self)
    }

    /// 默认恢复动作。调用方可以按场景覆盖（例如主文档损坏改成 `Fatal`）。
    pub const fn recovery(&self) -> Recovery {
        self.kind().default_recovery()
    }

    /// 跨 FFI 的稳定错误码（0 表示成功，所以错误码从 1 开始）。
    pub const fn code(&self) -> i32 {
        error_code(*self)
    }
}