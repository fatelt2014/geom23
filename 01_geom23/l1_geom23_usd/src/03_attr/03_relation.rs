//! 关系（`usd.md` §5 `attr` 的邻居：节点之间的关系，如 `material:binding`）。
//!
//! 句柄只持有「节点路径 + 关系名 + 共享 stage 数据」；目标列表按作者顺序保存。

use crate::data::StageRef;
use crate::error::{Result, UsdError};
use crate::path::SdfPath;

/// 一个关系的句柄。
///
/// 相等与哈希只看「节点路径 + 关系名」。
#[derive(Clone, Debug)]
pub struct Relationship {
    prim: SdfPath,
    name: String,
    stage: Option<StageRef>,
}

impl PartialEq for Relationship {
    fn eq(&self, other: &Self) -> bool {
        self.prim == other.prim && self.name == other.name
    }
}

impl Eq for Relationship {}

impl core::hash::Hash for Relationship {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.prim.hash(state);
        self.name.hash(state);
    }
}

impl Relationship {
    /// 造一个**游离**句柄（不绑 stage）。
    #[must_use]
    pub fn new(prim: SdfPath, name: impl Into<String>) -> Self {
        Self {
            prim,
            name: name.into(),
            stage: None,
        }
    }

    /// 由节点路径、关系名与共享数据造句柄。
    #[must_use]
    pub(crate) fn bind(prim: SdfPath, name: impl Into<String>, stage: Option<StageRef>) -> Self {
        Self {
            prim,
            name: name.into(),
            stage,
        }
    }

    /// 所属节点路径。
    #[must_use]
    pub fn prim(&self) -> &SdfPath {
        &self.prim
    }

    /// 关系名。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 是否绑在某个 stage 上。
    #[must_use]
    pub fn is_bound(&self) -> bool {
        self.stage.is_some()
    }

    /// 目标节点列表（顺序保持作者顺序）。
    pub fn targets(&self) -> Result<Vec<SdfPath>> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("relation::targets"))?;
        let data = stage.borrow();
        Ok(data
            .relation(&self.prim, &self.name)
            .cloned()
            .unwrap_or_default())
    }

    /// 写入目标列表（替换）。
    pub fn set_targets(&self, targets: &[SdfPath]) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("relation::set_targets"))?;
        let mut data = stage.borrow_mut();
        let slot = data.relation_mut(&self.prim, &self.name)?;
        slot.clear();
        slot.extend_from_slice(targets);
        Ok(())
    }

    /// 追加一个目标。
    pub fn add_target(&self, target: &SdfPath) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("relation::add_target"))?;
        stage
            .borrow_mut()
            .relation_mut(&self.prim, &self.name)?
            .push(target.clone());
        Ok(())
    }

    /// 清空目标。
    pub fn clear(&self) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("relation::clear"))?;
        stage
            .borrow_mut()
            .relation_mut(&self.prim, &self.name)?
            .clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::StageData;
    use crate::path::parse;

    fn bound(name: &str) -> Relationship {
        let data = StageData::new().shared();
        let prim = parse("/World/Cube").unwrap();
        data.borrow_mut().define(&prim, "Mesh");
        Relationship::bind(prim, name, Some(data))
    }

    #[test]
    fn handle_carries_prim_and_name() {
        let relation = Relationship::new(parse("/World/Cube").unwrap(), "material:binding");
        assert_eq!(relation.name(), "material:binding");
        assert_eq!(relation.prim(), &parse("/World/Cube").unwrap());
        assert!(!relation.is_bound());
    }

    #[test]
    fn detached_handles_report_clearly() {
        let relation = Relationship::new(SdfPath::root(), "proxyPrim");
        assert!(matches!(relation.targets(), Err(UsdError::Detached(_))));
        assert!(matches!(
            relation.set_targets(&[SdfPath::root()]),
            Err(UsdError::Detached(_))
        ));
        assert!(matches!(
            relation.add_target(&SdfPath::root()),
            Err(UsdError::Detached(_))
        ));
        assert!(matches!(relation.clear(), Err(UsdError::Detached(_))));
    }

    #[test]
    fn targets_keep_author_order_and_can_be_replaced() {
        let relation = bound("material:binding");
        assert!(relation.targets().unwrap().is_empty());
        let mat = parse("/World/Looks/Mat").unwrap();
        let proxy = parse("/World/Looks/Proxy").unwrap();
        relation.add_target(&mat).unwrap();
        relation.add_target(&proxy).unwrap();
        assert_eq!(
            relation.targets().unwrap(),
            vec![mat.clone(), proxy.clone()]
        );
        relation.set_targets(std::slice::from_ref(&proxy)).unwrap();
        assert_eq!(relation.targets().unwrap(), vec![proxy]);
        relation.clear().unwrap();
        assert!(relation.targets().unwrap().is_empty());
    }
}
