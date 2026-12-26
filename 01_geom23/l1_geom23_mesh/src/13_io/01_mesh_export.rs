// 代码风格鸿蒙化
// USD 未涉及：本模块只做网格几何的外部格式序列化，不读写 USD 场景。
//! 网格几何写出（`2d.md` §5.5 的 OBJ 通路）。
//!
//! 分层裁定：OBJ 等格式的几何序列化归 `geom23_mesh`，`l5_geom23_io` 只保留
//! 格式分派、路径、资源与登记。当前只保证「位置 + 面」的 OBJ 写出；UV、法线、
//! 材质和 glTF/FBX 的完整写出仍未迁移，不伪造已支持。

use std::fmt::Write as _;

use geom23_contracts::format::FormatId;

use crate::error::{MeshError, MeshResult};
use crate::mesh::Mesh;

/// 一份待导出的网格（名字用于 OBJ 的 `o` 行）。
#[derive(Clone, Debug)]
pub struct NamedMesh {
    /// 对象名。
    pub name: String,
    /// 网格数据。
    pub mesh: Mesh,
}

impl NamedMesh {
    /// 起一份待导出网格。
    #[must_use]
    pub fn new(name: impl Into<String>, mesh: Mesh) -> Self {
        Self {
            name: name.into(),
            mesh,
        }
    }
}

/// OBJ 写出：`v` 行在前、`o`/`f` 按对象分段，索引整体 1 基（OBJ 规范要求）。
///
/// 面索引越界、`face_vertex_counts` 与 `face_vertex_indices` 不一致、面顶点数不足
/// 或索引尾部有剩余数据时返回错误；错误发生在写出前的几何校验阶段，调用方不会
/// 拿到半份可当作成功结果的字节。
pub fn export_obj(meshes: &[NamedMesh]) -> MeshResult<Vec<u8>> {
    let mut out = String::new();
    let mut vertex_base = 1usize;

    for named in meshes {
        let mesh = &named.mesh;
        let _ = writeln!(out, "o {}", sanitize_name(&named.name));

        for point in &mesh.points {
            let _ = writeln!(out, "v {} {} {}", point[0], point[1], point[2]);
        }

        let mut cursor = 0usize;
        for (face_index, count) in mesh.face_vertex_counts.iter().enumerate() {
            let count = *count as usize;
            let Some(face) = mesh.face_vertex_indices.get(cursor..cursor + count) else {
                return Err(MeshError::Backend(
                    "mesh_io: faceVertexCounts disagrees with faceVertexIndices".to_string(),
                ));
            };
            cursor += count;

            if count < 3 {
                return Err(MeshError::Backend(format!(
                    "mesh_io: obj face {face_index} needs at least three vertices"
                )));
            }

            out.push('f');
            for index in face {
                let index = *index as usize;
                if index >= mesh.points.len() {
                    return Err(MeshError::Backend(
                        "mesh_io: face index out of range".to_string(),
                    ));
                }
                let _ = write!(out, " {}", vertex_base + index);
            }
            out.push('\n');
        }

        if cursor != mesh.face_vertex_indices.len() {
            return Err(MeshError::Backend(
                "mesh_io: trailing faceVertexIndices after the last face".to_string(),
            ));
        }

        vertex_base += mesh.points.len();
    }

    Ok(out.into_bytes())
}

/// 按格式分派网格写出。
///
/// 当前仅 `FormatId::OBJ` 真正写出。glTF/GLB/FBX 依赖 V2 的材质、贴图、JSON/二进制
/// 编码与文件输出模型，尚未按 V3 的 `Mesh`/契约迁移；这里保留明确的未支持错误。
pub fn export(format: FormatId, meshes: &[NamedMesh]) -> MeshResult<Vec<u8>> {
    match format {
        FormatId::OBJ => export_obj(meshes),
        FormatId::GLTF | FormatId::GLB => Err(MeshError::Unsupported(
            "mesh_export: glTF/GLB writer is not implemented; V2 writer still depends on material/texture and legacy IO types",
        )),
        FormatId::FBX => Err(MeshError::Unsupported(
            "mesh_export: FBX is import-only in this family; ASCII FBX writer remains in V2 and is not migrated",
        )),
        FormatId::FIGMA => Err(MeshError::Unsupported(
            "mesh_export: Figma is a 2D vector writer, not a mesh writer",
        )),
        _ => Err(MeshError::Unsupported("mesh_export: not a mesh format")),
    }
}

/// 把对象名规整成 OBJ 分组名：空白和换行会破坏单行 `o` 指令，统一替换为下划线。
fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect();
    if cleaned.is_empty() {
        "mesh".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle() -> Mesh {
        Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        }
    }

    #[test]
    fn obj_export_writes_name_vertices_and_one_based_face() {
        let bytes = export_obj(&[NamedMesh::new("Cube 1", triangle())]).unwrap();
        let text = String::from_utf8(bytes).unwrap();

        assert!(text.starts_with("o Cube_1\n"));
        assert_eq!(
            text.lines().filter(|line| line.starts_with("v ")).count(),
            3
        );
        assert!(text.contains("\nf 1 2 3\n"));
    }

    #[test]
    fn multiple_meshes_keep_global_vertex_base() {
        let meshes = vec![
            NamedMesh::new("A", triangle()),
            NamedMesh::new("B", triangle()),
        ];
        let text = String::from_utf8(export_obj(&meshes).unwrap()).unwrap();
        let faces: Vec<&str> = text.lines().filter(|line| line.starts_with("f ")).collect();

        assert_eq!(faces, vec!["f 1 2 3", "f 4 5 6"]);
    }

    #[test]
    fn invalid_geometry_is_rejected_before_output() {
        let mut bad_index = triangle();
        bad_index.face_vertex_indices = vec![0, 1, 9];
        assert!(matches!(
            export_obj(&[NamedMesh::new("bad-index", bad_index)]),
            Err(MeshError::Backend(message)) if message.contains("out of range")
        ));

        let mut count_mismatch = triangle();
        count_mismatch.face_vertex_counts = vec![4];
        assert!(matches!(
            export_obj(&[NamedMesh::new("bad-count", count_mismatch)]),
            Err(MeshError::Backend(message))
                if message.contains("faceVertexCounts")
                    || message.contains("faceVertexIndices")
        ));

        let mut short_face = triangle();
        short_face.face_vertex_counts = vec![2];
        short_face.face_vertex_indices = vec![0, 1];
        assert!(matches!(
            export_obj(&[NamedMesh::new("short-face", short_face)]),
            Err(MeshError::Backend(message)) if message.contains("at least three")
        ));
    }

    #[test]
    fn non_obj_formats_keep_explicit_owner_errors() {
        assert!(matches!(
            export(FormatId::GLB, &[]),
            Err(MeshError::Unsupported(message)) if message.contains("glTF")
        ));
        assert!(matches!(
            export(FormatId::FBX, &[]),
            Err(MeshError::Unsupported(message)) if message.contains("import-only")
        ));
        assert!(matches!(
            export(FormatId::PNG, &[]),
            Err(MeshError::Unsupported(_))
        ));
    }
}
