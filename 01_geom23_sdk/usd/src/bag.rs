// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §20 保留清单（不认识也不许丢）：`TypeName` / `UnknownValue` /
//! `UnknownAttr` / `ApiSchema` / `Meta` / `Bag`。
//! 参数和返回：纯数据结构 + 少量上限检查；写回顺序 = 读入顺序（§20.2）。
//! 一般用法：没建模的属性、元数据、未知 schema 一律进 bag 原样写回（§20.1）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§20（20.1–20.12）、§17 J23。

use crate::diag::Diagnostics;
use crate::limits::Limits;
use crate::types::{Animated, AssetPath, Interpolation, Role, ScenePath, Token};
use geom23_core::math::F16;
use std::sync::Arc;

/// 单 prim 元数据属性上限（§20.8）。
pub const BAG_MAX_PROPS_PER_PRIM: usize = 4096;
/// 单数组元素上限（§20.8）。
pub const BAG_MAX_ARRAY_LEN: usize = 1_000_000;
/// 整包字节上限（§20.8）：32 MB。
pub const BAG_MAX_BYTES: usize = 32 * 1024 * 1024;

/// USD 值类型名的原样字符串（`float3[]`、`token`、`matrix4d` …）。
/// 不解析、不归一化、不改写——`float3` 与 `vector3f` 语义不同，改了就错（§20.3）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeName(pub Arc<str>);

impl TypeName {
    pub fn new(s: &str) -> Self {
        Self(Arc::from(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 任意 USD 值。必须装得下 USD 的全部基础与复合值；装不下就是丢数据（§20.4）。
#[derive(Clone, Debug, PartialEq)]
pub enum UnknownValue {
    Bool(bool),
    Int(i32),
    Int64(i64),
    Half(F16),
    Float(f32),
    Double(f64),
    /// 字符串。`Arc<str>` 以免大段 `documentation` 被复制。
    String(Arc<str>),
    Token(Token),
    /// 资源路径。绝对路径也保留（只记诊断），不许静默改写。
    Asset(AssetPath),
    Vec2f([f32; 2]),
    Vec3f([f32; 3]),
    Vec4f([f32; 4]),
    Vec2d([f64; 2]),
    Vec3d([f64; 3]),
    Vec4d([f64; 4]),
    Mat2d([f64; 4]),
    Mat3d([f64; 9]),
    Mat4d([f64; 16]),
    /// 四元数 `(w, x, y, z)`，与 USD `quatf/quatd` 同序。
    Quatf([f32; 4]),
    Quatd([f64; 4]),
    TimeCode(f64),
    Path(ScenePath),
    /// 数组。元素类型由 `TypeName` 的 `[]` 后缀决定，这里不重复存。
    Array(Vec<UnknownValue>),
    /// 字典（`customData` / `assetInfo` / 元数据）。键序保留。
    Dict(Vec<(Token, UnknownValue)>),
    /// 装不进上面任何一支时的原文片段（只写不读）。
    Opaque(Arc<str>),
}

impl UnknownValue {
    /// 是否为数组且长度超限（§20.8）。
    pub fn exceeds_array_limit(&self, limits: &Limits) -> bool {
        match self {
            Self::Array(v) => v.len() > BAG_MAX_ARRAY_LEN.min(limits.array_len),
            _ => false,
        }
    }
}

/// 一条没建模的属性（§20）。
#[derive(Clone, Debug, PartialEq)]
pub struct UnknownAttr {
    /// 属性名，命名空间原文保留：`primvars:foo`、`inputs:roughness`、`xformOp:translate`。
    pub name: Token,
    /// USD 类型名，含 `[]` 后缀。
    pub type_name: TypeName,
    /// 语义角色（能认出就填，供法线变换等使用；认不出填 `None`）。
    pub role: Option<Role>,
    /// 仅 primvar 有：插值域。非 primvar 一律 `None`。
    pub interpolation: Option<Interpolation>,
    /// 值或时间采样。`Const` 表示文件里没有 `timeSamples`。
    pub value: Animated<UnknownValue>,
    /// 属性自身的元数据（`customData`、`displayName`、`hidden`、`documentation` …）。
    pub metadata: Vec<(Token, UnknownValue)>,
}

impl UnknownAttr {
    pub fn new(name: &str, type_name: &str, value: Animated<UnknownValue>) -> Self {
        Self {
            name: Token::intern(name),
            type_name: TypeName::new(type_name),
            role: None,
            interpolation: None,
            value,
            metadata: Vec::new(),
        }
    }
}

/// 一个 applied API schema。`name` 含实例名：`CollectionAPI:lightLink`（§20）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApiSchema {
    pub name: Token,
    /// 是否由我们的代码 apply（`true` = 认识；`false` = 只保留、不理解）。
    pub known: bool,
}

impl ApiSchema {
    pub fn known(name: &str) -> Self {
        Self {
            name: Token::intern(name),
            known: true,
        }
    }

    pub fn unknown(name: &str) -> Self {
        Self {
            name: Token::intern(name),
            known: false,
        }
    }
}

/// prim 级元数据。四个高频项单独建字段，其余全进 `other`（§20）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    /// USD: `displayName`。
    pub display_name: Option<Arc<str>>,
    /// USD: `documentation`。
    pub documentation: Option<Arc<str>>,
    /// USD: `hidden`（UI 可见性，与 `visibility` **不是一回事**）。
    pub hidden: bool,
    /// USD: `assetInfo`（`name` / `version` / `identifier` 等）。
    pub asset_info: Vec<(Token, UnknownValue)>,
    /// 其余元数据，含 `customData`。键序保留。
    pub other: Vec<(Token, UnknownValue)>,
    /// 未建模的属性。
    pub attrs: Vec<UnknownAttr>,
}

/// 一个 prim 的保留清单：元数据 + 未建模属性 + applied schema（§20）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bag {
    pub meta: Meta,
    pub schemas: Vec<ApiSchema>,
}

impl Bag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.meta.attrs.is_empty()
            && self.meta.other.is_empty()
            && self.meta.asset_info.is_empty()
            && self.meta.display_name.is_none()
            && self.meta.documentation.is_none()
            && !self.meta.hidden
            && self.schemas.is_empty()
    }

    /// 追加未建模属性；超过单 prim/单数组上限时截断并记 `usd.warn.bag.clamped`（§20.8）。
    pub fn push_attr(&mut self, attr: UnknownAttr, path: &str, limits: &Limits, diags: &mut Diagnostics) {
        let cap = BAG_MAX_PROPS_PER_PRIM.min(limits.props_per_prim);
        if self.meta.attrs.len() >= cap {
            diags.recoverable(
                "usd.warn.bag.clamped",
                path,
                format!("attr `{}` dropped: bag property cap {cap} reached", attr.name),
            );
            return;
        }
        if attr.value.is_const() {
            if let Animated::Const(v) = &attr.value {
                if v.exceeds_array_limit(limits) {
                    diags.recoverable(
                        "usd.warn.bag.clamped",
                        path,
                        format!("attr `{}` array exceeds limit, truncated", attr.name),
                    );
                }
            }
        }
        self.meta.attrs.push(attr);
    }

    /// 追加其余元数据（含 `customData`），保留键序。
    pub fn push_other(&mut self, key: &str, value: UnknownValue) {
        self.meta.other.push((Token::intern(key), value));
    }

    /// 追加一个 applied schema；不认识的也原样保留（§20.12）。
    pub fn push_schema(&mut self, schema: ApiSchema) {
        self.schemas.push(schema);
    }

    /// bag 是否与建模字段撞名（§20.7：建模字段赢 + `usd.warn.bag.conflict`）。
    pub fn conflicts_with(&self, modeled_name: &str) -> bool {
        let tok = Token::intern(modeled_name);
        self.meta.attrs.iter().any(|a| a.name == tok)
    }
}
