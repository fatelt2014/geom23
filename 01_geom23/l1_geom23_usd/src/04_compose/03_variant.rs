//! 变体集（`usd.md` §5 `compose`：变体的切换与查询）。
//!
//! 变体集是「同一个节点在不同选项下长什么样」：集名 + 候选名 + 当前选择。
//! 只有选择（`variantSelection`）是作者项，切换会改变组合结果；定义落在
//! [`crate::data::PrimData::variant_sets`]，选择落在 `variant_selections`。

use crate::data::VariantSetData;
use crate::error::{Result, UsdError};
use crate::path::SdfPath;
use crate::prim::Prim;

/// 一个变体集。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantSet {
    /// 所属节点路径。
    pub prim: SdfPath,
    /// 集名。
    pub name: String,
    /// 候选变体名。
    pub variants: Vec<String>,
    /// 当前选择；`None` 表示未选。
    pub selection: Option<String>,
}

impl Default for VariantSet {
    /// 落到伪根上的空集。
    fn default() -> Self {
        Self::new(SdfPath::root(), "")
    }
}

impl VariantSet {
    /// 空集（只给集名）。
    #[must_use]
    pub fn new(prim: SdfPath, name: impl Into<String>) -> Self {
        Self {
            prim,
            name: name.into(),
            variants: Vec::new(),
            selection: None,
        }
    }

    /// 是否已经选了某个变体。
    #[must_use]
    pub fn is_selected(&self) -> bool {
        self.selection.is_some()
    }
}

fn stage_of<'a>(prim: &'a Prim, what: &'static str) -> Result<std::cell::Ref<'a, crate::data::StageData>> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached(what))?;
    Ok(stage.borrow())
}

/// 节点上的全部变体集（按集名排序）。
pub fn variant_sets(prim: &Prim) -> Result<Vec<VariantSet>> {
    let stage = stage_of(prim, "compose::variant_sets（游离句柄）")?;
    let node = stage
        .prim(prim.path())
        .ok_or_else(|| UsdError::NotFound(prim.path().to_string()))?;
    Ok(node
        .variant_sets
        .iter()
        .map(|(name, definition)| VariantSet {
            prim: prim.path().clone(),
            name: name.clone(),
            variants: definition.variants.keys().cloned().collect(),
            selection: node.variant_selections.get(name).cloned(),
        })
        .collect())
}

fn with_node<T>(
    prim: &Prim,
    what: &'static str,
    op: impl FnOnce(&mut crate::data::PrimData) -> Result<T>,
) -> Result<T> {
    let stage = prim.shared_stage().ok_or(UsdError::Detached(what))?;
    let mut data = stage.borrow_mut();
    let node = data
        .prims
        .get_mut(prim.path())
        .ok_or_else(|| UsdError::NotFound(prim.path().to_string()))?;
    op(node)
}

/// 在集里新增一个候选变体（集不存在则新建）。
pub fn add_variant(prim: &Prim, set: &str, variant: &str) -> Result<()> {
    if set.is_empty() || variant.is_empty() {
        return Err(UsdError::InvalidValue("变体集名与候选名都不能为空"));
    }
    with_node(prim, "compose::add_variant（游离句柄）", |node| {
        node.variant_sets
            .entry(set.to_string())
            .or_insert_with(VariantSetData::default)
            .variants
            .entry(variant.to_string())
            .or_default();
        Ok(())
    })
}

/// 选一个变体（切换组合结果）；集或候选未定义报 [`UsdError::Compose`]。
pub fn select(prim: &Prim, set: &str, variant: &str) -> Result<()> {
    with_node(prim, "compose::select（游离句柄）", |node| {
        let definition = node
            .variant_sets
            .get(set)
            .ok_or(UsdError::Compose("variant set missing"))?;
        if !definition.variants.contains_key(variant) {
            return Err(UsdError::Compose("variant missing"));
        }
        node.variant_selections
            .insert(set.to_string(), variant.to_string());
        Ok(())
    })
}

/// 查询当前选择。
pub fn selection(prim: &Prim, set: &str) -> Result<Option<String>> {
    let stage = stage_of(prim, "compose::selection（游离句柄）")?;
    let node = stage
        .prim(prim.path())
        .ok_or_else(|| UsdError::NotFound(prim.path().to_string()))?;
    if !node.variant_sets.contains_key(set) {
        return Err(UsdError::Compose("variant set missing"));
    }
    Ok(node.variant_selections.get(set).cloned())
}

/// 清空选择（回到无变体状态）。
pub fn clear_selection(prim: &Prim, set: &str) -> Result<()> {
    with_node(prim, "compose::clear_selection（游离句柄）", |node| {
        if !node.variant_sets.contains_key(set) {
            return Err(UsdError::Compose("variant set missing"));
        }
        node.variant_selections.remove(set);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::StageData;
    use crate::path::parse;

    #[test]
    fn empty_set_is_unselected() {
        let set = VariantSet::new(parse("/World/Cube").unwrap(), "look");
        assert_eq!(set.name, "look");
        assert!(set.variants.is_empty());
        assert!(!set.is_selected());
    }

    #[test]
    fn variant_edits_roundtrip_on_a_bound_prim() {
        let mut data = StageData::new();
        data.define(&parse("/World/Cube").unwrap(), "Mesh");
        let stage = data.shared();
        let prim = Prim::bind(parse("/World/Cube").unwrap(), stage);
        add_variant(&prim, "look", "red").unwrap();
        add_variant(&prim, "look", "blue").unwrap();
        let sets = variant_sets(&prim).unwrap();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].variants, vec!["blue".to_string(), "red".to_string()]);
        assert_eq!(selection(&prim, "look").unwrap(), None);

        select(&prim, "look", "blue").unwrap();
        assert_eq!(selection(&prim, "look").unwrap(), Some("blue".to_string()));
        assert_eq!(variant_sets(&prim).unwrap()[0].selection, Some("blue".to_string()));
        assert!(matches!(
            select(&prim, "look", "green"),
            Err(UsdError::Compose(_))
        ));
        assert!(matches!(
            select(&prim, "missing", "blue"),
            Err(UsdError::Compose(_))
        ));
        clear_selection(&prim, "look").unwrap();
        assert_eq!(selection(&prim, "look").unwrap(), None);

        let detached = Prim::new(SdfPath::root());
        assert!(matches!(variant_sets(&detached), Err(UsdError::Detached(_))));
        assert!(matches!(
            add_variant(&detached, "look", "blue"),
            Err(UsdError::Detached(_))
        ));
    }
}