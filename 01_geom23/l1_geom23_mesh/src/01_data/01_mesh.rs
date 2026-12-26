//! 网格数据模型（`网格.md` §5）：**类型定义在契约层**，这里只做再导出。
//!
//! 网格数据类型（`Mesh` / `Orientation` / primvar / 细分方案）放在
//! `geom23_contracts::mesh`，因为 `geom23_mesh`（本 crate）与 `l1_geom23_usd` 都要用它，
//! 两边都只依赖契约层就互不依赖（`l1_geom23_usd/usd.md` §11）。
//!
//! 只存数据：几何运算在 [`crate::normal`] / [`crate::measure`]，拓扑在 [`crate::topology`]，
//! 编辑在 [`crate::transform`] 与 [`crate::tool`]。

pub use geom23_contracts::mesh::{
    Interpolation, Mesh, Normals, Orientation, Primvar, PrimvarData, PrimvarValues,
    SubdivisionScheme, TriangleAttributes, UvSet,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_type_is_the_contracts_type() {
        let mesh: geom23_contracts::mesh::Mesh = Mesh {
            points: vec![[0.0, 0.0, 0.0]],
            ..Mesh::new()
        };
        assert_eq!(mesh.vertex_count(), 1);
        assert_eq!(mesh.face_count(), 0);
        assert_eq!(mesh.orientation, Orientation::RightHanded);
    }
}
