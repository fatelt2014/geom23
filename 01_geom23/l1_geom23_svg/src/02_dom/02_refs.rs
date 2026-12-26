//! `id` 表与引用（`svg.md` §4 `dom`、§6.5）。
//!
//! 引用面：`use` / `href`、渐变与图案、蒙版、裁剪、滤镜、`marker`。成环一律拒绝并报错，
//! **不递归展开**（`svg.md` §6.5）；展开由 [`crate::builder`] 在组装场景时按需做。

use std::collections::HashMap;

use crate::error::{Result, SvgError};
use crate::node::{SvgDocument, SvgNode};
use crate::paint::{Paint, Reference};

/// `id` → 下标路径 的表，按文档序保存。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Defs {
    entries: Vec<(String, Vec<usize>)>,
}

impl Defs {
    /// 查一个 `id` 对应的下标路径。
    pub fn get(&self, id: &str) -> Option<&[usize]> {
        self.entries
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, path)| path.as_slice())
    }

    /// 条目数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 全部 `id`（文档序）。
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(id, _)| id.as_str())
    }

    /// 遍历 `id` 与路径。
    pub fn entries(&self) -> impl Iterator<Item = (&str, &[usize])> {
        self.entries
            .iter()
            .map(|(id, path)| (id.as_str(), path.as_slice()))
    }

    /// 插入一条；重复 `id` 保留第一个（与浏览器的 `getElementById` 一致）。
    pub fn insert(&mut self, id: String, path: Vec<usize>) {
        if self.get(&id).is_none() {
            self.entries.push((id, path));
        }
    }
}

/// 收集整棵树的 `id`。
pub fn collect_ids(root: &SvgNode) -> Defs {
    let mut defs = Defs::default();
    fn each(node: &SvgNode, defs: &mut Defs) {
        if let Some(id) = node.attribute("id") {
            let id = id.trim();
            if !id.is_empty() {
                defs.insert(id.to_string(), node.path.clone());
            }
        }
        for child in &node.children {
            each(child, defs);
        }
    }
    each(root, &mut defs);
    defs
}

/// 一个元素引用了哪些 `id`（去重、保持出现顺序）。
pub fn references_of(node: &SvgNode) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |id: &str| {
        let id = id.trim();
        if !id.is_empty() && !out.iter().any(|existing| existing == id) {
            out.push(id.to_string());
        }
    };
    if let Some(href) = node.attribute("href") {
        if let Some(reference) = Reference::parse(href) {
            push(&reference.id);
        }
    }
    let style = &node.style;
    for paint in [style.fill.as_ref(), style.stroke.as_ref()]
        .into_iter()
        .flatten()
    {
        if let Paint::Url(reference) = paint {
            push(&reference.id);
        }
    }
    for reference in [
        style.clip_path.as_ref(),
        style.mask.as_ref(),
        style.filter.as_ref(),
        style.marker_start.as_ref(),
        style.marker_mid.as_ref(),
        style.marker_end.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        push(&reference.id);
    }
    out
}

/// 检查引用成环。
pub fn check_cycles(document: &SvgDocument) -> Result<()> {
    let mut edges: Vec<(&str, Vec<String>)> = Vec::new();
    for (id, path) in document.defs.entries() {
        let Some(node) = document.node_at(path) else {
            continue;
        };
        edges.push((id, references_of(node)));
    }
    let index: HashMap<&str, usize> = edges
        .iter()
        .enumerate()
        .map(|(position, (id, _))| (*id, position))
        .collect();
    let mut state = vec![0u8; edges.len()];
    for start in 0..edges.len() {
        visit(start, &edges, &index, &mut state)?;
    }
    Ok(())
}

fn visit(
    current: usize,
    edges: &[(&str, Vec<String>)],
    index: &HashMap<&str, usize>,
    state: &mut Vec<u8>,
) -> Result<()> {
    match state[current] {
        1 => return Err(SvgError::CyclicReference(edges[current].0.to_string())),
        2 => return Ok(()),
        _ => {}
    }
    state[current] = 1;
    for target in &edges[current].1 {
        if let Some(next) = index.get(target.as_str()) {
            visit(*next, edges, index, state)?;
        }
    }
    state[current] = 2;
    Ok(())
}

/// 按 `id` 找元素，找不到就报 [`SvgError::UnknownReference`]。
pub fn resolve<'a>(document: &'a SvgDocument, id: &str) -> Result<&'a SvgNode> {
    let path = document
        .defs
        .get(id)
        .ok_or_else(|| SvgError::UnknownReference(id.to_string()))?;
    document
        .node_at(path)
        .ok_or_else(|| SvgError::UnknownReference(id.to_string()))
}

/// 把「元素内子下标」拼成绝对下标路径（图案 / 标记 / 裁剪 / 蒙版的内容定位）。
pub fn child_paths(base: &[usize], count: usize) -> Vec<Vec<usize>> {
    (0..count)
        .map(|index| {
            let mut path = base.to_vec();
            path.push(index);
            path
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_collected_in_document_order() {
        let document =
            SvgDocument::parse(r##"<svg><rect id="a"/><g><circle id="b"/></g></svg>"##).unwrap();
        let ids: Vec<&str> = document.defs.ids().collect();
        assert_eq!(ids, vec!["a", "b"]);
        assert_eq!(document.defs.get("b"), Some([1, 0].as_slice()));
    }

    #[test]
    fn references_include_use_href_and_paints() {
        let document = SvgDocument::parse(
            r##"<svg>
                 <defs><linearGradient id="g"/><path id="p"/></defs>
                 <use href="#p" fill="url(#g)"/>
               </svg>"##,
        )
        .unwrap();
        let use_node = document.node_at(&[1]).unwrap();
        let refs = references_of(use_node);
        assert!(refs.contains(&"p".to_string()));
        assert!(refs.contains(&"g".to_string()));
    }

    #[test]
    fn cycles_are_rejected() {
        let error = SvgDocument::parse(
            r##"<svg>
                 <defs><path id="a" clip-path="url(#b)"/><path id="b" clip-path="url(#a)"/></defs>
               </svg>"##,
        )
        .unwrap_err();
        assert!(matches!(error, SvgError::CyclicReference(_)));
    }

    #[test]
    fn self_reference_is_a_cycle() {
        let error =
            SvgDocument::parse(r##"<svg><g id="loop" fill="url(#loop)"/></svg>"##).unwrap_err();
        assert!(matches!(error, SvgError::CyclicReference(_)));
    }

    #[test]
    fn resolve_reports_unknown_id() {
        let document = SvgDocument::parse("<svg/>").unwrap();
        assert!(matches!(
            resolve(&document, "missing"),
            Err(SvgError::UnknownReference(_))
        ));
    }
}
