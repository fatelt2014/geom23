// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**棱柱 / 圆柱 / 圆锥的显式织密**——把回转体织到指定的侧面数。这是「操作」，
//!   不是图元参数：图元只给基础圆柱（`primitive::cylinder`，16 面）与基础圆锥（`primitive::cone`）。
//! 参数和返回：`cylinder_with(radius, half_height, sides) -> Mesh`；面数预览 `cylinder_counts(sides)`；
//!   `cone_with(radius, half_height, sides) -> Mesh`；面数预览 `cone_counts(sides)`。
//! 一般用法：要「两千面的圆柱 / 圆锥」就调这里；图元不动。
//! 用在案例：`00_scene/00_model/procedural`（程序化生成器按默认 32 段出柱与锥）
//! 公式：侧面顶面点 = (r·cosθ, r·sinθ, ±h)，θ = 2π·i/n，n = sides；圆锥的顶面退化成一点
//! 符号：r 半径；h 半高；n 侧面数；θ 方位角
//! 核心思想：**与球一样，织法是操作**。圆柱的「是根圆柱」由半径+高度决定，
//!   「圆到什么程度」由 sides 决定；把它塞进 `cylinder(radius, h, sides)` 会让每个
//!   只是想画根柱子的调用方都得先编一个边数。
//!
//! 预留位：`prism_with`（任意正多边形棱柱）将来落在这里，实现复用 `primitive::cylinder_mesh`
//! 的骨架。`cone_with` 已按原预留落在本文件（顶面退化到锥尖，见 `primitive::cone_mesh`）。

use crate::geom::mesh::Mesh;
use crate::geom::primitive;

/// 生成圆柱：轴 `+Z`、半径 `radius`、高 `2 × half_height`、中心在原点、侧面 `sides` 条边。
pub fn cylinder_with(radius: f32, half_height: f32, sides: u32) -> Mesh {
    primitive::cylinder_mesh(radius, half_height, sides)
}

/// 面数预览：返回 `(四边面数, 三角数)` = `(sides, 4 × sides)`——侧面各 1 个四边面，
/// 三角 = 侧 2·sides + 盖 2·sides。参数不可用时全零（与 `cylinder_with` 返回空网格一致）。
pub fn cylinder_counts(sides: u32) -> (usize, usize) {
    if sides < 3 {
        return (0, 0);
    }
    let n = sides as usize;
    (n, n * 4)
}

/// 生成圆锥：轴 `+Z`、底面半径 `radius`、高 `2 × half_height`、侧面 `sides` 条边；
/// 底面在 `z = −half_height`、锥尖在 `z = +half_height`，包围盒中心在原点。
pub fn cone_with(radius: f32, half_height: f32, sides: u32) -> Mesh {
    primitive::cone_mesh(radius, half_height, sides)
}

/// 面数预览：返回 `(四边面数, 三角数)` = `(0, 2 × sides)`——侧面顶边退化成锥尖，只剩三角形
/// （侧 `sides` + 底 `sides`）；圆锥没有四边面。参数不可用时全零（与 `cone_with` 返回空网格一致）。
pub fn cone_counts(sides: u32) -> (usize, usize) {
    if sides < 3 {
        return (0, 0);
    }
    (0, 2 * sides as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_changes_tessellation_only() {
        let coarse = cylinder_with(1.0, 1.0, 16);
        let fine = cylinder_with(1.0, 1.0, 64);
        let (quads, tris) = cylinder_counts(64);
        assert_eq!(fine.quad_count(), quads);
        assert_eq!(fine.triangle_count(), tris);
        assert!(fine.triangle_count() > coarse.triangle_count());
        assert!((fine.bounds().max.z - coarse.bounds().max.z).abs() < 1e-6);
        assert!((fine.bounds().max.x - coarse.bounds().max.x).abs() < 1e-5);
        for v in fine.vertices() {
            let r = (v.position().x * v.position().x + v.position().y * v.position().y).sqrt();
            if r > 1e-6 {
                assert!((r - 1.0).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn counts_match_generated_mesh() {
        for sides in [3u32, 8, 16, 200] {
            let (quads, tris) = cylinder_counts(sides);
            let mesh = cylinder_with(2.0, 0.5, sides);
            assert_eq!(mesh.quad_count(), quads);
            assert_eq!(mesh.triangle_count(), tris);
            // 侧面两圈（含接缝）4(n+1) + 两端盖中心 2 个
            assert_eq!(mesh.vertices().len(), 4 * (sides as usize + 1) + 2);
        }
    }

    #[test]
    fn invalid_sides_yield_empty_mesh() {
        assert!(cylinder_with(1.0, 1.0, 2).is_empty());
        assert_eq!(cylinder_counts(2), (0, 0));
    }

    /// 圆锥：面数与顶点数对得上，锥尖真的收成一点，底面半径不变。
    #[test]
    fn cone_counts_match_generated_mesh() {
        for sides in [3u32, 8, 16, 200] {
            let (quads, tris) = cone_counts(sides);
            let mesh = cone_with(2.0, 0.5, sides);
            assert_eq!(mesh.quad_count(), quads);
            assert_eq!(mesh.triangle_count(), tris);
            // 底圈 (n+1) + 锥尖按列 (n+1) + 底盖中心 1 + 底盖 rim (n+1)
            assert_eq!(mesh.vertices().len(), 3 * (sides as usize + 1) + 1);
        }
        assert_eq!(cone_counts(2), (0, 0));
        assert!(cone_with(1.0, 1.0, 2).is_empty());
    }

    /// 圆锥的几何口径：包围盒 = `(±r, ±r, ±h)`，锥尖在 `+h` 处收成一点。
    #[test]
    fn cone_is_centered_and_tapers_to_a_point() {
        let (r, h, n) = (2.0f32, 0.75f32, 12u32);
        let mesh = cone_with(r, h, n);
        let b = mesh.bounds();
        assert!((b.min.z + h).abs() < 1e-6, "底面在 −h：{:?}", b.min);
        assert!((b.max.z - h).abs() < 1e-6, "锥尖在 +h：{:?}", b.max);
        assert!((b.max.x - r).abs() < 1e-5 && (b.max.y - r).abs() < 1e-5);

        // `+h` 上的顶点全在轴上：锥尖是一点，不是一圈。
        for v in mesh
            .vertices()
            .iter()
            .filter(|v| (v.position().z - h).abs() < 1e-6)
        {
            let radial = (v.position().x * v.position().x + v.position().y * v.position().y).sqrt();
            assert!(radial < 1e-6, "锥尖必须收成一点，实得半径 {radial}");
        }
        // 侧面法线的 z 分量为正（朝外朝上），底盖是 −Z。
        let up = mesh
            .vertices()
            .iter()
            .filter(|v| v.normal().z > 0.0)
            .count();
        assert_eq!(up, (n as usize + 1) * 2, "侧面两圈都朝上");
    }
}
