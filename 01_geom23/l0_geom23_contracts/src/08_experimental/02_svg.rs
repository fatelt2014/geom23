//! SVG 契约（Experimental，`00_doc/00_契约.md` §7）。
//!
//! 要点：`SvgEditable{apply, undo}` + `SvgDiffSummary`——增量编辑而非整树重建。
//! DOM 模型由 `geom23_svg` 私有持有，契约层只给编辑入口与 diff 汇总。

use crate::error::Result;

/// 一次增量编辑的影响面。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SvgDiffSummary {
    /// 新增节点数。
    pub added: u32,
    /// 删除节点数。
    pub removed: u32,
    /// 修改节点数。
    pub changed: u32,
}

impl SvgDiffSummary {
    /// 是否没有实质变化（可用于跳过重绘）。
    pub const fn is_empty(&self) -> bool {
        self.added == 0 && self.removed == 0 && self.changed == 0
    }
}

/// 可增量编辑的 SVG 文档。
pub trait SvgEditable {
    /// 应用一次增量编辑（SVG 片段或补丁字节）；解析失败返回 `Unsupported`。
    fn apply(&mut self, edit: &[u8]) -> Result<SvgDiffSummary>;

    /// 回退最近一次增量编辑。
    fn undo(&mut self) -> Result<SvgDiffSummary>;
}
