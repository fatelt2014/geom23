//! 排版结果的数据模型（`文本.md` §5 `Layout` / `Line` / `PlacedRun`，另加竖排列模型）。
//!
//! 坐标口径（§7.1）：**横排原点在文字块左上，Y 向下**；`Line::top` 是行盒上沿、
//! `Line::baseline` 是基线 y、`Line::height` 是行盒高。
//!
//! **竖排**按协作看板 2026-12-25 裁定：新增 [`Column`] 与 [`Line`] 并存（不把 `Line` 的宽高对调），
//! 原点在文字块**右上**、列从右到左（`Column::left ≤ 0`、第一列贴右边界 `left + width = 0`），
//! `Column::baseline` 是竖线 x，列内字形按 [`Column::vertical_advance`] 向下推进；
//! 字体没有 `vmtx` 时按 [`EM_ADVANCE_RATIO`] 的 em 推进兜底（不拿水平 `hmtx` 冒充竖排）。
//! [`VerticalLayout`] 只是列的容器（`locate` 找列、`bounds` 以最左列左沿为 x）；
//! 排版本身（`layout_with`）对 `paragraph.vertical` 仍显式 `Unsupported`，等竖向变体与竖排命中接上。
//!
//! 相对 `文本.md` §5 的补充：`Line` 多了 `top` 与 `height`，`PlacedRun` 多了 `size`。
//! 文档只列 `runs` / `baseline` / `width`，但 §8 的 `line_bounds` 与光标高度
//! 都要行盒上下沿，本层补齐这两个字段（语义仍是行盒，不改文档字段含义）；
//! `size` 是画字形轮廓（[`crate::outline::glyph_outline`]）必须的字号，
//! 整形结果里只有推进量、没有字号，故随段一起带上。

use geom23_contracts::base::Rect2D;

use crate::shaping::GlyphRun;

/// 摆在行内的一段文字（`文本.md` §5）。
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedRun {
    /// 字形序列。
    pub run: GlyphRun,
    /// 本段原点的文字块坐标（横排即本段起点的基线位置）。
    pub origin: [f64; 2],
    /// 本段字号（pt），画轮廓用（补充字段，见模块注释）。
    pub size: f64,
}

impl PlacedRun {
    /// 建一段。
    pub fn new(run: GlyphRun, origin: [f64; 2], size: f64) -> Self {
        Self { run, origin, size }
    }
}

/// 一行排好的文字（`文本.md` §5）。
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// 行内各段，按显示顺序。
    pub runs: Vec<PlacedRun>,
    /// 基线 y。
    pub baseline: f64,
    /// 行宽（pt）。
    pub width: f64,
    /// 行盒上沿 y（补充字段，见模块注释）。
    pub top: f64,
    /// 行盒高（补充字段，见模块注释）。
    pub height: f64,
}

impl Line {
    /// 建一行。
    pub fn new(top: f64, height: f64, baseline: f64, runs: Vec<PlacedRun>, width: f64) -> Self {
        Self {
            runs,
            baseline,
            width,
            top,
            height,
        }
    }

    /// 空行（只有行高，没有段）。
    pub fn empty(top: f64, height: f64, baseline: f64) -> Self {
        Self::new(top, height, baseline, Vec::new(), 0.0)
    }

    /// 本行覆盖的字节区间 `[起, 止)`。
    pub fn cluster_span(&self) -> Option<(u32, u32)> {
        let mut span: Option<(u32, u32)> = None;
        for placed in &self.runs {
            for glyph in &placed.run.glyphs {
                let cluster = glyph.cluster;
                span = Some(match span {
                    Some((start, end)) => (start.min(cluster), end.max(cluster)),
                    None => (cluster, cluster),
                });
            }
        }
        span
    }

    /// 某个字节偏移对应的光标 x；偏移落在行尾之后时返回 `None`。
    pub fn cluster_x(&self, cluster: u32) -> Option<f64> {
        for placed in &self.runs {
            let mut x = placed.origin[0];
            for glyph in &placed.run.glyphs {
                if glyph.cluster == cluster {
                    return Some(x + glyph.offset[0]);
                }
                x += glyph.advance[0];
            }
        }
        None
    }

    /// 行盒矩形。
    pub fn rect(&self) -> Rect2D {
        Rect2D {
            x: 0.0,
            y: self.top,
            width: self.width,
            height: self.height,
        }
    }
}

/// 一列排好的竖排文字（`文本.md` §7.1；与 [`Line`] **并存**，不把行盒宽高对调）。
///
/// # 为什么单独一个类型
///
/// 竖排的几何与横排不是同一套东西：字沿 **y 向下**推进、列沿 **x 从右到左**排列、
/// 基线是一条**竖线**（用 `baseline` 的 x 表示），列盒的「行高」横过来才是列宽。
/// 把 `Line` 的 `width` / `height` 对调会同时丢掉「光标高度是列宽」和「行盒上沿是列左沿」
/// 两条语义，故按协作看板 2026-12-25 裁定新开此类型。
///
/// # 坐标口径
///
/// 沿用文字块坐标系（原点在文字块**右上**、x 向右、y 向下）：
/// 第一列贴右边界，占 `x ∈ [left, left + width]` 且 `left ≤ 0`；第二列在它左边，
/// 依此类推。这样上屏只需平移，不必再翻一次坐标系。
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// 列内各段，按从上到下。
    pub runs: Vec<PlacedRun>,
    /// 列盒左沿 x（第一列为负）。
    pub left: f64,
    /// 列盒宽（竖排的「行高」横过来）。
    pub width: f64,
    /// 基线 x（竖排基线是竖线）。
    pub baseline: f64,
    /// 列内已排高度（从原点向下量）。
    pub height: f64,
}

/// 缺 `vmtx` 时 CJK 竖排的推进兜底：按 **em**（= 字号）推进。
///
/// 不拿水平 `hmtx` 当竖排推进——半角字的 `hmtx` 只有 em 的一半，
/// 直接拿来用会让整列字挤在一起（协作看板 2026-12-25 裁定 ①）。
pub const EM_ADVANCE_RATIO: f64 = 1.0;

impl Column {
    /// 建一列。
    pub fn new(left: f64, width: f64, baseline: f64, runs: Vec<PlacedRun>, height: f64) -> Self {
        Self {
            runs,
            left,
            width,
            baseline,
            height,
        }
    }

    /// 空列（只有列宽，没有段）。
    pub fn empty(left: f64, width: f64, baseline: f64) -> Self {
        Self::new(left, width, baseline, Vec::new(), 0.0)
    }

    /// 竖排的逐字推进量：有 `vmtx` 用它，缺表时按 [`EM_ADVANCE_RATIO`] × 字号兜底。
    ///
    /// `vmtx_advance` 由字体度量层给出（`None` = 字体没有 `vmtx` 或该字形没登记）。
    pub fn vertical_advance(size: f64, vmtx_advance: Option<f64>) -> f64 {
        match vmtx_advance {
            Some(advance) if advance.is_finite() && advance > 0.0 => advance,
            _ => size * EM_ADVANCE_RATIO,
        }
    }

    /// 本列覆盖的字节区间 `[起, 止)`。
    pub fn cluster_span(&self) -> Option<(u32, u32)> {
        let mut span: Option<(u32, u32)> = None;
        for placed in &self.runs {
            for glyph in &placed.run.glyphs {
                let cluster = glyph.cluster;
                span = Some(match span {
                    Some((start, end)) => (start.min(cluster), end.max(cluster)),
                    None => (cluster, cluster),
                });
            }
        }
        span
    }

    /// 某个字节偏移对应的光标 y（沿列向下的位置）；偏移不在本列时返回 `None`。
    pub fn cluster_y(&self, cluster: u32) -> Option<f64> {
        for placed in &self.runs {
            let mut y = placed.origin[1];
            for glyph in &placed.run.glyphs {
                if glyph.cluster == cluster {
                    return Some(y + glyph.offset[1]);
                }
                y += glyph.advance[1];
            }
        }
        None
    }

    /// 列盒矩形（`x` 为列左沿，`height` 为列高）。
    pub fn rect(&self) -> Rect2D {
        Rect2D {
            x: self.left,
            y: 0.0,
            width: self.width,
            height: self.height,
        }
    }
}

/// 竖排的整段结果：列从右到左，`bounds` 的原点在文字块右上。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VerticalLayout {
    /// 列，按从右到左（第一列最靠右）。
    pub columns: Vec<Column>,
    /// 文字块范围；`x` 是**最左列**的左沿（负值），宽覆盖所有列。
    pub bounds: Rect2D,
}

impl VerticalLayout {
    /// 由列表算范围：宽取最左列到 0 的距离，高取最高列。
    pub fn from_columns(columns: Vec<Column>) -> Self {
        let left = columns
            .iter()
            .map(|column| column.left)
            .fold(0.0_f64, f64::min);
        let height = columns
            .iter()
            .map(|column| column.height)
            .fold(0.0_f64, f64::max);
        Self {
            columns,
            bounds: Rect2D {
                x: left,
                y: 0.0,
                width: -left,
                height,
            },
        }
    }

    /// 列数。
    pub fn column_count(&self) -> usize {
        self.columns.len()
    }

    /// 某个字节偏移落在第几列。
    pub fn locate(&self, offset: u32) -> Option<usize> {
        for (index, column) in self.columns.iter().enumerate() {
            let Some((start, end)) = column.cluster_span() else {
                continue;
            };
            if offset >= start && offset <= end {
                return Some(index);
            }
        }
        None
    }
}

/// 整段排版结果（`文本.md` §5）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// 行，按从上到下。
    pub lines: Vec<Line>,
    /// 文字块范围，原点在左上。
    pub bounds: Rect2D,
}

impl Layout {
    /// 由行表算范围：宽取最宽行，高取末行下沿。
    pub fn from_lines(lines: Vec<Line>) -> Self {
        let width = lines.iter().map(|line| line.width).fold(0.0_f64, f64::max);
        let height = lines
            .last()
            .map(|line| line.top + line.height)
            .unwrap_or(0.0);
        Self {
            lines,
            bounds: Rect2D {
                x: 0.0,
                y: 0.0,
                width,
                height,
            },
        }
    }

    /// 行数。
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// 文字块高。
    pub fn height(&self) -> f64 {
        self.bounds.height
    }

    /// 某个字节偏移落在第几行；越界返回 `None`。
    pub fn locate(&self, offset: u32) -> Option<usize> {
        for (index, line) in self.lines.iter().enumerate() {
            let Some((start, end)) = line.cluster_span() else {
                continue;
            };
            if offset >= start && offset <= end {
                return Some(index);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bidi::TextDirection;
    use crate::face::FontFaceRef;
    use crate::shaping::{GlyphRun, ShapedGlyph};
    use geom23_contracts::font::FaceId;

    fn placed(origin_x: f64, advances: &[f64]) -> PlacedRun {
        let glyphs = advances
            .iter()
            .enumerate()
            .map(|(index, advance)| ShapedGlyph::new(1, index as u32, *advance))
            .collect();
        PlacedRun {
            run: GlyphRun {
                font: FontFaceRef {
                    face: FaceId(1),
                    family: "Test".into(),
                },
                direction: TextDirection::LeftToRight,
                glyphs,
            },
            origin: [origin_x, 0.0],
            size: 10.0,
        }
    }

    #[test]
    fn cluster_x_accumulates_advances() {
        let line = Line::new(0.0, 12.0, 8.0, vec![placed(2.0, &[10.0, 10.0])], 20.0);
        assert_eq!(line.cluster_x(0), Some(2.0));
        assert_eq!(line.cluster_x(1), Some(12.0));
        assert_eq!(line.cluster_x(9), None);
        assert_eq!(line.cluster_span(), Some((0, 1)));
    }

    fn placed_y(origin_y: f64, advances: &[f64]) -> PlacedRun {
        let mut placed = placed(0.0, advances);
        placed.origin = [0.0, origin_y];
        for glyph in &mut placed.run.glyphs {
            glyph.advance = [0.0, glyph.advance[0]];
        }
        placed
    }

    #[test]
    fn vertical_advance_falls_back_to_em_when_vmtx_is_missing() {
        assert!((Column::vertical_advance(12.0, None) - 12.0).abs() < 1e-9);
        assert!((Column::vertical_advance(12.0, Some(15.0)) - 15.0).abs() < 1e-9);
        // 非法 / 非正的 vmtx 推进退回 em，不拿 0 把字叠在一起。
        assert!((Column::vertical_advance(12.0, Some(0.0)) - 12.0).abs() < 1e-9);
        assert!((Column::vertical_advance(12.0, Some(f64::NAN)) - 12.0).abs() < 1e-9);
    }

    #[test]
    fn column_advances_downwards_and_keeps_its_own_box() {
        let column = Column::new(-12.0, 12.0, -2.0, vec![placed_y(0.0, &[12.0, 12.0])], 24.0);
        assert_eq!(column.cluster_y(0), Some(0.0));
        assert_eq!(column.cluster_y(1), Some(12.0));
        assert_eq!(column.cluster_y(9), None);
        let rect = column.rect();
        assert!((rect.x + 12.0).abs() < 1e-9, "第一列贴右边界，左沿为负");
        assert!((rect.width - 12.0).abs() < 1e-9, "列宽 = 竖排行高");
        assert!((rect.height - 24.0).abs() < 1e-9, "列高 = 已排长度");
    }

    #[test]
    fn vertical_layout_orders_columns_right_to_left() {
        let first = Column::new(-12.0, 12.0, -2.0, vec![placed_y(0.0, &[12.0])], 12.0);
        let second = Column::new(-24.0, 12.0, -2.0, vec![placed_y(0.0, &[12.0, 12.0])], 24.0);
        let layout = VerticalLayout::from_columns(vec![first, second]);
        assert_eq!(layout.column_count(), 2);
        assert_eq!(layout.locate(0), Some(0));
        assert_eq!(layout.locate(1), Some(1), "第二列在同一列内推进");
        assert!((layout.bounds.x + 24.0).abs() < 1e-9, "左上角是最左列左沿");
        assert!((layout.bounds.width - 24.0).abs() < 1e-9);
        assert!((layout.bounds.height - 24.0).abs() < 1e-9);
        assert!(VerticalLayout::default().locate(0).is_none());
    }

    #[test]
    fn layout_bounds_follow_lines() {
        let lines = vec![
            Line::new(0.0, 12.0, 8.0, vec![placed(0.0, &[10.0, 10.0])], 20.0),
            Line::new(12.0, 12.0, 20.0, vec![placed(0.0, &[5.0])], 5.0),
        ];
        let layout = Layout::from_lines(lines);
        assert!((layout.bounds.width - 20.0).abs() < 1e-9);
        assert!((layout.height() - 24.0).abs() < 1e-9);
        assert_eq!(layout.locate(1), Some(0));
        assert_eq!(layout.line_count(), 2);
        assert!(Layout::default().locate(0).is_none());
    }
}
