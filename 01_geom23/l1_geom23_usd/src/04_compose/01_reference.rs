//! 引用与 payload（`usd.md` §5 `compose`：引用、内部继承、变体、层的编辑目标）。
//!
//! 引用是「外部文件里的某个节点」；payload 是延迟加载的引用。作者项落在
//! [`crate::data::PrimData`] 的 `references` / `payloads` 列表里，组合由
//! [`crate::layer::compose_layers`] 完成。

use crate::data::ReferenceArc;
use crate::error::{Result, UsdError};
use crate::path::SdfPath;
use crate::prim::Prim;

/// 一条引用 / payload 的作者项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// 外部文件定位串（`asset`）。
    pub asset: String,
    /// 目标节点在当前文件里的路径；`None` 表示默认节点。
    pub prim_path: Option<SdfPath>,
}

impl Reference {
    /// 引用整个文件（默认节点）。
    #[must_use]
    pub fn new(asset: impl Into<String>) -> Self {
        Self {
            asset: asset.into(),
            prim_path: None,
        }
    }

    /// 引用外部文件里的指定节点。
    #[must_use]
    pub fn with_prim_path(asset: impl Into<String>, prim_path: SdfPath) -> Self {
        Self {
            asset: asset.into(),
            prim_path: Some(prim_path),
        }
    }

    /// 组合后的目标写法（`asset</Path>`）；没有路径时用 `</>` 占位。
    #[must_use]
    pub fn target(&self) -> String {
        match &self.prim_path {
            Some(path) => format!("{}<{}>", self.asset, path),
            None => format!("{}</>", self.asset),
        }
    }

    fn to_arc(&self) -> ReferenceArc {
        ReferenceArc {
            asset: self.asset.clone(),
            prim_path: self.prim_path.clone(),
        }
    }

    fn from_arc(arc: &ReferenceArc) -> Self {
        Self {
            asset: arc.asset.clone(),
            prim_path: arc.prim_path.clone(),
        }
    }
}

fn with_prim_data<T>(prim: &Prim, op: impl FnOnce(&mut crate::data::PrimData) -> T) -> Result<T> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("compose::reference（游离句柄）"))?;
    let mut data = stage.borrow_mut();
    let node = data
        .prims
        .get_mut(prim.path())
        .ok_or_else(|| UsdError::NotFound(prim.path().to_string()))?;
    Ok(op(node))
}

/// 现有引用列表（作者顺序）。
pub fn references(prim: &Prim) -> Result<Vec<Reference>> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("compose::references（游离句柄）"))?;
    let data = stage.borrow();
    let node = data
        .prim(prim.path())
        .ok_or_else(|| UsdError::NotFound(prim.path().to_string()))?;
    Ok(node.references.iter().map(Reference::from_arc).collect())
}

/// 追加一条引用。
pub fn add_reference(prim: &Prim, reference: &Reference) -> Result<()> {
    if reference.asset.is_empty() {
        return Err(UsdError::InvalidValue("引用 asset 不能为空"));
    }
    with_prim_data(prim, |node| node.references.push(reference.to_arc()))
}

/// 清空引用。
pub fn clear_references(prim: &Prim) -> Result<()> {
    with_prim_data(prim, |node| node.references.clear())
}

/// 现有 payload 列表。
pub fn payloads(prim: &Prim) -> Result<Vec<Reference>> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("compose::payloads（游离句柄）"))?;
    let data = stage.borrow();
    let node = data
        .prim(prim.path())
        .ok_or_else(|| UsdError::NotFound(prim.path().to_string()))?;
    Ok(node.payloads.iter().map(Reference::from_arc).collect())
}

/// 追加一条 payload。
pub fn add_payload(prim: &Prim, payload: &Reference) -> Result<()> {
    if payload.asset.is_empty() {
        return Err(UsdError::InvalidValue("payload asset 不能为空"));
    }
    with_prim_data(prim, |node| node.payloads.push(payload.to_arc()))
}

/// 清空 payload。
pub fn clear_payloads(prim: &Prim) -> Result<()> {
    with_prim_data(prim, |node| node.payloads.clear())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::StageData;
    use crate::path::parse;

    #[test]
    fn reference_target_carries_prim_path() {
        assert_eq!(Reference::new("a.usda").target(), "a.usda</>");
        let with_path = Reference::with_prim_path("a.usda", parse("/World").unwrap());
        assert_eq!(with_path.target(), "a.usda</World>");
    }

    #[test]
    fn compose_edits_roundtrip_on_a_bound_prim() {
        let mut data = StageData::new();
        data.define(&parse("/World/Cube").unwrap(), "Mesh");
        let stage = data.shared();
        let prim = Prim::bind(parse("/World/Cube").unwrap(), stage);
        let reference = Reference::with_prim_path("a.usda", parse("/World").unwrap());
        add_reference(&prim, &reference).unwrap();
        add_reference(&prim, &Reference::new("b.usda")).unwrap();
        assert_eq!(references(&prim).unwrap(), vec![reference.clone(), Reference::new("b.usda")]);
        clear_references(&prim).unwrap();
        assert!(references(&prim).unwrap().is_empty());

        add_payload(&prim, &reference).unwrap();
        assert_eq!(payloads(&prim).unwrap(), vec![reference]);
        clear_payloads(&prim).unwrap();
        assert!(payloads(&prim).unwrap().is_empty());
    }

    #[test]
    fn detached_prim_reports_detached() {
        let prim = Prim::new(SdfPath::root());
        let reference = Reference::new("a.usda");
        assert!(matches!(references(&prim), Err(UsdError::Detached(_))));
        assert!(matches!(
            add_reference(&prim, &reference),
            Err(UsdError::Detached(_))
        ));
        assert!(matches!(clear_references(&prim), Err(UsdError::Detached(_))));
        assert!(matches!(payloads(&prim), Err(UsdError::Detached(_))));
        assert!(matches!(
            add_payload(&prim, &reference),
            Err(UsdError::Detached(_))
        ));
    }
}