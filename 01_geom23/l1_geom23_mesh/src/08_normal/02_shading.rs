// 代码风格鸿蒙化
// USD 未涉及：法线通道的 USD 序列化和插值 token 转换由 geom23_usd 负责，本文件只写内存 Primvar。
//! 着色模式（`网格.md` §4 `normal`、§9 手改法线保护）。
//!
//! - [`ShadingMode::Flat`] 写入 `Interpolation::Uniform` 的逐面 Newell 法线；
//! - [`ShadingMode::Smooth`] 写入 `Interpolation::Vertex` 的面积加权顶点法线，公式复用
//!   [`crate::normal::face_normals`] 与 [`crate::normal::vertex_normals`]，本文件不另写几何公式；
//! - 当前 crate 没有单独的“法线由着色器生成”标记，因此 [`has_custom_normals`] 按
//!   `Mesh::normals.is_some()` 判定。只要法线通道已存在（包括此前由本函数生成的通道），
//!   [`apply_shading`] 就保持原值、不递增 revision；需要在 Flat / Smooth 间重新切换时，
//!   调用方应先清空 `mesh.normals`，或后续为 `Mesh` 增加显式的手改来源标记。

use crate::error::{MeshError, Result};
use crate::mesh::{Interpolation, Mesh, Normals};
use crate::normal::NormalWeight;

/// 着色模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShadingMode {
    /// 面法线着色（USD 里是 `uniform` / `faceVarying` 常量）。
    #[default]
    Flat,
    /// 顶点法线插值着色（USD 里是 `vertex` 或 `faceVarying`）。
    Smooth,
}

/// 是否存在不应被自动覆盖的法线通道。
///
/// 现状口径：`Mesh::normals` 一旦存在，就视为作者数据；这与 [`crate::normal::recompute`]
/// 不覆盖既有法线的保护保持一致。
#[must_use]
pub fn has_custom_normals(mesh: &Mesh) -> bool {
    mesh.normals.is_some()
}

/// 按模式写入 [`Mesh::normals`]。
///
/// 已有法线通道时直接返回 `Ok(())`，保持法线值、插值方式和 `revision` 不变。
/// 空网格没有可计算的面法线，返回 [`MeshError::InvalidParam`]，而不是写入长度为零的通道。
pub fn apply_shading(mesh: &mut Mesh, mode: ShadingMode) -> Result<()> {
    if has_custom_normals(mesh) {
        return Ok(());
    }

    if mesh.face_count() == 0 {
        return Err(MeshError::InvalidParam(
            "shading：网格没有面，无法写入 Flat/Smooth 法线",
        ));
    }

    let values = match mode {
        ShadingMode::Flat => crate::normal::face_normals(mesh)?,
        ShadingMode::Smooth => {
            crate::normal::vertex_normals(mesh, NormalWeight::Area)?
        }
    };
    let interpolation = match mode {
        ShadingMode::Flat => Interpolation::Uniform,
        ShadingMode::Smooth => Interpolation::Vertex,
    };

    mesh.normals = Some(Normals {
        name: "primvars:normals".to_string(),
        values,
        interpolation,
    });
    mesh.touch();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn default_mode_is_flat() {
        assert_eq!(ShadingMode::default(), ShadingMode::Flat);
    }

    #[test]
    fn custom_normals_are_detected() {
        let mut mesh = Mesh::new();
        assert!(!has_custom_normals(&mesh));
        mesh.normals = Some(Normals {
            name: "primvars:normals".to_string(),
            values: vec![[0.0, 0.0, 1.0]],
            interpolation: Interpolation::FaceVarying,
        });
        assert!(has_custom_normals(&mesh));
    }

    #[test]
    fn flat_writes_one_uniform_face_normal_and_bumps_revision() {
        let mut mesh = quad();
        let before = mesh.revision;
        apply_shading(&mut mesh, ShadingMode::Flat).unwrap();

        let normals = mesh.normals.as_ref().expect("Flat 应写入法线");
        assert_eq!(normals.name, "primvars:normals");
        assert_eq!(normals.interpolation, Interpolation::Uniform);
        assert_eq!(normals.values.len(), 1);
        assert!((normals.values[0][1] - 1.0).abs() < 1e-12);
        assert_eq!(mesh.revision, before + 1);
    }

    #[test]
    fn smooth_writes_vertex_normals_and_bumps_revision() {
        let mut mesh = quad();
        let before = mesh.revision;
        apply_shading(&mut mesh, ShadingMode::Smooth).unwrap();

        let normals = mesh.normals.as_ref().expect("Smooth 应写入法线");
        assert_eq!(normals.name, "primvars:normals");
        assert_eq!(normals.interpolation, Interpolation::Vertex);
        assert_eq!(normals.values.len(), 4);
        for normal in &normals.values {
            assert!((normal[1] - 1.0).abs() < 1e-12);
        }
        assert_eq!(mesh.revision, before + 1);
    }

    #[test]
    fn existing_normals_are_not_overwritten_or_revision_bumped() {
        let mut mesh = quad();
        let custom = Normals {
            name: "primvars:normals".to_string(),
            values: vec![[0.0, 0.0, -1.0]; 4],
            interpolation: Interpolation::Vertex,
        };
        mesh.normals = Some(custom.clone());
        let before = mesh.revision;

        apply_shading(&mut mesh, ShadingMode::Flat).unwrap();
        assert_eq!(mesh.normals.as_ref(), Some(&custom));
        assert_eq!(mesh.revision, before);

        apply_shading(&mut mesh, ShadingMode::Smooth).unwrap();
        assert_eq!(mesh.normals.as_ref(), Some(&custom));
        assert_eq!(mesh.revision, before);
    }

    #[test]
    fn empty_mesh_is_rejected_instead_of_writing_empty_channel() {
        let mut mesh = Mesh::new();
        let error = apply_shading(&mut mesh, ShadingMode::Smooth).unwrap_err();
        assert!(matches!(error, MeshError::InvalidParam(_)));
        assert!(mesh.normals.is_none());
        assert_eq!(mesh.revision, 0);
    }
}
