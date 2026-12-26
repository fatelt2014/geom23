//! 文字元素的结构描述（`svg.md` §4 `text`、§7）。
//!
//! 本层只回答「文字在哪、分几段、锚点是什么、是不是沿路径」；**排版、换行与字形选择归
//! `geom23_text`**，所以这里不做任何度量。`x` / `y` / `dx` / `dy` 保持 [`Length`] 原样，
//! 单位换算交给消费方按自己的字号上下文做。

use crate::error::{Result, SvgError};
use crate::length::Length;
use crate::node::SvgNode;
use crate::paint::Reference;
use crate::syntax::parse_number_list;

/// 文本锚点。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAnchor {
    /// 起点对齐（默认）。
    #[default]
    Start,
    /// 中点对齐。
    Middle,
    /// 终点对齐。
    End,
}

/// `textPath` 的排布方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextPathMethod {
    /// 逐字形沿路径旋转（默认）。
    #[default]
    Align,
    /// 只拉伸不移除。
    Stretch,
}

/// `textPath` 挂在路径的哪一侧。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextPathSide {
    /// 左侧（默认）。
    #[default]
    Left,
    /// 右侧。
    Right,
}

/// `<textPath>` 的描述。
#[derive(Clone, Debug, PartialEq)]
pub struct TextPath {
    /// 指向路径元素的引用。
    pub href: Reference,
    /// `startOffset`。
    pub start_offset: Length,
    /// `method`。
    pub method: TextPathMethod,
    /// `side`。
    pub side: TextPathSide,
}

/// 一段文字（`text` 或 `tspan`）。
#[derive(Clone, Debug, PartialEq)]
pub struct TextChunk {
    /// 直属文本。
    pub content: String,
    /// 每个字形的绝对 X（空表表示沿用前一段的推进）。
    pub x: Vec<Length>,
    /// 每个字形的绝对 Y。
    pub y: Vec<Length>,
    /// 每个字形的相对位移 X。
    pub dx: Vec<Length>,
    /// 每个字形的相对位移 Y。
    pub dy: Vec<Length>,
    /// 每个字形的旋转（角度制）。
    pub rotate: Vec<f64>,
    /// 锚点。
    pub anchor: TextAnchor,
    /// 子 `tspan`。
    pub spans: Vec<TextChunk>,
    /// 是否挂在路径上。
    pub text_path: Option<TextPath>,
}

/// 解析 `<text>` 或 `<tspan>`。
pub fn parse(node: &SvgNode) -> Result<TextChunk> {
    let mut spans = Vec::new();
    let mut text_path = None;
    for child in &node.children {
        match child.tag.as_str() {
            "tspan" => spans.push(parse(child)?),
            "textPath" => text_path = Some(parse_text_path(child)?),
            _ => {}
        }
    }
    Ok(TextChunk {
        content: node.text.clone(),
        x: lengths_of(node, "x")?,
        y: lengths_of(node, "y")?,
        dx: lengths_of(node, "dx")?,
        dy: lengths_of(node, "dy")?,
        rotate: match node.attribute("rotate") {
            Some(text) => parse_number_list(text)?,
            None => Vec::new(),
        },
        anchor: match node.attribute("text-anchor") {
            Some("middle") => TextAnchor::Middle,
            Some("end") => TextAnchor::End,
            Some("start") | None => TextAnchor::Start,
            Some(other) => return Err(SvgError::invalid("text-anchor", other)),
        },
        spans,
        text_path,
    })
}

fn parse_text_path(node: &SvgNode) -> Result<TextPath> {
    let href = node
        .attribute("href")
        .and_then(Reference::parse)
        .ok_or(SvgError::MissingAttribute("href"))?;
    Ok(TextPath {
        href,
        start_offset: match node.attribute("startOffset") {
            Some(text) => Length::parse(text)?,
            None => Length::zero(),
        },
        method: match node.attribute("method") {
            Some("stretch") => TextPathMethod::Stretch,
            Some("align") | None => TextPathMethod::Align,
            Some(other) => return Err(SvgError::invalid("method", other)),
        },
        side: match node.attribute("side") {
            Some("right") => TextPathSide::Right,
            Some("left") | None => TextPathSide::Left,
            Some(other) => return Err(SvgError::invalid("side", other)),
        },
    })
}

/// 解析一串长度（逗号或空白分隔）。
pub fn parse_lengths(text: &str) -> Result<Vec<Length>> {
    let mut out = Vec::new();
    for part in text.split(|c: char| c == ',' || c.is_whitespace()) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        out.push(Length::parse(part)?);
    }
    Ok(out)
}

fn lengths_of(node: &SvgNode, name: &'static str) -> Result<Vec<Length>> {
    match node.attribute(name) {
        Some(text) => parse_lengths(text),
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::SvgDocument;

    fn element(source: &str, path: &[usize]) -> SvgNode {
        let document = SvgDocument::parse(source).unwrap();
        document.node_at(path).cloned().expect("节点存在")
    }

    fn text_node(source: &str, path: &[usize]) -> SvgNode {
        element(source, path)
    }

    #[test]
    fn parses_text_with_tspans_and_anchor() {
        let node = text_node(
            r#"<svg><text x="10 20" y="30" text-anchor="middle">hi<tspan dx="2">there</tspan></text></svg>"#,
            &[0],
        );
        let chunk = parse(&node).unwrap();
        assert_eq!(chunk.content, "hi");
        assert_eq!(chunk.x.len(), 2);
        assert_eq!(chunk.anchor, TextAnchor::Middle);
        assert_eq!(chunk.spans.len(), 1);
        assert_eq!(chunk.spans[0].content, "there");
    }

    #[test]
    fn parses_text_path_geometry_description() {
        let node = text_node(
            r##"<svg><text><textPath href="#curve" startOffset="25%" side="right">go</textPath></text></svg>"##,
            &[0],
        );
        let chunk = parse(&node).unwrap();
        let path = chunk.text_path.unwrap();
        assert_eq!(path.href.id, "curve");
        assert_eq!(path.start_offset.value, 25.0);
        assert_eq!(path.side, TextPathSide::Right);
    }

    #[test]
    fn text_path_requires_href() {
        let node = text_node("<svg><text><textPath>go</textPath></text></svg>", &[0]);
        assert!(matches!(
            parse(&node),
            Err(SvgError::MissingAttribute("href"))
        ));
    }

    #[test]
    fn length_lists_tolerate_commas() {
        let lengths = parse_lengths("1, 2  3").unwrap();
        assert_eq!(lengths.len(), 3);
    }
}
