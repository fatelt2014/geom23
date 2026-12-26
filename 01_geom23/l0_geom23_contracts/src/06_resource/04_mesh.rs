//! 网格契约（Provisional，`00_doc/00_契约.md` §6 数据与资源）。
//!
//! 两段内容，一个名词只出现一次：
//!
//! 1. **缓冲布局**：顶点属性布局、索引、细分级别、实例化，供渲染器与 GPU 资源层消费；
//! 2. **网格数据类型**：`Mesh` 与 primvar 属性，供 `geom23_mesh`（建模）与 `geom23_usd`
//!    （USD 网格属性）共用 —— 两者都只依赖契约层，互不依赖（`l1_geom23_usd/usd.md` §11）。
//!
//! 顶点点序遵循 §2.1：逆时针为正面，法线经逆转置变换。

use core::ops::Range;

use crate::base::Color4;
use crate::error::ContractError;

/// 顶点属性元素格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributeFormat {
    /// 单 f32。
    F32,
    /// 两个 f32。
    F32x2,
    /// 三个 f32。
    F32x3,
    /// 四个 f32。
    F32x4,
    /// 单 u32。
    U32,
    /// 四个 u8。
    U8x4,
}

/// 一项顶点属性在顶点缓冲中的位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexAttribute {
    /// 属性名（`points`、`normals`、`primvars:st` 等 USD 风格）。
    pub name: &'static str,
    /// 元素格式。
    pub format: AttributeFormat,
    /// 字节偏移。
    pub offset: u32,
}

/// 图元拓扑。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topology {
    /// 三角面。
    Triangles,
    /// 四边面（渲染前三角化）。
    Quads,
    /// 线。
    Lines,
    /// 点。
    Points,
}

/// 索引位宽。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexFormat {
    /// 16 位。
    U16,
    /// 32 位。
    U32,
}

/// 一份网格的缓冲布局。
#[derive(Clone, Debug, PartialEq)]
pub struct MeshLayout {
    /// 顶点属性表。
    pub attributes: Vec<VertexAttribute>,
    /// 单顶点字节数。
    pub vertex_stride: u32,
    /// 顶点数。
    pub vertex_count: u32,
    /// 拓扑。
    pub topology: Topology,
    /// 索引位宽，`None` 为顺序顶点。
    pub indices: Option<IndexFormat>,
    /// 细分级别，0 为不细分。
    pub subdiv_level: u8,
    /// 实例数，0 / 1 视为单实例。
    pub instance_count: u32,
}

/// 面的绕序朝向（对齐 `UsdGeomGprim.orientation`，家族值右手）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    /// 逆时针为正面（家族值，`00_doc/00_契约.md` §2.1）。
    #[default]
    RightHanded,
    /// 顺时针为正面（导入的非家族数据，经 `space::to_family` 归一后应回到右手）。
    LeftHanded,
}

impl Orientation {
    /// USD 的 token 写法（`rightHanded` / `leftHanded`）。
    #[must_use]
    pub fn usd_token(self) -> &'static str {
        match self {
            Self::RightHanded => "rightHanded",
            Self::LeftHanded => "leftHanded",
        }
    }
}

/// 细分方案（对齐 `UsdGeomMesh.subdivisionScheme`，家族默认 `none`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubdivisionScheme {
    /// 不细分（USD 默认）。
    #[default]
    None,
    /// 四边形 / 任意多边形网格的 Catmull-Clark 细分。
    CatmullClark,
    /// 三角网格的 Loop 细分。
    Loop,
    /// 只做线性（中点）细分，保持原形。
    Bilinear,
}

impl SubdivisionScheme {
    /// 是否不细分。
    #[must_use]
    pub fn is_none(self) -> bool {
        self == Self::None
    }

    /// USD 的 token 写法（`none` / `catmullClark` / `loop` / `bilinear`）。
    #[must_use]
    pub fn usd_token(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::CatmullClark => "catmullClark",
            Self::Loop => "loop",
            Self::Bilinear => "bilinear",
        }
    }

    /// 由 USD token 解析；未知 token 返回 `None`（调用方报 `Unsupported`，不猜）。
    #[must_use]
    pub fn from_usd_token(token: &str) -> Option<Self> {
        match token {
            "none" => Some(Self::None),
            "catmullClark" => Some(Self::CatmullClark),
            "loop" => Some(Self::Loop),
            "bilinear" => Some(Self::Bilinear),
            _ => None,
        }
    }
}

/// primvar 的插值方式（USD `interpolation`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Interpolation {
    /// 整个图元一个值，长度 1。
    Constant,
    /// 每个面一个值，长度 = 面数。
    Uniform,
    /// 每个顶点一个值，长度 = 顶点数。
    Vertex,
    /// 每个面角一个值，长度 = `face_vertex_indices` 长度（UV 与法线的默认口径）。
    #[default]
    FaceVarying,
    /// faceVarying 的细分线性变体；需要细分基网格，本期返回 `Unsupported`。
    FaceVaryingLinear,
}

impl Interpolation {
    /// USD 的 token 写法。
    #[must_use]
    pub fn usd_token(self) -> &'static str {
        match self {
            Self::Constant => "constant",
            Self::Uniform => "uniform",
            Self::Vertex => "vertex",
            Self::FaceVarying => "faceVarying",
            Self::FaceVaryingLinear => "faceVaryingLinear",
        }
    }

    /// 由 USD token 解析；未知 token 返回 `None`。
    #[must_use]
    pub fn from_usd_token(token: &str) -> Option<Self> {
        match token {
            "constant" => Some(Self::Constant),
            "uniform" => Some(Self::Uniform),
            "vertex" => Some(Self::Vertex),
            "faceVarying" => Some(Self::FaceVarying),
            "faceVaryingLinear" => Some(Self::FaceVaryingLinear),
            _ => None,
        }
    }
}

/// 一份同类型属性：名字 + 逐元素值 + 插值口径。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Primvar<T> {
    /// 属性名（USD 风格，如 `primvars:displayColor`）。
    pub name: String,
    /// 逐元素值。
    pub values: Vec<T>,
    /// 插值方式。
    pub interpolation: Interpolation,
}

impl<T> Primvar<T> {
    /// 元素个数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// 没有元素。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// 法线属性（`primvars:normals`，`[f64; 3]`）。
pub type Normals = Primvar<[f64; 3]>;

/// UV 属性（`primvars:st`，`[f64; 2]`）。
pub type UvSet = Primvar<[f64; 2]>;

/// 一份类型不定的属性，供 [`Mesh::primvars`] 这类异构表使用。
#[derive(Clone, Debug, PartialEq)]
pub struct PrimvarData {
    /// 属性名。
    pub name: String,
    /// 插值方式。
    pub interpolation: Interpolation,
    /// 逐元素值。
    pub values: PrimvarValues,
}

impl PrimvarData {
    /// 元素个数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// 没有元素。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.len() == 0
    }
}

/// 异构属性的值域（只覆盖 USD 常见的几档，够不上的走 `Unsupported`）。
#[derive(Clone, Debug, PartialEq)]
pub enum PrimvarValues {
    /// `float`。
    Float(Vec<f64>),
    /// `float2`。
    Float2(Vec<[f64; 2]>),
    /// `float3`。
    Float3(Vec<[f64; 3]>),
    /// `color4f`（线性、非预乘，`00_doc/00_契约.md` §2.3）。
    Color(Vec<Color4>),
    /// `int`。
    Int(Vec<i64>),
}

impl PrimvarValues {
    /// 元素个数。
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Float(values) => values.len(),
            Self::Float2(values) => values.len(),
            Self::Float3(values) => values.len(),
            Self::Color(values) => values.len(),
            Self::Int(values) => values.len(),
        }
    }

    /// 没有元素。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// 一份网格：USD 扁平数组 + 属性 + 细分口径（`网格.md` §5）。
///
/// 扁平数组的不变量由 `geom23_mesh::validate` 保证：`face_vertex_counts` 之和等于
/// `face_vertex_indices` 的长度，且所有索引落在 `points` 内。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// 顶点坐标，f64，右手系、Y 上、单位米（`00_doc/00_契约.md` §2.1）。
    pub points: Vec<[f64; 3]>,
    /// 每个面的顶点数（USD `faceVertexCounts`）。
    pub face_vertex_counts: Vec<u32>,
    /// 面的顶点下标（USD `faceVertexIndices`），面内逆时针为正面。
    pub face_vertex_indices: Vec<u32>,
    /// 面的绕序朝向。
    pub orientation: Orientation,
    /// 法线（`primvars:normals` 口径）；`None` 表示由法线计算现算。
    pub normals: Option<Normals>,
    /// UV（`primvars:st` 口径），默认 faceVarying。
    pub uvs: Option<UvSet>,
    /// 切线：每顶点 `[x, y, z, w]`，`w` 是副切线手性符号（±1）。
    ///
    /// `None` 表示未产出——消费方据此回退常量色或显式 `Unsupported`，**不得伪造**贴图。
    /// `primvars` 里同名数据不是真值：真值只在这里，由 `geom23_mesh` 按 UV 自研生成。
    pub tangents: Option<Vec<[f32; 4]>>,
    /// 其它 primvar（颜色、蒙皮权重等），按名字索引。
    pub primvars: Vec<PrimvarData>,
    /// 细分方案（细分级别由调用方给）。
    pub subdiv: SubdivisionScheme,
    /// 修订号：每次修改加一（`网格.md` §5），用于判断缓存与撤销记录是否过期。
    pub revision: u64,
}

/// 网格解出的**逐三角形**属性：能力层（渲染 / 光栅）唯一消费形状。
///
/// 为什么存在：`geom23_render` 与 `geom23_soft` 都不能反向依赖 `geom23_mesh`（能力层彼此零依赖），
/// 故「`Mesh` → 逐三角形 UV / 切线基」这一步的产物必须落在契约里，两边只吃这个结构。
///
/// 三角化与属性展开本身是算法，留实现侧（§10-3）；本类型只是数据。三条：
/// - 三个数组长度一致：`positions.len() == uvs/tangents` 的三角形数；
/// - 逐三角形的三个顶点按逆时针为正面（与 [`Mesh::face_vertex_indices`] 同口径）；
/// - `uvs` / `tangents` 为 `None` 表示该网格没这项数据，消费方不得伪造。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriangleAttributes {
    /// 每个三角形三个顶点的位置。
    pub positions: Vec<[[f64; 3]; 3]>,
    /// 每顶点 UV，f32、`[u, v]`。
    pub uvs: Option<Vec<[[f32; 2]; 3]>>,
    /// 每顶点切线 `[x, y, z, w]`，`w` 为副切线手性符号。
    pub tangents: Option<Vec<[[f32; 4]; 3]>>,
}

impl TriangleAttributes {
    /// 三角形数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.positions.len()
    }

    /// 是否没有三角形。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// 三个数组是否自洽（长度一致）；不自洽即产出方 bug，消费方应显式报错。
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        self.uvs
            .as_ref()
            .is_none_or(|u| u.len() == self.positions.len())
            && self
                .tangents
                .as_ref()
                .is_none_or(|t| t.len() == self.positions.len())
    }
}

impl Mesh {
    /// 空网格。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 没有任何顶点也没有任何面。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty() && self.face_vertex_counts.is_empty()
    }

    /// 顶点数。
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.points.len()
    }

    /// 面数。
    #[must_use]
    pub fn face_count(&self) -> usize {
        self.face_vertex_counts.len()
    }

    /// 第 `face` 个面在 [`Mesh::face_vertex_indices`] 里的区间。
    pub fn face_range(&self, face: u32) -> Result<Range<usize>, ContractError> {
        let index = face as usize;
        if index >= self.face_vertex_counts.len() {
            return Err(ContractError::Backend(format!(
                "mesh::face_range: face {index} out of bounds for {} faces",
                self.face_vertex_counts.len()
            )));
        }
        let start: usize = self.face_vertex_counts[..index]
            .iter()
            .map(|count| *count as usize)
            .sum();
        let len = self.face_vertex_counts[index] as usize;
        Ok(start..start + len)
    }

    /// 第 `face` 个面的顶点下标切片。
    pub fn face(&self, face: u32) -> Result<&[u32], ContractError> {
        let range = self.face_range(face)?;
        self.face_vertex_indices.get(range.clone()).ok_or_else(|| {
            ContractError::Backend(format!(
                "mesh::face: face {face} needs indices up to {}, got {}",
                range.end,
                self.face_vertex_indices.len()
            ))
        })
    }

    /// 第 `vertex` 个点的坐标。
    pub fn point(&self, vertex: u32) -> Result<[f64; 3], ContractError> {
        self.points.get(vertex as usize).copied().ok_or_else(|| {
            ContractError::Backend(format!(
                "mesh::point: vertex {vertex} out of bounds for {} points",
                self.points.len()
            ))
        })
    }

    /// 改一个点的坐标，并把 [`Mesh::revision`] 加一。
    pub fn set_point(&mut self, vertex: u32, value: [f64; 3]) -> Result<(), ContractError> {
        let len = self.points.len();
        let slot = self.points.get_mut(vertex as usize).ok_or_else(|| {
            ContractError::Backend(format!(
                "mesh::set_point: vertex {vertex} out of bounds for {len} points"
            ))
        })?;
        *slot = value;
        self.touch();
        Ok(())
    }

    /// 标记一次修改（`revision` 加一），返回新的修订号。
    pub fn touch(&mut self) -> u64 {
        self.revision = self.revision.wrapping_add(1);
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一个单位正方形（一个四边面，逆时针）。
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
    fn counts_and_ranges_follow_usd_layout() {
        let mesh = quad();
        assert_eq!(mesh.vertex_count(), 4);
        assert_eq!(mesh.face_count(), 1);
        assert_eq!(mesh.face_range(0).unwrap(), 0..4);
        assert_eq!(mesh.face(0).unwrap(), &[0, 1, 2, 3]);
        assert!(!mesh.is_empty());
    }

    #[test]
    fn out_of_range_access_is_an_error_not_a_panic() {
        let mesh = quad();
        assert!(mesh.face(1).is_err());
        assert!(mesh.point(9).is_err());
    }

    #[test]
    fn set_point_bumps_revision() {
        let mut mesh = quad();
        let before = mesh.revision;
        mesh.set_point(0, [0.0, 1.0, 0.0]).unwrap();
        assert_eq!(mesh.revision, before + 1);
        assert_eq!(mesh.point(0).unwrap(), [0.0, 1.0, 0.0]);
        assert!(mesh.set_point(99, [0.0; 3]).is_err());
    }

    #[test]
    fn defaults_match_the_family() {
        assert_eq!(Orientation::default(), Orientation::RightHanded);
        assert_eq!(SubdivisionScheme::default(), SubdivisionScheme::None);
        assert_eq!(Interpolation::default(), Interpolation::FaceVarying);
        assert!(Mesh::new().is_empty());
        assert_eq!(Orientation::LeftHanded.usd_token(), "leftHanded");
        assert_eq!(
            SubdivisionScheme::from_usd_token("catmullClark"),
            Some(SubdivisionScheme::CatmullClark)
        );
        assert_eq!(SubdivisionScheme::from_usd_token("noSuch"), None);
        assert_eq!(
            Interpolation::from_usd_token("vertex"),
            Some(Interpolation::Vertex)
        );
    }

    #[test]
    fn primvar_lengths_and_tags() {
        let uvs: UvSet = Primvar {
            name: "primvars:st".to_string(),
            values: vec![[0.0, 0.0], [1.0, 0.0]],
            interpolation: Interpolation::FaceVarying,
        };
        assert_eq!(uvs.len(), 2);
        assert!(!uvs.is_empty());

        let colors = PrimvarData {
            name: "primvars:displayColor".to_string(),
            interpolation: Interpolation::Uniform,
            values: PrimvarValues::Color(vec![Color4::default(); 3]),
        };
        assert_eq!(colors.len(), 3);
        assert_eq!(colors.values.len(), 3);
        assert!(!colors.is_empty());
    }
}

#[cfg(test)]
mod mesh_tangents_tests {
    use super::*;

    #[test]
    fn tangents_default_to_none_so_consumers_do_not_fake_textures() {
        let mesh = Mesh::new();
        assert!(mesh.tangents.is_none());
    }

    #[test]
    fn triangle_attributes_report_consistency() {
        let ok = TriangleAttributes {
            positions: vec![[[0.0; 3]; 3], [[1.0; 3]; 3]],
            uvs: Some(vec![[[0.0, 0.0]; 3]; 2]),
            tangents: Some(vec![[[1.0, 0.0, 0.0, 1.0]; 3]; 2]),
        };
        assert_eq!(ok.len(), 2);
        assert!(!ok.is_empty());
        assert!(ok.is_consistent());

        // UV 少一个三角形就是产出方 bug，必须能被看出来。
        let broken = TriangleAttributes {
            uvs: Some(vec![[[0.0, 0.0]; 3]; 1]),
            ..ok.clone()
        };
        assert!(!broken.is_consistent());

        // 没有 UV / 切线不算不自洽。
        let plain = TriangleAttributes {
            positions: ok.positions.clone(),
            uvs: None,
            tangents: None,
        };
        assert!(plain.is_consistent());
        assert!(TriangleAttributes::default().is_empty());
    }
}
