//! 合并（`网格.md` §7）：按距离合并重复顶点，顺带清理退化面。
//!
//! 实现口径（落到 V3 契约 `Mesh` 上）：
//! - 距离 ≤ `threshold` 的顶点并成一个（并查集 + 空间哈希网格，邻域 27 格内查）；
//!   合并后位置取簇内各点坐标的平均；簇保留最小原始编号作为代表点；
//! - `selected_only` 为真时只有选择集里的顶点参与合并，其它顶点原样不动；
//! - 面环里把顶点换成代表点后去掉相邻重复；不足 3 个顶点、出现重复顶点、
//!   或与已保留面共用同一条**有向边**（合并后会重叠）的面一并清掉；
//! - 顶点表压紧：只保留各簇代表点（按原编号升序重排）；
//! - 输出不保留法线 / UV / 切线 / primvar（顶点表变了，旧属性会错位）。

use std::collections::{HashMap, HashSet};

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::select::Selection;
use crate::tool::{EmptyPreview, MeshTool, ToolResult};

/// 合并工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Merge;

/// 合并参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MergeParams {
    /// 距离阈值，单位米；两顶点距离小于等于它即合并成一个。
    pub threshold: f64,
    /// 只在选择集范围内合并（`false` 时全网格）。
    pub selected_only: bool,
}

impl Default for MergeParams {
    fn default() -> Self {
        Self {
            threshold: 1e-6,
            selected_only: false,
        }
    }
}

/// 合并后的新网格 + 工具产物。
struct Outcome {
    mesh: Mesh,
    result: ToolResult,
}

/// 并查集找根（带路径对折）。
fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// 按参数跑一遍合并（不改入参）。
fn plan(mesh: &Mesh, selection: &Selection, params: &MergeParams) -> Result<Outcome> {
    if !params.threshold.is_finite() {
        return Err(MeshError::NotFinite {
            context: "merge：threshold",
        });
    }
    if params.threshold < 0.0 {
        return Err(MeshError::InvalidParam("merge：threshold 不能为负"));
    }
    let vertex_count = mesh.vertex_count();
    let face_count = mesh.face_count();

    // 参与合并的顶点集合。
    let mergeable: Vec<bool> = if params.selected_only {
        if let Some(&bad) = selection
            .vertices
            .iter()
            .find(|&&id| id as usize >= vertex_count)
        {
            return Err(MeshError::IndexOutOfBounds {
                context: "merge：顶点号越界",
                index: bad as usize,
                len: vertex_count,
            });
        }
        (0..vertex_count as u32)
            .map(|vertex| selection.vertices.contains(vertex))
            .collect()
    } else {
        vec![true; vertex_count]
    };

    // 空间哈希：格边长取阈值（为 0 时取极小值，只并完全重合的点）。
    let cell = if params.threshold > 0.0 {
        params.threshold
    } else {
        1e-12
    };
    let cell_key = |p: [f64; 3]| -> (i64, i64, i64) {
        (
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        )
    };

    let mut parent: Vec<usize> = (0..vertex_count).collect();
    let mut grid: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
    let limit2 = params.threshold * params.threshold;
    for vertex in 0..vertex_count as u32 {
        if !mergeable[vertex as usize] {
            continue;
        }
        let p = mesh.points[vertex as usize];
        let (kx, ky, kz) = cell_key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(bucket) = grid.get(&(kx + dx, ky + dy, kz + dz)) else {
                        continue;
                    };
                    for &other in bucket {
                        let q = mesh.points[other as usize];
                        let d2 =
                            (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
                        if d2 <= limit2 {
                            let root_a = find(&mut parent, vertex as usize);
                            let root_b = find(&mut parent, other as usize);
                            if root_a != root_b {
                                // 编号小的当根，代表点就是簇里最小的原始编号。
                                let (keep, drop) = if root_a < root_b {
                                    (root_a, root_b)
                                } else {
                                    (root_b, root_a)
                                };
                                parent[drop] = keep;
                            }
                        }
                    }
                }
            }
        }
        grid.entry((kx, ky, kz)).or_default().push(vertex);
    }

    // 统计每个簇：代表点编号（根）与簇内坐标和。
    let mut sum = vec![[0.0f64; 3]; vertex_count];
    let mut count = vec![0usize; vertex_count];
    for (vertex, p) in mesh.points.iter().enumerate() {
        let root = find(&mut parent, vertex);
        for axis in 0..3 {
            sum[root][axis] += p[axis];
        }
        count[root] += 1;
    }

    // 新顶点表：各簇代表点（根 == 自身），按原编号升序压紧。
    let mut remap = vec![0u32; vertex_count];
    let mut new_points: Vec<[f64; 3]> = Vec::new();
    let mut removed_vertices: Vec<u32> = Vec::new();
    for (vertex, slot) in remap.iter_mut().enumerate() {
        let root = find(&mut parent, vertex);
        if root == vertex {
            *slot = new_points.len() as u32;
            let n = count[root].max(1) as f64;
            new_points.push([sum[root][0] / n, sum[root][1] / n, sum[root][2] / n]);
        } else {
            removed_vertices.push(vertex as u32);
        }
    }

    // 面清理：换代表点 → 去相邻重复 → 不足 3 点 / 重复点 / 有向边冲突的整面丢掉。
    let mut counts: Vec<u32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut removed_faces: Vec<u32> = Vec::new();
    let mut directed: HashSet<(u32, u32)> = HashSet::new();
    for face in 0..face_count as u32 {
        let corners = mesh.face(face)?;
        let mut mapped: Vec<u32> = Vec::new();
        for &vertex in corners {
            let target = remap[find(&mut parent, vertex as usize)];
            if mapped.last() != Some(&target) {
                mapped.push(target);
            }
        }
        while mapped.len() >= 2 && mapped.first() == mapped.last() {
            mapped.pop();
        }
        let mut unique = mapped.clone();
        unique.sort_unstable();
        unique.dedup();
        let mut drop_face = mapped.len() < 3 || unique.len() != mapped.len();
        if !drop_face {
            let len = mapped.len();
            let mut edges = Vec::with_capacity(len);
            for slot in 0..len {
                let edge = (mapped[slot], mapped[(slot + 1) % len]);
                if directed.contains(&edge) {
                    drop_face = true;
                    break;
                }
                edges.push(edge);
            }
            if !drop_face {
                directed.extend(edges);
            }
        }
        if drop_face {
            removed_faces.push(face);
        } else {
            counts.push(mapped.len() as u32);
            indices.extend_from_slice(&mapped);
        }
    }

    let new_mesh = Mesh {
        points: new_points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        orientation: mesh.orientation,
        ..Mesh::new()
    };
    crate::validate::validate(&new_mesh)?;
    Ok(Outcome {
        result: ToolResult {
            removed_vertices,
            removed_faces,
            revision: new_mesh.revision,
            ..ToolResult::default()
        },
        mesh: new_mesh,
    })
}

impl MeshTool for Merge {
    type Params = MergeParams;
    type Preview = EmptyPreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        let _ = plan(mesh, selection, params)?;
        Ok(EmptyPreview)
    }

    fn apply(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<ToolResult> {
        let mut outcome = plan(mesh, selection, params)?;
        if outcome.result.removed_vertices.is_empty() && outcome.result.removed_faces.is_empty() {
            // 没有任何可合并的顶点：网格原样不动。
            return Ok(ToolResult::new(mesh.revision));
        }
        let revision = outcome.mesh.touch();
        outcome.result.revision = revision;
        *mesh = outcome.mesh;
        Ok(outcome.result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::{SelectMode, SelectOp};

    #[test]
    fn merge_threshold_defaults_to_a_micrometre() {
        let params = MergeParams::default();
        assert_eq!(params.threshold, 1e-6);
        assert!(!params.selected_only);
    }

    #[test]
    fn duplicate_seam_vertices_are_welded_and_the_duplicate_face_is_dropped() {
        // 两个三角形位置完全重合但顶点编号不同（缝合缝没焊）：
        // 点 3、4、5 分别与 0、1、2 重合。
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![3, 3],
            face_vertex_indices: vec![0, 1, 2, 3, 4, 5],
            ..Mesh::new()
        };
        let result = Merge
            .apply(&mut mesh, &Selection::new(), &MergeParams::default())
            .unwrap();
        // 焊成 3 个点；两个面变成同一个三角形 → 只留一个。
        assert_eq!(mesh.vertex_count(), 3);
        assert_eq!(mesh.face_count(), 1);
        assert_eq!(result.removed_vertices, vec![3, 4, 5]);
        assert_eq!(result.removed_faces, vec![1]);
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn nothing_to_merge_leaves_the_mesh_untouched() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let before = mesh.clone();
        let result = Merge
            .apply(&mut mesh, &Selection::new(), &MergeParams::default())
            .unwrap();
        assert!(result.is_empty());
        assert_eq!(mesh, before);
    }

    #[test]
    fn selected_only_leaves_unselected_duplicates_alone() {
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
            ],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        };
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, SelectOp::Set, &[0]);
        let result = Merge
            .apply(
                &mut mesh,
                &selection,
                &MergeParams {
                    threshold: 1e-6,
                    selected_only: true,
                },
            )
            .unwrap();
        // 只有顶点 0 参与合并，顶点 3 没选中 → 不合。
        assert!(result.is_empty());
        assert_eq!(mesh.vertex_count(), 4);
    }

    #[test]
    fn negative_or_non_finite_threshold_is_refused() {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        assert!(matches!(
            Merge.apply(
                &mut mesh,
                &Selection::new(),
                &MergeParams {
                    threshold: -1.0,
                    selected_only: false
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(matches!(
            Merge.apply(
                &mut mesh,
                &Selection::new(),
                &MergeParams {
                    threshold: f64::NAN,
                    selected_only: false
                }
            ),
            Err(MeshError::NotFinite { .. })
        ));
    }
}
