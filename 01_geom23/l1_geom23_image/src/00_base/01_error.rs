//! 图像层内部错误（`图像.md` §2：出 crate 前统一转契约错误）。
//!
//! 内部错误只为定位服务；跨 crate 交换一律走
//! `geom23_contracts::error::ContractError`（[`From`] 已实现，`Unsupported` 原样透传）。

use core::fmt;

use geom23_contracts::error::ContractError;

/// `geom23_image` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageError {
    /// 该模式 / 方法本期未接通；口径必须写清楚，**禁止静默降级**（`图像.md` §11）。
    Unsupported(&'static str),
    /// 尺寸或通道数对不上。
    ShapeMismatch {
        /// 出错上下文（函数名或步骤名）。
        context: &'static str,
        /// 期望的样本数。
        expected: usize,
        /// 实际的样本数。
        got: usize,
    },
    /// 像素坐标越界。
    OutOfBounds {
        /// X 像素坐标。
        x: u32,
        /// Y 像素坐标。
        y: u32,
    },
    /// 像素数据长度不足。
    BufferTooSmall {
        /// 期望的 `f32` 样本数。
        expected: usize,
        /// 实际的 `f32` 样本数。
        got: usize,
    },
    /// 需要 ICC 特性文件，但调用方没给。
    MissingProfile,
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::ShapeMismatch {
                context,
                expected,
                got,
            } => write!(
                f,
                "shape mismatch in {context}: expected {expected} samples, got {got}"
            ),
            Self::OutOfBounds { x, y } => write!(f, "pixel ({x}, {y}) is out of bounds"),
            Self::BufferTooSmall { expected, got } => write!(
                f,
                "buffer too small: expected {expected} samples, got {got}"
            ),
            Self::MissingProfile => write!(f, "icc profile is required"),
        }
    }
}

impl std::error::Error for ImageError {}

/// 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 跨 crate 边界经 `From<ImageError> for ContractError` 折叠）。
pub type ImageResult<T> = core::result::Result<T, ImageError>;

/// crate 内简写；类型本体即公开的 [`ImageResult`]，公开函数签名不触发私有接口告警。
pub(crate) use ImageResult as Result;

impl From<ImageError> for ContractError {
    /// `Unsupported` 原样透传（口径不能被抹成一句后端错误），其余折成 `Backend`。
    fn from(err: ImageError) -> Self {
        match err {
            ImageError::Unsupported(what) => Self::Unsupported(what),
            ImageError::MissingProfile => Self::Unsupported("icc profile is required"),
            other => Self::Backend(other.to_string()),
        }
    }
}
