//! 网格 schema（`usd.md` §5 `schema` 第一项：网格的读写）。
//!
//! 网格数据类型住在契约层（`geom23_contracts::mesh`，`usd.md` §11 的第一种处理方式），
//! 本 crate 与 `geom23_mesh` 都只依赖契约层，互不依赖；几何编辑仍在 `geom23_mesh`。
//! 属性名与口径：`points` / `faceVertexCounts` / `faceVertexIndices` /
//! `normals` / `primvars:st` / `subdivisionScheme` / `orientation`。
//!
//! 插值（`interpolation`）不进 `Value` 值域，按 `usd.md` 的口径当**原样保留的元数据**：
//! 读时从元数据行取 token，写时补一行同样的文本；缺省按 `faceVarying`（UV 与法线的
//! USD 默认口径）。

use geom23_contracts::mesh::{
    Interpolation, Mesh, Normals, Orientation, Primvar, SubdivisionScheme, UvSet,
};

use crate::error::{Result, UsdError};
use crate::prim::Prim;
use crate::value::Value;

/// 顶点坐标属性名。
pub const POINTS: &str = "points";
/// 面顶点数属性名。
pub const FACE_VERTEX_COUNTS: &str = "faceVertexCounts";
/// 面顶点下标属性名。
pub const FACE_VERTEX_INDICES: &str = "faceVertexIndices";
/// 法线属性名。
pub const NORMALS: &str = "normals";
/// UV 属性名。
pub const UVS: &str = "primvars:st";
/// 细分方案属性名。
pub const SUBDIVISION_SCHEME: &str = "subdivisionScheme";
/// 绕序朝向属性名。
pub const ORIENTATION: &str = "orientation";
/// 插值元数据键。
pub const INTERPOLATION_KEY: &str = "interpolation";

/// 一个 `Mesh` 节点的读写句柄。
#[derive(Clone, Copy, Debug)]
pub struct UsdMesh<'a> {
    prim: &'a Prim,
}

impl<'a> UsdMesh<'a> {
    /// 包一个节点（不校验类型，读的时候才核对 `Mesh`）。
    #[must_use]
    pub fn new(prim: &'a Prim) -> Self {
        Self { prim }
    }

    /// 底层节点。
    #[must_use]
    pub fn prim(&self) -> &'a Prim {
        self.prim
    }

    /// 读整份网格（七个 USD 属性一次取齐）。
    ///
    /// 只装本 crate 建模得住的部分：其它 primvar（颜色、蒙皮权重）不进
    /// [`Mesh::primvars`]，需要时按名字单独读，避免造半份数据。
    pub fn read(&self) -> Result<Mesh> {
        Ok(Mesh {
            points: self.points()?,
            face_vertex_counts: self.face_vertex_counts()?,
            face_vertex_indices: self.face_vertex_indices()?,
            orientation: self.orientation()?,
            normals: self.normals()?,
            uvs: self.uvs()?,
            tangents: None,
            primvars: Vec::new(),
            subdiv: self.subdivision_scheme()?,
            revision: 0,
        })
    }

    /// 写整份网格。
    pub fn write(&self, mesh: &Mesh) -> Result<()> {
        self.set_points(&mesh.points)?;
        self.set_face_vertex_counts(&mesh.face_vertex_counts)?;
        self.set_face_vertex_indices(&mesh.face_vertex_indices)?;
        if mesh.orientation != Orientation::default() {
            self.prim
                .attr(ORIENTATION)
                .set(&Value::Token(mesh.orientation.usd_token().to_string()))?;
        }
        if !mesh.subdiv.is_none() {
            self.prim
                .attr(SUBDIVISION_SCHEME)
                .set(&Value::Token(mesh.subdiv.usd_token().to_string()))?;
        }
        if let Some(normals) = &mesh.normals {
            self.write_primvar(
                NORMALS,
                "normal3f[]",
                &Value::Vec3Array(normals.values.clone()),
                normals,
            )?;
        }
        if let Some(uvs) = &mesh.uvs {
            self.write_primvar(
                UVS,
                "texCoord2f[]",
                &Value::Vec2Array(uvs.values.clone()),
                uvs,
            )?;
        }
        Ok(())
    }

    /// `points`：顶点坐标，家族空间 f64。
    pub fn points(&self) -> Result<Vec<[f64; 3]>> {
        match self.prim.attr(POINTS).get()? {
            Value::Vec3Array(values) => Ok(values),
            other => Err(type_mismatch("point3f[]", &other)),
        }
    }

    /// `faceVertexCounts`：每个面的顶点数。
    pub fn face_vertex_counts(&self) -> Result<Vec<u32>> {
        let value = self.prim.attr(FACE_VERTEX_COUNTS).get()?;
        to_u32_array(value, "int[]")
    }

    /// `faceVertexIndices`：面的顶点下标（逆时针为正面，§2.1）。
    pub fn face_vertex_indices(&self) -> Result<Vec<u32>> {
        let value = self.prim.attr(FACE_VERTEX_INDICES).get()?;
        to_u32_array(value, "int[]")
    }

    /// `normals`：法线（契约层 `Normals`，插值口径随 `interpolation`）。
    pub fn normals(&self) -> Result<Option<Normals>> {
        match self.prim.attr(NORMALS).get() {
            Ok(Value::Vec3Array(values)) => Ok(Some(Primvar {
                name: NORMALS.to_string(),
                values,
                interpolation: self.interpolation(NORMALS)?,
            })),
            Ok(other) => Err(type_mismatch("normal3f[]", &other)),
            // 没这个属性 = 由几何现算，不是错误。
            Err(UsdError::NotFound(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// `primvars:st`：UV（契约层 `UvSet`，默认 faceVarying）。
    pub fn uvs(&self) -> Result<Option<UvSet>> {
        match self.prim.attr(UVS).get() {
            Ok(Value::Vec2Array(values)) => Ok(Some(Primvar {
                name: UVS.to_string(),
                values,
                interpolation: self.interpolation(UVS)?,
            })),
            Ok(other) => Err(type_mismatch("texCoord2f[]", &other)),
            Err(UsdError::NotFound(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// `subdivisionScheme`（契约层 `SubdivisionScheme`，家族默认 `none`）。
    pub fn subdivision_scheme(&self) -> Result<SubdivisionScheme> {
        match self.prim.attr(SUBDIVISION_SCHEME).get() {
            Ok(Value::Token(token) | Value::String(token)) => {
                SubdivisionScheme::from_usd_token(&token).ok_or(UsdError::Unsupported(
                    "schema::mesh.subdivisionScheme：未知细分方案 token",
                ))
            }
            Ok(other) => Err(type_mismatch("token", &other)),
            Err(UsdError::NotFound(_)) => Ok(SubdivisionScheme::default()),
            Err(error) => Err(error),
        }
    }

    /// `orientation`（契约层 `Orientation`）。
    pub fn orientation(&self) -> Result<Orientation> {
        match self.prim.attr(ORIENTATION).get() {
            Ok(Value::Token(token) | Value::String(token)) => match token.as_str() {
                "rightHanded" => Ok(Orientation::RightHanded),
                "leftHanded" => Ok(Orientation::LeftHanded),
                _ => Err(UsdError::Unsupported(
                    "schema::mesh.orientation：未知绕序 token",
                )),
            },
            Ok(other) => Err(type_mismatch("token", &other)),
            Err(UsdError::NotFound(_)) => Ok(Orientation::default()),
            Err(error) => Err(error),
        }
    }

    /// 写 `points`（USD 规范类型名 `point3f[]`）。
    pub fn set_points(&self, points: &[[f64; 3]]) -> Result<()> {
        self.prim
            .attr(POINTS)
            .set_typed("point3f[]", &Value::Vec3Array(points.to_vec()))
    }

    /// 写 `faceVertexCounts`。
    pub fn set_face_vertex_counts(&self, counts: &[u32]) -> Result<()> {
        self.prim
            .attr(FACE_VERTEX_COUNTS)
            .set(&Value::IntArray(to_int_array(counts)?))
    }

    /// 写 `faceVertexIndices`。
    pub fn set_face_vertex_indices(&self, indices: &[u32]) -> Result<()> {
        self.prim
            .attr(FACE_VERTEX_INDICES)
            .set(&Value::IntArray(to_int_array(indices)?))
    }

    /// 某条 primvar 上的插值（元数据缺省按 `faceVarying`）。
    pub fn interpolation(&self, name: &str) -> Result<Interpolation> {
        match self.prim.attr(name).metadata_token(INTERPOLATION_KEY)? {
            Some(token) => interpolation_from_token(&token),
            None => Ok(Interpolation::FaceVarying),
        }
    }

    /// 写一条 primvar（值 + 插值元数据）。
    fn write_primvar<T>(
        &self,
        name: &str,
        type_name: &str,
        value: &Value,
        primvar: &Primvar<T>,
    ) -> Result<()> {
        let attr = self.prim.attr(name);
        attr.set_typed(type_name, value)?;
        attr.set_extra_metadata(format!(
            "{INTERPOLATION_KEY} = \"{}\"",
            primvar.interpolation.usd_token()
        ))
    }
}

/// 把一条 `interpolation` token 落到契约层的插值枚举；未知 token 报 `Unsupported`。
pub fn interpolation_from_token(token: &str) -> Result<Interpolation> {
    Interpolation::from_usd_token(token).ok_or(UsdError::Unsupported(
        "schema::mesh.interpolation：未知 interpolation token",
    ))
}

/// 组一份 UV 属性（名字固定 `primvars:st`）。
#[must_use]
pub fn uv_set(values: Vec<[f64; 2]>, interpolation: Interpolation) -> UvSet {
    Primvar {
        name: UVS.to_string(),
        values,
        interpolation,
    }
}

/// 类型不符（带期望与实际 token）。
fn type_mismatch(expected: &str, got: &Value) -> UsdError {
    UsdError::TypeMismatch {
        expected: expected.to_string(),
        got: got.type_name().to_string(),
    }
}

/// `int[]` → `u32`（负值或越界报 `InvalidValue`，不夹取）。
fn to_u32_array(value: Value, expected: &str) -> Result<Vec<u32>> {
    match value {
        Value::IntArray(values) => values
            .into_iter()
            .map(|item| {
                u32::try_from(item)
                    .map_err(|_| UsdError::InvalidValue("schema::mesh：下标为负或超出范围"))
            })
            .collect(),
        other => Err(type_mismatch(expected, &other)),
    }
}

/// `u32` → `int[]`（超过 `int` 范围报 `InvalidValue`）。
fn to_int_array(values: &[u32]) -> Result<Vec<i32>> {
    values
        .iter()
        .map(|item| {
            i32::try_from(*item)
                .map_err(|_| UsdError::InvalidValue("schema::mesh：元素数超过 int 范围"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Stage;

    fn stage_with_mesh() -> Stage {
        let mut stage = Stage::create().unwrap();
        stage.define_prim("/W", "Xform").unwrap();
        stage.define_prim("/W/Cube", "Mesh").unwrap();
        stage
    }

    fn sample_mesh() -> Mesh {
        Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            normals: Some(Primvar {
                name: NORMALS.to_string(),
                values: vec![[0.0, 0.0, 1.0]; 3],
                interpolation: Interpolation::Vertex,
            }),
            uvs: Some(uv_set(
                vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
                Interpolation::FaceVarying,
            )),
            ..Mesh::new()
        }
    }

    #[test]
    fn mesh_round_trips_through_a_stage() {
        let stage = stage_with_mesh();
        let prim = stage.prim_at("/W/Cube").unwrap();
        let mesh = sample_mesh();
        UsdMesh::new(&prim).write(&mesh).unwrap();

        let read_back = UsdMesh::new(&prim).read().unwrap();
        assert_eq!(read_back.points, mesh.points);
        assert_eq!(read_back.face_vertex_counts, vec![3]);
        assert_eq!(read_back.face_vertex_indices, vec![0, 1, 2]);
        assert_eq!(read_back.normals, mesh.normals);
        assert_eq!(read_back.uvs, mesh.uvs);
        assert_eq!(read_back.orientation, Orientation::RightHanded);
        assert!(read_back.subdiv.is_none());

        // 类型名按 USD 口径落在属性上，`.usda` 才写得对。
        assert_eq!(prim.attr(POINTS).type_name().unwrap(), "point3f[]");
        assert_eq!(prim.attr(FACE_VERTEX_COUNTS).type_name().unwrap(), "int[]");
        assert_eq!(prim.attr(UVS).type_name().unwrap(), "texCoord2f[]");
        assert_eq!(prim.attr(NORMALS).type_name().unwrap(), "normal3f[]");
    }

    #[test]
    fn non_default_orientation_and_subdivision_are_written() {
        let stage = stage_with_mesh();
        let prim = stage.prim_at("/W/Cube").unwrap();
        let mut mesh = sample_mesh();
        mesh.orientation = Orientation::LeftHanded;
        mesh.subdiv = SubdivisionScheme::CatmullClark;
        UsdMesh::new(&prim).write(&mesh).unwrap();
        let read_back = UsdMesh::new(&prim).read().unwrap();
        assert_eq!(read_back.orientation, Orientation::LeftHanded);
        assert_eq!(read_back.subdiv, SubdivisionScheme::CatmullClark);
    }

    #[test]
    fn missing_optional_attributes_mean_defaults_not_errors() {
        let stage = stage_with_mesh();
        let prim = stage.prim_at("/W/Cube").unwrap();
        // 只写必需的三件
        let mut mesh = sample_mesh();
        mesh.normals = None;
        mesh.uvs = None;
        UsdMesh::new(&prim).write(&mesh).unwrap();
        let read_back = UsdMesh::new(&prim).read().unwrap();
        assert_eq!(read_back.normals, None);
        assert_eq!(read_back.uvs, None);
        assert_eq!(read_back.orientation, Orientation::RightHanded);
    }

    #[test]
    fn wrong_attribute_types_are_reported() {
        let stage = stage_with_mesh();
        let prim = stage.prim_at("/W/Cube").unwrap();
        prim.attr(POINTS).set(&Value::Int(1)).unwrap();
        assert!(matches!(
            UsdMesh::new(&prim).points(),
            Err(UsdError::TypeMismatch { .. })
        ));
        prim.attr(FACE_VERTEX_INDICES)
            .set(&Value::IntArray(vec![-1]))
            .unwrap();
        assert!(matches!(
            UsdMesh::new(&prim).face_vertex_indices(),
            Err(UsdError::InvalidValue(_))
        ));
    }

    #[test]
    fn mesh_types_come_from_contracts() {
        let contract: geom23_contracts::mesh::Mesh = Mesh::new();
        assert!(contract.is_empty());
        assert_eq!(
            mesh_tokens(),
            ("faceVarying", "catmullClark", "rightHanded")
        );
        assert_eq!(
            interpolation_from_token("faceVarying").unwrap(),
            Interpolation::FaceVarying
        );
        assert!(matches!(
            interpolation_from_token("noSuchToken"),
            Err(UsdError::Unsupported(_))
        ));

        let uvs = uv_set(vec![[0.0, 0.0]], Interpolation::FaceVarying);
        assert_eq!(uvs.name, "primvars:st");
        assert_eq!(uvs.len(), 1);
    }

    fn mesh_tokens() -> (&'static str, &'static str, &'static str) {
        (
            Interpolation::FaceVarying.usd_token(),
            SubdivisionScheme::CatmullClark.usd_token(),
            Orientation::RightHanded.usd_token(),
        )
    }
}
