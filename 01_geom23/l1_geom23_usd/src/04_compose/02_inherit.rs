//! 内部继承（`usd.md` §5 `compose`：引用、内部继承、变体、层的编辑目标）。
//!
//! `inherits` 指 `class` 继承（`inherits = </_class_Base>`），
//! `specializes` 是较弱的继承，组合顺序不同（LIVRPS：Inherits 强于 Specializes）。

use crate::error::{Result, UsdError};
use crate::path::SdfPath;
use crate::prim::Prim;

/// 一条内部继承作者项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inheritance {
    /// 被继承的类节点路径。
    pub class_path: SdfPath,
}

impl Inheritance {
    /// 由类路径构造。
    #[must_use]
    pub fn new(class_path: SdfPath) -> Self {
        Self { class_path }
    }
}

fn read_list(prim: &Prim, which: &'static str) -> Result<Vec<SdfPath>> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("compose::inherit（游离句柄）"))?;
    let data = stage.borrow();
    let node = data
        .prim(prim.path())
        .ok_or_else(|| UsdError::NotFound(prim.path().to_string()))?;
    Ok(match which {
        "inherits" => node.inherits.clone(),
        _ => node.specializes.clone(),
    })
}

fn push_list(prim: &Prim, field: &'static str, class_path: &SdfPath) -> Result<()> {
    if class_path.is_root() {
        return Err(UsdError::InvalidPath(
            "/ 是根，不能作为继承类路径".to_string(),
        ));
    }
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("compose::add_inherit（游离句柄）"))?;
    let mut data = stage.borrow_mut();
    let node = data
        .prims
        .get_mut(prim.path())
        .ok_or_else(|| UsdError::NotFound(prim.path().to_string()))?;
    let list = match field {
        "inherits" => &mut node.inherits,
        _ => &mut node.specializes,
    };
    if !list.contains(class_path) {
        list.push(class_path.clone());
    }
    Ok(())
}

/// 现有 `inherits` 列表（作者顺序，组合时后者优先）。
pub fn inherits(prim: &Prim) -> Result<Vec<Inheritance>> {
    Ok(read_list(prim, "inherits")?
        .into_iter()
        .map(Inheritance::new)
        .collect())
}

/// 追加一条 `inherits`。
pub fn add_inherit(prim: &Prim, class_path: &SdfPath) -> Result<()> {
    push_list(prim, "inherits", class_path)
}

/// 现有 `specializes` 列表。
pub fn specializes(prim: &Prim) -> Result<Vec<SdfPath>> {
    read_list(prim, "specializes")
}

/// 追加一条 `specializes`。
pub fn add_specialize(prim: &Prim, class_path: &SdfPath) -> Result<()> {
    push_list(prim, "specializes", class_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::StageData;
    use crate::path::parse;

    #[test]
    fn inheritance_keeps_its_class_path() {
        let inheritance = Inheritance::new(parse("/_class_Base").unwrap());
        assert_eq!(inheritance.class_path, parse("/_class_Base").unwrap());
    }

    #[test]
    fn inherit_edits_roundtrip_on_a_bound_prim() {
        let mut data = StageData::new();
        data.define(&parse("/World/Cube").unwrap(), "Mesh");
        let stage = data.shared();
        let prim = Prim::bind(parse("/World/Cube").unwrap(), stage);
        let class = parse("/_class_Base").unwrap();
        add_inherit(&prim, &class).unwrap();
        add_inherit(&prim, &class).unwrap();
        assert_eq!(inherits(&prim).unwrap(), vec![Inheritance::new(class.clone())]);
        add_specialize(&prim, &class).unwrap();
        assert_eq!(specializes(&prim).unwrap(), vec![class]);

        let detached = Prim::new(SdfPath::root());
        assert!(matches!(inherits(&detached), Err(UsdError::Detached(_))));
        assert!(matches!(
            add_inherit(&detached, &parse("/_class_Base").unwrap()),
            Err(UsdError::Detached(_))
        ));
    }
}