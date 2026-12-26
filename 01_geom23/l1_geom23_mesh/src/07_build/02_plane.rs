//! 平面（`网格.md` §4 `build`）：XZ 平面上的矩形网格，Y 为法线。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;

/// 平面参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneSpec {
    /// X 向长度，单位米。
    pub width: f64,
    /// Z 向长度，单位米。
    pub depth: f64,
    /// 沿 X / Z 的分段数。
    pub segments: [u32; 2],
}

impl Default for PlaneSpec {
    fn default() -> Self {
        Self {
            width: 1.0,
            depth: 1.0,
            segments: [1, 1],
        }
    }
}

impl PlaneSpec {
    /// 参数是否可用（尺寸为正且有限、分段数不为 0）。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.width.is_finite()
            && self.depth.is_finite()
            && self.width > 0.0
            && self.depth > 0.0
            && self.segments.iter().all(|count| *count > 0)
    }
}

/// 造一个躺在 XZ 平面、以原点为中心的矩形（法线 +Y，面内逆时针为正面）。
pub fn build(spec: &PlaneSpec) -> Result<Mesh> {
    if !spec.is_valid() {
        return Err(MeshError::InvalidParam(
            "plane: 宽 / 深需为正且分段数不为 0",
        ));
    }
    let grid_x = spec.segments[0] as usize;
    let grid_z = spec.segments[1] as usize;
    let mut points = Vec::with_capacity((grid_x + 1) * (grid_z + 1));
    for iz in 0..=grid_z {
        // 从 −Z 往 +Z 铺：与 +Y 法线配合，行内 +X、行间 +Z 的顶点序才逆时针。
        let z = (iz as f64 / grid_z as f64 - 0.5) * spec.depth;
        for ix in 0..=grid_x {
            let x = (ix as f64 / grid_x as f64 - 0.5) * spec.width;
            points.push([x, 0.0, z]);
        }
    }
    let row = grid_x + 1;
    let mut counts = Vec::with_capacity(grid_x * grid_z);
    let mut indices = Vec::with_capacity(grid_x * grid_z * 4);
    for iz in 0..grid_z {
        for ix in 0..grid_x {
            let a = (iz * row + ix) as u32;
            let b = a + 1;
            let c = ((iz + 1) * row + ix + 1) as u32;
            let d = ((iz + 1) * row + ix) as u32;
            // (a→b 为 +X，a→d 为 +Z)：+X × +Z = −Y，反过来才是 +Y，故用 a,d,c,b。
            counts.push(4);
            indices.extend_from_slice(&[a, d, c, b]);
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
    fn default_spec_is_a_unit_quad() {
        let spec = PlaneSpec::default();
        assert_eq!(spec.segments, [1, 1]);
        assert!(spec.is_valid());
    }

    #[test]
    fn non_positive_size_is_refused() {
        let spec = PlaneSpec {
            width: 0.0,
            ..PlaneSpec::default()
        };
        assert!(!spec.is_valid());
        assert!(matches!(build(&spec), Err(MeshError::InvalidParam(_))));
    }

    #[test]
    fn single_segment_plane_is_one_quad_facing_up() {
        let mesh = build(&PlaneSpec::default()).unwrap();
        assert_eq!(mesh.points.len(), 4);
        assert_eq!(mesh.face_vertex_counts, vec![4]);
        assert_eq!(mesh.face_vertex_indices, vec![0, 2, 3, 1]);
        // 前三点叉乘要指 +Y
        let a = mesh.points[mesh.face_vertex_indices[0] as usize];
        let b = mesh.points[mesh.face_vertex_indices[1] as usize];
        let c = mesh.points[mesh.face_vertex_indices[2] as usize];
        let normal = cross(sub(b, a), sub(c, a));
        assert!(normal[1] > 0.0, "平面法线应朝 +Y，实际 {normal:?}");
    }

    #[test]
    fn segments_multiply_the_quad_count() {
        let mesh = build(&PlaneSpec {
            segments: [3, 2],
            ..PlaneSpec::default()
        })
        .unwrap();
        assert_eq!(mesh.points.len(), 4 * 3);
        assert_eq!(mesh.face_vertex_counts.len(), 6);
    }

    fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }
}
