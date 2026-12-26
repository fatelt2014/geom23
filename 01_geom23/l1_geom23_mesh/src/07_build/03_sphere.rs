//! 球（`网格.md` §4 `build`）：UV 球为主，二十面体球留到细化期。
//!
//! UV 球：Y 为极轴，纬向 `rings` 段、经向 `segments` 段；两极各收成一个顶点，
//! 极圈三角形、中间四边形，面内逆时针为正面（外法线朝外）。
//! 同时写出 `primvars:st`（`FaceVarying`，一面角一值）：`u = 经度 / 2π ∈ [0, 1]`
//! 接缝面在回绕侧取 1.0 不撕裂，`v = 1 − 极角 / π`（北极 1、南极 0），
//! 与 USD 的 v 向上口径一致；带贴图材质可直接采样。

use crate::error::{MeshError, Result};
use crate::mesh::{Interpolation, Mesh, Primvar};

/// 球的生成方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SphereKind {
    /// 经纬（UV）球：极点处三角形收拢，UV 好展开。
    #[default]
    Uv,
    /// 细分二十面体：三角形均匀，雕刻更友好。
    Icosphere,
}

/// 球参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SphereSpec {
    /// 半径，单位米。
    pub radius: f64,
    /// 经向分段数（UV 球）。
    pub segments: u32,
    /// 纬向分段数（UV 球）。
    pub rings: u32,
    /// 二十面体球的分裂次数（0 为原始二十面体）。
    pub subdivisions: u32,
    /// 生成方式。
    pub kind: SphereKind,
}

impl Default for SphereSpec {
    fn default() -> Self {
        Self {
            radius: 1.0,
            segments: 32,
            rings: 16,
            subdivisions: 0,
            kind: SphereKind::Uv,
        }
    }
}

impl SphereSpec {
    /// 参数是否可用（半径为正且有限、分段与次数满足生成方式）。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if !self.radius.is_finite() || self.radius <= 0.0 {
            return false;
        }
        match self.kind {
            SphereKind::Uv => self.segments >= 3 && self.rings >= 2,
            SphereKind::Icosphere => self.subdivisions <= 6,
        }
    }
}

/// 造一个以原点为球心、Y 为极轴的球。
pub fn build(spec: &SphereSpec) -> Result<Mesh> {
    if !spec.is_valid() {
        return Err(MeshError::InvalidParam(
            "sphere: 半径需为正；UV 球需 segments >= 3 且 rings >= 2；二十面体球 subdivisions <= 6",
        ));
    }
    match spec.kind {
        SphereKind::Uv => Ok(uv_sphere(spec)),
        SphereKind::Icosphere => Err(MeshError::Unsupported(
            "球创建：二十面体球（Icosphere）留到细化期",
        )),
    }
}

/// 经纬球。
fn uv_sphere(spec: &SphereSpec) -> Mesh {
    let segments = spec.segments as usize;
    let rings = spec.rings as usize;
    let mut points = Vec::with_capacity((rings - 1) * segments + 2);

    // 北极，然后每一纬一圈，最后南极：极点只留一个顶点，不带重复。
    points.push([0.0, spec.radius, 0.0]);
    for ring in 1..rings {
        let polar = std::f64::consts::PI * ring as f64 / rings as f64;
        let (sin_polar, cos_polar) = polar.sin_cos();
        for segment in 0..segments {
            let azimuth = std::f64::consts::TAU * segment as f64 / segments as f64;
            let (sin_azimuth, cos_azimuth) = azimuth.sin_cos();
            points.push([
                spec.radius * sin_polar * cos_azimuth,
                spec.radius * cos_polar,
                spec.radius * sin_polar * sin_azimuth,
            ]);
        }
    }
    let south = (points.len()) as u32;
    points.push([0.0, -spec.radius, 0.0]);

    let ring_start = |ring: usize| -> u32 { 1 + (ring as u32 - 1) * spec.segments };
    let ring_at =
        |ring: usize, segment: usize| -> u32 { ring_start(ring) + (segment % segments) as u32 };

    let mut counts = Vec::new();
    let mut indices = Vec::new();
    let mut uvs: Vec<[f64; 2]> = Vec::new();
    let segments_f = spec.segments as f64;
    let rings_f = spec.rings as f64;
    // 每圈的 v（v 向上：北极 1、南极 0）。
    let v_of_ring = |ring: usize| -> f64 { 1.0 - ring as f64 / rings_f };
    // 经线 u：第 segment 条经线（回绕时 = 1.0，保证接缝面不横穿整张图）。
    let u_of_segment = |segment: usize| -> f64 { segment as f64 / segments_f };
    // 北极扇：角顺序 [北极, 东邻经线, 本经线]；北极角 UV 取该扇 u 中点。
    for segment in 0..segments {
        counts.push(3);
        indices.extend_from_slice(&[0, ring_at(1, segment + 1), ring_at(1, segment)]);
        let u0 = u_of_segment(segment);
        let u1 = u_of_segment(segment + 1);
        uvs.extend_from_slice(&[
            [(u0 + u1) * 0.5, 1.0],
            [u1, v_of_ring(1)],
            [u0, v_of_ring(1)],
        ]);
    }
    // 中间带：角顺序 [a, b, c, d] = [ring 本经线, ring 东邻, ring+1 东邻, ring+1 本经线]。
    for ring in 1..rings - 1 {
        for segment in 0..segments {
            let a = ring_at(ring, segment);
            let b = ring_at(ring, segment + 1);
            let c = ring_at(ring + 1, segment + 1);
            let d = ring_at(ring + 1, segment);
            counts.push(4);
            indices.extend_from_slice(&[a, b, c, d]);
            let u0 = u_of_segment(segment);
            let u1 = u_of_segment(segment + 1);
            let v0 = v_of_ring(ring);
            let v1 = v_of_ring(ring + 1);
            uvs.extend_from_slice(&[[u0, v0], [u1, v0], [u1, v1], [u0, v1]]);
        }
    }
    // 南极扇：角顺序 [南极, 本经线, 东邻经线]；南极角 UV 取该扇 u 中点。
    for segment in 0..segments {
        counts.push(3);
        indices.extend_from_slice(&[
            south,
            ring_at(rings - 1, segment),
            ring_at(rings - 1, segment + 1),
        ]);
        let u0 = u_of_segment(segment);
        let u1 = u_of_segment(segment + 1);
        uvs.extend_from_slice(&[
            [(u0 + u1) * 0.5, 0.0],
            [u0, v_of_ring(rings - 1)],
            [u1, v_of_ring(rings - 1)],
        ]);
    }

    Mesh {
        points,
        face_vertex_counts: counts,
        face_vertex_indices: indices,
        uvs: Some(Primvar {
            name: "primvars:st".to_string(),
            values: uvs,
            interpolation: Interpolation::FaceVarying,
        }),
        ..Mesh::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_spec_is_a_valid_uv_sphere() {
        let spec = SphereSpec::default();
        assert_eq!(spec.kind, SphereKind::Uv);
        assert!(spec.is_valid());
    }

    #[test]
    fn invalid_specs_are_rejected() {
        let flat = SphereSpec {
            radius: 0.0,
            ..SphereSpec::default()
        };
        assert!(!flat.is_valid());
        assert!(matches!(build(&flat), Err(MeshError::InvalidParam(_))));

        let coarse = SphereSpec {
            segments: 2,
            ..SphereSpec::default()
        };
        assert!(!coarse.is_valid());

        let too_deep = SphereSpec {
            kind: SphereKind::Icosphere,
            subdivisions: 9,
            ..SphereSpec::default()
        };
        assert!(!too_deep.is_valid());
        assert!(matches!(build(&too_deep), Err(MeshError::InvalidParam(_))));
    }

    #[test]
    fn uv_sphere_has_two_poles_and_no_duplicates() {
        let spec = SphereSpec {
            segments: 8,
            rings: 4,
            ..SphereSpec::default()
        };
        let mesh = build(&spec).unwrap();
        // 两极 + (rings-1) 圈 × segments
        assert_eq!(mesh.points.len(), 2 + 3 * 8);
        // 所有点都在球面上
        assert!(mesh.points.iter().all(|point| {
            let radius = (point[0] * point[0] + point[1] * point[1] + point[2] * point[2]).sqrt();
            (radius - 1.0).abs() < 1e-12
        }));
        // 面数：两极 2×segments 个三角 + 中间 (rings-2)×segments 个四边形
        assert_eq!(mesh.face_vertex_counts.len(), 2 * 8 + 2 * 8);
        assert_eq!(
            mesh.face_vertex_counts
                .iter()
                .filter(|count| **count == 3)
                .count(),
            16
        );
    }

    #[test]
    fn every_face_normal_points_outward() {
        let mesh = build(&SphereSpec {
            segments: 6,
            rings: 3,
            ..SphereSpec::default()
        })
        .unwrap();
        let mut start = 0;
        for count in &mesh.face_vertex_counts {
            let count = *count as usize;
            let ids: Vec<usize> = mesh.face_vertex_indices[start..start + count]
                .iter()
                .map(|value| *value as usize)
                .collect();
            let a = mesh.points[ids[0]];
            let b = mesh.points[ids[1]];
            let c = mesh.points[ids[2]];
            let normal = cross(sub(b, a), sub(c, a));
            let centroid = ids
                .iter()
                .fold([0.0; 3], |acc, id| add(acc, mesh.points[*id]));
            assert!(dot(normal, centroid) > 0.0, "球面片朝内了");
            start += count;
        }
    }

    #[test]
    fn uv_sphere_carries_face_varying_uvs_without_seam_tear() {
        let spec = SphereSpec {
            segments: 8,
            rings: 4,
            ..SphereSpec::default()
        };
        let mesh = build(&spec).unwrap();
        let uvs = mesh.uvs.as_ref().expect("UV 球必须带 primvars:st");
        assert_eq!(uvs.name, "primvars:st");
        assert_eq!(uvs.interpolation, Interpolation::FaceVarying);
        assert_eq!(uvs.values.len(), mesh.face_vertex_indices.len());
        // 每个面角的 UV 都在 [0,1]×[0,1]；v 从南极 0 到北极 1。
        assert!(uvs
            .values
            .iter()
            .all(|uv| { (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]) }));
        let min_v = uvs
            .values
            .iter()
            .map(|uv| uv[1])
            .fold(f64::INFINITY, f64::min);
        let max_v = uvs
            .values
            .iter()
            .map(|uv| uv[1])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((min_v - 0.0).abs() < 1e-12 && (max_v - 1.0).abs() < 1e-12);
        // 接缝面：u 从 7/8 跨到 1.0，而不是回到 0。
        let u_max = uvs
            .values
            .iter()
            .map(|uv| uv[0])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((u_max - 1.0).abs() < 1e-12, "接缝回绕侧应取 u=1.0");
        let mut cursor = 0usize;
        for &count in &mesh.face_vertex_counts {
            let count = count as usize;
            let corner_uvs = &uvs.values[cursor..cursor + count];
            let u_span = corner_uvs
                .iter()
                .map(|uv| uv[0])
                .fold(f64::NEG_INFINITY, f64::max)
                - corner_uvs
                    .iter()
                    .map(|uv| uv[0])
                    .fold(f64::INFINITY, f64::min);
            assert!(u_span <= 1.0 / 8.0 + 1e-12, "单个面不得横跨整张 UV 图");
            cursor += count;
        }
    }

    #[test]
    fn icosphere_is_reported_as_unimplemented() {
        let spec = SphereSpec {
            kind: SphereKind::Icosphere,
            ..SphereSpec::default()
        };
        assert!(matches!(build(&spec), Err(MeshError::Unsupported(_))));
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
