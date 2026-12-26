//! 属性路径（`动画.md` §5 `AnimTrack.property`）。
//!
//! 轨道的键是「被动画的是哪个属性」。家族里这类路径有两种来源：
//! 3D 侧是 USD 的属性路径（`/World/Cube.xformOp:translate`），2D 侧是图层属性
//! （`/Layer/Background/opacity`）。本模块只负责**当成不透明字符串**持有与拼接，
//! 不解释语义、不做 SdfPath 校验——校验归 `l1_geom23_usd`。

use core::fmt;

/// 一条被动画属性的路径。
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PropertyPath(String);

impl PropertyPath {
    /// 由字符串构造。
    pub fn new(path: impl Into<String>) -> Self {
        Self(path.into())
    }

    /// 取原文。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 是否为空路径（未绑定属性的轨道）。
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 拼接子路径：父路径尾部的 `/` 会被吃掉，避免出现 `//`。
    pub fn child(&self, name: &str) -> Self {
        let name = name.trim_start_matches('/');
        if self.0.is_empty() {
            return Self(format!("/{name}"));
        }
        if self.0.ends_with('/') {
            return Self(format!("{}{name}", self.0));
        }
        Self(format!("{}/{name}", self.0))
    }

    /// 父路径；顶层或空路径返回 `None`。
    pub fn parent(&self) -> Option<Self> {
        let trimmed = self.0.trim_end_matches('/');
        let cut = trimmed.rfind('/')?;
        if cut == 0 {
            return Some(Self("/".to_owned()));
        }
        Some(Self(trimmed[..cut].to_owned()))
    }

    /// 按 `/` 切段，空段（首尾 `/`、重复 `/`）丢掉。
    ///
    /// 供 2D / 3D 绑定侧按层级理解路径，例如
    /// `/World/Cube.xformOp:translate` → `["World", "Cube.xformOp:translate"]`。
    /// 本 crate 仍不解释各段含义。
    pub fn segments(&self) -> Vec<&str> {
        self.0.split('/').filter(|part| !part.is_empty()).collect()
    }

    /// 本路径是否位于 `prefix` 之下（`prefix` 自身也算）。
    ///
    /// 按**段边界**比较，不是裸字符串前缀：`/World/Cube` 不匹配 `/World/CubeX/opacity`。
    /// 3D 侧一次绑定节点的全部属性、2D 侧一次绑定图层的全部属性都走这里。
    pub fn is_under(&self, prefix: &Self) -> bool {
        if prefix.0.is_empty() || prefix.0 == "/" {
            return true;
        }
        let prefix = prefix.0.trim_end_matches('/');
        if self.0 == prefix {
            return true;
        }
        match self.0.strip_prefix(prefix) {
            Some(rest) => rest.starts_with('/'),
            None => false,
        }
    }
}

impl From<&str> for PropertyPath {
    fn from(path: &str) -> Self {
        Self(path.to_owned())
    }
}

impl From<String> for PropertyPath {
    fn from(path: String) -> Self {
        Self(path)
    }
}

impl fmt::Display for PropertyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_never_doubles_the_separator() {
        assert_eq!(
            PropertyPath::new("/World").child("Cube").as_str(),
            "/World/Cube"
        );
        assert_eq!(
            PropertyPath::new("/World/").child("Cube").as_str(),
            "/World/Cube"
        );
        assert_eq!(
            PropertyPath::new("/World").child("/Cube").as_str(),
            "/World/Cube"
        );
        assert_eq!(PropertyPath::new("").child("Cube").as_str(), "/Cube");
    }

    #[test]
    fn parent_walks_up_one_level() {
        let path = PropertyPath::new("/World/Cube/opacity");
        assert_eq!(path.parent().unwrap().as_str(), "/World/Cube");
        assert_eq!(PropertyPath::new("/World").parent().unwrap().as_str(), "/");
        assert!(PropertyPath::new("/").parent().is_none());
        assert!(PropertyPath::default().is_empty());
    }

    #[test]
    fn segments_drop_empty_parts() {
        assert_eq!(
            PropertyPath::new("/World/Cube.xformOp:translate").segments(),
            vec!["World", "Cube.xformOp:translate"]
        );
        assert_eq!(
            PropertyPath::new("Layer//Background/").segments(),
            vec!["Layer", "Background"]
        );
        assert!(PropertyPath::default().segments().is_empty());
    }

    #[test]
    fn is_under_respects_segment_boundaries() {
        let node = PropertyPath::new("/World/Cube");
        assert!(PropertyPath::new("/World/Cube/opacity").is_under(&node));
        assert!(node.is_under(&node));
        // 裸字符串前缀不算：CubeX 不是 Cube 的子节点
        assert!(!PropertyPath::new("/World/CubeX/opacity").is_under(&node));
        assert!(!PropertyPath::new("/World/Other/opacity").is_under(&node));
        // 根路径包含一切
        assert!(PropertyPath::new("/anything").is_under(&PropertyPath::new("/")));
        assert!(PropertyPath::new("/anything").is_under(&PropertyPath::default()));
    }
}
