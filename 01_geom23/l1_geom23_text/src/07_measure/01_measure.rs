//! 光标与命中（`文本.md` §4 `measure`、§8）。
//!
//! 三个入口互为逆运算（§12 第 6 条验收）：
//! - [`caret_at`]：字节偏移 → 光标位置与高度；
//! - [`hit_test`]：位置 → 最近的字节偏移；
//! - [`line_bounds`]：字节偏移 → 所在行盒。
//!
//! 双向文本里同一偏移两侧的光标不同（§8），[`Caret::secondary`] 给另一侧；
//! 骨架期只按运行方向判断「另一侧在右」，精确的层级解算随三期双向排版一起做。

use geom23_contracts::base::Rect2D;

use crate::error::{Result, TextError};
use crate::line::Layout;

/// 光标（§8）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    /// 对应的字节偏移。
    pub offset: u32,
    /// 光标位置（文字块坐标，点在光标**左上角**）。
    pub position: [f64; 2],
    /// 光标高度（等于行盒高）。
    pub height: f64,
    /// 双向文本中同一偏移的另一侧位置；单向文本为 `None`。
    pub secondary: Option<[f64; 2]>,
}

/// 文本命中结果（§8）：字节偏移、所在行与前后半侧。
///
/// 不叫 `Hit`：契约 `frame::Hit` 是屏幕/射线拾取结果（实例、深度、uv），
/// 两者语义不同；按 `00_契约.md` §10-12 改名为 [`TextHit`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextHit {
    /// 最近的字节偏移。
    pub offset: u32,
    /// 所在行下标。
    pub line: usize,
    /// 是否贴在字符后沿（`true` 表示落在该字符右半边）。
    pub trailing: bool,
}

/// 字节偏移 → 光标。
pub fn caret_at(layout: &Layout, offset: u32) -> Result<Caret> {
    let index = layout
        .locate(offset)
        .ok_or_else(|| TextError::invalid("偏移不在排版结果里"))?;
    let line = &layout.lines[index];
    let x = line.cluster_x(offset).unwrap_or(line.width);
    let mut secondary = None;
    for placed in &line.runs {
        if !placed.run.direction.is_reverse() {
            continue;
        }
        for glyph in &placed.run.glyphs {
            if glyph.cluster == offset {
                secondary = Some([x + glyph.advance[0], line.top]);
            }
        }
    }
    Ok(Caret {
        offset,
        position: [x, line.top],
        height: line.height,
        secondary,
    })
}

/// 位置 → 最近的字节偏移：先按 y 选行，再按每个字形的推进中点判定落哪一侧。
pub fn hit_test(layout: &Layout, point: [f64; 2]) -> Result<TextHit> {
    if layout.lines.is_empty() {
        return Err(TextError::invalid("排版结果为空"));
    }
    let index = select_line(layout, point[1]);
    let line = &layout.lines[index];
    let fallback = TextHit {
        offset: line.cluster_span().map(|(_, end)| end).unwrap_or(0),
        line: index,
        trailing: true,
    };
    for placed in &line.runs {
        let mut x = placed.origin[0];
        for glyph in &placed.run.glyphs {
            let start = x + glyph.offset[0];
            let middle = start + glyph.advance[0] * 0.5;
            if point[0] < middle {
                return Ok(TextHit {
                    offset: glyph.cluster,
                    line: index,
                    trailing: false,
                });
            }
            x += glyph.advance[0];
        }
    }
    Ok(fallback)
}

/// 字节偏移 → 所在行盒。行盒 x 从文字块原点起算，对齐偏移已含在段的原点上。
pub fn line_bounds(layout: &Layout, offset: u32) -> Result<Rect2D> {
    let index = layout
        .locate(offset)
        .ok_or_else(|| TextError::invalid("偏移不在排版结果里"))?;
    Ok(layout.lines[index].rect())
}

/// y 落在哪一行；超出上下沿时夹到首行 / 末行。
fn select_line(layout: &Layout, y: f64) -> usize {
    let found = layout
        .lines
        .iter()
        .position(|line| y >= line.top && y < line.top + line.height);
    found.unwrap_or_else(|| if y < 0.0 { 0 } else { layout.lines.len() - 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bidi::TextDirection;
    use crate::face::FontFaceRef;
    use crate::line::{Line, PlacedRun};
    use crate::shaping::{GlyphRun, ShapedGlyph};
    use geom23_contracts::font::FaceId;

    fn sample_layout() -> Layout {
        let glyphs = vec![ShapedGlyph::new(1, 0, 10.0), ShapedGlyph::new(2, 1, 10.0)];
        let run = GlyphRun {
            font: FontFaceRef {
                face: FaceId(1),
                family: "Test".into(),
            },
            direction: TextDirection::LeftToRight,
            glyphs,
        };
        let line = Line::new(
            0.0,
            12.0,
            8.0,
            vec![PlacedRun {
                run,
                origin: [0.0, 0.0],
                size: 10.0,
            }],
            20.0,
        );
        Layout::from_lines(vec![line])
    }

    #[test]
    fn caret_lands_on_cluster_start() {
        let layout = sample_layout();
        let caret = caret_at(&layout, 1).unwrap();
        assert!((caret.position[0] - 10.0).abs() < 1e-9);
        assert!((caret.height - 12.0).abs() < 1e-9);
        assert_eq!(caret.secondary, None);
    }

    #[test]
    fn hit_test_picks_nearer_half() {
        let layout = sample_layout();
        let left = hit_test(&layout, [12.0, 5.0]).unwrap();
        assert_eq!(left.offset, 1);
        assert!(!left.trailing);
        let past_end = hit_test(&layout, [100.0, 5.0]).unwrap();
        assert_eq!(past_end.offset, 1);
        assert!(past_end.trailing);
    }

    #[test]
    fn line_bounds_returns_line_box() {
        let layout = sample_layout();
        let rect = line_bounds(&layout, 0).unwrap();
        assert!((rect.width - 20.0).abs() < 1e-9);
        assert!((rect.height - 12.0).abs() < 1e-9);
    }

    #[test]
    fn out_of_range_offsets_are_rejected() {
        let layout = sample_layout();
        assert!(caret_at(&layout, 99).is_err());
        assert!(line_bounds(&layout, 99).is_err());
        assert!(hit_test(&Layout::default(), [0.0, 0.0]).is_err());
    }
}
