//! 圆柱（`网格.md` §4 `build`）：Y 为轴，可选上下封盖。
//!
//! 侧壁一圈 `segments` 段、上下两圈顶点与封盖共用（不重复造点）；封盖是中心点扇。
//! 面内逆时针为正面（外法线朝外）。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;

/// 圆柱参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CylinderSpec {
    /// 半径，单位米。
    pub radius: f64,
    /// 高，单位米。
    pub height: f64,
    /// 侧向分段数。
    pub segments: u32,
    /// 是否生成封盖。
    pub cap: bool,
}

impl Default for CylinderSpec {
    fn default() -> Self {
        Self {
            radius: 0.5,
            height: 1.0,
            segments: 32,
            cap: true,
        }
    }
}

impl CylinderSpec {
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

/// 造一个以原点为中心、Y 为轴的圆柱。
pub fn build(spec: &CylinderSpec) -> Result<Mesh> {
    if !spec.is_valid() {
        return Err(MeshError::InvalidParam(
            "cylinder: 半径与高需为正，分段数 >= 3",
        ));
    }
    let segments = spec.segments as usize;
    let half = spec.height / 2.0;
    let mut points = Vec::with_capacity(segments * 2 + 2);
    // 底圈 0..segments，顶圈 segments..2*segments
    for level in [-half, half] {
        for segment in 0..segments {
            let azimuth = std::f64::consts::TAU * segment as f64 / segments as f64;
            let (sin_azimuth, cos_azimuth) = azimuth.sin_cos();
            points.push([spec.radius * cos_azimuth, level, spec.radius * sin_azimuth]);
        }
    }
    let bottom_center = (points.len()) as u32;
    points.push([0.0, -half, 0.0]);
    let top_center = (points.len()) as u32;
    points.push([0.0, half, 0.0]);

    let at =
        |level: usize, segment: usize| -> u32 { (level * segments + segment % segments) as u32 };

    let mut counts = Vec::new();
    let mut indices = Vec::new();
    // 侧壁：(底 i, 顶 i, 顶 i+1, 底 i+1) 的外法线朝外。
    for segment in 0..segments {
        counts.push(4);
        indices.extend_from_slice(&[
            at(0, segment),
            at(1, segment),
            at(1, segment + 1),
            at(0, segment + 1),
        ]);
    }
    if spec.cap {
        // 顶盖朝 +Y：(中心, 顶 i+1, 顶 i)；底盖朝 −Y 反向。
        for segment in 0..segments {
            counts.push(3);
            indices.extend_from_slice(&[top_center, at(1, segment + 1), at(1, segment)]);
            counts.push(3);
            indices.extend_from_slice(&[bottom_center, at(0, segment), at(0, segment + 1)]);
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
    fn default_spec_is_a_capped_cylinder() {
        let spec = CylinderSpec::default();
        assert!(spec.is_valid());
        assert!(spec.cap);
    }

    #[test]
    fn invalid_specs_are_rejected() {
        let flat = CylinderSpec {
            radius: 0.0,
            ..CylinderSpec::default()
        };
        assert!(!flat.is_valid());
        assert!(matches!(build(&flat), Err(MeshError::InvalidParam(_))));
        let coarse = CylinderSpec {
            segments: 2,
            ..CylinderSpec::default()
        };
        assert!(!coarse.is_valid());
    }

    #[test]
    fn capped_cylinder_shares_rings_with_its_caps() {
        let spec = CylinderSpec {
            segments: 8,
            ..CylinderSpec::default()
        };
        let mesh = build(&spec).unwrap();
        // 两圈 8 点 + 两个中心点
        assert_eq!(mesh.points.len(), 18);
        // 8 个侧面 + 8 个顶盖三角 + 8 个底盖三角
        assert_eq!(mesh.face_vertex_counts.len(), 24);
        assert_eq!(
            mesh.face_vertex_counts
                .iter()
                .filter(|count| **count == 3)
                .count(),
            16
        );
    }

    #[test]
    fn cap_can_be_switched_off() {
        let mesh = build(&CylinderSpec {
            segments: 6,
            cap: false,
            ..CylinderSpec::default()
        })
        .unwrap();
        assert_eq!(mesh.face_vertex_counts.len(), 6);
        assert!(mesh.face_vertex_counts.iter().all(|count| *count == 4));
    }

    #[test]
    fn side_and_caps_face_outward() {
        let mesh = build(&CylinderSpec {
            segments: 6,
            ..CylinderSpec::default()
        })
        .unwrap();
        let origin = [0.0, 0.0, 0.0];
        let mut start = 0;
        for count in &mesh.face_vertex_counts {
            let count = *count as usize;
            let ids: Vec<usize> = mesh.face_vertex_indices[start..start + count]
                .iter()
                .map(|value| *value as usize)
                .collect();
            let normal = face_normal(&mesh.points, &ids);
            // 侧壁用面中心比较；封盖用中心点方向（轴向）比较
            let centroid = ids
                .iter()
                .fold(origin, |acc, id| add(acc, mesh.points[*id]));
            let scale = 1.0 / count as f64;
            let centroid = [
                centroid[0] * scale,
                centroid[1] * scale,
                centroid[2] * scale,
            ];
            let reference = if count == 3 {
                // 封盖：面中心相对圆心的方向就是法线方向（顶盖上 / 底下）
                [0.0, centroid[1], 0.0]
            } else {
                centroid
            };
            assert!(dot(normal, reference) > 0.0, "柱面片朝内了");
            start += count;
        }
    }

    fn face_normal(points: &[[f64; 3]], ids: &[usize]) -> [f64; 3] {
        let a = points[ids[0]];
        let b = points[ids[1]];
        let c = points[ids[2]];
        cross(sub(b, a), sub(c, a))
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
