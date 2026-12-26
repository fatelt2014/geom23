//! SdfPath（`usd.md` §5 `prim`）：USD 的绝对路径，`/World/Geom/Cube` 这样。
//!
//! **类型本体在契约**：`geom23_contracts::usd::SdfPath` 是「一个名词一处定义」的唯一真值
//!（`00_doc/00_契约.md` §7 usd 行、§10-12），本模块只再导出它，并补两件实作侧的事：
//!
//! 1. [`parse`] / [`append_child`]：把契约的 `ContractError` 折成本层的
//!    [`UsdError::InvalidPath`]（错误分类学留在实作 crate，契约不做）；
//! 2. 讲清本层的调用口径——对外暴露的路径必须绝对（`parse`），相对的
//!    「源层内查子节点」写法只在读侧内部用契约的 `SdfPath::new`。
//!
//! 路径的合法性、父子、属性段、变体选择、祖先判定全在契约实现，本模块零算法。

pub use geom23_contracts::usd::SdfPath;

use crate::error::{Result, UsdError};

/// 解析一条**绝对**路径；非法写法折成 [`UsdError::InvalidPath`] 并带回原文。
pub fn parse(text: &str) -> Result<SdfPath> {
    SdfPath::parse(text).map_err(|_| UsdError::InvalidPath(text.to_owned()))
}

/// 挂一个子节点；名字不合法折成 [`UsdError::InvalidPath`]。
pub fn append_child(path: &SdfPath, name: &str) -> Result<SdfPath> {
    path.child(name)
        .map_err(|_| UsdError::InvalidPath(format!("{}/{name}", path.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_is_its_own_thing() {
        let root = SdfPath::root();
        assert!(root.is_root());
        assert_eq!(root.as_str(), "/");
        assert_eq!(root.name(), Some(""));
        assert_eq!(root.parent(), None);
        assert_eq!(root.segments().count(), 0);
    }

    #[test]
    fn parse_accepts_absolute_named_paths() {
        let path = parse("/World/Geom/Cube_01").unwrap();
        assert_eq!(path.name(), Some("Cube_01"));
        assert_eq!(
            path.segments().collect::<Vec<_>>(),
            ["World", "Geom", "Cube_01"]
        );
        assert_eq!(path.to_string(), "/World/Geom/Cube_01");
        assert!(parse("/").unwrap().is_root());
    }

    #[test]
    fn parse_rejects_bad_paths() {
        for bad in [
            "",
            "World",
            "/World/",
            "//World",
            "/World//Cube",
            "/1Cube",
            "/World/Cube-01",
        ] {
            assert!(
                matches!(parse(bad), Err(UsdError::InvalidPath(_))),
                "should reject {bad}"
            );
        }
    }

    #[test]
    fn parent_walks_back_to_root() {
        let path = parse("/World/Geom").unwrap();
        let parent = path.parent().unwrap();
        assert_eq!(parent, parse("/World").unwrap());
        let top = parent.parent().unwrap();
        assert_eq!(top, SdfPath::root());
        assert_eq!(top.parent(), None);
    }

    #[test]
    fn append_child_builds_valid_paths() {
        let root = SdfPath::root();
        assert_eq!(
            append_child(&root, "World").unwrap(),
            parse("/World").unwrap()
        );
        let world = parse("/World").unwrap();
        assert_eq!(
            append_child(&world, "Cube").unwrap(),
            parse("/World/Cube").unwrap()
        );
        assert!(matches!(
            append_child(&world, ""),
            Err(UsdError::InvalidPath(_))
        ));
        assert!(matches!(
            append_child(&world, "1st"),
            Err(UsdError::InvalidPath(_))
        ));
    }

    #[test]
    fn property_paths_only_in_the_last_segment() {
        let points = parse("/World/Cube.points").unwrap();
        assert!(points.is_property());
        assert_eq!(points.property(), Some("points"));
        let namespaced = parse("/World/Cube.primvars:st").unwrap();
        assert_eq!(namespaced.property(), Some("primvars:st"));
        assert!(!parse("/World/Cube").unwrap().is_property());
        assert!(parse("/World.points/Cube").is_err());
        assert!(parse("/World/Cube.").is_err());
    }

    #[test]
    fn prim_path_strips_the_property_segment() {
        let shader_output = parse("/World/Looks/Mat/PreviewSurface.outputs:surface").unwrap();
        assert_eq!(
            shader_output.prim_path(),
            parse("/World/Looks/Mat/PreviewSurface").unwrap()
        );
        // `parent()` 在属性路径上会跳过 prim 本身，所以取 prim 必须走 `prim_path()`。
        assert_eq!(
            shader_output.parent().unwrap(),
            parse("/World/Looks/Mat").unwrap()
        );
        let plain = parse("/World/Cube").unwrap();
        assert_eq!(plain.prim_path(), plain);
        assert_eq!(SdfPath::root().prim_path(), SdfPath::root());
    }

    #[test]
    fn ancestry_is_strict() {
        let world = parse("/World").unwrap();
        let cube = parse("/World/Cube").unwrap();
        let worldwide = parse("/Worldwide").unwrap();
        assert!(world.is_ancestor_of(&cube));
        assert!(!world.is_ancestor_of(&worldwide));
        assert!(!world.is_ancestor_of(&world));
        assert!(SdfPath::root().is_ancestor_of(&world));
        assert!(!SdfPath::root().is_ancestor_of(&SdfPath::root()));
    }
}
