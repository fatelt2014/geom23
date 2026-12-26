//! stage 的实际数据（`usd.md` §5 `stage` / §7 数据约定）：层里的节点树与元数据。
//!
//! [`Stage`](crate::stage::Stage)、[`Prim`](crate::prim::Prim)、
//! [`Attr`](crate::attr::Attr) 三个句柄共享同一份 [`StageData`]（`Rc<RefCell<…>>`），
//! 句柄只带路径，数据只在这里长；这样「读写都回到 stage」是真的回到同一份数据，
//! 不是各持一份副本。
//!
//! 层栈、引用、变体选择这些组合语义在 `04_compose`（期四），本文件只放**单层**内容：
//! 节点（`def` / `over` / `class`）、类型名、激活位、属性、关系、以及对未知元数据的原样保留。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::error::{Result, UsdError};
use crate::metadata::StageMetadata;
use crate::notifier::Notifier;
use crate::path::SdfPath;
use crate::value::Value;

/// 共享的 stage 数据句柄。
pub type StageRef = Rc<RefCell<StageData>>;

/// 节点的声明种类（对应 `.usda` 的 `def` / `over` / `class`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrimKind {
    /// `def`：定义一个新节点。
    #[default]
    Def,
    /// `over`：只覆盖已有节点的内容。
    Over,
    /// `class`：只在继承里有意义（期四）。
    Class,
}

impl PrimKind {
    /// `.usda` 里的关键字。
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Def => "def",
            Self::Over => "over",
            Self::Class => "class",
        }
    }

    /// 由关键字还原。
    pub fn from_keyword(text: &str) -> Option<Self> {
        match text {
            "def" => Some(Self::Def),
            "over" => Some(Self::Over),
            "class" => Some(Self::Class),
            _ => None,
        }
    }
}

/// 一个属性的数据。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttrData {
    /// 作者写下的 USD 类型名（`float3[]` / `token` …），写回时原样保留。
    pub type_name: String,
    /// 默认值；`None` 表示声明了但没赋值。
    pub value: Option<Value>,
    /// 是否 `custom` 属性。
    pub custom: bool,
    /// 是否 `uniform`（不随时间变化）。
    pub uniform: bool,
    /// 连接来源（shader 输入接线）：属性的输出端路径。
    pub connections: Vec<SdfPath>,
    /// 时间采样（时间单位秒，按时间升序），与默认值 `value` 并存。
    pub time_samples: Vec<(f64, Value)>,
    /// 时间采样的插值方式；`None` 表示按 USD 默认（线性）。
    pub interpolation: Option<crate::time_sample::TimeInterpolation>,
    /// 本 crate 不建模的元数据项，原样保留（每项一行文本），写出时照抄。
    pub extra_metadata: Vec<String>,
}

impl AttrData {
    /// 声明一个属性（只给类型，不给值）。
    #[must_use]
    pub fn declared(type_name: impl Into<String>) -> Self {
        Self {
            type_name: type_name.into(),
            ..Self::default()
        }
    }
}

/// 一条引用 / payload / 外部组合弧的作者项（`usd.md` §5 `compose`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceArc {
    /// 外部层定位串（`@asset@`）。
    pub asset: String,
    /// 目标节点路径；`None` 表示外部层的 `defaultPrim`（无则取首个可定义节点）。
    pub prim_path: Option<SdfPath>,
}

/// 一个变体候选里的覆盖内容。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VariantContent {
    /// 对所在节点自身的覆盖（类型名 / 属性 / 关系 / 激活位）。
    pub owner: PrimData,
    /// 对子树的覆盖：绝对路径 → 数据（路径必须以所属节点为前缀）。
    pub overrides: BTreeMap<SdfPath, PrimData>,
}

/// 一个变体集的定义：集名在 [`PrimData::variant_sets`] 的键上，这里只放候选。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VariantSetData {
    /// 候选名 → 覆盖内容。
    pub variants: BTreeMap<String, VariantContent>,
}

/// 层栈里的一条子层声明（`subLayers` 元素）。
#[derive(Clone, Debug, PartialEq)]
pub struct SubLayerRef {
    /// 子层资产定位串。
    pub asset: String,
    /// 时间偏移。
    pub offset: f64,
    /// 时间缩放。
    pub scale: f64,
}

impl SubLayerRef {
    /// 无时间映射的子层。
    #[must_use]
    pub fn new(asset: impl Into<String>) -> Self {
        Self {
            asset: asset.into(),
            offset: 0.0,
            scale: 1.0,
        }
    }

    /// 带 `offset` / `scale` 时间映射的子层。
    #[must_use]
    pub fn with_offset(mut self, offset: f64, scale: f64) -> Self {
        self.offset = offset;
        self.scale = scale;
        self
    }
}

/// 一个节点的数据。
#[derive(Clone, Debug, PartialEq)]
pub struct PrimData {
    /// 声明种类。
    pub kind: PrimKind,
    /// 类型名（`Xform` / `Mesh` / `Camera` …）；空串表示只 `def` 不带类型。
    pub type_name: String,
    /// 是否激活（USD 默认激活）。
    pub active: bool,
    /// 是否在某层显式写过 `active`（组合时只有显式意见才覆盖弱层）。
    pub has_active: bool,
    /// 属性：名字 → 数据。
    pub attrs: BTreeMap<String, AttrData>,
    /// 关系：名字 → 目标列表。
    pub relations: BTreeMap<String, Vec<SdfPath>>,
    /// `references` 弧（作者顺序，后者更强）。
    pub references: Vec<ReferenceArc>,
    /// `payload` 弧（作者顺序，后者更强）。
    pub payloads: Vec<ReferenceArc>,
    /// `inherits` 内部类继承（作者顺序，后者更强）。
    pub inherits: Vec<SdfPath>,
    /// `specializes` 内部继承（作者顺序，后者更强）。
    pub specializes: Vec<SdfPath>,
    /// 变体集定义：集名 → 候选表。
    pub variant_sets: BTreeMap<String, VariantSetData>,
    /// 变体选择：集名 → 当前候选名（`variants = { set = "name" }`）。
    pub variant_selections: BTreeMap<String, String>,
    /// 不建模的节点元数据，原样保留（如 `kind = "component"`）。
    pub extra_metadata: Vec<String>,
}

impl Default for PrimData {
    fn default() -> Self {
        Self {
            kind: PrimKind::Def,
            type_name: String::new(),
            active: true,
            has_active: false,
            attrs: BTreeMap::new(),
            relations: BTreeMap::new(),
            references: Vec::new(),
            payloads: Vec::new(),
            inherits: Vec::new(),
            specializes: Vec::new(),
            variant_sets: BTreeMap::new(),
            variant_selections: BTreeMap::new(),
            extra_metadata: Vec::new(),
        }
    }
}

impl PrimData {
    /// 造一个 `def TYPE "name"` 形态的节点数据。
    #[must_use]
    pub fn new(kind: PrimKind, type_name: impl Into<String>) -> Self {
        Self {
            kind,
            type_name: type_name.into(),
            ..Self::default()
        }
    }
}

/// 一个 stage 的全部内容。
///
/// 手写 `Debug`：里面的 [`Notifier`] 装着回调闭包，没有 `Debug`。
#[derive(Default)]
pub struct StageData {
    /// 本层定位串（匿名层可留空）。
    pub identifier: String,
    /// 根层的直接子层声明（`subLayers`，前面的更强）。
    pub sub_layers: Vec<SubLayerRef>,
    /// 组合时展开的层栈标识（强→弱，根层在首位；打开后由组合层填入）。
    pub layer_stack: Vec<String>,
    /// 当前编辑目标层标识；`None` 表示根层。
    pub edit_target: Option<String>,
    /// stage 元数据（上轴、单位、帧率）。
    pub metadata: StageMetadata,
    /// 节点表：绝对路径 → 数据（`BTreeMap` 保证遍历顺序稳定，写文件时可复现）。
    pub prims: BTreeMap<SdfPath, PrimData>,
    /// 默认时间范围（秒）。
    pub time_range: Option<(f64, f64)>,
    /// `startTimeCode`（原始 timecode，不做换算）。
    pub start_time_code: Option<f64>,
    /// `endTimeCode`。
    pub end_time_code: Option<f64>,
    /// `defaultPrim`（根层默认节点名）。
    pub default_prim: Option<String>,
    /// 不建模的 stage 元数据，原样保留。
    pub extra_metadata: Vec<String>,
    /// 变更通知中心（句柄也往这里发，所以放在共享数据里）。
    pub notifier: Notifier,
}

impl core::fmt::Debug for StageData {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("StageData")
            .field("identifier", &self.identifier)
            .field("sub_layers", &self.sub_layers)
            .field("layer_stack", &self.layer_stack)
            .field("edit_target", &self.edit_target)
            .field("metadata", &self.metadata)
            .field("prims", &self.prims)
            .field("time_range", &self.time_range)
            .field("start_time_code", &self.start_time_code)
            .field("end_time_code", &self.end_time_code)
            .field("default_prim", &self.default_prim)
            .field("extra_metadata", &self.extra_metadata)
            .field("pending_changes", &self.notifier.pending_len())
            .finish()
    }
}

impl StageData {
    /// 空数据。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 包成共享句柄。
    #[must_use]
    pub fn shared(self) -> StageRef {
        Rc::new(RefCell::new(self))
    }

    /// 节点是否存在。
    #[must_use]
    pub fn contains(&self, path: &SdfPath) -> bool {
        self.prims.contains_key(path)
    }

    /// 取节点数据。
    #[must_use]
    pub fn prim(&self, path: &SdfPath) -> Option<&PrimData> {
        self.prims.get(path)
    }

    /// 取节点数据（可变）；不存在报 [`UsdError::NotFound`]。
    pub fn prim_mut(&mut self, path: &SdfPath) -> Result<&mut PrimData> {
        self.prims
            .get_mut(path)
            .ok_or_else(|| UsdError::NotFound(path.to_string()))
    }

    /// 直接子节点（按名字排序；只看一层）。
    #[must_use]
    pub fn children(&self, path: &SdfPath) -> Vec<SdfPath> {
        self.prims
            .keys()
            .filter(|candidate| candidate.parent().as_ref() == Some(path))
            .cloned()
            .collect()
    }

    /// 子树里的全部节点（含自身，先序）。
    #[must_use]
    pub fn subtree(&self, path: &SdfPath) -> Vec<SdfPath> {
        self.prims
            .keys()
            .filter(|candidate| *candidate == path || path.is_ancestor_of(candidate))
            .cloned()
            .collect()
    }

    /// 定义节点：缺的祖先按 `def`（无类型）补齐；已存在只更新类型名。
    ///
    /// 返回 `true` 表示这次真的新建了，方便调用方决定要不要发通知。
    pub fn define(&mut self, path: &SdfPath, type_name: &str) -> bool {
        if path.is_root() {
            return false;
        }
        // 祖先补齐：USD 规定祖先必须存在，这里按「无类型 def」补，语义最保守
        let mut ancestor = path.parent();
        let mut missing: Vec<SdfPath> = Vec::new();
        while let Some(current) = ancestor {
            if current.is_root() || self.prims.contains_key(&current) {
                break;
            }
            missing.push(current.clone());
            ancestor = current.parent();
        }
        for path in missing.into_iter().rev() {
            self.prims.insert(path, PrimData::default());
        }
        match self.prims.get_mut(path) {
            Some(existing) => {
                if !type_name.is_empty() {
                    existing.type_name = type_name.to_string();
                }
                false
            }
            None => {
                self.prims
                    .insert(path.clone(), PrimData::new(PrimKind::Def, type_name));
                true
            }
        }
    }

    /// 删除节点及其整棵子树，返回删除的节点数。
    pub fn remove(&mut self, path: &SdfPath) -> usize {
        let victims = self.subtree(path);
        for victim in &victims {
            self.prims.remove(victim);
        }
        victims.len()
    }

    /// 取属性数据。
    #[must_use]
    pub fn attr(&self, prim: &SdfPath, name: &str) -> Option<&AttrData> {
        self.prims.get(prim)?.attrs.get(name)
    }

    /// 取属性数据（可变）；节点或属性不存在都报 [`UsdError::NotFound`]。
    pub fn attr_mut(&mut self, prim: &SdfPath, name: &str) -> Result<&mut AttrData> {
        self.prims
            .get_mut(prim)
            .ok_or_else(|| UsdError::NotFound(prim.to_string()))?
            .attrs
            .get_mut(name)
            .ok_or_else(|| UsdError::NotFound(format!("{prim}.{name}")))
    }

    /// 写属性值：不存在就按值的类型名建出来；`type_name` 不一致报
    /// [`UsdError::TypeMismatch`]（不做隐式换类型）。
    pub fn set_attr(&mut self, prim: &SdfPath, name: &str, value: &Value) -> Result<()> {
        let declared = value.type_name();
        let node = self
            .prims
            .get_mut(prim)
            .ok_or_else(|| UsdError::NotFound(prim.to_string()))?;
        match node.attrs.get_mut(name) {
            Some(existing) => {
                if !existing.type_name.is_empty() && existing.type_name != declared {
                    return Err(UsdError::TypeMismatch {
                        expected: existing.type_name.clone(),
                        got: declared.to_string(),
                    });
                }
                existing.type_name = declared.to_string();
                existing.value = Some(value.clone());
                Ok(())
            }
            None => {
                node.attrs.insert(
                    name.to_string(),
                    AttrData {
                        type_name: declared.to_string(),
                        value: Some(value.clone()),
                        ..AttrData::default()
                    },
                );
                Ok(())
            }
        }
    }

    /// 取关系目标。
    #[must_use]
    pub fn relation(&self, prim: &SdfPath, name: &str) -> Option<&Vec<SdfPath>> {
        self.prims.get(prim)?.relations.get(name)
    }

    /// 关系目标（可变）；不存在就建一个空列表。
    pub fn relation_mut(&mut self, prim: &SdfPath, name: &str) -> Result<&mut Vec<SdfPath>> {
        let node = self
            .prims
            .get_mut(prim)
            .ok_or_else(|| UsdError::NotFound(prim.to_string()))?;
        Ok(node.relations.entry(name.to_string()).or_default())
    }

    /// 记录的节点总数。
    #[must_use]
    pub fn prim_count(&self) -> usize {
        self.prims.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::parse;

    fn path(text: &str) -> SdfPath {
        parse(text).unwrap()
    }

    #[test]
    fn define_fills_missing_ancestors_once() {
        let mut data = StageData::new();
        assert!(data.define(&path("/World/Geom/Cube"), "Mesh"));
        assert!(data.contains(&path("/World")));
        assert!(data.contains(&path("/World/Geom")));
        assert_eq!(data.prim(&path("/World")).unwrap().type_name, "");
        assert_eq!(
            data.prim(&path("/World/Geom/Cube")).unwrap().type_name,
            "Mesh"
        );

        // 再来一次只更新类型，不新建
        assert!(!data.define(&path("/World/Geom/Cube"), "Xform"));
        assert_eq!(
            data.prim(&path("/World/Geom/Cube")).unwrap().type_name,
            "Xform"
        );
        assert_eq!(data.prim_count(), 3);
        // 根不能定义
        assert!(!data.define(&SdfPath::root(), "Xform"));
        assert_eq!(data.prim_count(), 3);
    }

    #[test]
    fn children_and_subtree_stay_one_level_and_depth_first() {
        let mut data = StageData::new();
        for text in ["/World/A", "/World/B", "/World/A/C", "/World/B/D"] {
            data.define(&path(text), "Xform");
        }
        let world = path("/World");
        let children: Vec<String> = data
            .children(&world)
            .iter()
            .map(|p| p.name().unwrap_or_default().to_string())
            .collect();
        assert_eq!(children, ["A", "B"]);
        let subtree: Vec<String> = data
            .subtree(&path("/World/A"))
            .iter()
            .map(|p| p.to_string())
            .collect();
        assert_eq!(subtree, ["/World/A", "/World/A/C"]);
    }

    #[test]
    fn remove_takes_the_whole_subtree() {
        let mut data = StageData::new();
        data.define(&path("/World/A/C/D"), "Xform");
        assert_eq!(data.remove(&path("/World/A")), 3);
        assert!(data.contains(&path("/World")));
        assert_eq!(data.prim_count(), 1);
        assert_eq!(data.remove(&path("/World/A")), 0);
    }

    #[test]
    fn attrs_keep_their_declared_type_and_reject_others() {
        let mut data = StageData::new();
        data.define(&path("/World/Cube"), "Mesh");
        let cube = path("/World/Cube");
        data.set_attr(&cube, "size", &Value::Double(2.0)).unwrap();
        assert_eq!(data.attr(&cube, "size").unwrap().type_name, "double");
        let mismatch = data.set_attr(&cube, "size", &Value::Token("big".into()));
        assert!(matches!(mismatch, Err(UsdError::TypeMismatch { .. })));
        assert!(matches!(
            data.set_attr(&path("/World/Nope"), "size", &Value::Double(1.0)),
            Err(UsdError::NotFound(_))
        ));
        assert!(matches!(
            data.attr_mut(&cube, "missing"),
            Err(UsdError::NotFound(_))
        ));
    }

    #[test]
    fn relations_are_ordered_and_created_on_demand() {
        let mut data = StageData::new();
        data.define(&path("/World/Cube"), "Mesh");
        let cube = path("/World/Cube");
        data.relation_mut(&cube, "material:binding")
            .unwrap()
            .push(path("/World/Looks/Mat"));
        assert_eq!(
            data.relation(&cube, "material:binding").unwrap(),
            &vec![path("/World/Looks/Mat")]
        );
        assert!(data.relation(&cube, "proxyPrim").is_none());
    }
}
