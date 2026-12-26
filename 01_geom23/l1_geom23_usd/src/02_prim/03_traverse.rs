//! 层级遍历与查找（`usd.md` §5 `prim`：层级遍历、按名称和类型查找）。
//!
//! 一律先序、同层按名字排序（stage 数据用 `BTreeMap`，顺序稳定可复现）。

use crate::error::Result;
use crate::prim::Prim;

/// 遍历选项。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraverseOptions {
    /// 只收该类型的节点（`None` 收全部）。
    pub type_name: Option<String>,
    /// 最大深度（`None` 为整棵子树）；深度按「距起点的层数」算，0 只含自身。
    pub max_depth: Option<usize>,
    /// 是否包含未激活节点及它们的子树。
    pub include_inactive: bool,
}

impl TraverseOptions {
    /// 整棵子树、不过滤。
    #[must_use]
    pub fn all() -> Self {
        Self::default()
    }

    /// 只收某个类型。
    #[must_use]
    pub fn of_type(type_name: impl Into<String>) -> Self {
        Self {
            type_name: Some(type_name.into()),
            ..Self::default()
        }
    }
}

/// 遍历 `prim` 及其子树，返回命中的节点（先序）。
pub fn traverse(prim: &Prim, options: &TraverseOptions) -> Result<Vec<Prim>> {
    let mut out = Vec::new();
    visit(prim, options, 0, &mut out)?;
    Ok(out)
}

fn visit(prim: &Prim, options: &TraverseOptions, depth: usize, out: &mut Vec<Prim>) -> Result<()> {
    let active = prim.is_active().unwrap_or(true);
    if !active && !options.include_inactive {
        return Ok(());
    }
    let type_matches = options
        .type_name
        .as_deref()
        .is_none_or(|wanted| prim.type_name().unwrap_or_default() == wanted);
    if type_matches {
        out.push(prim.clone());
    }
    if options.max_depth.is_some_and(|max| depth >= max) {
        return Ok(());
    }
    for child in prim.children()? {
        visit(&child, options, depth + 1, out)?;
    }
    Ok(())
}

/// 按名字找直接子节点。
pub fn find(prim: &Prim, name: &str) -> Result<Option<Prim>> {
    prim.child(name)
}

/// 在子树里按类型找全部节点。
pub fn find_by_type(prim: &Prim, type_name: &str) -> Result<Vec<Prim>> {
    traverse(prim, &TraverseOptions::of_type(type_name))
}

/// 在子树里按名字找全部节点（同层同名不可能重复，跨层可以）。
pub fn find_by_name(prim: &Prim, name: &str) -> Result<Vec<Prim>> {
    Ok(traverse(prim, &TraverseOptions::all())?
        .into_iter()
        .filter(|candidate| candidate.name() == name)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::StageData;
    use crate::path::parse;

    fn scene() -> Prim {
        let data = StageData::new().shared();
        {
            let mut data = data.borrow_mut();
            data.define(&parse("/World").unwrap(), "Xform");
            data.define(&parse("/World/Geom").unwrap(), "Xform");
            data.define(&parse("/World/Geom/Cube").unwrap(), "Mesh");
            data.define(&parse("/World/Light").unwrap(), "Light");
        }
        Prim::bind(parse("/World").unwrap(), data)
    }

    fn names(prims: &[Prim]) -> Vec<String> {
        prims.iter().map(|prim| prim.name().to_string()).collect()
    }

    #[test]
    fn options_build_the_usual_filters() {
        assert_eq!(TraverseOptions::all(), TraverseOptions::default());
        let cubes = TraverseOptions::of_type("Mesh");
        assert_eq!(cubes.type_name.as_deref(), Some("Mesh"));
        assert_eq!(cubes.max_depth, None);
        assert!(!cubes.include_inactive);
    }

    #[test]
    fn traversal_is_depth_first_and_ordered() {
        let world = scene();
        assert_eq!(
            names(&traverse(&world, &TraverseOptions::all()).unwrap()),
            ["World", "Geom", "Cube", "Light"]
        );
        assert_eq!(names(&find_by_type(&world, "Mesh").unwrap()), ["Cube"]);
        assert_eq!(names(&find_by_name(&world, "Geom").unwrap()), ["Geom"]);
        assert!(find_by_name(&world, "Nothing").unwrap().is_empty());
    }

    #[test]
    fn depth_and_active_filters_apply() {
        let world = scene();
        let shallow = TraverseOptions {
            max_depth: Some(1),
            ..TraverseOptions::all()
        };
        assert_eq!(
            names(&traverse(&world, &shallow).unwrap()),
            ["World", "Geom", "Light"]
        );

        world
            .child("Geom")
            .unwrap()
            .unwrap()
            .set_active(false)
            .unwrap();
        let active_only = traverse(&world, &TraverseOptions::all()).unwrap();
        assert_eq!(names(&active_only), ["World", "Light"]);
        let with_inactive = TraverseOptions {
            include_inactive: true,
            ..TraverseOptions::all()
        };
        assert_eq!(
            names(&traverse(&world, &with_inactive).unwrap()),
            ["World", "Geom", "Cube", "Light"]
        );
    }

    #[test]
    fn finds_are_reported_through_paths() {
        let world = scene();
        assert!(find(&world, "Geom").unwrap().is_some());
        assert!(find(&world, "Nope").unwrap().is_none());
        assert!(matches!(
            find(&world, "1st"),
            Err(crate::error::UsdError::InvalidPath(_))
        ));
        // 游离句柄：没有子树，遍历只有自己
        let detached = Prim::new(parse("/World").unwrap());
        assert_eq!(
            names(&traverse(&detached, &TraverseOptions::all()).unwrap()),
            ["World"]
        );
    }
}
