//! XML 解析（`svg.md` §4 `parser`）：手写扫描器，零第三方依赖。
//!
//! 只覆盖 SVG 需要的子集：元素、属性、文本、注释、CDATA、DOCTYPE（跳过）、
//! 处理指令（跳过）、命名空间前缀（标签名去前缀，属性保留原名并在查询时按本地名回退）。
//!
//! 宽容处与严格处：
//!
//! - 宽容：多余空白、单双引号、无引号属性值、`&nbsp;` 之外未识别的实体原样保留。
//! - 严格：标签必须成对（或自闭合）、属性名不能为空、嵌套超过 [`MAX_DEPTH`] 直接报错。
//! - 位置：行列都从 1 起，**列按字节计**（不做字符宽度推断），够定位就行。

use crate::error::{Result, SvgError};

/// 元素最大嵌套层数，防止恶意输入把栈打爆。
pub const MAX_DEPTH: u32 = 256;

/// 解析出的 XML 元素（纯数据，属性查询在 [`crate::syntax`]）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XmlNode {
    /// 本地名（已去命名空间前缀，`svg:rect` → `rect`）。
    pub name: String,
    /// 属性，保留原文名（含前缀）与文档顺序。
    pub attributes: Vec<(String, String)>,
    /// 子元素。
    pub children: Vec<XmlNode>,
    /// 直属文本（实体已解码、空白保留；CDATA 原样拼接）。
    pub text: String,
    /// 起始标签所在行（1 起）。
    pub line: u32,
    /// 起始标签所在列（1 起，按字节计）。
    pub column: u32,
}

impl XmlNode {
    /// 造一个空元素。
    pub fn new(name: impl Into<String>, line: u32, column: u32) -> Self {
        Self {
            name: name.into(),
            attributes: Vec::new(),
            children: Vec::new(),
            text: String::new(),
            line,
            column,
        }
    }
}

/// 取本地名：最后一个 `:` 之后的部分（没有前缀就是自己）。
pub fn local_name(name: &str) -> &str {
    match name.rfind(':') {
        Some(at) => &name[at + 1..],
        None => name,
    }
}

/// 解析一份完整 XML 文档，返回包着唯一根元素的 `#document` 节点。
pub fn parse(source: &str) -> Result<XmlNode> {
    let children = parse_fragment(source)?;
    if children.len() != 1 {
        return Err(SvgError::syntax(
            1,
            1,
            format!("需要恰好一个根元素，实际 {}", children.len()),
        ));
    }
    let mut doc = XmlNode::new("#document", 1, 1);
    doc.children = children;
    Ok(doc)
}

/// 解析一段 XML 片段，返回顶层元素序列（SVG 增量补丁会用到）。
pub fn parse_fragment(source: &str) -> Result<Vec<XmlNode>> {
    let mut scan = Scan::new(source);
    let (children, _text) = parse_content(&mut scan, None, 0)?;
    if children.is_empty() {
        return Err(SvgError::syntax(1, 1, "没有根元素"));
    }
    Ok(children)
}

/// 解码 XML 实体（`&lt;` / `&#65;` / `&#x41;`，未识别的原样保留）。
pub fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let decoded = after.find(';').and_then(|semi| {
            let entity = &after[..semi];
            let ch = match entity {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => entity.strip_prefix('#').and_then(decode_numeric),
            }?;
            Some((ch, semi))
        });
        match decoded {
            Some((ch, semi)) => {
                out.push(ch);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_numeric(text: &str) -> Option<char> {
    let code = match text.strip_prefix('x').or_else(|| text.strip_prefix('X')) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => text.parse::<u32>().ok()?,
    };
    char::from_u32(code)
}

/// 扫描器：按字节前进，维护行列。
struct Scan<'a> {
    src: &'a [u8],
    pos: usize,
    line: u32,
    column: u32,
}

impl<'a> Scan<'a> {
    fn new(source: &'a str) -> Self {
        let mut scan = Self {
            src: source.as_bytes(),
            pos: 0,
            line: 1,
            column: 1,
        };
        // 跳过 UTF-8 BOM
        if scan.src.starts_with(&[0xEF, 0xBB, 0xBF]) {
            for _ in 0..3 {
                scan.bump();
            }
        }
        scan
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        if byte == b'\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(byte)
    }

    fn starts_with(&self, pattern: &str) -> bool {
        self.src[self.pos..].starts_with(pattern.as_bytes())
    }

    fn skip_ws(&mut self) -> bool {
        let mut skipped = false;
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() {
                self.bump();
                skipped = true;
            } else {
                break;
            }
        }
        skipped
    }

    fn take_name(&mut self) -> String {
        let start = self.pos;
        while let Some(byte) = self.peek() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':' | b'.') {
                self.bump();
            } else {
                break;
            }
        }
        self.slice(start).to_string()
    }

    fn slice(&self, start: usize) -> &'a str {
        core::str::from_utf8(&self.src[start..self.pos]).unwrap_or_default()
    }

    /// 吃掉 `terminator` 之前的内容并返回它；到文件末尾就报错。
    fn take_until(&mut self, terminator: &str) -> Result<String> {
        let start = self.pos;
        loop {
            if self.peek().is_none() {
                return Err(SvgError::syntax(
                    self.line,
                    self.column,
                    format!("缺少结束标记 `{terminator}`"),
                ));
            }
            if self.starts_with(terminator) {
                let body = self.slice(start).to_string();
                for _ in 0..terminator.len() {
                    self.bump();
                }
                return Ok(body);
            }
            self.bump();
        }
    }
}

/// 解析元素内容，`closing` 为 `Some` 时必须遇到同名结束标签。
fn parse_content(
    scan: &mut Scan<'_>,
    closing: Option<&str>,
    depth: u32,
) -> Result<(Vec<XmlNode>, String)> {
    let mut children = Vec::new();
    let mut text = String::new();
    loop {
        if scan.peek().is_none() {
            return match closing {
                Some(tag) => Err(SvgError::syntax(
                    scan.line,
                    scan.column,
                    format!("元素 `<{tag}>` 未闭合"),
                )),
                None => Ok((children, text)),
            };
        }
        if scan.peek() != Some(b'<') {
            let start = scan.pos;
            while let Some(byte) = scan.peek() {
                if byte == b'<' {
                    break;
                }
                scan.bump();
            }
            text.push_str(&decode_entities(scan.slice(start)));
            continue;
        }

        if scan.starts_with("<!--") {
            for _ in 0..4 {
                scan.bump();
            }
            scan.take_until("-->")?;
            continue;
        }
        if scan.starts_with("<![CDATA[") {
            for _ in 0..9 {
                scan.bump();
            }
            let body = scan.take_until("]]>")?;
            text.push_str(&body);
            continue;
        }
        if scan.starts_with("<?") {
            for _ in 0..2 {
                scan.bump();
            }
            scan.take_until("?>")?;
            continue;
        }
        if scan.starts_with("<!") {
            skip_doctype(scan)?;
            continue;
        }

        if scan.starts_with("</") {
            let (line, column) = (scan.line, scan.column);
            scan.bump();
            scan.bump();
            let raw_name = scan.take_name();
            let name = local_name(&raw_name).to_string();
            scan.skip_ws();
            if scan.peek() != Some(b'>') {
                return Err(SvgError::syntax(line, column, "结束标签缺少 `>`"));
            }
            scan.bump();
            return match closing {
                Some(tag) if tag == name => Ok((children, text)),
                Some(tag) => Err(SvgError::syntax(
                    line,
                    column,
                    format!("结束标签 `</{name}>` 与 `<{tag}>` 不匹配"),
                )),
                None => Err(SvgError::syntax(
                    line,
                    column,
                    format!("多余的结束标签 `</{name}>`"),
                )),
            };
        }

        children.push(parse_element(scan, depth)?);
    }
}

fn parse_element(scan: &mut Scan<'_>, depth: u32) -> Result<XmlNode> {
    let (line, column) = (scan.line, scan.column);
    scan.bump(); // '<'
    let raw_name = scan.take_name();
    if raw_name.is_empty() {
        return Err(SvgError::syntax(line, column, "标签名为空"));
    }
    let name = local_name(&raw_name).to_string();
    let mut node = XmlNode::new(name.clone(), line, column);
    let mut self_closing = false;

    loop {
        scan.skip_ws();
        match scan.peek() {
            None => return Err(SvgError::syntax(line, column, format!("`<{name}>` 未结束"))),
            Some(b'>') => {
                scan.bump();
                break;
            }
            Some(b'/') => {
                scan.bump();
                if scan.peek() != Some(b'>') {
                    return Err(SvgError::syntax(
                        scan.line,
                        scan.column,
                        "自闭合标签缺少 `>`",
                    ));
                }
                scan.bump();
                self_closing = true;
                break;
            }
            Some(_) => {
                let (attr_line, attr_column) = (scan.line, scan.column);
                let attr_name = scan.take_name();
                if attr_name.is_empty() {
                    return Err(SvgError::syntax(attr_line, attr_column, "属性名非法"));
                }
                scan.skip_ws();
                let value = if scan.peek() == Some(b'=') {
                    scan.bump();
                    scan.skip_ws();
                    parse_attribute_value(scan)?
                } else {
                    String::new()
                };
                node.attributes.push((attr_name, value));
            }
        }
    }

    if !self_closing {
        if depth >= MAX_DEPTH {
            return Err(SvgError::syntax(
                line,
                column,
                format!("嵌套超过 {MAX_DEPTH} 层"),
            ));
        }
        let (children, text) = parse_content(scan, Some(&name), depth + 1)?;
        node.children = children;
        node.text = text;
    }
    Ok(node)
}

fn parse_attribute_value(scan: &mut Scan<'_>) -> Result<String> {
    match scan.peek() {
        Some(quote @ (b'"' | b'\'')) => {
            scan.bump();
            let start = scan.pos;
            loop {
                match scan.peek() {
                    None => {
                        return Err(SvgError::syntax(
                            scan.line,
                            scan.column,
                            "属性值缺少引号结束",
                        ))
                    }
                    Some(byte) if byte == quote => {
                        let raw = scan.slice(start).to_string();
                        scan.bump();
                        return Ok(decode_entities(&raw));
                    }
                    Some(_) => {
                        scan.bump();
                    }
                }
            }
        }
        _ => {
            let start = scan.pos;
            while let Some(byte) = scan.peek() {
                if byte.is_ascii_whitespace() || byte == b'>' || byte == b'/' {
                    break;
                }
                scan.bump();
            }
            Ok(decode_entities(scan.slice(start)))
        }
    }
}

fn skip_doctype(scan: &mut Scan<'_>) -> Result<()> {
    let (line, column) = (scan.line, scan.column);
    let mut bracket_depth = 0usize;
    loop {
        match scan.bump() {
            None => return Err(SvgError::syntax(line, column, "DOCTYPE 未结束")),
            Some(b'[') => bracket_depth += 1,
            Some(b']') => bracket_depth = bracket_depth.saturating_sub(1),
            Some(b'>') if bracket_depth == 0 => return Ok(()),
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_element_with_attributes_and_text() {
        let doc = parse(r#"<svg width="10"><text x='1'>hi &amp; bye</text></svg>"#).unwrap();
        let root = &doc.children[0];
        assert_eq!(root.name, "svg");
        assert_eq!(root.attributes[0], ("width".to_string(), "10".to_string()));
        assert_eq!(root.children[0].name, "text");
        assert_eq!(root.children[0].text, "hi & bye");
    }

    #[test]
    fn strips_namespace_prefix_from_tag_only() {
        let doc = parse(r##"<svg:svg xlink:href="#a"/>"##).unwrap();
        let root = &doc.children[0];
        assert_eq!(root.name, "svg");
        assert_eq!(root.attributes[0].0, "xlink:href");
    }

    #[test]
    fn skips_comments_doctype_and_pi() {
        let source = "<?xml version=\"1.0\"?><!-- hi --><!DOCTYPE svg [ <!ENTITY a \"b\"> ]><svg/>";
        let doc = parse(source).unwrap();
        assert_eq!(doc.children.len(), 1);
        assert_eq!(doc.children[0].name, "svg");
    }

    #[test]
    fn cdata_is_kept_verbatim() {
        let doc = parse("<svg><![CDATA[<b>&amp;</b>]]></svg>").unwrap();
        assert_eq!(doc.children[0].text, "<b>&amp;</b>");
    }

    #[test]
    fn unclosed_element_reports_position() {
        let err = parse("<svg>\n  <g>\n</svg>").unwrap_err();
        match err {
            SvgError::Syntax { message, .. } => assert!(message.contains("`<g>`")),
            other => panic!("unexpected {other}"),
        }
    }

    #[test]
    fn numeric_entities_decode() {
        assert_eq!(decode_entities("&#65;&#x42;"), "AB");
        assert_eq!(decode_entities("&unknown;"), "&unknown;");
    }
}
