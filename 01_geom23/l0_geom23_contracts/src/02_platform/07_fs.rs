//! 文件系统契约（Stable）。
//!
//! 全家族**唯一**的文件字节入口：插件、格式读写、资源加载都只能拿到 [`FileSystem`]，
//! 自己开 `std::fs` 即违规（`00_doc/需求与目标/02_安全性保障.md` 的 CI 禁令）。
//!
//! 实现方必须保证：所有路径都落在 [`FileSystem::root`] 之内，越界一律返回
//! [`crate::error::ContractError::Io`]，且不暴露平台原生句柄。

use crate::error::Result;

/// 一次目录枚举结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FsEntry {
    /// 相对 root 的路径，`/` 分隔。
    pub path: String,
    /// 是否目录。
    pub is_dir: bool,
    /// 字节数；目录为 0。
    pub size: u64,
}

/// 一次文件变更。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsChange {
    /// 新建。
    Created(String),
    /// 内容或元信息改变。
    Modified(String),
    /// 删除。
    Removed(String),
    /// 重命名（旧路径，新路径）。
    Renamed(String, String),
}

/// 监视句柄，由实现方分配。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WatchId(pub u64);

/// 受控文件访问。
pub trait FileSystem {
    /// 沙箱根，绝对路径；空串表示不限（仅桌面端允许）。
    fn root(&self) -> &str;

    /// 读全部字节。
    fn read(&self, path: &str) -> Result<Vec<u8>>;

    /// 写全部字节，父目录不存在时创建。
    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<()>;

    /// 是否存在。
    fn exists(&self, path: &str) -> bool;

    /// 规范化路径（消 `.` / `..` / 符号链接），并校验仍在 root 内。
    fn canonicalize(&self, path: &str) -> Result<String>;

    /// 枚举目录，不递归；非目录返回 `Io`。
    fn list(&self, dir: &str) -> Result<Vec<FsEntry>>;

    /// 监视文件或目录。
    fn watch(&mut self, path: &str) -> Result<WatchId>;

    /// 取消监视。
    fn unwatch(&mut self, watch: WatchId);

    /// 拉取自上次调用以来的变更（不阻塞）；未登记或已取消返回空。
    fn take_changes(&mut self, watch: WatchId) -> Vec<FsChange>;
}
