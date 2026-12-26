//! 光追核心：把一张视口切成可独立提交的瓦片（`渲染器内核.md` §7「光追核心」）。
//!
//! 本模块只管**派发几何**（瓦片划分与顺序），不管采样：采样参数已按看板上收契约
//! `geom23_contracts::render::PathTraceSettings`，CPU 基线（`geom23_soft`）与每条 GPU 内核
//! 吃同一份设置；本库只做瓦片派发，不持采样参数。
//!
//! 瓦片类型同样按裁定上收契约：瓦片就是像素网格上的整数矩形 `PixelRect`
//! （§10-12「一个名词一处定义」），面积/包含判定/蛇形排序是算法，按 §10-3 留本文实现。
//!
//! 瓦片序是**蛇形序**（偶数行左→右、奇数行右→左）：同一行的相邻瓦片共享缓存行，
//! 且顺序与线程数无关，任何线程切片方式得到的输出都一致（快照可比）。

use geom23_contracts::base::Extent2D;
use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::render::PixelRect;

/// 瓦片像素数（契约 `PixelRect` 不带算法，面积按 §10-3 留实现侧）。
#[must_use]
pub const fn area(tile: PixelRect) -> u64 {
    tile.width as u64 * tile.height as u64
}

/// 该像素是否落在瓦片内（左闭右开）。
#[must_use]
pub const fn contains(tile: PixelRect, x: u32, y: u32) -> bool {
    x >= tile.x && x < tile.x + tile.width && y >= tile.y && y < tile.y + tile.height
}

/// 按 `tile` 边长切瓦片；`extent` 有零边或 `tile == 0` 一律 `Unsupported`。
///
/// 返回顺序即派发顺序（蛇形），最后一行/列可以是残片。
pub fn plan(extent: Extent2D, tile: u32) -> Result<Vec<PixelRect>> {
    if extent.width == 0 || extent.height == 0 {
        return Err(ContractError::Unsupported("render: 空视口没有可派发的瓦片"));
    }
    if tile == 0 {
        return Err(ContractError::Unsupported("render: 光追瓦片边长不能为 0"));
    }

    let columns = extent.width.div_ceil(tile);
    let rows = extent.height.div_ceil(tile);
    let mut tiles = Vec::with_capacity(columns as usize * rows as usize);
    for row in 0..rows {
        let y = row * tile;
        let height = tile.min(extent.height - y);
        for step in 0..columns {
            // 蛇形序：奇数行反向。
            let column = if row % 2 == 0 {
                step
            } else {
                columns - 1 - step
            };
            let x = column * tile;
            let width = tile.min(extent.width - x);
            tiles.push(PixelRect {
                x,
                y,
                width,
                height,
            });
        }
    }
    Ok(tiles)
}

/// 一次派发：瓦片表 + 提交上限。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dispatch {
    tiles: Vec<PixelRect>,
    max_in_flight: u32,
}

impl Dispatch {
    /// 切瓦片并把并行上限默认成 1（先由调用方按后端能力改）。
    pub fn new(extent: Extent2D, tile: u32) -> Result<Self> {
        Ok(Self {
            tiles: plan(extent, tile)?,
            max_in_flight: 1,
        })
    }

    /// 瓦片表（派发顺序）。
    #[must_use]
    pub fn tiles(&self) -> &[PixelRect] {
        &self.tiles
    }

    /// 瓦片数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    /// 是否没有瓦片（构造期已排掉空视口，正常恒为 `false`）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// 同时最多提交几块（GPU 内核的 in-flight 上限）。
    #[must_use]
    pub const fn max_in_flight(&self) -> u32 {
        self.max_in_flight
    }

    /// 设置 in-flight 上限；0 视为 1。
    pub fn set_max_in_flight(&mut self, value: u32) {
        self.max_in_flight = value.max(1);
    }

    /// 覆盖像素总数（应恒等于视口面积，供快照测试断言不漏不重）。
    #[must_use]
    pub fn covered_pixels(&self) -> u64 {
        self.tiles.iter().map(|tile| area(*tile)).sum()
    }

    /// 按 `max_in_flight` 把瓦片切成波次（每波最多这么多个一起飞）。
    ///
    /// 返回每波在 `tiles()` 里的下标区间，波次顺序即派发顺序。
    #[must_use]
    pub fn waves(&self) -> Vec<core::ops::Range<usize>> {
        let step = self.max_in_flight as usize;
        let mut waves = Vec::with_capacity(self.tiles.len().div_ceil(step));
        let mut start = 0;
        while start < self.tiles.len() {
            let end = (start + step).min(self.tiles.len());
            waves.push(start..end);
            start = end;
        }
        waves
    }

    /// 逐瓦片跑一遍执行器，按派发顺序返回每块的耗时。
    ///
    /// 失败立即中断：已经跑完的瓦片计时照样返回不了（`Err` 只带错误本身），
    /// 因为半帧结果不该被当成一帧上屏。
    pub fn execute<E: TileExecutor>(&self, executor: &mut E) -> Result<Vec<TileTiming>> {
        let mut timings = Vec::with_capacity(self.tiles.len());
        for tile in &self.tiles {
            let started = std::time::Instant::now();
            executor.execute(*tile)?;
            timings.push(TileTiming {
                tile: *tile,
                elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
            });
        }
        Ok(timings)
    }
}

/// 一块瓦片的执行方（CPU 基线 / GPU 内核各自实现）。
pub trait TileExecutor {
    /// 把这一块瓦片画出来；失败即整帧失败。
    fn execute(&mut self, tile: PixelRect) -> Result<()>;
}

/// 一块瓦片的耗时（接性能面板）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileTiming {
    /// 哪一块。
    pub tile: PixelRect,
    /// 耗时（毫秒）。
    pub elapsed_ms: f64,
}

/// 一轮派发的总耗时（各瓦片之和）。
#[must_use]
pub fn total_ms(timings: &[TileTiming]) -> f64 {
    timings.iter().map(|timing| timing.elapsed_ms).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extent(width: u32, height: u32) -> Extent2D {
        Extent2D { width, height }
    }

    #[test]
    fn tiles_cover_the_viewport_exactly_once() {
        let dispatch = Dispatch::new(extent(7, 5), 4).unwrap();
        assert_eq!(dispatch.covered_pixels(), 35);
        let mut hits = [0u32; 35];
        for tile in dispatch.tiles() {
            for y in tile.y..tile.y + tile.height {
                for x in tile.x..tile.x + tile.width {
                    hits[(y * 7 + x) as usize] += 1;
                }
            }
        }
        assert!(hits.iter().all(|count| *count == 1), "不漏不重");
    }

    #[test]
    fn order_is_snake_shaped_and_deterministic() {
        let tiles = plan(extent(8, 8), 4).unwrap();
        let first_row: Vec<(u32, u32)> = tiles[..2].iter().map(|t| (t.x, t.y)).collect();
        let second_row: Vec<(u32, u32)> = tiles[2..4].iter().map(|t| (t.x, t.y)).collect();
        assert_eq!(first_row, vec![(0, 0), (4, 0)]);
        assert_eq!(second_row, vec![(4, 4), (0, 4)], "奇数行反向");
        assert_eq!(tiles, plan(extent(8, 8), 4).unwrap(), "同一输入同一顺序");
    }

    #[test]
    fn remainder_tiles_are_trimmed() {
        let tiles = plan(extent(5, 5), 4).unwrap();
        let last = tiles.last().copied().unwrap();
        assert_eq!((last.x, last.y, last.width, last.height), (0, 4, 4, 1));
        assert!(contains(last, 0, 4));
        assert!(!contains(last, 4, 4), "残片宽度按剩余像素裁");
    }

    #[test]
    fn empty_viewport_and_zero_tile_are_rejected() {
        assert!(plan(extent(0, 10), 4).is_err());
        assert!(plan(extent(10, 0), 4).is_err());
        assert!(plan(extent(10, 10), 0).is_err());
    }

    #[test]
    fn tiles_are_the_contract_pixel_rect_not_a_local_copy() {
        // 注释锚点：派发瓦片就是契约 `PixelRect`，本库不再有同名 `Tile` 类型。
        let tiles: Vec<PixelRect> = plan(extent(3, 3), 2).unwrap();
        assert_eq!(
            tiles,
            vec![
                PixelRect {
                    x: 0,
                    y: 0,
                    width: 2,
                    height: 2
                },
                PixelRect {
                    x: 2,
                    y: 0,
                    width: 1,
                    height: 2
                },
                PixelRect {
                    x: 2,
                    y: 2,
                    width: 1,
                    height: 1
                },
                PixelRect {
                    x: 0,
                    y: 2,
                    width: 2,
                    height: 1
                },
            ],
            "蛇形序，残片按剩余像素裁"
        );
        assert_eq!(area(tiles[0]), 4);
        assert!(contains(tiles[0], 1, 1));
        assert!(!contains(tiles[0], 2, 1));
    }

    #[test]
    fn max_in_flight_never_drops_to_zero() {
        let mut dispatch = Dispatch::new(extent(4, 4), 2).unwrap();
        assert_eq!(dispatch.max_in_flight(), 1);
        dispatch.set_max_in_flight(3);
        assert_eq!(dispatch.max_in_flight(), 3);
        dispatch.set_max_in_flight(0);
        assert_eq!(dispatch.max_in_flight(), 1);
        assert!(!dispatch.is_empty());
        assert_eq!(dispatch.len(), 4);
    }

    #[test]
    fn waves_cover_every_tile_once_in_order() {
        let mut dispatch = Dispatch::new(extent(8, 8), 4).unwrap();
        assert_eq!(dispatch.len(), 4);
        dispatch.set_max_in_flight(3);
        let waves = dispatch.waves();
        assert_eq!(waves, vec![0..3, 3..4]);
        let flattened: Vec<usize> = waves.into_iter().flatten().collect();
        assert_eq!(flattened, vec![0, 1, 2, 3], "波次顺序即派发顺序");
    }

    /// 记录跑过哪些瓦片的执行器。
    #[derive(Debug, Default)]
    struct Recorder {
        seen: Vec<(u32, u32)>,
        fail_at: Option<usize>,
    }

    impl TileExecutor for Recorder {
        fn execute(&mut self, tile: PixelRect) -> Result<()> {
            if self.fail_at == Some(self.seen.len()) {
                return Err(ContractError::Backend("tile failed".to_string()));
            }
            self.seen.push((tile.x, tile.y));
            Ok(())
        }
    }

    #[test]
    fn execute_walks_tiles_in_dispatch_order_and_times_them() {
        let dispatch = Dispatch::new(extent(4, 4), 2).unwrap();
        let mut recorder = Recorder::default();
        let timings = dispatch.execute(&mut recorder).unwrap();
        assert_eq!(
            recorder.seen,
            vec![(0, 0), (2, 0), (2, 2), (0, 2)],
            "蛇形序"
        );
        assert_eq!(timings.len(), 4);
        assert_eq!(timings[0].tile, dispatch.tiles()[0]);
        assert!(timings.iter().all(|timing| timing.elapsed_ms >= 0.0));
        assert!(total_ms(&timings) >= 0.0);
    }

    #[test]
    fn execute_stops_at_the_first_failure() {
        let dispatch = Dispatch::new(extent(4, 4), 2).unwrap();
        let mut recorder = Recorder {
            seen: Vec::new(),
            fail_at: Some(2),
        };
        assert!(dispatch.execute(&mut recorder).is_err());
        assert_eq!(recorder.seen.len(), 2, "失败后不再往下跑");
    }
}
