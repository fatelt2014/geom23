//! 格式契约（Provisional）。
//!
//! `l5_geom23_io` 的注册表边界：格式的扩展名 / MIME / 魔数、导入导出方向、
//! 以及导入导出参数（空间约定、合并方式）。
//!
//! 家族格式标识 [`FormatId`] 全家族只有这一处：剪贴板、拖放、插件扩展都复用它，
//! 不再各自定义字符串常量。

use crate::error::Result;
use crate::space::SpaceConvention;

/// 格式标识。
///
/// 家族内部格式用 `geom23/` 前缀；系统格式沿用 MIME；USD 家族沿用官方扩展名的
/// `usd/` 前缀。字符串是稳定键，禁止改名（改名即破坏剪贴板与插件兼容）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FormatId(pub &'static str);

impl FormatId {
    /// 家族图层。
    pub const LAYERS: Self = Self("geom23/layers");
    /// 家族选择集。
    pub const SELECTION: Self = Self("geom23/selection");
    /// 家族打包格式（`g23x`）。
    pub const G23X: Self = Self("geom23/g23x");

    /// 纯文本。
    pub const TEXT: Self = Self("text/plain");
    /// PNG 位图。
    pub const PNG: Self = Self("image/png");
    /// SVG 矢量图（导出）。
    pub const SVG: Self = Self("image/svg+xml");
    /// JPEG 位图。
    pub const JPG: Self = Self("image/jpeg");

    /// USD 文本（`.usda`）。
    pub const USDA: Self = Self("usd/usda");
    /// USD 二进制（`.usdc`）。
    pub const USDC: Self = Self("usd/usdc");
    /// USD 打包（`.usdz`）。
    pub const USDZ: Self = Self("usd/usdz");
    /// OBJ。
    pub const OBJ: Self = Self("model/obj");
    /// FBX。
    pub const FBX: Self = Self("model/fbx");
    /// glTF 2.0 JSON。
    pub const GLTF: Self = Self("model/gltf+json");
    /// glTF 2.0 二进制。
    pub const GLB: Self = Self("model/gltf-binary");
    /// Photoshop 文档。
    pub const PSD: Self = Self("image/vnd.adobe.photoshop");
    /// Figma 文档（导出用）。
    pub const FIGMA: Self = Self("application/vnd.figma");
}

/// 格式的可用方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatDirection {
    /// 只能读。
    Import,
    /// 只能写。
    Export,
    /// 读写双向。
    Both,
}

/// 一种格式的描述，注册进 [`FormatRegistry`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatDescriptor {
    /// 标识。
    pub id: FormatId,
    /// 扩展名，不含点，全小写，第一个为规范扩展名。
    pub extensions: &'static [&'static str],
    /// MIME。
    pub mime: &'static str,
    /// 文件头字节，用于无扩展名时探测；空表示不靠魔数。
    pub magic: &'static [u8],
    /// 方向。
    pub direction: FormatDirection,
}

/// 导入时的合并方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeMode {
    /// 替换当前文档内容。
    Replace,
    /// 追加为新的根节点。
    Append,
    /// 单位/上轴/手性转换后并入（§2.7）。
    Convert,
}

/// 导入参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImportOptions {
    /// 来源 stage 的空间约定，交给 `space::to_family` 归一。
    pub space: SpaceConvention,
    /// 合并方式。
    pub merge: MergeMode,
    /// 是否保留来源命名；为假时由 io 生成稳定名。
    pub preserve_names: bool,
}

/// 导出参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportOptions {
    /// 目标空间约定，交给 `space::from_family` 反向归一。
    pub space: SpaceConvention,
    /// 是否压缩（`usdz` / `g23x` 生效）。
    pub compression: bool,
    /// USD 目标版本标签，如 `"24.11"`；非 USD 格式忽略。
    pub usd_version: &'static str,
}

/// 格式注册表。
pub trait FormatRegistry {
    /// 登记一种格式；`id` 重复或扩展名与已登记格式冲突返回
    /// [`crate::error::ContractError::Unsupported`]。
    fn register(&mut self, descriptor: FormatDescriptor) -> Result<()>;

    /// 按标识取描述。
    fn descriptor(&self, id: FormatId) -> Option<&FormatDescriptor>;

    /// 探测格式：先按 `magic` 比对文件头，再按 `extension` 兜底；都不中返回 `None`。
    fn probe(&self, bytes: &[u8], extension: Option<&str>) -> Option<FormatId>;

    /// 已登记的全部格式，按登记顺序。
    fn ids(&self) -> Vec<FormatId>;
}
