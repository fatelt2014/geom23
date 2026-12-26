//! 组装 2D 场景（`svg.md` §4 `builder`、§5、§12 四期）。
//!
//! 按文档序把可绘制元素摊平成 [`Scene::nodes`]：每个节点带
//! **几何（路径或文字描述）+ 计算样式 + 累计变换**，不含任何已渲染像素（`svg.md` §5）。
//!
//! - 容器（`svg` / `g` / `a` / `switch`）与图形元素都按文档序出节点，顺序即绘制顺序；
//! - `use` 在这里展开：解析 `href`、叠加 `x`/`y` 平移，然后按引用目标重走一遍；
//! - `defs` / 资源类元素 / 元信息不出节点；`display="none"` 连子树一起跳过；
//! - `image` 涉及外部资源，归 `geom23_io`，本层跳过（不报错也不伪造）。
//!
//! [`SvgEditable`] 的 `apply` 接受一份完整 SVG 文本（补丁格式契约层还没定），先做
//! 「解析 + 结构 diff + 压栈」，保证 `undo` 与 `SvgDiffSummary` 可用；真正的增量补丁等
//! 契约补出格式后再替换这一步。

use std::collections::BTreeMap;

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::error::{ContractError, Result as ContractResult};
use geom23_contracts::space::AffineTransform;
use geom23_contracts::svg::{SvgDiffSummary, SvgEditable};

use crate::cascade::ComputedStyle;
use crate::error::{Result, SvgError};
use crate::length::{Length, LengthContext};
use crate::node::{SvgDocument, SvgNode};
use crate::paint::Reference;
use crate::path::{Path, SubPath};
use crate::refs;
use crate::shapes;
use crate::syntax::{mul, translate};
use crate::text::{self, TextChunk};

/// 节点几何。
#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    /// 纯容器（`g` / `svg` / `a`），没有自己的图元。
    Group,
    /// 路径几何（基本形状已转成路径）。
    Path(Path),
    /// 文字结构描述（排版归 `geom23_text`）。
    Text(TextChunk),
}

/// 场景里的一个节点。
#[derive(Clone, Debug, PartialEq)]
pub struct SceneNode {
    /// 在文档树里的下标路径。
    pub source: Vec<usize>,
    /// 来源标签名（`rect` / `path` / `text` …）。
    pub tag: String,
    /// 几何。
    pub geometry: Geometry,
    /// 计算样式。
    pub style: ComputedStyle,
    /// 累计到根的变换（含本元素 `transform`）。
    pub transform: AffineTransform,
}

/// 组装后的 2D 场景。
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// 节点序列，文档序即绘制序。
    pub nodes: Vec<SceneNode>,
    /// 文档 `viewBox`。
    pub view_box: Option<Rect2D>,
    /// 视口矩形。
    pub viewport: Rect2D,
    /// 「用户坐标系 → 视口」矩阵。
    pub transform: AffineTransform,
}

/// 组装场景：百分比按视口宽度取参考（`svg.md` §6.1）。
pub fn build(document: &SvgDocument, viewport: Rect2D) -> Result<Scene> {
    let ctx = LengthContext::default().with_base(viewport.width);
    build_with_context(document, viewport, &ctx)
}

/// 组装场景，百分比参考由调用方给（宽、高、对角线各自不同时用这个入口）。
pub fn build_with_context(
    document: &SvgDocument,
    viewport: Rect2D,
    ctx: &LengthContext,
) -> Result<Scene> {
    let root_transform = document.root_transform(viewport);
    let mut nodes = Vec::new();
    walk(document, &document.root, root_transform, ctx, 0, &mut nodes)?;
    Ok(Scene {
        nodes,
        view_box: document.view_box,
        viewport,
        transform: root_transform,
    })
}

/// `use` 展开的最大深度，防止引用链把栈拉爆（成环已在 [`crate::refs`] 拒绝）。
pub const MAX_USE_DEPTH: u32 = 32;

fn walk(
    document: &SvgDocument,
    node: &SvgNode,
    parent: AffineTransform,
    ctx: &LengthContext,
    depth: u32,
    out: &mut Vec<SceneNode>,
) -> Result<()> {
    if !node.style.display || node.is_definition_only() {
        return Ok(());
    }
    let transform = mul(node.style.transform, parent);

    if node.tag == "use" {
        if depth >= MAX_USE_DEPTH {
            return Err(SvgError::Unsupported("use 展开深度超限（引用链过长）"));
        }
        let reference = node
            .attribute("href")
            .and_then(Reference::parse)
            .ok_or(SvgError::MissingAttribute("href"))?;
        let target = refs::resolve(document, &reference.id)?;
        let x = length_attr(node, "x", 0.0, ctx)?;
        let y = length_attr(node, "y", 0.0, ctx)?;
        let shifted = mul(translate(x, y), transform);
        return walk(document, target, shifted, ctx, depth + 1, out);
    }

    if node.tag == "image" {
        // 外部资源归 io；这里既不报错也不伪造一份几何。
        return Ok(());
    }

    let geometry = match node.tag.as_str() {
        "svg" | "g" | "a" | "switch" => Geometry::Group,
        "rect" => Geometry::Path(rect_of(node, ctx)?),
        "circle" => Geometry::Path(circle_of(node, ctx)?),
        "ellipse" => Geometry::Path(ellipse_of(node, ctx)?),
        "line" => Geometry::Path(line_of(node, ctx)?),
        "polyline" => Geometry::Path(polyline_of(node, false)?),
        "polygon" => Geometry::Path(polyline_of(node, true)?),
        "path" => Geometry::Path(path_of(node)?),
        "text" => Geometry::Text(text::parse(node)?),
        _ => {
            // 不认识的元素按标准忽略，只递归子节点。
            for child in &node.children {
                walk(document, child, transform, ctx, depth, out)?;
            }
            return Ok(());
        }
    };

    out.push(SceneNode {
        source: node.path.clone(),
        tag: node.tag.clone(),
        geometry,
        style: node.style.clone(),
        transform,
    });
    for child in &node.children {
        walk(document, child, transform, ctx, depth, out)?;
    }
    Ok(())
}

fn length_attr(node: &SvgNode, name: &str, fallback: f64, ctx: &LengthContext) -> Result<f64> {
    match node.attribute(name) {
        Some(text) => Length::parse(text)?.user_units(ctx),
        None => Ok(fallback),
    }
}

fn number_list(node: &SvgNode, name: &str) -> Result<Vec<Point2D>> {
    let Some(text) = node.attribute(name) else {
        return Ok(Vec::new());
    };
    let values = crate::syntax::parse_number_list(text)?;
    if values.len() % 2 != 0 {
        return Err(SvgError::invalid("points", text.trim()));
    }
    Ok(values
        .chunks(2)
        .map(|pair| Point2D {
            x: pair[0],
            y: pair[1],
        })
        .collect())
}

fn rect_of(node: &SvgNode, ctx: &LengthContext) -> Result<Path> {
    let x = length_attr(node, "x", 0.0, ctx)?;
    let y = length_attr(node, "y", 0.0, ctx)?;
    let width = length_attr(node, "width", 0.0, ctx)?;
    let height = length_attr(node, "height", 0.0, ctx)?;
    let rx = length_attr(node, "rx", 0.0, ctx)?;
    let ry = length_attr(node, "ry", 0.0, ctx)?;
    let corner = if rx > 0.0 || ry > 0.0 {
        Some(if ry > 0.0 { (rx, ry) } else { (rx, rx) })
    } else {
        None
    };
    Ok(shapes::rect(x, y, width, height, corner))
}

fn circle_of(node: &SvgNode, ctx: &LengthContext) -> Result<Path> {
    let cx = length_attr(node, "cx", 0.0, ctx)?;
    let cy = length_attr(node, "cy", 0.0, ctx)?;
    let r = length_attr(node, "r", 0.0, ctx)?;
    Ok(shapes::circle(cx, cy, r))
}

fn ellipse_of(node: &SvgNode, ctx: &LengthContext) -> Result<Path> {
    let cx = length_attr(node, "cx", 0.0, ctx)?;
    let cy = length_attr(node, "cy", 0.0, ctx)?;
    let rx = length_attr(node, "rx", 0.0, ctx)?;
    let ry = length_attr(node, "ry", 0.0, ctx)?;
    Ok(shapes::ellipse(cx, cy, rx, ry))
}

fn line_of(node: &SvgNode, ctx: &LengthContext) -> Result<Path> {
    let x1 = length_attr(node, "x1", 0.0, ctx)?;
    let y1 = length_attr(node, "y1", 0.0, ctx)?;
    let x2 = length_attr(node, "x2", 0.0, ctx)?;
    let y2 = length_attr(node, "y2", 0.0, ctx)?;
    Ok(shapes::line(
        Point2D { x: x1, y: y1 },
        Point2D { x: x2, y: y2 },
    ))
}

fn polyline_of(node: &SvgNode, closed: bool) -> Result<Path> {
    Ok(shapes::polyline(&number_list(node, "points")?, closed))
}

fn path_of(node: &SvgNode) -> Result<Path> {
    let Some(text) = node.attribute("d") else {
        return Ok(Path {
            subpaths: Vec::<SubPath>::new(),
        });
    };
    let commands = crate::pathdata::parse_d(text)?;
    Path::from_commands(&commands)
}

fn fingerprint(document: &SvgDocument) -> BTreeMap<Vec<usize>, (String, String)> {
    let mut map = BTreeMap::new();
    document.walk(&mut |node| {
        let attributes = node
            .attributes
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join(";");
        map.insert(node.path.clone(), (node.tag.clone(), attributes));
    });
    map
}

fn diff(lhs: &SvgDocument, rhs: &SvgDocument) -> SvgDiffSummary {
    let before = fingerprint(lhs);
    let after = fingerprint(rhs);
    let mut summary = SvgDiffSummary::default();
    for (path, entry) in &after {
        match before.get(path) {
            None => summary.added += 1,
            Some(previous) if previous != entry => summary.changed += 1,
            Some(_) => {}
        }
    }
    for path in before.keys() {
        if !after.contains_key(path) {
            summary.removed += 1;
        }
    }
    summary
}

impl SvgEditable for SvgDocument {
    fn apply(&mut self, edit: &[u8]) -> ContractResult<SvgDiffSummary> {
        let text = core::str::from_utf8(edit)
            .map_err(|_| ContractError::Backend("svg 补丁不是合法 UTF-8".to_string()))?;
        let next = SvgDocument::parse(text).map_err(ContractError::from)?;
        let summary = diff(self, &next);
        let previous = core::mem::replace(self, next);
        self.undo_stack.push(previous);
        Ok(summary)
    }

    fn undo(&mut self) -> ContractResult<SvgDiffSummary> {
        let Some(previous) = self.undo_stack.pop() else {
            return Ok(SvgDiffSummary::default());
        };
        let summary = diff(self, &previous);
        // 弹回来的那份自带更早的历史栈，直接整体替换即可多级回退
        *self = previous;
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport() -> Rect2D {
        Rect2D {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
        }
    }

    #[test]
    fn document_order_is_paint_order() {
        let document =
            SvgDocument::parse("<svg><rect width='10' height='10'/><circle r='5'/></svg>").unwrap();
        let scene = build(&document, viewport()).unwrap();
        let tags: Vec<&str> = scene.nodes.iter().map(|node| node.tag.as_str()).collect();
        assert_eq!(tags, vec!["svg", "rect", "circle"]);
    }

    #[test]
    fn group_transform_accumulates_to_children() {
        let document = SvgDocument::parse(
            "<svg><g transform='translate(10,20)'><rect transform='translate(1,2)'/></g></svg>",
        )
        .unwrap();
        let scene = build(&document, viewport()).unwrap();
        let rect = scene.nodes.iter().find(|node| node.tag == "rect").unwrap();
        let origin = crate::syntax::apply(&rect.transform, Point2D { x: 0.0, y: 0.0 });
        assert!((origin.x - 11.0).abs() < 1e-9 && (origin.y - 22.0).abs() < 1e-9);
    }

    #[test]
    fn use_is_expanded_with_its_offset() {
        let document = SvgDocument::parse(
            "<svg><defs><rect id='r' width='4' height='4'/></defs><use href='#r' x='5' y='6'/></svg>",
        )
        .unwrap();
        let scene = build(&document, viewport()).unwrap();
        let rect = scene.nodes.iter().find(|node| node.tag == "rect").unwrap();
        let origin = crate::syntax::apply(&rect.transform, Point2D { x: 0.0, y: 0.0 });
        assert!((origin.x - 5.0).abs() < 1e-9 && (origin.y - 6.0).abs() < 1e-9);
        // defs 里的原件不出节点，只出 use 展开后的那一份
        assert_eq!(
            scene.nodes.iter().filter(|node| node.tag == "rect").count(),
            1
        );
    }

    #[test]
    fn display_none_skips_subtree_and_definitions_are_not_drawn() {
        let document = SvgDocument::parse(
            "<svg><defs><rect id='r'/></defs><g display='none'><circle r='1'/></g></svg>",
        )
        .unwrap();
        let scene = build(&document, viewport()).unwrap();
        assert!(scene.nodes.iter().all(|node| node.tag != "circle"));
        assert!(scene.nodes.iter().all(|node| node.tag != "rect"));
    }

    #[test]
    fn viewbox_maps_into_viewport() {
        let document =
            SvgDocument::parse("<svg viewBox='0 0 10 10'><rect width='10' height='10'/></svg>")
                .unwrap();
        let scene = build(&document, viewport()).unwrap();
        // 10×10 塞进 200×100：等比 10 倍、水平居中（左右各留 50），右下角落在 (150, 100)
        let corner = crate::syntax::apply(&scene.transform, Point2D { x: 10.0, y: 10.0 });
        assert!((corner.x - 150.0).abs() < 1e-9, "corner.x = {}", corner.x);
        assert!((corner.y - 100.0).abs() < 1e-9, "corner.y = {}", corner.y);
    }

    #[test]
    fn shapes_become_paths() {
        let document = SvgDocument::parse(
            "<svg><rect width='10' height='10'/><polygon points='0 0 10 0 10 10'/></svg>",
        )
        .unwrap();
        let scene = build(&document, viewport()).unwrap();
        for node in &scene.nodes[1..] {
            assert!(matches!(node.geometry, Geometry::Path(_)));
        }
    }

    #[test]
    fn apply_reports_diff_and_undo_restores() {
        let mut document = SvgDocument::parse("<svg><rect/></svg>").unwrap();
        let summary = document
            .apply(b"<svg><rect/><circle/></svg>")
            .expect("apply");
        assert_eq!(summary.added, 1);
        assert_eq!(summary.removed, 0);
        assert_eq!(document.root.children.len(), 2);

        let undo = document.undo().expect("undo");
        assert_eq!(undo.removed, 1);
        assert_eq!(document.root.children.len(), 1);
    }

    #[test]
    fn apply_rejects_non_utf8_and_keeps_document() {
        let mut document = SvgDocument::parse("<svg/>").unwrap();
        assert!(document.apply(&[0xFF, 0xFE]).is_err());
        assert_eq!(document.root.tag, "svg");
    }
}
