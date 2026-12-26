// 代码风格鸿蒙化
// USD 未涉及：二维空间索引与绘制批次统计，不认三维、USD。
//! 是什么：二维画布的**均匀网格空间索引** [`SpatialGrid`] 与**绘制批次** [`DrawBatch`]
//!   （迁自 V2 `02_engine/2d/spatial.rs`，几何层唯一真值）——网格按单元格收图形下标，
//!   矩形查询只扫相交格子；批次按图层统计图形数与外接盒。
//! 参数和返回：`SpatialGrid::{new, insert, query, len, is_empty, cell_size, bounds, clear}`；
//!   `DrawBatch::{layer, count, bounds}`。
//! 一般用法：`let mut grid = SpatialGrid::new(128.0); grid.insert(0, bounds); let hits = grid.query(rect);`。

use std::collections::HashMap;

use geom23_contracts::base::Rect2D;
use geom23_math::vec2::union_rect;

/// 均匀网格空间索引：`(cx, cy) -> 图形下标表`。
#[derive(Clone, Debug, Default)]
pub struct SpatialGrid {
    cell_size: f64,
    cells: HashMap<(i32, i32), Vec<usize>>,
    bounds: Option<Rect2D>,
    count: usize,
}

impl SpatialGrid {
    /// 新建网格（单元格边长，至少 1；非有限值按 32）。
    #[must_use]
    pub fn new(cell_size: f64) -> Self {
        Self {
            cell_size: if cell_size.is_finite() {
                cell_size.max(1.0)
            } else {
                32.0
            },
            cells: HashMap::new(),
            bounds: None,
            count: 0,
        }
    }

    /// 插入一个图形：按包围盒覆盖的所有格子登记同一 `index`。
    pub fn insert(&mut self, index: usize, bounds: Rect2D) {
        if bounds.width <= 0.0
            || bounds.height <= 0.0
            || !bounds.x.is_finite()
            || !bounds.y.is_finite()
        {
            return;
        }
        let (x0, y0, x1, y1) = self.cell_range(bounds);
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                self.cells.entry((cx, cy)).or_default().push(index);
            }
        }
        self.bounds = Some(union_rect(self.bounds, bounds));
        self.count += 1;
    }

    /// 查询与 `rect` 相交的图形下标（去重、按插入顺序稳定升序）。
    #[must_use]
    pub fn query(&self, rect: Rect2D) -> Vec<usize> {
        if rect.width <= 0.0
            || rect.height <= 0.0
            || !rect.x.is_finite()
            || !rect.y.is_finite()
        {
            return Vec::new();
        }
        let (x0, y0, x1, y1) = self.cell_range(rect);
        let mut out = Vec::new();
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                if let Some(list) = self.cells.get(&(cx, cy)) {
                    out.extend_from_slice(list);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// 已插入图形数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.count
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// 单元格边长。
    #[must_use]
    pub fn cell_size(&self) -> f64 {
        self.cell_size
    }

    /// 全部已插入图形的并集包围盒。
    #[must_use]
    pub fn bounds(&self) -> Option<Rect2D> {
        self.bounds
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.cells.clear();
        self.bounds = None;
        self.count = 0;
    }

    fn cell_range(&self, rect: Rect2D) -> (i32, i32, i32, i32) {
        let cs = self.cell_size;
        let x0 = (rect.x / cs).floor() as i32;
        let y0 = (rect.y / cs).floor() as i32;
        let x1 = ((rect.x + rect.width) / cs).ceil() as i32 - 1;
        let y1 = ((rect.y + rect.height) / cs).ceil() as i32 - 1;
        (x0, y0, x1.max(x0), y1.max(y0))
    }
}

/// 一组连续同层图形的绘制批次。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawBatch {
    /// 图层号。
    pub layer: u8,
    /// 本批图形数。
    pub count: usize,
    /// 本批包围盒（空批为 `None`）。
    pub bounds: Option<Rect2D>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width: w,
            height: h,
        }
    }

    #[test]
    fn grid_query_returns_inserted_indices_overlapping() {
        let mut grid = SpatialGrid::new(50.0);
        grid.insert(0, rect(0.0, 0.0, 10.0, 10.0));
        grid.insert(1, rect(200.0, 200.0, 10.0, 10.0));
        assert_eq!(grid.len(), 2);
        assert_eq!(grid.query(rect(-5.0, -5.0, 20.0, 20.0)), vec![0]);
        assert_eq!(grid.query(rect(195.0, 195.0, 30.0, 30.0)), vec![1]);
        assert_eq!(grid.query(rect(0.0, 0.0, 300.0, 300.0)), vec![0, 1]);
        assert!(grid.bounds().is_some());
    }
}