//! primvar 属性（`网格.md` §5 的 `Primvar` 口径）：**类型定义在契约层**，这里只做再导出。
//!
//! 插值口径对齐 USD 的 `interpolation` token：`constant` / `uniform` / `vertex` /
//! `faceVarying` / `faceVaryingLinear`。长度规则由 [`crate::validate::validate_primvar`] 校验。

pub use geom23_contracts::mesh::{
    Interpolation, Normals, Primvar, PrimvarData, PrimvarValues, UvSet,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primvar_types_are_the_contracts_types() {
        let uvs: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0]],
            interpolation: Interpolation::FaceVarying,
        };
        let contract: geom23_contracts::mesh::UvSet = uvs;
        assert_eq!(contract.len(), 1);
        assert_eq!(Interpolation::default(), Interpolation::FaceVarying);
    }
}
