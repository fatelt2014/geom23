// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §21 组合与层：`Layer` / `LayerOffset` / `ArcKind` / `Arc` / `Provenance`。
//! 参数和返回：读入把多文件多弧展平成 `Stage.nodes` 并保留 `Provenance`；导出永远单层单文件。
//! 一般用法：强度顺序 **LIVRPS**：Local > Inherits > Variant > Reference > Payload > Specialize。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§21（21.1–21.14）、§18 组合对照。

use crate::types::{AssetPath, LayerId, ScenePath, Token};

/// 时间映射：`out = offset + scale × in`（§21）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerOffset {
    pub offset: f64,
    pub scale: f64,
}

impl Default for LayerOffset {
    fn default() -> Self {
        Self {
            offset: 0.0,
            scale: 1.0,
        }
    }
}

impl LayerOffset {
    pub const fn new(offset: f64, scale: f64) -> Self {
        Self { offset, scale }
    }

    /// 把本层的时间码映射到外层：`out = offset + scale × in`。
    pub fn apply(&self, in_time: f64) -> f64 {
        self.offset + self.scale * in_time
    }

    /// 是否为单位映射。
    pub fn is_identity(&self) -> bool {
        self.offset == 0.0 && self.scale == 1.0
    }
}

/// 一个物理文件（`usda` / `usdc` / `usdz` 里的一个层）（§21）。
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// 文件路径。顶层层可绝对；子层相对顶层层所在目录。
    pub path: AssetPath,
    /// 子层，按声明顺序。**前面的更强**。
    pub sublayers: Vec<LayerId>,
    /// 该层的时间映射，来自 `subLayerOffsets`。
    pub offset: LayerOffset,
    /// 该层是否 authored 过 `def`（纯 `over` 层不产生新 prim）。
    pub has_defs: bool,
}

impl Layer {
    pub fn new(path: AssetPath) -> Self {
        Self {
            path,
            sublayers: Vec::new(),
            offset: LayerOffset::default(),
            has_defs: true,
        }
    }
}

/// 组合弧种类。强度顺序见 LIVRPS（§21.1）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArcKind {
    Local,
    Inherit,
    Variant,
    Reference,
    Payload,
    Specialize,
}

impl ArcKind {
    /// LIVRPS 强度值：数值越大越强（21.1）。
    pub const fn strength(self) -> u8 {
        match self {
            Self::Local => 6,
            Self::Inherit => 5,
            Self::Variant => 4,
            Self::Reference => 3,
            Self::Payload => 2,
            Self::Specialize => 1,
        }
    }

    /// 是否按 LIVRPS 比 `self` 更强。
    pub const fn stronger_than(self, other: Self) -> bool {
        self.strength() > other.strength()
    }
}

/// 一条弧。`asset == None` 表示同一文件内的内部弧（§21）。
#[derive(Clone, Debug, PartialEq)]
pub struct Arc {
    pub kind: ArcKind,
    /// 外部文件；`None` = 本文件内。
    pub asset: Option<AssetPath>,
    /// 目标 prim 路径。
    pub prim: ScenePath,
    /// 目标的时间偏移。
    pub offset: LayerOffset,
    /// 仅变体弧有：`(变体集名, 选中项)`。
    pub variant: Option<(Token, Token)>,
}

impl Arc {
    /// 内部弧 / 外部弧的通用构造。
    pub fn new(kind: ArcKind, asset: Option<AssetPath>, prim: ScenePath) -> Self {
        Self {
            kind,
            asset,
            prim,
            offset: LayerOffset::default(),
            variant: None,
        }
    }

    pub fn with_offset(mut self, offset: LayerOffset) -> Self {
        self.offset = offset;
        self
    }

    pub fn with_variant(mut self, set: Token, chosen: Token) -> Self {
        self.variant = Some((set, chosen));
        self
    }
}

/// 节点的来源。只读；默认不导出（可选写 `customData` 作调试）（§21）。
#[derive(Clone, Debug, PartialEq)]
pub struct Provenance {
    /// 首次定义该 prim 的层。
    pub layer: AssetPath,
    /// 该层里的原始路径（展平后可能已改名）。
    pub prim: ScenePath,
    /// 从根到本 prim 的弧链，按强弱顺序。
    pub arcs: Vec<Arc>,
    /// 被多少个更强层用 `over` 改写过。
    pub overrides: u32,
}

impl Provenance {
    pub fn new(layer: AssetPath, prim: ScenePath) -> Self {
        Self {
            layer,
            prim,
            arcs: Vec::new(),
            overrides: 0,
        }
    }

    /// 弧链中最强的一条（按 LIVRPS，同级取链上更靠前的）。
    pub fn strongest_arc(&self) -> Option<&Arc> {
        self.arcs.iter().max_by_key(|a| a.kind.strength())
    }
}
