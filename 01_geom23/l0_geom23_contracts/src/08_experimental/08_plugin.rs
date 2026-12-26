//! 插件契约（Experimental，`00_doc/00_契约.md` §7）。
//!
//! 要点：注册工具 / 图层内容 / 格式 / 笔刷；只暴露 contracts 类型。
//! 注册重复视为错误，由注册表返回，插件的接入问题不允许静默吞掉。

use crate::error::Result;
use crate::format::FormatId;

/// 可被插件扩展的点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extension {
    /// 工具。
    Tool,
    /// 图层内容。
    LayerContent,
    /// 文件格式。
    Format,
    /// 笔刷。
    Brush,
}

/// 插件清单。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginManifest {
    /// 名字。
    pub name: &'static str,
    /// 版本（语义化版本串）。
    pub version: &'static str,
    /// 声明的扩展点，与实际注册项不一致即视为失败。
    pub extensions: Vec<Extension>,
}

/// 插件。
pub trait Plugin {
    /// 清单。
    fn manifest(&self) -> PluginManifest;

    /// 接入：只允许通过注册表暴露能力，不得拿到底层内核句柄。
    fn init(&mut self, registry: &mut dyn PluginRegistry) -> Result<()>;
}

/// 插件注册表。
pub trait PluginRegistry {
    /// 注册工具，`id` 与 `Tool::id` 一致。
    fn register_tool(&mut self, id: &'static str) -> Result<()>;

    /// 注册图层内容，`tag` 与 `LayerContent::tag` 一致。
    fn register_layer(&mut self, tag: &'static str) -> Result<()>;

    /// 注册文件格式。
    fn register_format(&mut self, extension: &'static str, format: FormatId) -> Result<()>;

    /// 注册笔刷。
    fn register_brush(&mut self, id: &'static str) -> Result<()>;
}
