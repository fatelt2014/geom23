//! 切线基（`网格.md` §4 `uv` 的伴生能力）：按 UV 自研产出切线，零三方。
//!
//! # 为什么在本 crate 产出
//!
//! 契约 `mesh::Mesh.tangents` 与 `mesh::TriangleAttributes` 只放**类型**，
//! 「按 UV 算切线」是算法（`00_doc/00_契约.md` §10-3 契约不做算法），
//! 而 `geom23_render` / `geom23_soft` 又不许反向依赖本 crate —— 于是：
//! 本模块算，产物写回 `Mesh.tangents`，并以 [`triangle_attributes`] 交出
//! 契约的逐三角形结构给能力层。
//!
//! # 算法（Lengyel 的口径，手写实现）
//!
//! 1. 每个面按扇形三角化（`v0, vi, vi+1`，与 `face_vertex_indices` 的逆时针绕序一致）；
//! 2. 每三角形按 UV 差分解切线 / 副切线：`denom = duv1.x*duv2.y - duv2.x*duv1.y`，
//!    `T = (duv2.y*e1 - duv1.y*e2) / denom`、`B = (duv1.x*e2 - duv2.x*e1) / denom`；
//! 3. 按顶点累加（同一顶点被多个面共用时自动平均）；
//! 4. 逐顶点对法线做 Gram-Schmidt 正交化，`w = sign(dot(cross(N, T), B))` 记手性；
//! 5. UV 退化（`denom` 近零）的三角形跳过、不产生 NaN；某顶点完全没被覆盖时
//!    按法线造一条正交切线并把 `w` 记为 `+1`，**不返回 NaN 也不留零向量**。
//!
//! # 口径
//!
//! - `w` 是副切线手性符号（`+1` / `-1`），法线贴图按 `bitangent = w * cross(N, T)` 恢复；
//! - 没有 UV 就没有切线：返回 `Unsupported`，`TriangleAttributes.tangents` 保持 `None`，
//!   消费方据此回退常量色或显式 `Unsupported`，**不得伪造贴图**（契约同口径）。

use crate::error::{MeshError, Result};
use crate::mesh::{Interpolation, Mesh, TriangleAttributes};
use crate::vec3::{add, cross, dot, length, normalize, scale, sub};
use crate::normal::{self, NormalWeight};
use crate::uv;

/// UV 面积元近零的阈值（低于它认为该三角形的 UV 退化，跳过不贡献切线）。
const DEGENERATE_UV: f64 = 1e-12;

/// 单个三角形的 UV 切线 / 副切线（Lengyel 口径，未归一化）；UV 退化返回 `None`。
///
/// `T = (dv2·e1 − dv1·e2) / denom`、`B = (du1·e2 − du2·e1) / denom`，
/// `denom = du1·dv2 − du2·dv1`；与 [`per_vertex`] 累加用的是同一条公式。
pub fn triangle_basis(
    p0: [f64; 3],
    p1: [f64; 3],
    p2: [f64; 3],
    uv0: [f64; 2],
    uv1: [f64; 2],
    uv2: [f64; 2],
) -> Option<([f64; 3], [f64; 3])> {
    let du1 = uv1[0] - uv0[0];
    let dv1 = uv1[1] - uv0[1];
    let du2 = uv2[0] - uv0[0];
    let dv2 = uv2[1] - uv0[1];
    let denom = du1 * dv2 - du2 * dv1;
    if denom.abs() <= DEGENERATE_UV {
        return None;
    }
    let e1 = sub(p1, p0);
    let e2 = sub(p2, p0);
    let r = 1.0 / denom;
    let tangent = scale(sub(scale(e1, dv2), scale(e2, dv1)), r);
    let bitangent = scale(sub(scale(e2, du1), scale(e1, du2)), r);
    Some((tangent, bitangent))
}

/// 单个三角形的单位切线；UV 退化或切线长度近零返回 `None`。
///
/// 给不需要逐顶点累加的消费方（如光追打包）直接取单位切线。
pub fn unit_tangent(
    p0: [f64; 3],
    p1: [f64; 3],
    p2: [f64; 3],
    uv0: [f64; 2],
    uv1: [f64; 2],
    uv2: [f64; 2],
) -> Option<[f64; 3]> {
    let (t, _) = triangle_basis(p0, p1, p2, uv0, uv1, uv2)?;
    let len = length(t);
    if !len.is_finite() || len <= DEGENERATE_UV {
        return None;
    }
    Some(scale(t, 1.0 / len))
}

/// 按 UV 算出每顶点切线 `[x, y, z, w]`（不写回网格）。
///
/// 面角 UV 一律经 [`crate::uv::uv_at`] 取，四种插值口径都由它负责；
/// 法线取 `primvars:normals`（`Vertex` 插值时）或现算面积加权顶点法线。
pub fn per_vertex(mesh: &Mesh) -> Result<Vec<[f32; 4]>> {
    if mesh.vertex_count() == 0 || mesh.face_count() == 0 {
        return Err(MeshError::InvalidParam(
            "tangent::per_vertex：网格没有面，算不出切线基",
        ));
    }
    if mesh.uvs.is_none() {
        return Err(MeshError::Unsupported(
            "网格没有 UV：切线基由 UV 差分得出，先 set_uv",
        ));
    }

    let normals = vertex_normals(mesh)?;
    let mut tangent_sum = vec![[0.0f64; 3]; mesh.vertex_count()];
    let mut bitangent_sum = vec![[0.0f64; 3]; mesh.vertex_count()];
    let mut covered = vec![false; mesh.vertex_count()];

    for face in 0..mesh.face_count() as u32 {
        let range = mesh.face_range(face)?;
        if range.len() < 3 {
            continue;
        }
        let corner = |offset: usize| -> Result<([f64; 3], [f64; 2])> {
            let index = range.start + offset;
            let vertex = mesh.face_vertex_indices[index];
            let point = mesh.point(vertex)?;
            let st = uv::uv_at(mesh, face, offset)?;
            Ok((point, st))
        };
        let (p0, st0) = corner(0)?;
        for offset in 1..range.len() - 1 {
            let (p1, st1) = corner(offset)?;
            let (p2, st2) = corner(offset + 1)?;
            let Some((tangent, bitangent)) = triangle_basis(p0, p1, p2, st0, st1, st2) else {
                // UV 退化：该三角形对切线无信息，跳过（不是错，别产出 NaN）。
                continue;
            };

            for index in [0, offset, offset + 1] {
                let vertex = mesh.face_vertex_indices[range.start + index] as usize;
                tangent_sum[vertex] = add(tangent_sum[vertex], tangent);
                bitangent_sum[vertex] = add(bitangent_sum[vertex], bitangent);
                covered[vertex] = true;
            }
        }
    }

    let mut out = Vec::with_capacity(mesh.vertex_count());
    for vertex in 0..mesh.vertex_count() {
        let n = normals[vertex];
        let raw = tangent_sum[vertex];
        let mut t = sub(raw, scale(n, dot(n, raw)));
        if length(t) < DEGENERATE_UV {
            // 该顶点没被任何非退化三角形覆盖（或累加正好抵消）：按法线造一条正交切线。
            t = any_perpendicular(n);
        }
        let t = normalize(t);
        let sign = if dot(cross(n, t), bitangent_sum[vertex]) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let _ = covered[vertex];
        out.push([t[0] as f32, t[1] as f32, t[2] as f32, sign as f32]);
    }
    Ok(out)
}

/// 按 UV 算切线并写回 `mesh.tangents`，成功才改网格（失败不改）。
pub fn compute(mesh: &mut Mesh) -> Result<()> {
    let tangents = per_vertex(mesh)?;
    mesh.tangents = Some(tangents);
    mesh.touch();
    Ok(())
}

/// 交出契约的逐三角形属性（能力层唯一消费形状）。
///
/// - `positions`：扇形三角化后的三角形顶点；
/// - `uvs`：网格有 UV 时按面角展开成 `f32`，没有则 `None`；
/// - `tangents`：优先用 `mesh.tangents`（已产出时按顶点号取），否则按 UV 现算；
///   两条路都拿不到（没 UV）时为 `None`。
pub fn triangle_attributes(mesh: &Mesh) -> Result<TriangleAttributes> {
    let mut positions = Vec::new();
    for face in 0..mesh.face_count() as u32 {
        let range = mesh.face_range(face)?;
        if range.len() < 3 {
            continue;
        }
        let p0 = mesh.point(mesh.face_vertex_indices[range.start])?;
        for offset in 1..range.len() - 1 {
            let p1 = mesh.point(mesh.face_vertex_indices[range.start + offset])?;
            let p2 = mesh.point(mesh.face_vertex_indices[range.start + offset + 1])?;
            positions.push([p0, p1, p2]);
        }
    }

    let mut attributes = TriangleAttributes {
        positions,
        uvs: None,
        tangents: None,
    };
    if mesh.uvs.is_none() {
        return Ok(attributes);
    }
    if mesh.tangents.is_some() && mesh.tangents.as_ref().map(Vec::len) != Some(mesh.vertex_count())
    {
        return Err(MeshError::CountMismatch {
            context: "tangent::triangle_attributes",
            expected: mesh.vertex_count(),
            got: mesh.tangents.as_ref().map_or(0, Vec::len),
        });
    }

    let computed;
    let tangents: &[[f32; 4]] = match mesh.tangents.as_deref() {
        Some(ready) => ready,
        None => {
            computed = per_vertex(mesh)?;
            &computed
        }
    };

    let triangles = attributes.positions.len();
    let mut uvs = Vec::with_capacity(triangles);
    let mut tangents_out = Vec::with_capacity(triangles);
    let mut triangle = 0usize;
    for face in 0..mesh.face_count() as u32 {
        let range = mesh.face_range(face)?;
        if range.len() < 3 {
            continue;
        }
        let corners: Vec<usize> = (0..range.len()).collect();
        for offset in 1..range.len() - 1 {
            let pick = [corners[0], corners[offset], corners[offset + 1]];
            let mut tri_uv = [[0.0f32; 2]; 3];
            let mut tri_tangent = [[0.0f32; 4]; 3];
            for (slot, corner) in pick.iter().copied().enumerate() {
                let st = uv::uv_at(mesh, face, corner)?;
                tri_uv[slot] = [st[0] as f32, st[1] as f32];
                let vertex = mesh.face_vertex_indices[range.start + corner] as usize;
                tri_tangent[slot] = tangents[vertex];
            }
            uvs.push(tri_uv);
            tangents_out.push(tri_tangent);
            triangle += 1;
        }
    }
    debug_assert_eq!(triangle, triangles);
    attributes.uvs = Some(uvs);
    attributes.tangents = Some(tangents_out);
    debug_assert!(attributes.is_consistent());
    Ok(attributes)
}

/// 顶点法线：`primvars:normals` 是 `Vertex` 口径时直接用，否则按面积加权现算。
fn vertex_normals(mesh: &Mesh) -> Result<Vec<[f64; 3]>> {
    if let Some(normals) = &mesh.normals {
        if normals.interpolation == Interpolation::Vertex && normals.len() == mesh.vertex_count() {
            return Ok(normals.values.clone());
        }
    }
    normal::vertex_normals(mesh, NormalWeight::Area)
}

fn any_perpendicular(n: [f64; 3]) -> [f64; 3] {
    // 取与 n 最不平行的世界轴叉乘，得到一条确定的正交方向（不引入随机）。
    let axis = if n[0].abs() <= n[1].abs() && n[0].abs() <= n[2].abs() {
        [1.0, 0.0, 0.0]
    } else if n[1].abs() <= n[2].abs() {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    normalize(cross(axis, n))
}

#[cfg(test)]
mod triangle_basis_tests {
    use super::*;

    #[test]
    fn triangle_basis_matches_lengyel_and_unit_tangent_is_normalized() {
        let p0 = [0.0, 0.0, 0.0];
        let p1 = [2.0, 0.0, 0.0];
        let p2 = [0.0, 1.0, 0.0];
        let uv0 = [0.0, 0.0];
        let uv1 = [1.0, 0.0];
        let uv2 = [0.0, 1.0];
        let (t, b) = triangle_basis(p0, p1, p2, uv0, uv1, uv2).expect("非退化 UV");
        assert!((t[0] - 2.0).abs() < 1e-12 && t[1].abs() < 1e-12);
        assert!(b[0].abs() < 1e-12 && (b[1] - 1.0).abs() < 1e-12);
        let unit = unit_tangent(p0, p1, p2, uv0, uv1, uv2).expect("单位切线");
        assert!((unit[0] - 1.0).abs() < 1e-12 && unit[1].abs() < 1e-12);
        // UV 退化没有切线。
        assert!(triangle_basis(p0, p1, p2, uv0, uv1, [2.0, 0.0]).is_none());
        assert!(unit_tangent(p0, p1, p2, uv0, uv1, [2.0, 0.0]).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Primvar, UvSet};

    /// XZ 平面上的一个四边形，法线 +Y（与 `plane::build` 的绕序一致）。
    fn quad_with_uvs() -> Mesh {
        let mut mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 3, 2, 1],
            ..Mesh::new()
        };
        let uvs: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
            interpolation: Interpolation::FaceVarying,
        };
        crate::uv::set_uv(&mut mesh, uvs).unwrap();
        mesh
    }

    /// 立方体的一份网格（六面，法线朝外，无 UV）。
    fn cube() -> Mesh {
        crate::cube::build(&crate::cube::CubeSpec::default()).unwrap()
    }

    fn add_box_uvs(mesh: &mut Mesh) {
        let mut values = Vec::with_capacity(mesh.face_vertex_indices.len());
        for face in 0..mesh.face_count() as u32 {
            let count = mesh.face_vertex_counts[face as usize];
            let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            for corner in 0..count as usize {
                values.push(square[corner % 4]);
            }
        }
        let uvs: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values,
            interpolation: Interpolation::FaceVarying,
        };
        crate::uv::set_uv(mesh, uvs).unwrap();
    }

    #[test]
    fn tangents_are_orthogonal_to_the_normal_and_unit_length() {
        let mesh = quad_with_uvs();
        let tangents = per_vertex(&mesh).unwrap();
        assert_eq!(tangents.len(), 4);
        let normals = normal::vertex_normals(&mesh, NormalWeight::Area).unwrap();
        for (tangent, normal) in tangents.iter().zip(&normals) {
            let t = [tangent[0] as f64, tangent[1] as f64, tangent[2] as f64];
            assert!(length(t) > 0.9, "切线必须是单位向量：{tangent:?}");
            assert!(
                dot(t, *normal).abs() < 1e-5,
                "切线必须与法线正交：t={t:?} n={normal:?}"
            );
            assert!(
                (tangent[3] - 1.0).abs() < 1e-6 || (tangent[3] + 1.0).abs() < 1e-6,
                "手性只能是 ±1：{tangent:?}"
            );
        }
    }

    #[test]
    fn tangent_follows_the_u_direction_of_the_uv_islands() {
        let mesh = quad_with_uvs();
        let tangents = per_vertex(&mesh).unwrap();
        // 该四边形的 u 沿 +X（0→1 号面角），v 沿 -Z 方向变化，故切线应贴近 ±X。
        for tangent in &tangents {
            assert!(
                tangent[0].abs() > 0.9,
                "切线应沿 UV 的 u 方向（±X）：{tangent:?}"
            );
        }
    }

    #[test]
    fn missing_uvs_are_reported_not_faked() {
        let mesh = cube();
        assert!(matches!(per_vertex(&mesh), Err(MeshError::Unsupported(_))));
        let attributes = triangle_attributes(&mesh).unwrap();
        assert!(attributes.uvs.is_none());
        assert!(attributes.tangents.is_none());
        assert_eq!(attributes.len(), 12, "立方体六面 → 12 个三角形");
        assert!(attributes.is_consistent());
    }

    #[test]
    fn compute_writes_tangents_and_bumps_revision() {
        let mut mesh = cube();
        add_box_uvs(&mut mesh);
        let before = mesh.revision;
        compute(&mut mesh).unwrap();
        assert_eq!(mesh.revision, before + 1);
        let tangents = mesh.tangents.as_ref().expect("切线已写入");
        assert_eq!(tangents.len(), mesh.vertex_count());

        // 已产出后再取逐三角形属性，直接按顶点号展开，不重算。
        let attributes = triangle_attributes(&mesh).unwrap();
        assert_eq!(attributes.len(), 12);
        assert!(attributes.is_consistent());
        assert_eq!(
            attributes.tangents.as_ref().map(|t| t.len()),
            Some(12),
            "逐三角形切线数与三角形数一致"
        );
    }

    #[test]
    fn triangle_attributes_expand_per_corner_uvs_and_positions() {
        let mesh = quad_with_uvs();
        let attributes = triangle_attributes(&mesh).unwrap();
        assert_eq!(attributes.len(), 2, "四边形扇形三角化成两个三角形");
        let uvs = attributes.uvs.as_ref().unwrap();
        assert_eq!(uvs[0], [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]);
        assert_eq!(uvs[1], [[0.0, 0.0], [1.0, 1.0], [1.0, 0.0]]);
        // 位置按同一绕序展开（逆时针为正面）。
        assert_eq!(attributes.positions[0][0], [0.0, 0.0, 0.0]);
        assert_eq!(attributes.positions[0][1], [0.0, 0.0, 1.0]);
        assert_eq!(attributes.positions[0][2], [1.0, 0.0, 1.0]);
    }

    #[test]
    fn degenerate_uv_triangles_do_not_produce_nan() {
        // 四个面角的 UV 全挤在一条线上：denom 为 0，切线只能走兜底正交方向。
        let mut mesh = quad_with_uvs();
        let collapsed: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0], [0.0, 0.5], [0.0, 1.0], [0.0, 1.0]],
            interpolation: Interpolation::FaceVarying,
        };
        crate::uv::set_uv(&mut mesh, collapsed).unwrap();
        let tangents = per_vertex(&mesh).unwrap();
        for tangent in &tangents {
            assert!(tangent.iter().all(|c| c.is_finite()), "不得出现 NaN/Inf");
            let t = [tangent[0] as f64, tangent[1] as f64, tangent[2] as f64];
            assert!(length(t) > 0.9, "兜底切线也要是单位向量：{tangent:?}");
            assert!((tangent[3] - 1.0).abs() < 1e-6, "兜底手性取 +1");
        }
    }

    #[test]
    fn an_empty_or_faceless_mesh_is_rejected() {
        let mut empty = Mesh::new();
        assert!(matches!(
            per_vertex(&empty),
            Err(MeshError::InvalidParam(_))
        ));
        empty.points.push([0.0, 0.0, 0.0]);
        assert!(matches!(
            per_vertex(&empty),
            Err(MeshError::InvalidParam(_))
        ));
    }

    #[test]
    fn a_stale_tangent_array_is_a_count_mismatch() {
        let mut mesh = quad_with_uvs();
        mesh.tangents = Some(vec![[1.0, 0.0, 0.0, 1.0]; 2]);
        assert!(matches!(
            triangle_attributes(&mesh),
            Err(MeshError::CountMismatch { .. })
        ));
    }
}
