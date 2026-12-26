//! 裁剪与蒙版（`svg.md` §4 `effects`）。
//!
//! 只解析描述：单位、区域、子元素下标、蒙版类型。真正的裁剪与蒙版合成归 scene2d /
//! `geom23_image`（`svg.md` §7 §9），本层不产出任何像素。

use geom23_contracts::space::AffineTransform;

use crate::error::Result;
use crate::filter::Region;
use crate::length::{parse_units, Units};
use crate::syntax::{attr, parse_transform};
use crate::xml::XmlNode;

/// `<clipPath>` 的描述。
#[derive(Clone, Debug, PartialEq)]
pub struct ClipPath {
    /// 元素 `id`。
    pub id: String,
    /// `clipPathUnits`。
    pub units: Units,
    /// `transform`。
    pub transform: AffineTransform,
    /// 子元素在自身元素内的下标。
    pub children: Vec<usize>,
}

impl ClipPath {
    /// 解析 `<clipPath>`。
    pub fn parse(node: &XmlNode, id: impl Into<String>) -> Result<Self> {
        Ok(Self {
            id: id.into(),
            units: match attr(node, "clipPathUnits") {
                Some(text) => parse_units(text)?,
                None => Units::UserSpaceOnUse,
            },
            transform: match attr(node, "transform") {
                Some(text) => parse_transform(text)?,
                None => AffineTransform::IDENTITY,
            },
            children: (0..node.children.len()).collect(),
        })
    }
}

/// 蒙版取值方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MaskType {
    /// 取亮度（默认）。
    #[default]
    Luminance,
    /// 取 alpha。
    Alpha,
}

/// `<mask>` 的描述。
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    /// 元素 `id`。
    pub id: String,
    /// `maskUnits`：区域坐标系。
    pub units: Units,
    /// `maskContentUnits`：内容坐标系。
    pub content_units: Units,
    /// 蒙版区域。
    pub region: Region,
    /// 取值方式。
    pub mask_type: MaskType,
    /// 子元素在自身元素内的下标。
    pub children: Vec<usize>,
}

impl Mask {
    /// 解析 `<mask>`。
    pub fn parse(node: &XmlNode, id: impl Into<String>) -> Result<Self> {
        Ok(Self {
            id: id.into(),
            units: match attr(node, "maskUnits") {
                Some(text) => parse_units(text)?,
                None => Units::ObjectBoundingBox,
            },
            content_units: match attr(node, "maskContentUnits") {
                Some(text) => parse_units(text)?,
                None => Units::UserSpaceOnUse,
            },
            region: Region::parse(node)?,
            mask_type: match attr(node, "mask-type") {
                Some("alpha") => MaskType::Alpha,
                Some("luminance") | None => MaskType::Luminance,
                Some(other) => return Err(crate::error::SvgError::invalid("mask-type", other)),
            },
            children: (0..node.children.len()).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    fn parse_root(source: &str) -> XmlNode {
        xml::parse(source).unwrap().children.remove(0)
    }

    #[test]
    fn clip_path_defaults_to_user_space() {
        let node = parse_root(r#"<clipPath id="c"><rect/></clipPath>"#);
        let clip = ClipPath::parse(&node, "c").unwrap();
        assert_eq!(clip.units, Units::UserSpaceOnUse);
        assert_eq!(clip.children, vec![0]);
    }

    #[test]
    fn mask_reads_units_region_and_type() {
        let node =
            parse_root(r#"<mask id="m" mask-type="alpha" x="0" y="0" width="100" height="100"/>"#);
        let mask = Mask::parse(&node, "m").unwrap();
        assert_eq!(mask.mask_type, MaskType::Alpha);
        assert_eq!(mask.units, Units::ObjectBoundingBox);
        assert!((mask.region.width.value - 100.0).abs() < 1e-9);
    }
}
