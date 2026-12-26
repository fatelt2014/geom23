//! 图案与标记（`svg.md` §4 `paint`）。
//!
//! 两者都只给**描述 + 内容下标**：`children` 是子元素在自身元素内的下标，消费方拼上
//! 该元素在文档树里的路径才是绝对定位（见 [`crate::refs::child_paths`]）。
//! 图案与标记的实际贴图 / 摆放归 `geom23_image` 与 scene2d。

use geom23_contracts::base::Rect2D;
use geom23_contracts::space::AffineTransform;

use crate::error::Result;
use crate::length::{parse_units, Length, Unit, Units};
use crate::syntax::{attr, parse_number, parse_transform};
use crate::viewbox::{parse_preserve_aspect_ratio, parse_view_box, PreserveAspectRatio};
use crate::xml::XmlNode;

/// `<pattern>` 的描述。
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    /// 元素 `id`。
    pub id: String,
    /// `patternUnits`：图案瓷砖的坐标系。
    pub units: Units,
    /// `patternContentUnits`：瓷砖内部内容的坐标系。
    pub content_units: Units,
    /// `patternTransform`。
    pub transform: AffineTransform,
    /// 瓷砖起点 X。
    pub x: Length,
    /// 瓷砖起点 Y。
    pub y: Length,
    /// 瓷砖宽。
    pub width: Length,
    /// 瓷砖高。
    pub height: Length,
    /// `viewBox`（给了就按它映射到瓷砖）。
    pub view_box: Option<Rect2D>,
    /// `preserveAspectRatio`。
    pub preserve: PreserveAspectRatio,
    /// 子元素在自身元素内的下标。
    pub children: Vec<usize>,
}

/// 标记方向。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkerOrient {
    /// 沿路径切线方向。
    Auto,
    /// `auto-start-reverse`：起点反向。
    AutoStartReverse,
    /// 固定角度（角度制）。
    Angle(f64),
}

impl Default for MarkerOrient {
    /// SVG 默认 `0`（固定朝右）。
    fn default() -> Self {
        Self::Angle(0.0)
    }
}

/// 标记的尺寸基准。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerUnits {
    /// 随描边宽度缩放（SVG 默认）。
    StrokeWidth,
    /// 直接用用户单位。
    UserSpaceOnUse,
}

impl Default for MarkerUnits {
    /// SVG 默认 `strokeWidth`。
    fn default() -> Self {
        Self::StrokeWidth
    }
}

/// `<marker>` 的描述。
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    /// 元素 `id`。
    pub id: String,
    /// `markerUnits`。
    pub units: MarkerUnits,
    /// 对齐点 X。
    pub ref_x: Length,
    /// 对齐点 Y。
    pub ref_y: Length,
    /// 标记宽。
    pub marker_width: Length,
    /// 标记高。
    pub marker_height: Length,
    /// 方向。
    pub orient: MarkerOrient,
    /// `viewBox`。
    pub view_box: Option<Rect2D>,
    /// `preserveAspectRatio`。
    pub preserve: PreserveAspectRatio,
    /// 子元素在自身元素内的下标。
    pub children: Vec<usize>,
}

/// 解析 `<pattern>`。
pub fn parse_pattern(node: &XmlNode, id: impl Into<String>) -> Result<Pattern> {
    Ok(Pattern {
        id: id.into(),
        units: units_or(node, "patternUnits", Units::ObjectBoundingBox)?,
        content_units: units_or(node, "patternContentUnits", Units::UserSpaceOnUse)?,
        transform: transform_or(node, "patternTransform")?,
        x: length_or(node, "x", 0.0)?,
        y: length_or(node, "y", 0.0)?,
        width: length_or(node, "width", 0.0)?,
        height: length_or(node, "height", 0.0)?,
        view_box: view_box_or(node)?,
        preserve: preserve_or(node)?,
        children: child_indices(node),
    })
}

/// 解析 `<marker>`。
pub fn parse_marker(node: &XmlNode, id: impl Into<String>) -> Result<Marker> {
    Ok(Marker {
        id: id.into(),
        units: match attr(node, "markerUnits") {
            Some("userSpaceOnUse") => MarkerUnits::UserSpaceOnUse,
            Some("strokeWidth") | None => MarkerUnits::StrokeWidth,
            Some(other) => return Err(crate::error::SvgError::invalid("markerUnits", other)),
        },
        ref_x: length_or(node, "refX", 0.0)?,
        ref_y: length_or(node, "refY", 0.0)?,
        marker_width: length_or(node, "markerWidth", 3.0)?,
        marker_height: length_or(node, "markerHeight", 3.0)?,
        orient: parse_orient(node)?,
        view_box: view_box_or(node)?,
        preserve: preserve_or(node)?,
        children: child_indices(node),
    })
}

fn parse_orient(node: &XmlNode) -> Result<MarkerOrient> {
    match attr(node, "orient") {
        None => Ok(MarkerOrient::default()),
        Some("auto") => Ok(MarkerOrient::Auto),
        Some("auto-start-reverse") => Ok(MarkerOrient::AutoStartReverse),
        Some(text) => {
            let degrees = parse_number(text.trim_end_matches("deg"))?;
            Ok(MarkerOrient::Angle(degrees))
        }
    }
}

fn units_or(node: &XmlNode, name: &str, fallback: Units) -> Result<Units> {
    match attr(node, name) {
        Some(text) => parse_units(text),
        None => Ok(fallback),
    }
}

fn transform_or(node: &XmlNode, name: &str) -> Result<AffineTransform> {
    match attr(node, name) {
        Some(text) => parse_transform(text),
        None => Ok(AffineTransform::IDENTITY),
    }
}

fn length_or(node: &XmlNode, name: &str, default: f64) -> Result<Length> {
    match attr(node, name) {
        Some(text) => Length::parse(text),
        None => Ok(Length::new(default, Unit::None)),
    }
}

fn view_box_or(node: &XmlNode) -> Result<Option<Rect2D>> {
    match attr(node, "viewBox") {
        Some(text) => Ok(Some(parse_view_box(text)?)),
        None => Ok(None),
    }
}

fn preserve_or(node: &XmlNode) -> Result<PreserveAspectRatio> {
    match attr(node, "preserveAspectRatio") {
        Some(text) => parse_preserve_aspect_ratio(text),
        None => Ok(PreserveAspectRatio::default()),
    }
}

fn child_indices(node: &XmlNode) -> Vec<usize> {
    (0..node.children.len()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    fn parse_root(source: &str) -> XmlNode {
        xml::parse(source).unwrap().children.remove(0)
    }

    #[test]
    fn pattern_reads_tile_and_units() {
        let node = parse_root(
            r#"<pattern id="p" width="10" height="10" patternUnits="userSpaceOnUse">
                 <rect width="10" height="10"/>
               </pattern>"#,
        );
        let pattern = parse_pattern(&node, "p").unwrap();
        assert_eq!(pattern.units, Units::UserSpaceOnUse);
        assert_eq!(pattern.content_units, Units::UserSpaceOnUse);
        assert!((pattern.width.value - 10.0).abs() < 1e-9);
        assert_eq!(pattern.children, vec![0]);
    }

    #[test]
    fn marker_orient_variants() {
        let auto = parse_root(r#"<marker id="m" orient="auto"/>"#);
        assert_eq!(parse_marker(&auto, "m").unwrap().orient, MarkerOrient::Auto);
        let angled = parse_root(r#"<marker id="m" orient="45deg"/>"#);
        assert_eq!(
            parse_marker(&angled, "m").unwrap().orient,
            MarkerOrient::Angle(45.0)
        );
    }
}
