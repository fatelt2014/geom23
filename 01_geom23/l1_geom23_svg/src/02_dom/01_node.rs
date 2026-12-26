//! 文档模型（`svg.md` §4 `dom`、§5）。
//!
//! `SvgDocument` = `root` + `defs` + `view_box`（+ 视口尺寸与 `preserveAspectRatio`）。
//! 每个 [`SvgNode`] 自带**层叠后的** [`ComputedStyle`] 与它在树里的下标路径，路径是 `id`
//! 查找与增量编辑的稳定键（`refs` 用它换到具体子树）。
//!
//! `undo_stack` 是 [`geom23_contracts::svg::SvgEditable`] 需要的回退栈，私有字段，
//! 不参与 `svg.md` §5 的数据模型口径。

use geom23_contracts::base::Rect2D;
use geom23_contracts::space::AffineTransform;

use crate::cascade::{compute as compute_style, ComputedStyle, StyleSheet};
use crate::error::{Result, SvgError};
use crate::length::{Length, LengthContext};
use crate::refs::{check_cycles, collect_ids, Defs};
use crate::syntax::{attr, attr_from};
use crate::viewbox::{
    parse_preserve_aspect_ratio, parse_view_box, resolve_viewport, viewport_transform,
    PreserveAspectRatio,
};
use crate::xml::{self, XmlNode};

/// 文档里的一个元素。
#[derive(Clone, Debug, PartialEq)]
pub struct SvgNode {
    /// 本地标签名。
    pub tag: String,
    /// 属性（原文名，保留前缀）。
    pub attributes: Vec<(String, String)>,
    /// 层叠后的样式。
    pub style: ComputedStyle,
    /// 子元素。
    pub children: Vec<SvgNode>,
    /// 直属文本（`text` / `tspan` 的内容、`<style>` 的规则体）。
    pub text: String,
    /// 在文档树里的下标路径（根是空表）。
    pub path: Vec<usize>,
    /// 起始标签行号。
    pub line: u32,
    /// 起始标签列号。
    pub column: u32,
}

impl SvgNode {
    /// 取属性（原名优先，按本地名回退）。
    pub fn attribute(&self, name: &str) -> Option<&str> {
        attr_from(&self.attributes, name)
    }

    /// 是图形元素还是容器（`g` / `svg` / `a` / `use` / `switch`）。
    pub fn is_container(&self) -> bool {
        matches!(self.tag.as_str(), "svg" | "g" | "a" | "use" | "switch")
    }

    /// 是否只提供定义、不直接绘制（`defs` / 资源类元素 / 元信息）。
    pub fn is_definition_only(&self) -> bool {
        matches!(
            self.tag.as_str(),
            "defs"
                | "style"
                | "title"
                | "desc"
                | "metadata"
                | "script"
                | "symbol"
                | "linearGradient"
                | "radialGradient"
                | "pattern"
                | "marker"
                | "clipPath"
                | "mask"
                | "filter"
        )
    }
}

/// 一份解析好的 SVG 文档。
#[derive(Clone, Debug, PartialEq)]
pub struct SvgDocument {
    /// 根元素（通常是 `<svg>`）。
    pub root: SvgNode,
    /// `id` 表。
    pub defs: Defs,
    /// `viewBox`。
    pub view_box: Option<Rect2D>,
    /// 根元素 `width`。
    pub width: Option<Length>,
    /// 根元素 `height`。
    pub height: Option<Length>,
    /// 根元素 `preserveAspectRatio`。
    pub preserve: PreserveAspectRatio,
    /// 回退栈（`SvgEditable::undo` 用）。
    pub(crate) undo_stack: Vec<SvgDocument>,
}

impl SvgDocument {
    /// 解析 SVG 文本。
    pub fn parse(source: &str) -> Result<Self> {
        let document = xml::parse(source)?;
        let root_xml = document
            .children
            .first()
            .ok_or_else(|| SvgError::syntax(1, 1, "没有根元素"))?;
        if root_xml.name != "svg" {
            return Err(SvgError::invalid("root", root_xml.name.clone()));
        }
        let sheet = collect_stylesheet(root_xml)?;
        let ctx = LengthContext::default();
        let mut path = Vec::new();
        let root = build_tree(root_xml, &ComputedStyle::default(), &sheet, &ctx, &mut path)?;

        let view_box = match attr(root_xml, "viewBox") {
            Some(text) => Some(parse_view_box(text)?),
            None => None,
        };
        let width = match attr(root_xml, "width") {
            Some(text) => Some(Length::parse(text)?),
            None => None,
        };
        let height = match attr(root_xml, "height") {
            Some(text) => Some(Length::parse(text)?),
            None => None,
        };
        let preserve = match attr(root_xml, "preserveAspectRatio") {
            Some(text) => parse_preserve_aspect_ratio(text)?,
            None => PreserveAspectRatio::default(),
        };

        let mut document = Self {
            root,
            defs: Defs::default(),
            view_box,
            width,
            height,
            preserve,
            undo_stack: Vec::new(),
        };
        document.defs = collect_ids(&document.root);
        check_cycles(&document)?;
        Ok(document)
    }

    /// 按下标路径取元素。
    pub fn node_at(&self, path: &[usize]) -> Option<&SvgNode> {
        let mut node = &self.root;
        for index in path {
            node = node.children.get(*index)?;
        }
        Some(node)
    }

    /// 深度优先遍历（文档序）。
    pub fn walk(&self, visit: &mut impl FnMut(&SvgNode)) {
        fn each(node: &SvgNode, visit: &mut impl FnMut(&SvgNode)) {
            visit(node);
            for child in &node.children {
                each(child, visit);
            }
        }
        each(&self.root, visit);
    }

    /// 视口矩形：`width` / `height` / `viewBox` 三者互相补。
    pub fn viewport(&self, parent: Rect2D, ctx: &LengthContext) -> Result<Rect2D> {
        resolve_viewport(self.width, self.height, parent, self.view_box, ctx)
    }

    /// 「用户坐标系 → 视口坐标系」矩阵；没有 `viewBox` 时是单位阵。
    pub fn root_transform(&self, viewport: Rect2D) -> AffineTransform {
        match self.view_box {
            Some(view_box) => viewport_transform(view_box, viewport, self.preserve),
            None => AffineTransform::IDENTITY,
        }
    }

    /// 还能回退几次。
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }
}

fn build_tree(
    xml: &XmlNode,
    parent_style: &ComputedStyle,
    sheet: &StyleSheet,
    ctx: &LengthContext,
    path: &mut Vec<usize>,
) -> Result<SvgNode> {
    let style = compute_style(xml, parent_style, sheet, ctx)?;
    let mut node = SvgNode {
        tag: xml.name.clone(),
        attributes: xml.attributes.clone(),
        style: style.clone(),
        children: Vec::new(),
        text: xml.text.clone(),
        path: path.clone(),
        line: xml.line,
        column: xml.column,
    };
    for (index, child) in xml.children.iter().enumerate() {
        path.push(index);
        let built = build_tree(child, &style, sheet, ctx, path);
        path.pop();
        node.children.push(built?);
    }
    Ok(node)
}

fn collect_stylesheet(root: &XmlNode) -> Result<StyleSheet> {
    let mut text = String::new();
    fn gather(node: &XmlNode, text: &mut String) {
        if node.name == "style" {
            text.push_str(&node.text);
            text.push('\n');
        }
        for child in &node.children {
            gather(child, text);
        }
    }
    gather(root, &mut text);
    if text.trim().is_empty() {
        return Ok(StyleSheet::empty());
    }
    StyleSheet::parse(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Paint;

    #[test]
    fn parses_viewport_metadata_and_stylesheet() {
        let document = SvgDocument::parse(
            r##"<svg width="200" height="100" viewBox="0 0 10 10">
                 <style>rect { fill: #00ff00 }</style>
                 <rect id="r" width="10" height="10"/>
               </svg>"##,
        )
        .unwrap();
        assert!(
            (document
                .viewport(Rect2D::default(), &LengthContext::default())
                .unwrap()
                .width
                - 200.0)
                .abs()
                < 1e-9
        );
        let rect = document
            .defs
            .get("r")
            .map(|path| document.node_at(path))
            .unwrap();
        let rect = rect.unwrap();
        match &rect.style.fill {
            Some(Paint::Color(color)) => assert!(color.g > 0.5),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn node_paths_are_stable_keys() {
        let document = SvgDocument::parse("<svg><g><rect/></g></svg>").unwrap();
        assert_eq!(document.root.path, Vec::<usize>::new());
        let rect = document.node_at(&[0, 0]).unwrap();
        assert_eq!(rect.tag, "rect");
        assert_eq!(rect.path, vec![0, 0]);
    }

    #[test]
    fn style_is_inherited_down_the_tree() {
        let document = SvgDocument::parse(r##"<svg fill="#0000ff"><g><rect/></g></svg>"##).unwrap();
        let rect = document.node_at(&[0, 0]).unwrap();
        match &rect.style.fill {
            Some(Paint::Color(color)) => assert!(color.b > 0.5),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn rejects_non_svg_root() {
        assert!(SvgDocument::parse("<html/>").is_err());
    }
}
