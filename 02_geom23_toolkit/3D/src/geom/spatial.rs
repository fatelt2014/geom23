// USD 符合性待核：未过契约 §21 三闸
//! 是什么：场景空间格键——把一个世界坐标点压成一个整数「格子号」，用来给实例分组。
//! 参数和返回：`grid_key(p, cell, bits, origin) -> u32`；同一格的点返回同一个键。
//! 一般用法：合批 / 剔除 / LOD 分组时，把 `grid_key` 塞进桶键的高位、把颜色或材质塞低位，
//! 于是「同一格里的东西」自然排在一起，每个桶的包围盒只有一格大，剔除判据才有分辨率。
//! 用在案例：`demo_geometry_pipeline` 主案例（50 万立方体）与六个几何管线案例都用它切桶。
//! 公式：`ix = floor((p.x − origin.x) / cell.x)`，每轴夹到 `0..2^bits`，再按 `iz<<2b | iy<<b | ix` 拼键
//! 核心思想：**分桶必须按空间切，不能按出现顺序切**——按出现顺序切，每个桶都铺满整场，
//! 桶的 AABB 等于整场 AABB，于是视锥 / Hi-Z / LOD 三条判据同时失效，看着像"剔除坏了"。

use geom23_core::math::Vec3;

/// 把一个世界坐标点压进 `2^bits` 见方的三维格，返回 `3·bits` 位的格键。
///
/// - `cell`：每格的**世界尺寸**（三个分量可以不同——例如 XY 用 4 m、Z 用 3 m，
///   高度方向通常比水平方向细，因为物体在高度上的分布范围更窄）。
/// - `bits`：每轴位数，夹在 `1..=10`；`bits = 4` 是最常用档（每轴 16 格、共 4096 格）。
/// - `origin`：格子网络的起点（世界坐标）。用场景包围盒的 `min` 最省事，
///   这样整场的点都落在正半轴、不会被夹到边界上。
///
/// 越界点夹到边缘格而**不丢弃**：丢弃会让「有一部分实例既不在任何桶里、也没被剔除」，
/// 那种漏画比挤在一个格子里难查得多。
pub fn grid_key(p: Vec3, cell: Vec3, bits: u32, origin: Vec3) -> u32 {
    let bits = bits.clamp(1, 10);
    let n = (1i32 << bits) - 1;
    let cx = if cell.x.abs() > f32::EPSILON { cell.x } else { 1.0 };
    let cy = if cell.y.abs() > f32::EPSILON { cell.y } else { 1.0 };
    let cz = if cell.z.abs() > f32::EPSILON { cell.z } else { 1.0 };
    let ix = (((p.x - origin.x) / cx).floor() as i32).clamp(0, n) as u32;
    let iy = (((p.y - origin.y) / cy).floor() as i32).clamp(0, n) as u32;
    let iz = (((p.z - origin.z) / cz).floor() as i32).clamp(0, n) as u32;
    (iz << (2 * bits)) | (iy << bits) | ix
}

/// 每轴 4 bit（16 格、共 4096 格）的常用档：`grid_key` 的 `bits` 参数直接传它。
pub const BITS_4: u32 = 4;

#[cfg(test)]
mod tests {
    use super::*;

    /// 同一格必同键、相邻格必不同键——这是分桶能不能用的最低要求。
    #[test]
    fn neighbours_land_in_different_cells() {
        let cell = Vec3::splat(5.0);
        let o = Vec3::new(-8.0, -8.0, 0.0);
        let a = grid_key(Vec3::new(-7.9, -7.9, 0.1), cell, BITS_4, o);
        let b = grid_key(Vec3::new(-7.8, -7.8, 0.2), cell, BITS_4, o);
        let c = grid_key(Vec3::new(-2.9, -7.9, 0.1), cell, BITS_4, o);
        assert_eq!(a, b, "同一格必须同键");
        assert_ne!(a, c, "相邻格必须不同键");
    }

    /// 越界点夹到边缘格，不产生越界键号。
    #[test]
    fn out_of_range_points_clamp() {
        let cell = Vec3::splat(1.0);
        let o = Vec3::ZERO;
        let far = grid_key(Vec3::new(1.0e6, -1.0e6, 1.0e6), cell, BITS_4, o);
        assert!(far <= 0xFFF, "键号必须留在 3×4 bit 内");
    }

    /// 三轴独立：Z 分量只影响高位，不串到 X/Y。
    #[test]
    fn axes_are_independent() {
        let cell = Vec3::new(2.0, 2.0, 3.0);
        let o = Vec3::ZERO;
        let base = grid_key(Vec3::new(1.0, 1.0, 1.0), cell, BITS_4, o);
        let raised = grid_key(Vec3::new(1.0, 1.0, 4.0), cell, BITS_4, o);
        assert_eq!(base & 0xFF, raised & 0xFF, "抬 Z 不该改 X/Y 那 8 位");
        assert_ne!(base >> 8, raised >> 8, "抬 Z 必须改 Z 那 4 位");
    }
}
