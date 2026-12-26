//! 样式层叠与继承（`svg.md` §4 `style`、§6.3）。
//!
//! 优先级按 `svg.md` §6.3 的文档口径执行：**内联 `style` → 元素属性 → 样式表 → 继承值 →
//! 默认值**。注意这与 SVG 1.1 的 CSS 规定（样式表优先于 presentation attribute）相反，
//! 这里以项目文档为准；等 `svg.md` 改口径时只动 [`compute`] 一处。
//!
//! 样式表只支持 `tag` / `.class` / `#id` / `*` 四种简单选择器（够 SVG 里 `<style>` 的常见
//! 用法），组合选择器与 `@` 规则一律 `Unsupported`，不静默按通配处理。

use geom23_contracts::base::Color4;
use geom23_contracts::curve::{CapStyle, FillRule, JoinStyle};
use geom23_contracts::space::AffineTransform;

use crate::error::{Result, SvgError};
use crate::length::LengthContext;
use crate::paint::{parse_color, parse_paint, Paint, Reference};
use crate::property::{
    parse_cap, parse_dasharray, parse_fill_rule, parse_join, parse_length_value, parse_opacity,
    parse_visibility, Visibility,
};
use crate::syntax::{attr, parse_transform};
use crate::xml::XmlNode;

/// 计算后的样式：一层元素上最终生效的绘制参数（`svg.md` §5）。
#[derive(Clone, Debug, PartialEq)]
pub struct ComputedStyle {
    /// 填充；`None` 表示不填充。
    pub fill: Option<Paint>,
    /// 填充规则。
    pub fill_rule: FillRule,
    /// 填充不透明度。
    pub fill_opacity: f32,
    /// 描边。
    pub stroke: Option<Paint>,
    /// 描边宽度（用户单位）。
    pub stroke_width: f32,
    /// 描边不透明度。
    pub stroke_opacity: f32,
    /// 线帽。
    pub stroke_linecap: CapStyle,
    /// 拐角。
    pub stroke_linejoin: JoinStyle,
    /// 尖角上限。
    pub stroke_miterlimit: f32,
    /// 虚线模式。
    pub stroke_dasharray: Vec<f32>,
    /// 虚线相位。
    pub stroke_dashoffset: f32,
    /// 整元素不透明度（**不继承**）。
    pub opacity: f32,
    /// 是否绘制（`display`，**不继承**）。
    pub display: bool,
    /// 可见性（继承）。
    pub visibility: Visibility,
    /// 元素自身变换（**不继承**，来自 `transform` 属性）。
    pub transform: AffineTransform,
    /// `clip-path` 引用。
    pub clip_path: Option<Reference>,
    /// `mask` 引用。
    pub mask: Option<Reference>,
    /// `filter` 引用。
    pub filter: Option<Reference>,
    /// 当前颜色，`currentColor` 的解析结果（继承）。
    pub color: Color4,
    /// 图元可见所需的 `marker-start` 引用。
    pub marker_start: Option<Reference>,
    /// `marker-mid` 引用。
    pub marker_mid: Option<Reference>,
    /// `marker-end` 引用。
    pub marker_end: Option<Reference>,
}

impl Default for ComputedStyle {
    /// SVG 初始值：黑填充、无描边、线宽 1、miter 4、不透明、可见、单位阵。
    fn default() -> Self {
        Self {
            fill: Some(Paint::Color(Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            })),
            fill_rule: FillRule::NonZero,
            fill_opacity: 1.0,
            stroke: None,
            stroke_width: 1.0,
            stroke_opacity: 1.0,
            stroke_linecap: CapStyle::Butt,
            stroke_linejoin: JoinStyle::Miter,
            stroke_miterlimit: 4.0,
            stroke_dasharray: Vec::new(),
            stroke_dashoffset: 0.0,
            opacity: 1.0,
            display: true,
            visibility: Visibility::Visible,
            transform: AffineTransform::IDENTITY,
            clip_path: None,
            mask: None,
            filter: None,
            color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            marker_start: None,
            marker_mid: None,
            marker_end: None,
        }
    }
}

impl ComputedStyle {
    /// 从父样式继承可继承项，不可继承项回到初始值。
    pub fn inherited_from(parent: &Self) -> Self {
        Self {
            fill: parent.fill.clone(),
            fill_rule: parent.fill_rule,
            fill_opacity: parent.fill_opacity,
            stroke: parent.stroke.clone(),
            stroke_width: parent.stroke_width,
            stroke_opacity: parent.stroke_opacity,
            stroke_linecap: parent.stroke_linecap,
            stroke_linejoin: parent.stroke_linejoin,
            stroke_miterlimit: parent.stroke_miterlimit,
            stroke_dasharray: parent.stroke_dasharray.clone(),
            stroke_dashoffset: parent.stroke_dashoffset,
            visibility: parent.visibility,
            color: parent.color,
            ..Self::default()
        }
    }

    /// 应用一批声明（`style=""` 或样式表规则体）。
    pub fn apply_declarations(
        &mut self,
        declarations: &[(String, String)],
        ctx: &LengthContext,
    ) -> Result<()> {
        for (name, value) in declarations {
            self.apply_declaration(name, value, ctx)?;
        }
        Ok(())
    }

    /// 应用一条声明；本层不认识的属性直接忽略（SVG 里大量属性与本层无关）。
    pub fn apply_declaration(
        &mut self,
        name: &str,
        value: &str,
        ctx: &LengthContext,
    ) -> Result<()> {
        match name {
            "color" => self.color = parse_color(value)?,
            "fill" => self.fill = Some(parse_paint(value)?),
            "fill-opacity" => self.fill_opacity = parse_opacity(value)?,
            "fill-rule" => self.fill_rule = parse_fill_rule(value)?,
            "stroke" => self.stroke = Some(parse_paint(value)?),
            "stroke-width" => self.stroke_width = parse_length_value(value, ctx)?,
            "stroke-opacity" => self.stroke_opacity = parse_opacity(value)?,
            "stroke-linecap" => self.stroke_linecap = parse_cap(value)?,
            "stroke-linejoin" => self.stroke_linejoin = parse_join(value)?,
            "stroke-miterlimit" => {
                let limit = crate::syntax::parse_number(value)?;
                if limit.is_nan() || limit < 1.0 {
                    return Err(SvgError::invalid("stroke-miterlimit", value.trim()));
                }
                self.stroke_miterlimit = limit as f32;
            }
            "stroke-dasharray" => self.stroke_dasharray = parse_dasharray(value, ctx)?,
            "stroke-dashoffset" => self.stroke_dashoffset = parse_length_value(value, ctx)?,
            "opacity" => self.opacity = parse_opacity(value)?,
            "display" => self.display = !value.trim().eq_ignore_ascii_case("none"),
            "visibility" => self.visibility = parse_visibility(value)?,
            "transform" => self.transform = parse_transform(value)?,
            "clip-path" => self.clip_path = parse_reference(value)?,
            "mask" => self.mask = parse_reference(value)?,
            "filter" => self.filter = parse_reference(value)?,
            "marker-start" => self.marker_start = parse_reference(value)?,
            "marker-mid" => self.marker_mid = parse_reference(value)?,
            "marker-end" => self.marker_end = parse_reference(value)?,
            _ => {}
        }
        Ok(())
    }
}

fn parse_reference(value: &str) -> Result<Option<Reference>> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    Reference::parse(value)
        .map(Some)
        .ok_or_else(|| SvgError::invalid("reference", value.trim()))
}

/// 一条样式表规则的简单选择器。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selector {
    /// `*`。
    Universal,
    /// `rect`。
    Tag(String),
    /// `.cls`。
    Class(String),
    /// `#id`。
    Id(String),
}

impl Selector {
    /// 解析一个简单选择器。
    pub fn parse(text: &str) -> Result<Self> {
        let trimmed = text.trim();
        if trimmed == "*" {
            return Ok(Self::Universal);
        }
        if let Some(id) = trimmed.strip_prefix('#') {
            if !id.is_empty() && is_name(id) {
                return Ok(Self::Id(id.to_string()));
            }
        }
        if let Some(class) = trimmed.strip_prefix('.') {
            if !class.is_empty() && is_name(class) {
                return Ok(Self::Class(class.to_string()));
            }
        }
        if is_name(trimmed) {
            return Ok(Self::Tag(trimmed.to_string()));
        }
        Err(SvgError::Unsupported(
            "stylesheets support only `tag`, `.class`, `#id`, `*` selectors",
        ))
    }

    /// 是否命中该元素。
    pub fn matches(&self, node: &XmlNode) -> bool {
        match self {
            Self::Universal => true,
            Self::Tag(tag) => node.name == *tag,
            Self::Id(id) => attr(node, "id") == Some(id.as_str()),
            Self::Class(class) => attr(node, "class")
                .map(|value| value.split_whitespace().any(|item| item == class))
                .unwrap_or(false),
        }
    }
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// 一条样式表规则。
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// 选择器。
    pub selector: Selector,
    /// 声明序列。
    pub declarations: Vec<(String, String)>,
}

/// 一份样式表。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleSheet {
    /// 规则序列，按出现顺序。
    pub rules: Vec<Rule>,
}

impl StyleSheet {
    /// 空表。
    pub fn empty() -> Self {
        Self::default()
    }

    /// 解析 CSS 文本：只认 `selector { decls }`，注释先剔掉。
    pub fn parse(source: &str) -> Result<Self> {
        let text = strip_comments(source);
        let mut rules = Vec::new();
        let mut rest = text.as_str();
        while let Some(open) = rest.find('{') {
            let selector_text = rest[..open].trim();
            let Some(close) = rest[open..].find('}').map(|at| at + open) else {
                return Err(SvgError::Unsupported(
                    "stylesheets with unclosed rule blocks",
                ));
            };
            let body = &rest[open + 1..close];
            rest = &rest[close + 1..];
            if selector_text.starts_with('@') {
                return Err(SvgError::Unsupported("stylesheets with at-rules"));
            }
            let declarations = inline_declarations(body);
            for part in selector_text.split(',') {
                rules.push(Rule {
                    selector: Selector::parse(part)?,
                    declarations: declarations.clone(),
                });
            }
        }
        Ok(Self { rules })
    }

    /// 命中该元素的规则（保持出现顺序，后面的覆盖前面的）。
    pub fn matching<'a>(&'a self, node: &'a XmlNode) -> impl Iterator<Item = &'a Rule> + 'a {
        self.rules
            .iter()
            .filter(move |rule| rule.selector.matches(node))
    }
}

/// 解析 `style=""` 或规则体：按 `;` 切声明、按第一个 `:` 切名值。
pub fn inline_declarations(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter_map(|declaration| {
            let (name, value) = declaration.split_once(':')?;
            let name = name.trim();
            let value = value.trim();
            if name.is_empty() || value.is_empty() {
                return None;
            }
            Some((name.to_string(), value.to_string()))
        })
        .collect()
}

fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// 本层认的 presentation attribute 名单（顺序即应用顺序，`transform` 放最后）。
pub const PRESENTATION_ATTRIBUTES: [&str; 22] = [
    "color",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    "display",
    "visibility",
    "clip-path",
    "mask",
    "filter",
    "marker-start",
    "marker-mid",
    "marker-end",
    "transform",
];

/// 算出一个元素的最终样式：继承 → 样式表 → 元素属性 → 内联 `style`。
pub fn compute(
    node: &XmlNode,
    parent: &ComputedStyle,
    sheet: &StyleSheet,
    ctx: &LengthContext,
) -> Result<ComputedStyle> {
    let mut style = ComputedStyle::inherited_from(parent);
    for rule in sheet.matching(node) {
        style.apply_declarations(&rule.declarations, ctx)?;
    }
    for name in PRESENTATION_ATTRIBUTES {
        if let Some(value) = attr(node, name) {
            style.apply_declaration(name, value, ctx)?;
        }
    }
    if let Some(inline) = attr(node, "style") {
        style.apply_declarations(&inline_declarations(inline), ctx)?;
    }
    Ok(style)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    fn element(source: &str) -> XmlNode {
        xml::parse(source).unwrap().children.remove(0)
    }

    #[test]
    fn presentation_attribute_beats_stylesheet() {
        let sheet = StyleSheet::parse("rect { fill: #0000ff }").unwrap();
        let node = element(r##"<rect fill="#ff0000"/>"##);
        let style = compute(
            &node,
            &ComputedStyle::default(),
            &sheet,
            &LengthContext::default(),
        )
        .unwrap();
        match style.fill {
            Some(Paint::Color(color)) => assert!((color.r - 1.0).abs() < 1e-6 && color.b < 1e-6),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn inline_style_beats_attributes() {
        let sheet = StyleSheet::empty();
        let node = element(r##"<rect fill="#ff0000" style="fill:#00ff00"/>"##);
        let style = compute(
            &node,
            &ComputedStyle::default(),
            &sheet,
            &LengthContext::default(),
        )
        .unwrap();
        match style.fill {
            Some(Paint::Color(color)) => assert!(color.g > color.r),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn inherited_fill_flows_down_but_opacity_does_not() {
        let sheet = StyleSheet::empty();
        let parent_node = element(r##"<g fill="#00ff00" opacity="0.25"/>"##);
        let parent = compute(
            &parent_node,
            &ComputedStyle::default(),
            &sheet,
            &LengthContext::default(),
        )
        .unwrap();
        let child = element("<rect/>");
        let child_style = compute(&child, &parent, &sheet, &LengthContext::default()).unwrap();
        assert!(matches!(child_style.fill, Some(Paint::Color(_))));
        assert!((child_style.opacity - 1.0).abs() < 1e-6);
        assert_eq!(parent.opacity, 0.25);
    }

    #[test]
    fn class_and_id_selectors_match() {
        let sheet = StyleSheet::parse(".hot { stroke: red } #main { stroke-width: 4 }").unwrap();
        let node = element(r#"<rect id="main" class="hot cold"/>"#);
        let style = compute(
            &node,
            &ComputedStyle::default(),
            &sheet,
            &LengthContext::default(),
        )
        .unwrap();
        assert!(matches!(style.stroke, Some(Paint::Color(_))));
        assert!((style.stroke_width - 4.0).abs() < 1e-6);
    }

    #[test]
    fn unsupported_selector_is_reported() {
        assert!(Selector::parse("g > rect").is_err());
        assert!(StyleSheet::parse("@media print { rect {} }").is_err());
    }

    #[test]
    fn declaration_parser_tolerates_spacing() {
        let declarations = inline_declarations("fill : #fff ; ; opacity:0.5;");
        assert_eq!(declarations.len(), 2);
        assert_eq!(declarations[1].0, "opacity");
    }
}
