//! 简单 UV 展开（`网格.md` §4 `uv`：UV 读写、简单展开）。
//!
//! 实现口径（V2 `text`/UV 读写的投影口径迁入，落到 V3 `Mesh::uvs` 的 `primvars:st` 上）：
//! - 输出一律是 **faceVarying**（长度 = `face_vertex_indices` 长度，一面角一值），写入走 [`crate::uv::set_uv`]；
//! - 平面投影按世界坐标（1 单位 = 1 UV）：`X` → `[z, y]`、`Y` → `[x, z]`、`Z` → `[x, y]`；
//! - 盒式投影：每个面按自己法线绝对值最大的轴选上面三档之一（整面同轴，面内不撕裂）；
//! - 柱面投影：绕 Y 轴，`u = atan2(z, x) / 2π + 0.5 ∈ [0, 1)`，`v = y`（跨接缝的面不做接缝修正，整面直接取）；
//! - 没有 UV 时 `uvs` 为 `None`，本函数负责建表；空网格写一张空表。

use std::f64::consts::TAU;

use crate::error::Result;
use crate::mesh::{Interpolation, Mesh};
use crate::primvar::UvSet;

/// 平面投影的投影轴。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlanarAxis {
    /// 沿 X 投影（UV 取 Z / Y）。
    #[default]
    X,
    /// 沿 Y 投影（UV 取 X / Z）。
    Y,
    /// 沿 Z 投影（UV 取 X / Y）。
    Z,
}

/// 展开方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnwrapKind {
    /// 平面投影。
    Planar(PlanarAxis),
    /// 盒式投影（按面法线选最合适的轴）。
    Box,
    /// 柱面投影（绕 Y 轴）。
    Cylindrical,
}

impl Default for UnwrapKind {
    /// 默认沿 X 平面投影。
    fn default() -> Self {
        Self::Planar(PlanarAxis::X)
    }
}

/// 平面投影：`[x, y, z]` → `[u, v]`。
fn planar(axis: PlanarAxis, p: [f64; 3]) -> [f64; 2] {
    match axis {
        PlanarAxis::X => [p[2], p[1]],
        PlanarAxis::Y => [p[0], p[2]],
        PlanarAxis::Z => [p[0], p[1]],
    }
}

/// 按面法线选「绝对值最大的轴」做平面投影。
fn box_projected(normal: [f64; 3], p: [f64; 3]) -> [f64; 2] {
    let ax = normal[0].abs();
    let ay = normal[1].abs();
    let az = normal[2].abs();
    if ax >= ay && ax >= az {
        planar(PlanarAxis::X, p)
    } else if ay >= az {
        planar(PlanarAxis::Y, p)
    } else {
        planar(PlanarAxis::Z, p)
    }
}

/// 柱面投影（绕 Y 轴）。
fn cylindrical(p: [f64; 3]) -> [f64; 2] {
    let u = p[2].atan2(p[0]) / TAU + 0.5;
    [u, p[1]]
}

/// 展开成 faceVarying UV，写进 [`Mesh::uvs`]。
///
/// 展开失败（例如面索引坏）时不改 `mesh.uvs`；成功时走 [`crate::uv::set_uv`] 顺带 `revision + 1`。
pub fn unwrap(mesh: &mut Mesh, kind: UnwrapKind) -> Result<()> {
    let total_corners = mesh.face_vertex_indices.len();
    let face_normals = if kind == UnwrapKind::Box {
        crate::normal::face_normals(mesh)?
    } else {
        Vec::new()
    };
    let mut values: Vec<[f64; 2]> = Vec::with_capacity(total_corners);
    for face in 0..mesh.face_count() as u32 {
        let corners = mesh.face(face)?;
        let normal = face_normals
            .get(face as usize)
            .copied()
            .unwrap_or([0.0, 1.0, 0.0]);
        for &vertex in corners {
            let p = mesh.point(vertex)?;
            values.push(match kind {
                UnwrapKind::Planar(axis) => planar(axis, p),
                UnwrapKind::Box => box_projected(normal, p),
                UnwrapKind::Cylindrical => cylindrical(p),
            });
        }
    }
    let uvs = UvSet {
        name: "primvars:st".to_string(),
        values,
        interpolation: Interpolation::FaceVarying,
    };
    crate::uv::set_uv(mesh, uvs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 单位正方形（XZ 平面）。
    fn quad() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        }
    }

    #[test]
    fn default_kind_is_planar_x() {
        assert_eq!(UnwrapKind::default(), UnwrapKind::Planar(PlanarAxis::X));
    }

    #[test]
    fn planar_y_projects_xz_and_writes_face_varying_uvs() {
        let mut mesh = quad();
        let before = mesh.revision;
        unwrap(&mut mesh, UnwrapKind::Planar(PlanarAxis::Y)).unwrap();
        let uvs = crate::uv::uv(&mesh).unwrap();
        assert_eq!(uvs.len(), 4);
        assert_eq!(uvs.interpolation, Interpolation::FaceVarying);
        assert_eq!(
            uvs.values,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
        );
        assert_eq!(mesh.revision, before + 1);
        // 面角取 UV 能取到同一张表。
        assert_eq!(crate::uv::uv_at(&mesh, 0, 2), Ok([1.0, 1.0]));
    }

    #[test]
    fn box_projection_picks_the_axis_by_face_normal() {
        // 立方体六个面各占一个轴向：每面 4 个 UV，共 24 个，且每个面的 UV 是「面内两个坐标」。
        let mut cube = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        unwrap(&mut cube, UnwrapKind::Box).unwrap();
        let uvs = crate::uv::uv(&cube).unwrap();
        assert_eq!(uvs.len(), 24);
        assert!(uvs
            .values
            .iter()
            .all(|uv| uv[0].is_finite() && uv[1].is_finite()));
        // 每个面内 UV 不自交：4 个角互不相同（面是正对的轴，投影无退化）。
        for face in 0..cube.face_count() as u32 {
            let range = cube.face_range(face).unwrap();
            let four: Vec<[f64; 2]> = uvs.values[range].to_vec();
            let mut sorted = four.clone();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
            sorted.dedup();
            assert_eq!(sorted.len(), 4, "面 {face} 的 UV 退化");
        }
    }

    #[test]
    fn cylindrical_wraps_angle_into_unit_range() {
        let mut mesh = Mesh {
            points: vec![[1.0, 2.0, 0.0], [0.0, 3.0, 1.0], [-1.0, 4.0, 0.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        };
        unwrap(&mut mesh, UnwrapKind::Cylindrical).unwrap();
        let uvs = crate::uv::uv(&mesh).unwrap();
        assert_eq!(uvs.values.len(), 3);
        assert!((uvs.values[0][0] - 0.5).abs() < 1e-12, "x 轴正向 u = 0.5");
        assert!((uvs.values[0][1] - 2.0).abs() < 1e-12);
        assert!((uvs.values[1][0] - 0.75).abs() < 1e-12, "z 轴正向 u = 0.75");
        assert!((uvs.values[2][0] - 1.0).abs() < 1e-12 || (uvs.values[2][0]).abs() < 1e-12);
    }

    #[test]
    fn empty_mesh_gets_an_empty_uv_table() {
        let mut mesh = Mesh::new();
        unwrap(&mut mesh, UnwrapKind::Box).unwrap();
        let uvs = crate::uv::uv(&mesh).unwrap();
        assert!(uvs.is_empty());
    }
}
