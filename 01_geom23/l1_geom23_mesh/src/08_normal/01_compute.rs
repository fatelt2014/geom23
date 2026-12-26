//! 法线计算（`网格.md` §4 `normal` §9）。
//!
//! 口径：面法线按 Newell 法（对四边及以上也稳定），顶点法线按权重合成；
//! 改位置后重算，除非调用方手改过法线（[`crate::shading`] 负责区分）。
//!
//! 退化面（共线或重复点、面积为 0）的法线落 `[0, 0, 0]` 而不是临时编一个方向：
//! 编方向会让后续的光照与翻转判断拿到假数据。

use crate::error::{MeshError, Result};
use crate::mesh::{Interpolation, Mesh, Normals};
use crate::vec3::{dot, length, normalize, polygon_area, sub};

/// 顶点法线的合成权重。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NormalWeight {
    /// 面法线等权平均（面积差异大时会被小面拖偏）。
    Uniform,
    /// 按面积加权（多数 DCC 的默认）。
    #[default]
    Area,
    /// 按角加权（大角度面贡献大，靠近平滑）。
    Angle,
}

/// 每个面的几何法线，长度 = 面数。
pub fn face_normals(mesh: &Mesh) -> Result<Vec<[f64; 3]>> {
    if mesh.face_count() == 0 {
        return Ok(Vec::new());
    }
    let mut normals = Vec::with_capacity(mesh.face_count());
    for face in 0..mesh.face_count() as u32 {
        let indices = mesh
            .face(face)
            .map_err(|_| MeshError::InvalidParam("normal::face_normals：面索引不连续"))?;
        normals.push(newell(points_of(mesh, indices)?));
    }
    Ok(normals)
}

/// 每个顶点的法线，长度 = 顶点数。
pub fn vertex_normals(mesh: &Mesh, weight: NormalWeight) -> Result<Vec<[f64; 3]>> {
    if mesh.vertex_count() == 0 {
        return Ok(Vec::new());
    }
    let mut sums = vec![[0.0_f64; 3]; mesh.vertex_count()];
    for face in 0..mesh.face_count() as u32 {
        let indices = mesh
            .face(face)
            .map_err(|_| MeshError::InvalidParam("normal::vertex_normals：面索引不连续"))?;
        let corners = points_of(mesh, indices)?;
        let normal = newell(corners.clone());
        let area = polygon_area(&corners);
        for (slot, vertex) in indices.iter().enumerate() {
            let vertex = *vertex as usize;
            let factor = match weight {
                NormalWeight::Uniform => 1.0,
                NormalWeight::Area => area,
                NormalWeight::Angle => corner_angle(&corners, slot),
            };
            for axis in 0..3 {
                sums[vertex][axis] += normal[axis] * factor;
            }
        }
    }
    Ok(sums.into_iter().map(normalize).collect())
}

/// 供平滑着色使用的顶点法线（全仓统一取舍口径）：网格自带 `Vertex` 插值法线用自带的，
/// 没有法线通道时按 `weight` 现算；自带其它插值口径或长度对不上返回 `None`（尊重作者，不覆盖）。
#[must_use]
pub fn shading_normals(mesh: &Mesh, weight: NormalWeight) -> Option<Vec<[f64; 3]>> {
    let vertex_count = mesh.points.len();
    match &mesh.normals {
        Some(normals)
            if normals.interpolation == Interpolation::Vertex && normals.len() == vertex_count =>
        {
            Some(normals.values.clone())
        }
        Some(_) => None,
        None => vertex_normals(mesh, weight)
            .ok()
            .filter(|computed| computed.len() == vertex_count),
    }
}

/// 就地重算法线并写入 [`Mesh::normals`]（vertex 插值口径），修订号加一。
///
/// 空网格（没有面）如实报错：没有面就谈不上朝向，写一份空法线只会让上游误判「已算过」。
pub fn recompute(mesh: &mut Mesh, weight: NormalWeight) -> Result<()> {
    if mesh.face_count() == 0 {
        return Err(MeshError::InvalidParam(
            "normal::recompute：网格没有面，算不出法线",
        ));
    }
    let values = vertex_normals(mesh, weight)?;
    mesh.normals = Some(Normals {
        name: "primvars:normals".to_string(),
        values,
        interpolation: Interpolation::Vertex,
    });
    mesh.touch();
    Ok(())
}

/// 取一个面的顶点坐标。
fn points_of(mesh: &Mesh, indices: &[u32]) -> Result<Vec<[f64; 3]>> {
    indices
        .iter()
        .map(|vertex| {
            mesh.point(*vertex)
                .map_err(|_| MeshError::InvalidParam("normal：面引用了不存在的顶点"))
        })
        .collect()
}

/// Newell 法算多边形法线（未归一）。
fn newell(corners: Vec<[f64; 3]>) -> [f64; 3] {
    let mut normal = [0.0_f64; 3];
    let len = corners.len();
    for slot in 0..len {
        let current = corners[slot];
        let next = corners[(slot + 1) % len];
        normal[0] += (current[1] - next[1]) * (current[2] + next[2]);
        normal[1] += (current[2] - next[2]) * (current[0] + next[0]);
        normal[2] += (current[0] - next[0]) * (current[1] + next[1]);
    }
    normalize(normal)
}

/// 第 `slot` 个角的内角（弧度）。
fn corner_angle(corners: &[[f64; 3]], slot: usize) -> f64 {
    let len = corners.len();
    let current = corners[slot];
    let prev = corners[(slot + len - 1) % len];
    let next = corners[(slot + 1) % len];
    let a = sub(prev, current);
    let b = sub(next, current);
    let denominator = length(a) * length(b);
    if denominator <= 0.0 {
        return 0.0;
    }
    let cosine = (dot(a, b) / denominator).clamp(-1.0, 1.0);
    cosine.acos()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// XZ 面上朝上的单位正方形（逆时针，法线 +Y）。
    fn quad() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 3, 2, 1],
            ..Mesh::new()
        }
    }

    #[test]
    fn default_weight_is_area() {
        assert_eq!(NormalWeight::default(), NormalWeight::Area);
    }

    #[test]
    fn face_normal_follows_the_winding() {
        let normals = face_normals(&quad()).unwrap();
        assert_eq!(normals.len(), 1);
        assert!((normals[0][1] - 1.0).abs() < 1e-12);
        // 翻一个面的绕序，法线该反过来。
        let mut flipped = quad();
        flipped.face_vertex_indices = vec![3, 0, 1, 2];
        let flipped_normals = face_normals(&flipped).unwrap();
        assert!((flipped_normals[0][1] + 1.0).abs() < 1e-12);
    }

    #[test]
    fn vertex_normals_aggregate_with_weights() {
        let mesh = quad();
        for weight in [
            NormalWeight::Uniform,
            NormalWeight::Area,
            NormalWeight::Angle,
        ] {
            let normals = vertex_normals(&mesh, weight).unwrap();
            assert_eq!(normals.len(), 4);
            for normal in normals {
                assert!(
                    (normal[1] - 1.0).abs() < 1e-9,
                    "{weight:?} 的顶点法线应朝上"
                );
            }
        }
    }

    #[test]
    fn recompute_writes_vertex_channel_and_bumps_revision() {
        let mut mesh = quad();
        let before = mesh.revision;
        recompute(&mut mesh, NormalWeight::Area).unwrap();
        assert_eq!(mesh.revision, before + 1);
        let normals = mesh.normals.expect("应写入 primvars:normals");
        assert_eq!(normals.name, "primvars:normals");
        assert_eq!(normals.interpolation, Interpolation::Vertex);
        assert_eq!(normals.len(), 4);
    }

    #[test]
    fn shading_normals_uses_vertex_channel_or_computes_area_weighted() {
        let mut mesh = quad();
        let computed = shading_normals(&mesh, NormalWeight::Area).expect("应现算顶点法线");
        assert_eq!(computed.len(), 4);
        assert!(computed.iter().all(|normal| (normal[1] - 1.0).abs() < 1e-9));
        recompute(&mut mesh, NormalWeight::Uniform).unwrap();
        let stored = shading_normals(&mesh, NormalWeight::Area).expect("应使用自带法线");
        assert_eq!(stored.len(), 4);
        let mut flat = quad();
        flat.normals = Some(Normals {
            name: "primvars:normals".to_string(),
            values: vec![[0.0, 0.0, 1.0]; 4],
            interpolation: Interpolation::Uniform,
        });
        assert!(shading_normals(&flat, NormalWeight::Area).is_none());
    }

    #[test]
    fn empty_mesh_is_refused_not_silently_filled() {
        let mut mesh = Mesh::new();
        assert!(matches!(
            recompute(&mut mesh, NormalWeight::Area),
            Err(MeshError::InvalidParam(_))
        ));
        assert!(mesh.normals.is_none());
        assert_eq!(face_normals(&mesh).unwrap().len(), 0);
    }

    #[test]
    fn degenerate_face_gets_a_zero_normal() {
        // 三点共线：面积 0，法线落零，不编方向。
        let mesh = Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        };
        assert_eq!(face_normals(&mesh).unwrap(), vec![[0.0, 0.0, 0.0]]);
    }
}
