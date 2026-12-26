//! 三角形 → 瓦片分箱（`软光栅.md` §4「tile 光栅」）。
//!
//! 一帧只给每个三角形算一次屏幕包围盒，然后按包围盒与瓦片相交把它放进对应瓦片；
//! 每个瓦片只遍历命中它的三角形。分箱结果按三角形下标升序，且与瓦片序无关，
//! 保证「同一输入同一绘制序」。
//!
//! 本模块不裁剪、不做背面剔除：裁剪属上游（视锥剔除在 `l2_geom23_scene3d`），
//! 背面由光栅化的绕序判定（契约 §2.1 逆时针为正面）。

use geom23_contracts::render::PixelRect;

use crate::error::SoftError;
use crate::Result;

/// 三角形在屏幕空间的轴对齐包围盒。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds2 {
    /// 最小 X。
    pub min_x: f32,
    /// 最小 Y。
    pub min_y: f32,
    /// 最大 X。
    pub max_x: f32,
    /// 最大 Y。
    pub max_y: f32,
}

impl Bounds2 {
    /// 由三点屏幕坐标求包围盒。
    #[must_use]
    pub fn from_points(points: [[f32; 2]; 3]) -> Self {
        let mut bounds = Self {
            min_x: f32::INFINITY,
            min_y: f32::INFINITY,
            max_x: f32::NEG_INFINITY,
            max_y: f32::NEG_INFINITY,
        };
        for [x, y] in points {
            bounds.min_x = bounds.min_x.min(x);
            bounds.min_y = bounds.min_y.min(y);
            bounds.max_x = bounds.max_x.max(x);
            bounds.max_y = bounds.max_y.max(y);
        }
        bounds
    }

    /// 是否与该瓦片有交集（半开区间，`[x, x+width)`）。
    #[must_use]
    pub fn overlaps(&self, tile: PixelRect) -> bool {
        self.max_x > tile.x as f32
            && self.min_x < (tile.x + tile.width) as f32
            && self.max_y > tile.y as f32
            && self.min_y < (tile.y + tile.height) as f32
    }
}

/// 分箱：返回每个瓦片命中的三角形下标（升序）。
///
/// `bounds` 与 `tiles` 一一对应顺序无关；输出长度恒等于瓦片数。
pub fn bin(bounds: &[Bounds2], tiles: &[PixelRect]) -> Vec<Vec<u32>> {
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); tiles.len()];
    for (index, bounds) in bounds.iter().enumerate() {
        for (slot, tile) in tiles.iter().enumerate() {
            if bounds.overlaps(*tile) {
                buckets[slot].push(index as u32);
            }
        }
    }
    buckets
}

/// 分箱后立刻丢掉空瓦片（跳过整块没有几何的瓦片）。
#[must_use]
pub fn bin_non_empty(bounds: &[Bounds2], tiles: &[PixelRect]) -> Vec<(PixelRect, Vec<u32>)> {
    tiles
        .iter()
        .copied()
        .zip(bin(bounds, tiles))
        .filter(|(_, ids)| !ids.is_empty())
        .collect()
}

/// 校验分箱输入：包围盒里不许有 NaN（有 NaN 等于「什么都命中不了」，是上游客错）。
pub fn validate(bounds: &[Bounds2]) -> Result<()> {
    let finite = bounds.iter().all(|bounds| {
        bounds.min_x.is_finite()
            && bounds.min_y.is_finite()
            && bounds.max_x.is_finite()
            && bounds.max_y.is_finite()
    });
    if finite {
        Ok(())
    } else {
        Err(SoftError::Unsupported("soft: 三角形包围盒含非有限值"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::tiles;

    fn screen_extent(width: u32, height: u32) -> geom23_contracts::base::Extent2D {
        geom23_contracts::base::Extent2D { width, height }
    }

    #[test]
    fn a_spanning_triangle_lands_in_both_tiles() {
        let tiles = tiles(screen_extent(4, 2), 2).unwrap();
        let bounds = Bounds2::from_points([[0.5, 0.5], [3.5, 0.5], [0.5, 1.5]]);
        let buckets = bin(&[bounds], &tiles);
        assert_eq!(buckets.len(), 2);
        assert_eq!(buckets[0], vec![0]);
        assert_eq!(buckets[1], vec![0], "跨左右两块瓦片都要收");
    }

    #[test]
    fn an_outside_triangle_lands_nowhere() {
        let tiles = tiles(screen_extent(4, 2), 2).unwrap();
        let bounds = Bounds2::from_points([[-9.0, -9.0], [-8.0, -9.0], [-9.0, -8.0]]);
        let buckets = bin(&[bounds], &tiles);
        assert!(buckets.iter().all(Vec::is_empty));
        assert!(bin_non_empty(&[bounds], &tiles).is_empty());
    }

    #[test]
    fn ids_are_ascending_within_a_tile() {
        // 4×4 切 2×2 共四块，蛇形序：0=(0,0) 1=(2,0) 2=(2,2) 3=(0,2)。
        let tiles = tiles(screen_extent(4, 4), 2).unwrap();
        let a = Bounds2::from_points([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
        let b = Bounds2::from_points([[2.0, 2.0], [3.0, 2.0], [2.0, 3.0]]);
        let buckets = bin(&[a, b], &tiles);
        assert_eq!(buckets[0], vec![0], "只有第一个三角形碰到左上瓦片");
        assert_eq!(buckets[2], vec![1], "第二个落在右下瓦片");
        assert!(buckets[1].is_empty() && buckets[3].is_empty());
        let non_empty = bin_non_empty(&[a, b], &tiles);
        assert_eq!(non_empty, vec![(tiles[0], vec![0]), (tiles[2], vec![1])]);
    }

    #[test]
    fn nan_bounds_are_rejected() {
        let bad = Bounds2 {
            min_x: f32::NAN,
            ..Bounds2::from_points([[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]])
        };
        assert!(validate(&[bad]).is_err());
        assert!(validate(&[Bounds2::from_points([[0.0, 0.0], [1.0, 1.0], [2.0, 0.0]])]).is_ok());
    }
}
