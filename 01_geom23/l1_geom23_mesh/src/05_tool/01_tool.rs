//! 建模工具的统一形状（`网格.md` §7）。
//!
//! 所有工具遵循同一个流程：**预览 → 确认**。预览只算不改网格，确认后才真正修改。
//! 工具不直接改文档，落数据走调用方（`00_doc/00_契约.md` §6 `tool` 的口径）。

use crate::error::Result;
use crate::mesh::Mesh;
use crate::select::Selection;

/// 预览结果：只描述「确认后会变成什么」，不持有可变网格。
pub trait ToolPreview {
    /// 预览没有任何变化（工具在当前选择上不适用）。
    fn is_empty(&self) -> bool;
}

/// 骨架期的空预览。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmptyPreview;

impl ToolPreview for EmptyPreview {
    fn is_empty(&self) -> bool {
        true
    }
}

/// 一次工具确认后的产物：新建与被删的元素编号 + 新修订号。
///
/// 切刀一类工具靠 `created_edges` / `created_vertices` 把新元素交给编辑器加进选择集
/// （`网格.md` §7 末条）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolResult {
    /// 新建顶点。
    pub created_vertices: Vec<u32>,
    /// 新建边。
    pub created_edges: Vec<u32>,
    /// 新建面。
    pub created_faces: Vec<u32>,
    /// 被删顶点。
    pub removed_vertices: Vec<u32>,
    /// 被删边。
    pub removed_edges: Vec<u32>,
    /// 被删面。
    pub removed_faces: Vec<u32>,
    /// 修改后的网格修订号。
    pub revision: u64,
}

impl ToolResult {
    /// 只有修订号的空产物。
    #[must_use]
    pub fn new(revision: u64) -> Self {
        Self {
            revision,
            ..Self::default()
        }
    }

    /// 没动任何元素。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.created_vertices.is_empty()
            && self.created_edges.is_empty()
            && self.created_faces.is_empty()
            && self.removed_vertices.is_empty()
            && self.removed_edges.is_empty()
            && self.removed_faces.is_empty()
    }
}

/// 建模工具：预览不改网格，确认才写。
pub trait MeshTool {
    /// 工具参数（宽度、分段数、吸附方式等）。
    type Params;
    /// 预览类型。
    type Preview: ToolPreview;

    /// 只计算预览，不改 `mesh`。
    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview>;

    /// 真正修改网格；失败时必须保持 `mesh` 原样（`网格.md` §9 第一条）。
    fn apply(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<ToolResult>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_preview_is_empty() {
        assert!(EmptyPreview.is_empty());
    }

    #[test]
    fn fresh_tool_result_is_empty() {
        let result = ToolResult::new(7);
        assert!(result.is_empty());
        assert_eq!(result.revision, 7);
    }
}
