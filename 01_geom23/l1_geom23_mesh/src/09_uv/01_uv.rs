//! UV 读写（`网格.md` §4 `uv`）：`primvars:st`，默认 faceVarying。

use crate::error::{MeshError, Result};
use crate::mesh::{Interpolation, Mesh};
use crate::primvar::UvSet;
use crate::validate::validate_primvar;

/// 取 UV；没有 UV 时为 `None`。
#[must_use]
pub fn uv(mesh: &Mesh) -> Option<&UvSet> {
    mesh.uvs.as_ref()
}

/// 写入 UV，先按插值口径校验长度，失败时不改网格（`网格.md` §9）。
pub fn set_uv(mesh: &mut Mesh, uvs: UvSet) -> Result<()> {
    validate_primvar(mesh, &uvs.name, uvs.interpolation, uvs.len())?;
    mesh.uvs = Some(uvs);
    mesh.touch();
    Ok(())
}

/// 取某个面第 `corner` 个面角上的 UV（按插值口径换算）。
///
/// 四种插值口径各自的取法（长度口径见 [`crate::validate::validate_primvar`]）：
/// - `Constant`：整份属性只有 1 个值，所有面角都取它；
/// - `Uniform`：一面一值，取第 `face` 个；
/// - `Vertex`：一顶点一值，先用 `face_vertex_indices` 把面角折成顶点号；
/// - `FaceVarying`：一面角一值，直接用面角在扁平数组里的下标；
/// - `FaceVaryingLinear`：需要细分基网格，如实 `Unsupported`。
pub fn uv_at(mesh: &Mesh, face: u32, corner: usize) -> Result<[f64; 2]> {
    let range = mesh.face_range(face)?;
    if corner >= range.len() {
        return Err(MeshError::IndexOutOfBounds {
            context: "uv_at",
            index: corner,
            len: range.len(),
        });
    }
    let uvs = mesh
        .uvs
        .as_ref()
        .ok_or(MeshError::Unsupported("网格没有 UV：先 set_uv 再取面角 UV"))?;
    let index = range.start + corner;
    let slot = match uvs.interpolation {
        Interpolation::Constant => 0,
        Interpolation::Uniform => face as usize,
        Interpolation::Vertex => mesh.face_vertex_indices[index] as usize,
        Interpolation::FaceVarying => index,
        Interpolation::FaceVaryingLinear => {
            return Err(MeshError::Unsupported(
                "faceVaryingLinear 插值需要细分基网格：期六",
            ));
        }
    };
    uvs.values
        .get(slot)
        .copied()
        .ok_or(MeshError::IndexOutOfBounds {
            context: "uv_at",
            index: slot,
            len: uvs.values.len(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primvar::{Interpolation, Primvar};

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
    fn missing_uv_is_none() {
        assert!(uv(&quad()).is_none());
    }

    #[test]
    fn set_uv_validates_length_and_bumps_revision() {
        let mut mesh = quad();
        let before = mesh.revision;

        let bad: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0]; 2],
            interpolation: Interpolation::FaceVarying,
        };
        assert!(set_uv(&mut mesh, bad).is_err());
        assert!(uv(&mesh).is_none());
        assert_eq!(mesh.revision, before);

        let good: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0]; 4],
            interpolation: Interpolation::FaceVarying,
        };
        assert_eq!(set_uv(&mut mesh, good), Ok(()));
        assert_eq!(uv(&mesh).map(UvSet::len), Some(4));
        assert_eq!(mesh.revision, before + 1);
    }

    #[test]
    fn uv_at_follows_the_interpolation() {
        let mut mesh = quad();
        let face_varying: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            interpolation: Interpolation::FaceVarying,
        };
        set_uv(&mut mesh, face_varying).unwrap();
        assert_eq!(uv_at(&mesh, 0, 2), Ok([1.0, 1.0]));
        assert_eq!(uv_at(&mesh, 0, 3), Ok([0.0, 1.0]));
        assert!(matches!(
            uv_at(&mesh, 0, 4),
            Err(MeshError::IndexOutOfBounds { .. })
        ));

        let uniform: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.25, 0.5]],
            interpolation: Interpolation::Uniform,
        };
        set_uv(&mut mesh, uniform).unwrap();
        assert_eq!(
            uv_at(&mesh, 0, 3),
            Ok([0.25, 0.5]),
            "一面一值，四个面角同值"
        );

        let constant: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.5, 0.5]],
            interpolation: Interpolation::Constant,
        };
        set_uv(&mut mesh, constant).unwrap();
        assert_eq!(uv_at(&mesh, 0, 0), Ok([0.5, 0.5]));

        // Vertex：第 2 个面角的顶点是 2 号点
        let vertex: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            interpolation: Interpolation::Vertex,
        };
        set_uv(&mut mesh, vertex).unwrap();
        assert_eq!(uv_at(&mesh, 0, 2), Ok([1.0, 1.0]));
    }

    #[test]
    fn uv_at_without_uvs_is_explicit() {
        let mesh = quad();
        assert!(matches!(uv_at(&mesh, 0, 0), Err(MeshError::Unsupported(_))));
    }

    #[test]
    fn uv_at_rejects_a_missing_face() {
        let mut mesh = quad();
        let uvs: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0]; 4],
            interpolation: Interpolation::FaceVarying,
        };
        set_uv(&mut mesh, uvs).unwrap();
        assert!(uv_at(&mesh, 3, 0).is_err());
    }
}
