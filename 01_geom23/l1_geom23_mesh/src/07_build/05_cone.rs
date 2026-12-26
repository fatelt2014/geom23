//! 圆锥（`网格.md` §4 `build`）：Y 为轴，可选底盖。
//!
//! 侧壁由一个顶点扇到一圈底点，底盖与侧壁共用那圈底点；面内逆时针为正面（外法线朝外）。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;

/// 圆锥参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConeSpec {
    /// 底半径，单位米。
    pub radius: f64,
    /// 高，单位米。
    pub height: f64,
    /// 底圈分段数。
    pub segments: u32,
    /// 是否生成底盖。
    pub cap: bool,
}

impl Default for ConeSpec {
    fn default() -> Self {
        Self {
            radius: 0.5,
            height: 1.0,
            segments: 32,
            cap: true,
        }
    }
}

impl ConeSpec {
    /// 参数是否可用（半径与高为正且有限、分段数 ≥ 3）。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.radius.is_finite()
            && self.radius > 0.0
            && self.height.is_finite()
            && self.height > 0.0
            && self.segments >= 3
    }
}

/// 造一个底面在 −Y、顶点在 +Y 的圆锥。
pub fn build(spec: &ConeSpec) -> Result<Mesh> {
    if !spec.is_valid() {
        return Err(MeshError::InvalidParam("cone: 半径与高需为正，分段数 >= 3"));
    }
    let segments = spec.segments as usize;
    let half = spec.height / 2.0;
    let mut points = Vec::with_capacity(segments + 2);
    for segment in 0..segments {
        let azimuth = std::f64::consts::TAU * segment as f64 / segments as f64;
        let (sin_azimuth, cos_azimuth) = azimuth.sin_cos();
        points.push([spec.radius * cos_azimuth, -half, spec.radius * sin_azimuth]);
    }
    let apex = (points.len()) as u32;
    points.push([0.0, half, 0.0]);
    let base_center = (points.len()) as u32;
    points.push([0.0, -half, 0.0]);

    let at = |segment: usize| -> u32 { (segment % segments) as u32 };

    let mut counts = Vec::new();
    let mut indices = Vec::new();
    // 侧壁：(底 i, 顶点, 底 i+1) 的外法线朝外。
    for segment in 0..segments {
        counts.push(3);
        indices.extend_from_slice(&[at(segment), apex, at(segment + 1)]);
    }
    if spec.cap {
        // 底盖朝 −Y：(中心, 底 i, 底 i+1)。
        for segment in 0..segments {
            counts.push(3);
            indices.extend_from_slice(&[base_center, at(segment), at(segment + 1)]);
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
    fn default_spec_is_a_capped_cone() {
        let spec = ConeSpec::default();
        assert!(spec.is_valid());
        assert!(spec.cap);
    }

    #[test]
    fn invalid_specs_are_rejected() {
        let flat = ConeSpec {
            height: 0.0,
            ..ConeSpec::default()
        };
        assert!(!flat.is_valid());
        assert!(matches!(build(&flat), Err(MeshError::InvalidParam(_))));
    }

    #[test]
    fn cone_shares_its_base_ring_with_the_cap() {
        let mesh = build(&ConeSpec {
            segments: 8,
            ..ConeSpec::default()
        })
        .unwrap();
        // 8 个底点 + 顶点 + 底心
        assert_eq!(mesh.points.len(), 10);
        // 8 个侧面 + 8 个底盖三角
        assert_eq!(mesh.face_vertex_counts.len(), 16);
        // 顶点在 +Y、底圈在 −Y
        assert!((mesh.points[8][1] - 0.5).abs() < 1e-12);
        assert!((mesh.points[0][1] + 0.5).abs() < 1e-12);
    }

    #[test]
    fn every_face_normal_points_outward() {
        let mesh = build(&ConeSpec {
            segments: 6,
            ..ConeSpec::default()
        })
        .unwrap();
        let mut start = 0;
        for (face, count) in mesh.face_vertex_counts.iter().enumerate() {
            let count = *count as usize;
            let ids: Vec<usize> = mesh.face_vertex_indices[start..start + count]
                .iter()
                .map(|value| *value as usize)
                .collect();
            let a = mesh.points[ids[0]];
            let b = mesh.points[ids[1]];
            let c = mesh.points[ids[2]];
            let normal = cross(sub(b, a), sub(c, a));
            // 侧壁：法线与「面中心 − 轴上同高那点」同向；底盖：法线朝 −Y
            let centroid = ids
                .iter()
                .fold([0.0; 3], |acc, id| add(acc, mesh.points[*id]));
            let scale = 1.0 / count as f64;
            let centroid = [
                centroid[0] * scale,
                centroid[1] * scale,
                centroid[2] * scale,
            ];
            let reference = if face < 6 { centroid } else { [0.0, -1.0, 0.0] };
            assert!(dot(normal, reference) > 0.0, "锥面片朝内了");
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
