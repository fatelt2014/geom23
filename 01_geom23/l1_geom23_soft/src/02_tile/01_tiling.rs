//! 瓦片划分：把视口切成 `tile × tile` 的瓦片，按蛇形序产出（`软光栅.md` §4「tile 光栅」）。
//!
//! 为什么是蛇形序：CPU 基线要**确定性**——同一输入、任意线程数，输出必须逐像素一致，
//! 才能拿 `image_diff` 与 GPU 结果比对（契约 `image_diff` 的口径）。蛇形序同时让同一行的
//! 相邻瓦片共享缓存行，单线程跑也不吃亏。
//!
//! 瓦片类型按看板裁定上收契约：**像素网格上的整数矩形就是 `PixelRect`**，本库不再另立 `Tile`
//! （§10-12「一个名词一处定义」）；面积/包含/蛇形排序是算法，按 §10-3 留实现侧，故在本文件做自由函数。

use geom23_contracts::base::Extent2D;
use geom23_contracts::render::PixelRect;

use crate::error::SoftError;
use crate::Result;

/// 瓦片像素数。
#[must_use]
pub const fn area(tile: PixelRect) -> u64 {
    tile.width as u64 * tile.height as u64
}

/// 该像素是否落在瓦片内（左闭右开）。
#[must_use]
pub const fn contains(tile: PixelRect, x: u32, y: u32) -> bool {
    x >= tile.x && x < tile.x + tile.width && y >= tile.y && y < tile.y + tile.height
}

/// 切瓦片；`tile == 0` 或视口有零边返回 [`SoftError::ZeroExtent`] / `Unsupported`。
pub fn tiles(extent: Extent2D, tile: u32) -> Result<Vec<PixelRect>> {
    if extent.width == 0 || extent.height == 0 {
        return Err(SoftError::ZeroExtent);
    }
    if tile == 0 {
        return Err(SoftError::Unsupported("soft: 瓦片边长不能为 0"));
    }
    let columns = extent.width.div_ceil(tile);
    let rows = extent.height.div_ceil(tile);
    let mut out = Vec::with_capacity(columns as usize * rows as usize);
    for row in 0..rows {
        let y = row * tile;
        let height = tile.min(extent.height - y);
        for step in 0..columns {
            let column = if row % 2 == 0 {
                step
            } else {
                columns - 1 - step
            };
            let x = column * tile;
            let width = tile.min(extent.width - x);
            out.push(PixelRect {
                x,
                y,
                width,
                height,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extent(width: u32, height: u32) -> Extent2D {
        Extent2D { width, height }
    }

    #[test]
    fn tiles_cover_exactly_once() {
        let grid = tiles(extent(5, 3), 2).unwrap();
        let mut hits = [0u8; 15];
        for tile in &grid {
            for y in tile.y..tile.y + tile.height {
                for x in tile.x..tile.x + tile.width {
                    hits[(y * 5 + x) as usize] += 1;
                }
            }
        }
        assert!(hits.iter().all(|count| *count == 1), "不漏不重");
        assert_eq!(grid.iter().map(|tile| area(*tile)).sum::<u64>(), 15);
    }

    #[test]
    fn order_is_snake_shaped() {
        let grid = tiles(extent(4, 4), 2).unwrap();
        let order: Vec<(u32, u32)> = grid.iter().map(|tile| (tile.x, tile.y)).collect();
        assert_eq!(
            order,
            vec![(0, 0), (2, 0), (2, 2), (0, 2)],
            "偶数行左→右，奇数行右→左"
        );
        assert_eq!(grid, tiles(extent(4, 4), 2).unwrap(), "同一输入同一序");
    }

    #[test]
    fn remainder_tiles_are_trimmed() {
        let grid = tiles(extent(3, 3), 2).unwrap();
        let last = grid.last().copied().unwrap();
        assert_eq!((last.x, last.y, last.width, last.height), (0, 2, 2, 1));
        assert!(contains(last, 1, 2));
        assert!(!contains(last, 2, 2));
    }

    #[test]
    fn bad_inputs_are_reported() {
        assert_eq!(tiles(extent(0, 1), 2).unwrap_err(), SoftError::ZeroExtent);
        assert!(tiles(extent(1, 1), 0).is_err());
    }

    #[test]
    fn tiles_are_the_contract_pixel_rect_not_a_local_copy() {
        // 注释锚点：瓦片就是契约 `PixelRect`，本库不再有同名 `Tile` 类型。
        let grid: Vec<PixelRect> = tiles(extent(2, 2), 1).unwrap();
        assert_eq!(grid.len(), 4, "2×2 视口切 1 像素瓦片共四块");
        let expected_first = PixelRect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        assert_eq!(grid[0], expected_first);
        assert_eq!(
            grid.iter().map(|tile| area(*tile)).sum::<u64>(),
            4,
            "契约类型没有 area，面积由本库自由函数算"
        );
    }
}
