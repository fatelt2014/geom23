//! 顶点空间索引（`网格.md` §8「空间索引」）：开始雕刻时建一次，之后每笔只查笔刷范围内顶点。
//!
//! 实现口径（`geom23_num` 未落地前的过渡实现，按文末十行提醒第 10 条用「均匀网格哈希」顶替）：
//! - 建索引时按 `cell_size` 把顶点装进 `(i64, i64, i64)` 格桶；`cell_size == 0` 自动取
//!   包围盒对角线 / 1000（全重合或空网格时取 1e-3）；
//! - 球查询遍历球包围盒覆盖到的格子，桶内逐个比距离 `≤ radius`，结果写入 `out`（先清空，再升序排好）；
//! - 索引存的是**建索引那一刻**的坐标快照（`SpatialIndex` 不改网格）；网格点动过之后要重建。
//!
//! ```text
//! // 需要 geom23_num 补的 API（十行提醒）
//! 1  均匀网格 / KD 树构建：输入顶点坐标，输出可查询索引
//! 2  半径查询：给定球心与半径，返回候选顶点下标（不保证数量有序）
//! 3  最近顶点查询：给点找 k 个最近顶点（笔刷落点吸附）
//! 4  并行构建：百万顶点建索引要控制在毫秒级
//! 5  查询可复用缓冲：避免每帧分配
//! 6  查询结果确定性：同输入同顺序，便于快照测试
//! 7  与 geom23_math::bbox::Bvh 的关系：BVH 服务射线求交，本索服务半径查询，别混用
//! 8  并行度由 contracts::job 的工作池给，库内不自建线程
//! 9  以上都放 l1_geom23_num，本 crate 只调用
//! 10 未落地前用均匀网格哈希顶替，并在调用处标注替换点
//! ```

use std::collections::HashMap;

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;

/// 顶点空间索引。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpatialIndex {
    cell_size: f64,
    vertex_count: usize,
    /// 建索引时的顶点坐标快照。
    points: Vec<[f64; 3]>,
    /// 格坐标 → 该格内顶点下标（升序）。
    cells: HashMap<(i64, i64, i64), Vec<u32>>,
}

/// 点落到哪个格。
fn cell_of(p: [f64; 3], cell: f64) -> (i64, i64, i64) {
    (
        (p[0] / cell).floor() as i64,
        (p[1] / cell).floor() as i64,
        (p[2] / cell).floor() as i64,
    )
}

impl SpatialIndex {
    /// 按给定格子尺寸建索引（`cell_size` 非正时自动取包围盒对角线的千分之一）。
    ///
    /// `cell_size` 为 NaN / 负数 / 无穷返回 [`MeshError::InvalidParam`]。
    pub fn build(mesh: &Mesh, cell_size: f64) -> Result<Self> {
        if !cell_size.is_finite() || cell_size < 0.0 {
            return Err(MeshError::InvalidParam(
                "spatial：cell_size 须为有限且不小于 0（0 表示自动取包围盒对角线 ÷ 1000）",
            ));
        }
        let cell = if cell_size > 0.0 {
            cell_size
        } else {
            let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for p in &mesh.points {
                for axis in 0..3 {
                    min[axis] = min[axis].min(p[axis]);
                    max[axis] = max[axis].max(p[axis]);
                }
            }
            let diag = if mesh.points.is_empty() {
                0.0
            } else {
                ((max[0] - min[0]).powi(2) + (max[1] - min[1]).powi(2) + (max[2] - min[2]).powi(2))
                    .sqrt()
            };
            if diag > 0.0 {
                diag / 1000.0
            } else {
                1e-3
            }
        };
        let points = mesh.points.clone();
        let mut cells: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
        for (vertex, p) in points.iter().enumerate() {
            cells
                .entry(cell_of(*p, cell))
                .or_default()
                .push(vertex as u32);
        }
        Ok(Self {
            cell_size: cell,
            vertex_count: points.len(),
            points,
            cells,
        })
    }

    /// 格子尺寸，单位米。
    #[must_use]
    pub fn cell_size(&self) -> f64 {
        self.cell_size
    }

    /// 建索引时的顶点数。
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.vertex_count
    }

    /// 查询落在球内的顶点，写入 `out` 并返回个数（复用缓冲，不每帧分配）。
    ///
    /// 结果先清空 `out` 再写入，按顶点号升序（确定性，同输入同顺序）。
    /// `radius` 非有限或为负、索引为空时返回 0（`out` 被清空）。
    pub fn query_sphere(&self, center: [f64; 3], radius: f64, out: &mut Vec<u32>) -> usize {
        out.clear();
        if !radius.is_finite() || radius < 0.0 || self.points.is_empty() {
            return 0;
        }
        if center.iter().any(|v| !v.is_finite()) {
            return 0;
        }
        let cell = self.cell_size;
        let lo = cell_of(
            [center[0] - radius, center[1] - radius, center[2] - radius],
            cell,
        );
        let hi = cell_of(
            [center[0] + radius, center[1] + radius, center[2] + radius],
            cell,
        );
        let limit = radius * radius;
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for z in lo.2..=hi.2 {
                    let Some(bucket) = self.cells.get(&(x, y, z)) else {
                        continue;
                    };
                    for &vertex in bucket {
                        let p = self.points[vertex as usize];
                        let d2 = (p[0] - center[0]).powi(2)
                            + (p[1] - center[1]).powi(2)
                            + (p[2] - center[2]).powi(2);
                        if d2 <= limit {
                            out.push(vertex);
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Mesh {
        crate::cube::build(&crate::cube::CubeSpec::default()).unwrap()
    }

    #[test]
    fn negative_or_non_finite_cell_size_is_invalid() {
        let mesh = Mesh::new();
        assert!(matches!(
            SpatialIndex::build(&mesh, -1.0),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            SpatialIndex::build(&mesh, f64::NAN),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            SpatialIndex::build(&mesh, f64::INFINITY),
            Err(MeshError::InvalidParam(_))
        ));
    }

    #[test]
    fn default_index_is_empty() {
        let index = SpatialIndex::default();
        assert_eq!(index.vertex_count(), 0);
        assert_eq!(index.cell_size(), 0.0);
        let mut out = vec![7, 8, 9];
        assert_eq!(index.query_sphere([0.0; 3], 1.0, &mut out), 0);
        assert!(out.is_empty(), "查询前先清空复用缓冲");
    }

    #[test]
    fn zero_cell_size_picks_the_auto_cell() {
        let index = SpatialIndex::build(&cube(), 0.0).unwrap();
        assert_eq!(index.vertex_count(), 8);
        let diag = 3.0_f64.sqrt();
        assert!((index.cell_size() - diag / 1000.0).abs() < 1e-12);
        // 空网格：格子尺寸退化为 1e-3，不会除零。
        let empty = SpatialIndex::build(&Mesh::new(), 0.0).unwrap();
        assert_eq!(empty.vertex_count(), 0);
        assert!((empty.cell_size() - 1e-3).abs() < 1e-15);
    }

    #[test]
    fn sphere_query_returns_vertices_sorted_and_reuses_the_buffer() {
        // 单位立方体（默认 CubeSpec 为 1 米边长、居中或角点都已由 cube::build 定，这里只按质心算）。
        let mesh = cube();
        let centroid = mesh.points.iter().fold([0.0; 3], |acc, p| {
            [acc[0] + p[0], acc[1] + p[1], acc[2] + p[2]]
        });
        let centroid = [
            centroid[0] / mesh.points.len() as f64,
            centroid[1] / mesh.points.len() as f64,
            centroid[2] / mesh.points.len() as f64,
        ];
        let index = SpatialIndex::build(&mesh, 0.25).unwrap();
        let mut out = vec![99, 98];
        // 半径覆盖所有 8 个角点（质心到角点 = √3/2 ≈ 0.866）。
        let count = index.query_sphere(centroid, 0.87, &mut out);
        assert_eq!(count, 8);
        assert_eq!(out, vec![0, 1, 2, 3, 4, 5, 6, 7]);
        // 半径太小：没有点。
        assert_eq!(index.query_sphere(centroid, 0.1, &mut out), 0);
        assert!(out.is_empty());
        // 非法半径：0 个点。
        assert_eq!(index.query_sphere(centroid, -1.0, &mut out), 0);
        assert_eq!(index.query_sphere(centroid, f64::NAN, &mut out), 0);

        // 精确命中单个顶点：以顶点 0 为球心、半径 0 → 只有它自己。
        let first = mesh.points[0];
        assert_eq!(index.query_sphere(first, 0.0, &mut out), 1);
        assert_eq!(out, vec![0]);
    }
}
