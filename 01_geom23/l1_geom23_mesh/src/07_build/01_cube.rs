//! 立方体（`网格.md` §4 `build`）：基本体之一，输出扁平数组网格。
//!
//! 每个面按 `segments` 铺一张网格，最后按坐标**焊点**（同一角点只留一份），
//! 所以单段立方体是 8 点 6 面，分段立方体也不会在棱上留下重叠顶点。
//! 面内顶点逆时针为正面（`00_doc/00_契约.md` §2.1），外法线朝外。

use std::collections::HashMap;

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;

/// 立方体参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubeSpec {
    /// 三边长度，单位米。
    pub size: [f64; 3],
    /// 每边分段数，1 为单段（每面一个四边面）。
    pub segments: [u32; 3],
}

impl Default for CubeSpec {
    fn default() -> Self {
        Self {
            size: [1.0, 1.0, 1.0],
            segments: [1, 1, 1],
        }
    }
}

impl CubeSpec {
    /// 参数是否可用（边长有限且为正、分段数不为 0）。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.size
            .iter()
            .all(|value| value.is_finite() && *value > 0.0)
            && self.segments.iter().all(|count| *count > 0)
    }
}

/// 焊点用的坐标量化（1e-9 的格子内视为同一个点）。
const WELD: f64 = 1e9;

/// 造一个以原点为中心的立方体（面内逆时针为正面，`00_doc/00_契约.md` §2.1）。
pub fn build(spec: &CubeSpec) -> Result<Mesh> {
    if !spec.is_valid() {
        return Err(MeshError::InvalidParam("cube: 边长需为正且分段数不为 0"));
    }
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut welded: HashMap<[i64; 3], u32> = HashMap::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for axis in 0..3 {
        // `u` / `v` 取另外两轴，且 `e_u × e_v = e_axis`，所以正方向面的逆时针顺序直接给外法线。
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        for sign in [-1.0_f64, 1.0] {
            let grid_u = spec.segments[u] as usize;
            let grid_v = spec.segments[v] as usize;
            let mut node = vec![0_u32; (grid_u + 1) * (grid_v + 1)];
            for iv in 0..=grid_v {
                for iu in 0..=grid_u {
                    let mut position = [0.0_f64; 3];
                    let fu = iu as f64 / grid_u as f64 - 0.5;
                    let fv = iv as f64 / grid_v as f64 - 0.5;
                    position[axis] = sign * spec.size[axis] / 2.0;
                    position[u] = fu * spec.size[u];
                    position[v] = fv * spec.size[v];
                    let key = [
                        (position[0] * WELD).round() as i64,
                        (position[1] * WELD).round() as i64,
                        (position[2] * WELD).round() as i64,
                    ];
                    let index = *welded.entry(key).or_insert_with(|| {
                        points.push(position);
                        (points.len() - 1) as u32
                    });
                    node[iv * (grid_u + 1) + iu] = index;
                }
            }
            for iv in 0..grid_v {
                for iu in 0..grid_u {
                    let a = node[iv * (grid_u + 1) + iu];
                    let b = node[iv * (grid_u + 1) + iu + 1];
                    let c = node[(iv + 1) * (grid_u + 1) + iu + 1];
                    let d = node[(iv + 1) * (grid_u + 1) + iu];
                    let quad = if sign > 0.0 {
                        [a, b, c, d]
                    } else {
                        // 反向面从里侧看才是逆时针，翻一次序。
                        [a, d, c, b]
                    };
                    counts.push(4);
                    indices.extend_from_slice(&quad);
                }
            }
        }
    }

    Ok(Mesh {
        points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        ..Mesh::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_spec_is_a_unit_cube() {
        let spec = CubeSpec::default();
        assert_eq!(spec.size, [1.0, 1.0, 1.0]);
        assert_eq!(spec.segments, [1, 1, 1]);
        assert!(spec.is_valid());
    }

    #[test]
    fn zero_segments_is_invalid() {
        let spec = CubeSpec {
            segments: [1, 0, 1],
            ..CubeSpec::default()
        };
        assert!(!spec.is_valid());
        assert!(matches!(build(&spec), Err(MeshError::InvalidParam(_))));
    }

    #[test]
    fn single_segment_cube_is_eight_points_six_quads() {
        let mesh = build(&CubeSpec::default()).unwrap();
        assert_eq!(mesh.points.len(), 8);
        assert_eq!(mesh.face_vertex_counts.len(), 6);
        assert!(mesh.face_vertex_counts.iter().all(|count| *count == 4));
        assert_eq!(mesh.face_vertex_indices.len(), 24);
        // 各点都在 ±0.5 的角上
        assert!(mesh
            .points
            .iter()
            .all(|point| point.iter().all(|value| (value.abs() - 0.5).abs() < 1e-12)));
    }

    #[test]
    fn segmented_cube_welds_shared_edges() {
        let mesh = build(&CubeSpec {
            segments: [2, 2, 2],
            ..CubeSpec::default()
        })
        .unwrap();
        // 3×3×3 格子里的表面点：27 个格子点减掉体心的 1 个，共 26 个，且没有重复。
        assert_eq!(mesh.points.len(), 26);
        assert_eq!(mesh.face_vertex_counts.len(), 6 * 4);
    }

    #[test]
    fn every_face_normal_points_outward() {
        let mesh = build(&CubeSpec::default()).unwrap();
        let mut start = 0;
        for count in &mesh.face_vertex_counts {
            let count = *count as usize;
            let index: Vec<usize> = mesh.face_vertex_indices[start..start + count]
                .iter()
                .map(|value| *value as usize)
                .collect();
            let a = mesh.points[index[0]];
            let b = mesh.points[index[1]];
            let c = mesh.points[index[2]];
            let normal = cross(sub(b, a), sub(c, a));
            let centroid = index
                .iter()
                .fold([0.0; 3], |acc, id| add(acc, mesh.points[*id]));
            assert!(dot(normal, centroid) > 0.0, "面朝向内了");
            start += count;
        }
    }

    fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
    }

    fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }
}
