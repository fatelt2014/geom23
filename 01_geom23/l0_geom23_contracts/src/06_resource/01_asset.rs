//! 资源引用契约（Provisional，`00_doc/00_契约.md` §6 数据与资源）。
//!
//! 要点：资源引用、异步加载状态、缓存键、变更通知。
//! 引用与定位由 `io` 解释，契约只保证「键稳定、状态可查、变更可拉」。

use crate::error::Result;

/// 资源定位方式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetLocator {
    /// 相对当前文档的路径。
    Relative(String),
    /// 绝对路径。
    Absolute(String),
    /// USD 资产路径（SdfPath 风格）。
    SdfPath(String),
    /// 打包内 id（g23x 包）。
    Packed(u64),
}

/// 资源状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetState {
    /// 尚未解析。
    Unknown,
    /// 异步加载中。
    Loading,
    /// 可用。
    Ready,
    /// 失败，附原因。
    Failed(&'static str),
}

/// 缓存键：定位方式 + 解析器版本决定，跨帧稳定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AssetKey(pub u64);

/// 一次状态变更。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssetChange {
    /// 键。
    pub key: AssetKey,
    /// 新状态。
    pub state: AssetState,
}

/// 资源库。
pub trait AssetStore {
    /// 解析定位，拿到稳定键；同一 `locator` 必然得到同一键。
    fn resolve(&mut self, locator: AssetLocator) -> Result<AssetKey>;

    /// 触发异步加载；重复调用幂等。
    fn begin_load(&mut self, key: AssetKey) -> Result<()>;

    /// 查询状态。
    fn state(&self, key: AssetKey) -> AssetState;

    /// 拉取自上次调用以来的变更（不阻塞）。
    fn take_changes(&mut self) -> Vec<AssetChange>;
}
