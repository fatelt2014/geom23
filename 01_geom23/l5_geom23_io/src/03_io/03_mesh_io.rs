// 代码风格鸿蒙化
// USD 涉及：本文件不直接读写 USD，但网格导出结果可能被上层转成 USD 引用或资产。
//! 网格进出口分派：OBJ 的几何序列化已下沉到 `geom23_mesh::io`，本层保留对外 API、
//! 格式分派和错误口径；glTF / GLB / FBX 尚未迁移完整写出，如实报 `Unsupported`。
//!
//! OBJ 当前只写「位置 + 面」（顶点、面索引、`o` 分组）：UV / 法线 / 材质要等
//! `geom23_mesh` 的对应数据模型与 V2 导出迁移后再追加，不在这里凭空造数据。

use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::format::FormatId;

/// 一份待导出的网格（名字用于 OBJ 的 `o` 行）。
pub use geom23_mesh::io::NamedMesh;

/// OBJ 写出：`v` 行在前、`o`/`f` 按对象分段，索引整体 1 基（OBJ 规范要求）。
pub fn export_obj(meshes: &[NamedMesh]) -> Result<Vec<u8>> {
    geom23_mesh::io::export_obj(meshes).map_err(ContractError::from)
}

/// 按格式分派导出：OBJ 已通，其余格式保持明确的未实现错误。
pub fn export(format: FormatId, meshes: &[NamedMesh]) -> Result<Vec<u8>> {
    geom23_mesh::io::export(format, meshes).map_err(ContractError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::mesh::Mesh;

    fn triangle() -> Mesh {
        Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        }
    }

    #[test]
    fn obj_export_writes_vertices_and_one_based_faces() {
        let mesh = NamedMesh::new("Cube 1", triangle());
        let text = String::from_utf8(export_obj(&[mesh]).unwrap()).unwrap();
        assert!(text.starts_with("o Cube_1\n"));
        assert_eq!(
            text.lines().filter(|line| line.starts_with("v ")).count(),
            3
        );
        assert!(text.contains("\nf 1 2 3\n"));
    }

    #[test]
    fn second_mesh_keeps_global_vertex_base() {
        let meshes = vec![
            NamedMesh::new("A", triangle()),
            NamedMesh::new("B", triangle()),
        ];
        let text = String::from_utf8(export_obj(&meshes).unwrap()).unwrap();
        let faces: Vec<&str> = text.lines().filter(|line| line.starts_with("f ")).collect();
        assert_eq!(faces, vec!["f 1 2 3", "f 4 5 6"]);
    }

    #[test]
    fn broken_indices_are_rejected() {
        let mut mesh = triangle();
        mesh.face_vertex_indices = vec![0, 1, 9];
        assert!(matches!(
            export_obj(&[NamedMesh::new("bad", mesh)]),
            Err(ContractError::Backend(_))
        ));
        let mut short = triangle();
        short.face_vertex_counts = vec![4];
        assert!(matches!(
            export_obj(&[NamedMesh::new("short", short)]),
            Err(ContractError::Backend(_))
        ));
    }

    #[test]
    fn other_formats_report_their_owner() {
        assert!(matches!(
            export(FormatId::GLB, &[]),
            Err(ContractError::Unsupported(text)) if text.contains("glTF")
        ));
        assert!(matches!(
            export(FormatId::FBX, &[]),
            Err(ContractError::Unsupported(text)) if text.contains("import-only")
        ));
        assert!(matches!(
            export(FormatId::PNG, &[]),
            Err(ContractError::Unsupported(_))
        ));
    }
}
