//! prim（`usd.md` §5 `prim`）：节点句柄、类型、子节点、属性与关系的入口。
//!
//! 句柄只持有「路径 + 共享 stage 数据」：读要回到 stage，所以复制句柄很便宜，
//! 且两个句柄指向同一份数据（改一个立刻对另一个可见）。
//!
//! 游离句柄（[`Prim::new`]，没有 stage）不报错、也不假装有数据：`exists` 恒 `false`、
//! `type_name` 是空串、`children` 是空表；写操作报 [`crate::error::UsdError::Detached`]。

use std::collections::BTreeMap;

use crate::attr::Attr;
use crate::data::{PrimKind, StageRef};
use crate::error::{Result, UsdError};
use crate::path::SdfPath;
use crate::relation::Relationship;

/// 一个节点（USD prim）的句柄。
///
/// 相等与哈希只看路径（同一 stage 上同路径就是同一个节点）。
#[derive(Clone, Debug)]
pub struct Prim {
    path: SdfPath,
    stage: Option<StageRef>,
}

impl PartialEq for Prim {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for Prim {}

impl core::hash::Hash for Prim {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.path.hash(state);
    }
}

impl Prim {
    /// 由路径造一个**游离**句柄（不绑 stage）；要真数据请用 [`crate::stage::Stage::prim_at`]。
    #[must_use]
    pub fn new(path: SdfPath) -> Self {
        Self { path, stage: None }
    }

    /// 共享数据句柄（游离句柄返回 `None`）；供同 crate 的时间采样等模块直接读写 stage 数据。
    #[must_use]
    pub(crate) fn shared_stage(&self) -> Option<&StageRef> {
        self.stage.as_ref()
    }

    /// 由路径与共享数据造句柄。
    #[must_use]
    pub(crate) fn bind(path: SdfPath, stage: StageRef) -> Self {
        Self {
            path,
            stage: Some(stage),
        }
    }

    /// 节点路径。
    #[must_use]
    pub fn path(&self) -> &SdfPath {
        &self.path
    }

    /// 是否绑在某个 stage 上。
    #[must_use]
    pub fn is_bound(&self) -> bool {
        self.stage.is_some()
    }

    /// 节点名（路径最后一段）。
    #[must_use]
    pub fn name(&self) -> &str {
        self.path.name().unwrap_or_default()
    }

    /// 父节点句柄；根没有父。
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        let parent = self.path.parent()?;
        Some(Self {
            path: parent,
            stage: self.stage.clone(),
        })
    }

    /// 同一 stage 上按路径重取句柄（子节点、属性目标等用）。
    fn rebind(&self, path: SdfPath) -> Self {
        Self {
            path,
            stage: self.stage.clone(),
        }
    }

    /// 同一 stage 上按路径取任意 prim（跨子树定位：材质 → `outputs:surface` 指向的着色器、
    /// 贴图节点 → `st` 指向的 primvar 读取器）。
    ///
    /// 节点不存在返回 `Ok(None)`；游离句柄恒 `Ok(None)`。
    pub fn lookup(&self, path: &SdfPath) -> Result<Option<Self>> {
        let Some(stage) = &self.stage else {
            return Ok(None);
        };
        let exists = stage.borrow().contains(path);
        Ok(exists.then(|| Self::bind(path.clone(), stage.clone())))
    }

    /// 节点类型名（`Xform` / `Mesh` / `Camera` …）；空表示只 `def` 无类型。
    ///
    /// 游离句柄返回空串，节点不存在报 [`UsdError::NotFound`]。
    pub fn type_name(&self) -> Result<String> {
        let Some(stage) = &self.stage else {
            return Ok(String::new());
        };
        let data = stage.borrow();
        Ok(data
            .prim(&self.path)
            .ok_or_else(|| UsdError::NotFound(self.path.to_string()))?
            .type_name
            .clone())
    }

    /// 声明种类（`def` / `over` / `class`）。
    pub fn kind(&self) -> Result<PrimKind> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("prim::kind"))?;
        let data = stage.borrow();
        Ok(data
            .prim(&self.path)
            .ok_or_else(|| UsdError::NotFound(self.path.to_string()))?
            .kind)
    }

    /// 节点是否被激活（`active` 元数据；USD 默认激活）。
    pub fn is_active(&self) -> Result<bool> {
        let Some(stage) = &self.stage else {
            return Ok(true);
        };
        let data = stage.borrow();
        Ok(data
            .prim(&self.path)
            .ok_or_else(|| UsdError::NotFound(self.path.to_string()))?
            .active)
    }

    /// 设激活位。
    pub fn set_active(&self, active: bool) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("prim::set_active"))?;
        stage.borrow_mut().prim_mut(&self.path)?.active = active;
        stage.borrow_mut().prim_mut(&self.path)?.has_active = true;
        Ok(())
    }

    /// 节点是否真的存在于当前 stage；游离句柄恒 `false`。
    pub fn exists(&self) -> Result<bool> {
        let Some(stage) = &self.stage else {
            return Ok(false);
        };
        Ok(stage.borrow().contains(&self.path))
    }

    /// 取子节点；不存在返回 `Ok(None)`。
    pub fn child(&self, name: &str) -> Result<Option<Self>> {
        let path = crate::path::append_child(&self.path, name)?;
        if self.stage.is_none() {
            return Ok(None);
        }
        let exists = self
            .stage
            .as_ref()
            .map(|stage| stage.borrow().contains(&path))
            .unwrap_or(false);
        Ok(exists.then(|| self.rebind(path)))
    }

    /// 全部直接子节点（按名字排序）。
    pub fn children(&self) -> Result<Vec<Self>> {
        let Some(stage) = &self.stage else {
            return Ok(Vec::new());
        };
        let paths = stage.borrow().children(&self.path);
        Ok(paths.into_iter().map(|path| self.rebind(path)).collect())
    }

    /// 全部属性名（已排序）。
    pub fn attrs(&self) -> Result<Vec<String>> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("prim::attrs"))?;
        let data = stage.borrow();
        let prim = data
            .prim(&self.path)
            .ok_or_else(|| UsdError::NotFound(self.path.to_string()))?;
        Ok(prim.attrs.keys().cloned().collect())
    }

    /// 全部关系名 → 目标。
    pub fn relations(&self) -> Result<BTreeMap<String, Vec<SdfPath>>> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("prim::relations"))?;
        let data = stage.borrow();
        let prim = data
            .prim(&self.path)
            .ok_or_else(|| UsdError::NotFound(self.path.to_string()))?;
        Ok(prim.relations.clone())
    }

    /// 属性句柄（不校验存在性，读的时候才报错）。
    #[must_use]
    pub fn attr(&self, name: &str) -> Attr {
        Attr::bind(self.path.clone(), name, self.stage.clone())
    }

    /// 关系句柄。
    #[must_use]
    pub fn relation(&self, name: &str) -> Relationship {
        Relationship::bind(self.path.clone(), name, self.stage.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::StageData;
    use crate::path::parse;
    use crate::value::Value;

    fn bound(path: &str) -> Prim {
        let data = StageData::new().shared();
        data.borrow_mut()
            .define(&parse("/World/Cube").unwrap(), "Mesh");
        data.borrow_mut()
            .define(&parse("/World/Cube/Geom").unwrap(), "Scope");
        Prim::bind(parse(path).unwrap(), data)
    }

    #[test]
    fn handle_carries_path_and_name() {
        let prim = Prim::new(parse("/World/Cube").unwrap());
        assert_eq!(prim.name(), "Cube");
        assert_eq!(prim.path(), &parse("/World/Cube").unwrap());
        assert_eq!(prim.parent().unwrap().path(), &parse("/World").unwrap());
        assert_eq!(Prim::new(SdfPath::root()).parent(), None);
        assert!(!prim.is_bound());
    }

    #[test]
    fn detached_handles_are_honest_instead_of_pretending() {
        let prim = Prim::new(parse("/World").unwrap());
        assert!(!prim.exists().unwrap());
        assert_eq!(prim.type_name().unwrap(), "");
        assert!(prim.is_active().unwrap());
        assert!(prim.children().unwrap().is_empty());
        assert!(prim.child("Cube").unwrap().is_none());
        assert!(matches!(prim.child("1st"), Err(UsdError::InvalidPath(_))));
        assert!(matches!(prim.kind(), Err(UsdError::Detached(_))));
        assert!(matches!(prim.set_active(false), Err(UsdError::Detached(_))));
        assert!(matches!(prim.attrs(), Err(UsdError::Detached(_))));
    }

    #[test]
    fn bound_handles_read_the_shared_data() {
        let cube = bound("/World/Cube");
        assert!(cube.exists().unwrap());
        assert_eq!(cube.type_name().unwrap(), "Mesh");
        assert_eq!(cube.kind().unwrap(), PrimKind::Def);
        assert!(cube.is_active().unwrap());
        let children = cube.children().unwrap();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].name(), "Geom");
        assert!(cube.child("Geom").unwrap().is_some());
        assert!(cube.child("Nope").unwrap().is_none());
        assert!(matches!(
            Prim::bind(
                parse("/World/Missing").unwrap(),
                cube.stage.clone().unwrap()
            )
            .type_name(),
            Err(UsdError::NotFound(_))
        ));
    }

    #[test]
    fn attr_and_relation_handles_share_the_stage() {
        let cube = bound("/World/Cube");
        let attr = cube.attr("size");
        assert_eq!(attr.name(), "size");
        assert_eq!(attr.prim(), cube.path());
        attr.set(&Value::Double(3.0)).unwrap();
        assert_eq!(attr.get().unwrap(), Value::Double(3.0));
        assert_eq!(cube.attrs().unwrap(), vec!["size".to_string()]);

        let relation = cube.relation("material:binding");
        relation
            .add_target(&parse("/World/Looks/Mat").unwrap())
            .unwrap();
        assert_eq!(relation.targets().unwrap().len(), 1);
        assert_eq!(cube.relations().unwrap().len(), 1);
        cube.set_active(false).unwrap();
        assert!(!cube.is_active().unwrap());
    }
}
