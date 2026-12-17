// USD 符合性待核：未过契约 §21 三闸
//! 是什么：球的**显式织密**——把单位球织到指定的经线/纬线数。这是「操作」，
//!   不是图元参数：图元只给一颗基础球（`primitive::uv_sphere`，8 × 6 的最少闭合划分）。
//! 参数和返回：`uv_sphere_with(segments, rings) -> Mesh`（单位球、球心在原点）；
//!   `SphereDesc` / `SphereCounts` 是带半径/球心的显式描述与面数预览（本文件的唯一计数来源）。
//! 一般用法：要万面球就调这里（或对基础球 `subdivide` + `project_to_sphere`），图元不动。
//! 用在案例：3D 案例 的球网格（密度是案例自己的负载旋钮）
//! 公式：球面 x = r·sinφ·cosθ，y = r·cosφ，z = r·sinφ·sinθ，φ ∈ [0,π]，θ ∈ [0,2π)；法线 = normalize(p − center)
//! 符号：r 半径；φ 极角（按 ring 划分）；θ 方位角（按 segment 划分）；p 顶点位置；center 球心
//! 核心思想：按经（θ）纬（φ）双循环织点，θ 在 0 与 2π 各织一份以缝合 UV；
//!   每个格子拆成两个三角形，绕序与外法线一致。**与「基础球 + 细分」等价，但按解析式直接织更准**。
//!
//! 为什么它不在 `primitive` 里：`segments` / `rings` 是「织多密」，不改变「这是颗球」这件事。
//! 图元一旦背上密度参数，调用方拿一颗球之前就必须先答一个它不关心的问题（本仓曾经的
//! `plane(half, cells, z)` 就是这么来的，一个立方体 + 一块平面的场景铺了 4608 个三角形）。

use geom23_core::math::Vec3;

use crate::geom::mesh::Mesh;

/// 球体参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SphereDesc {
    /// 经度分段数（绕 Z 轴一圈的格子数），`>= 3`。
    pub segments: u32,
    /// 纬度环数（从南极到北极的行数，含两极各一行），`>= 3`。
    pub rings: u32,
    /// 半径，`> 0`。
    pub radius: f32,
    /// 球心（模型局部坐标）。
    pub center: Vec3,
}

/// 生成前的面数预览。**唯一的计数来源**：生成器与测试都从这里取，不各算一套。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SphereCounts {
    pub vertices: usize,
    pub quads: usize,
    pub pole_triangles: usize,
    pub triangles: usize,
}

impl SphereDesc {
    /// 参数是否可用：分段与环数都 `>= 3`，半径有限且为正，球心有限。
    pub fn is_valid(&self) -> bool {
        self.segments >= 3
            && self.rings >= 3
            && self.radius.is_finite()
            && self.radius > 0.0
            && self.center.is_finite()
    }

    /// 面数与顶点数预览；参数不可用时全零。
    pub fn counts(&self) -> SphereCounts {
        if !self.is_valid() {
            return SphereCounts::default();
        }
        let segments = self.segments as usize;
        let rings = self.rings as usize;
        let quads = segments * (rings - 2);
        let pole_triangles = 2 * segments;
        SphereCounts {
            vertices: (segments + 1) * (rings + 1),
            quads,
            pole_triangles,
            triangles: quads * 2 + pole_triangles,
        }
    }

    /// 生成网格。参数不可用时返回空网格（不做静默夹取）。
    pub fn generate(&self) -> Mesh {
        if !self.is_valid() {
            return Mesh::empty();
        }
        Mesh::from_triangles(
            crate::geom::primitive::sphere_lattice(self.center, self.radius, self.segments, self.rings),
            crate::geom::primitive::sphere_indices(self.segments, self.rings),
        )
        .with_quads(crate::geom::primitive::sphere_quads(self.segments, self.rings))
    }

    /// 反过来求解：给**目标三角形数**，找一个最接近的 `(segments, rings)`。
    ///
    /// 公式是 `2·segments·(rings−1)`（见 [`Self::counts`]），不是 `sqrt(tris/2)`——
    /// 用后者反解会把 1000 面算成 992，读数就跟着错（这条踩过）。
    /// `segments` 在 3..=512 上搜，每档再试 `rings−1`、`rings`、`rings+1` 三个候选，取绝对误差最小。
    ///
    /// 用途：按面数造测试模型。五类极限负载里 ②（50 万物体 × <200 面）、
    /// ③（1000 模型 × 10 万面）、⑤（10 万模型 × 10 万面）都需要「给个面数，来一份网格」，
    /// 手填 `segments/rings` 既对不准也难复跑。
    ///
    /// `target` 夹在 `8 ..= 2·512·511`；半径 1、球心原点——位置/大小由调用方用矩阵摆。
    /// 实际面数用 `self.counts().triangles` 读，别假设它正好等于 `target`。
    pub fn nearest_triangles(target: usize) -> Self {
        const SEG_MAX: u32 = 512;
        let target = target.clamp(8, 2 * 512 * 511);
        let mut best = (3u32, 3u32, usize::MAX);
        for segments in 3..=SEG_MAX {
            let base = (target / (2 * segments as usize))
                .saturating_add(1)
                .clamp(3, SEG_MAX as usize) as u32;
            for rings in [
                base.saturating_sub(1).max(3),
                base,
                (base + 1).min(SEG_MAX),
            ] {
                let err = (2 * segments as usize * (rings as usize - 1)).abs_diff(target);
                if err < best.2 {
                    best = (segments, rings, err);
                }
            }
        }
        Self {
            segments: best.0,
            rings: best.1,
            radius: 1.0,
            center: Vec3::ZERO,
        }
    }
}

/// 生成单位 UV 球（半径 1、球心在原点、`+Z` 为极轴）织到指定密度。
///
/// 这是「把球织到多密」的操作入口；要「一颗球」用 `primitive::uv_sphere(radius)`。
pub fn uv_sphere_with(segments: u32, rings: u32) -> Mesh {
    SphereDesc {
        segments,
        rings,
        radius: 1.0,
        center: Vec3::ZERO,
    }
    .generate()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> SphereDesc {
        SphereDesc {
            segments: 8,
            rings: 6,
            radius: 2.0,
            center: Vec3::new(1.0, 0.0, 0.0),
        }
    }

    #[test]
    fn counts_match_generated_mesh() {
        let mut descs = vec![small()];
        for (segments, rings) in [(3, 3), (37, 21), (100, 51)] {
            descs.push(SphereDesc {
                segments,
                rings,
                radius: 1.0,
                center: Vec3::ZERO,
            });
        }
        for desc in descs {
            let counts = desc.counts();
            let mesh = desc.generate();
            assert_eq!(mesh.vertices().len(), counts.vertices, "{desc:?}");
            assert_eq!(mesh.quad_count(), counts.quads, "{desc:?}");
            assert_eq!(mesh.triangle_count(), counts.triangles, "{desc:?}");
            assert_eq!(mesh.indices().len(), counts.triangles * 3, "{desc:?}");
        }
    }

    #[test]
    fn count_formula_is_the_only_source() {
        for (segments, rings) in [(4u32, 4u32), (250, 201), (7, 13)] {
            let counts = SphereDesc {
                segments,
                rings,
                radius: 1.0,
                center: Vec3::ZERO,
            }
            .counts();
            let (s, r) = (segments as usize, rings as usize);
            assert_eq!(counts.vertices, (s + 1) * (r + 1));
            assert_eq!(counts.quads, s * (r - 2));
            assert_eq!(counts.pole_triangles, 2 * s);
            assert_eq!(counts.triangles, 2 * s * (r - 1));
        }
    }

    #[test]
    fn winding_is_counter_clockwise_from_outside() {
        let desc = SphereDesc {
            segments: 12,
            rings: 8,
            radius: 1.0,
            center: Vec3::ZERO,
        };
        let mesh = desc.generate();
        for tri in 0..mesh.triangle_count() {
            let [a, b, c] = mesh.triangle(tri).unwrap();
            let area2 = (b - a).cross(c - a);
            assert!(area2.length() > 1e-9, "degenerate triangle at {tri}");
            let centroid = (a + b + c) * (1.0 / 3.0);
            assert!(area2.dot(centroid) > 0.0, "inward winding at {tri}");
        }
    }

    #[test]
    fn invalid_desc_yields_empty_mesh() {
        for desc in [
            SphereDesc { segments: 2, rings: 6, radius: 1.0, center: Vec3::ZERO },
            SphereDesc { segments: 8, rings: 2, radius: 1.0, center: Vec3::ZERO },
            SphereDesc { segments: 8, rings: 6, radius: 0.0, center: Vec3::ZERO },
            SphereDesc { segments: 8, rings: 6, radius: -1.0, center: Vec3::ZERO },
        ] {
            assert!(!desc.is_valid());
            assert_eq!(desc.counts(), SphereCounts::default());
            assert!(desc.generate().is_empty());
        }
    }

    #[test]
    fn base_sphere_is_the_coarsest_closed_lattice() {
        // 基础球 + 织密操作必须同源：密度等于基础织法时两者逐位相同。
        let base = crate::geom::primitive::uv_sphere(1.0);
        let same = uv_sphere_with(
            crate::geom::primitive::BASE_SEGMENTS,
            crate::geom::primitive::BASE_RINGS,
        );
        assert_eq!(base.indices(), same.indices());
        assert_eq!(base.vertices().len(), same.vertices().len());
        for (a, b) in base.vertices().iter().zip(same.vertices()) {
            assert!((a.position() - b.position()).length() < 1e-6);
            assert!((a.normal() - b.normal()).length() < 1e-6);
        }
    }
}
