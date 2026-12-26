//! 平滑（`网格.md` §7）：拉普拉斯平滑，只动点不动拓扑。
//!
//! 口径：每个受影响顶点向「一环邻点的平均」按 `factor` 靠一步，迭代 `iterations` 次；
//! 邻接关系从头到尾不变（同一份半边结构算一次），所以迭代不会漂移。
//! `preserve_boundary` 为真时边界顶点不动——开口网格上平滑边界会把轮廓吃掉。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::select::Selection;
use crate::tool::{EmptyPreview, MeshTool, ToolResult};
use crate::topology::HalfedgeMesh;

/// 平滑工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Smooth;

/// 平滑参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothParams {
    /// 迭代次数。
    pub iterations: u32,
    /// 每步向邻域平均移动的比例，0..=1。
    pub factor: f64,
    /// 保持边界（边界点不动）。
    pub preserve_boundary: bool,
}

impl Default for SmoothParams {
    fn default() -> Self {
        Self {
            iterations: 1,
            factor: 0.5,
            preserve_boundary: true,
        }
    }
}

impl MeshTool for Smooth {
    type Params = SmoothParams;
    type Preview = EmptyPreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        self.neighbourhood(mesh, selection, params)?;
        Ok(EmptyPreview)
    }

    fn apply(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<ToolResult> {
        let (targets, neighbours) = self.neighbourhood(mesh, selection, params)?;
        if targets.is_empty() {
            return Err(MeshError::EmptySelection);
        }
        let mut working = mesh.points.clone();
        for _ in 0..params.iterations {
            let mut next = working.clone();
            for (slot, vertex) in targets.iter().enumerate() {
                let ring = &neighbours[slot];
                if ring.is_empty() {
                    continue;
                }
                let mut average = [0.0_f64; 3];
                for neighbour in ring {
                    let point = working[*neighbour as usize];
                    for axis in 0..3 {
                        average[axis] += point[axis];
                    }
                }
                let count = ring.len() as f64;
                for value in &mut average {
                    *value /= count;
                }
                let current = working[*vertex as usize];
                for axis in 0..3 {
                    next[*vertex as usize][axis] =
                        current[axis] + (average[axis] - current[axis]) * params.factor;
                }
            }
            working = next;
        }
        // 平滑只改坐标不改拓扑：校验过不去就整份回滚。
        let snapshot = mesh.points.clone();
        mesh.points = working;
        if let Err(error) = crate::validate::validate(mesh) {
            mesh.points = snapshot;
            return Err(error);
        }
        let revision = mesh.touch();
        Ok(ToolResult {
            revision,
            ..ToolResult::default()
        })
    }
}

impl Smooth {
    /// 参与平滑的顶点（升序）与各自的一环邻点。
    fn neighbourhood(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &SmoothParams,
    ) -> Result<(Vec<u32>, Vec<Vec<u32>>)> {
        if !(0.0..=1.0).contains(&params.factor) {
            return Err(MeshError::InvalidParam("smooth：factor 必须在 0..=1"));
        }
        if params.iterations == 0 {
            return Err(MeshError::InvalidParam("smooth：iterations 不能为 0"));
        }
        let structure = HalfedgeMesh::build(mesh)?;
        let mut targets = if selection.is_empty() {
            (0..mesh.vertex_count() as u32).collect::<Vec<u32>>()
        } else {
            crate::transform::affected_vertices(mesh, selection)?
        };
        targets.sort_unstable();
        targets.dedup();
        if params.preserve_boundary {
            targets.retain(|vertex| !structure.is_boundary_vertex(*vertex));
        }
        let neighbours = targets
            .iter()
            .map(|vertex| structure.one_ring(*vertex))
            .collect();
        Ok((targets, neighbours))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cube::{self, CubeSpec};
    use crate::plane::{self, PlaneSpec};
    use crate::select::SelectMode;

    #[test]
    fn smooth_defaults_keep_the_boundary() {
        let params = SmoothParams::default();
        assert_eq!(params.iterations, 1);
        assert_eq!(params.factor, 0.5);
        assert!(params.preserve_boundary);
    }

    #[test]
    fn smoothing_pulls_a_bump_toward_the_neighbourhood() {
        // 3×3 网格的中间点抬高，平滑一次应该往下走（邻点都在 y=0）。
        let mut mesh = plane::build(&PlaneSpec {
            width: 2.0,
            depth: 2.0,
            segments: [2, 2],
        })
        .unwrap();
        let center = (0..mesh.vertex_count() as u32)
            .find(|vertex| {
                let point = mesh.points[*vertex as usize];
                point[0].abs() < 1e-9 && point[2].abs() < 1e-9
            })
            .expect("3×3 网格应有中心点");
        mesh.points[center as usize][1] = 1.0;
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, crate::select::SelectOp::Set, &[center]);
        let params = SmoothParams {
            iterations: 1,
            factor: 1.0,
            preserve_boundary: true,
        };
        Smooth.apply(&mut mesh, &selection, &params).unwrap();
        // factor=1 → 直接落到邻点平均（y=0）
        assert!(mesh.points[center as usize][1].abs() < 1e-9);
    }

    #[test]
    fn boundary_vertices_stay_when_preserving() {
        let mut mesh = plane::build(&PlaneSpec {
            width: 2.0,
            depth: 2.0,
            segments: [2, 2],
        })
        .unwrap();
        let before = mesh.points.clone();
        let params = SmoothParams {
            iterations: 2,
            factor: 0.5,
            preserve_boundary: true,
        };
        Smooth.apply(&mut mesh, &Selection::new(), &params).unwrap();
        let structure = HalfedgeMesh::build(&mesh).unwrap();
        for vertex in 0..mesh.vertex_count() as u32 {
            if structure.is_boundary_vertex(vertex) {
                assert_eq!(mesh.points[vertex as usize], before[vertex as usize]);
            }
        }
    }

    #[test]
    fn cube_interior_smoothing_keeps_it_closed() {
        let mut mesh = cube::build(&CubeSpec::default()).unwrap();
        let params = SmoothParams {
            iterations: 1,
            factor: 0.25,
            preserve_boundary: true,
        };
        Smooth.apply(&mut mesh, &Selection::new(), &params).unwrap();
        // 立方体每个顶点都是三面角点、没有边界顶点，平滑会把角收圆。
        crate::validate::validate(&mesh).unwrap();
    }

    #[test]
    fn bad_parameters_are_refused() {
        let mesh = cube::build(&CubeSpec::default()).unwrap();
        let mut mesh = mesh;
        for params in [
            SmoothParams {
                iterations: 0,
                factor: 0.5,
                preserve_boundary: true,
            },
            SmoothParams {
                iterations: 1,
                factor: 1.5,
                preserve_boundary: true,
            },
        ] {
            assert!(matches!(
                Smooth.apply(&mut mesh, &Selection::new(), &params),
                Err(MeshError::InvalidParam(_))
            ));
        }
    }

    #[test]
    fn nothing_to_smooth_is_reported() {
        // 单个四边形全是边界顶点，preserve_boundary 下没有可平滑的点。
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        };
        let params = SmoothParams::default();
        assert!(matches!(
            Smooth.apply(&mut mesh, &Selection::new(), &params),
            Err(MeshError::EmptySelection)
        ));
    }
}
