// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §7 几何：拓扑（CSR）、primvar（四档插值域）、包围盒、子集、网格资产。
//! 参数和返回：`Topology` / `Primvar` / `PrimvarValues` / `Bounds3` / `Subset` / `MeshAsset`
//! 及 `validate`（J3 / J4 / J5 / J9）。
//! 一般用法：SoA 布局，禁止 AoS 打包存储；n-gon 原样保留。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§7（7.1–7.6）、§17 J3–J5 / J9。

use crate::diag::Diagnostics;
use crate::types::{
    ColorLinear, Normal3, Point3, Role, ScenePath, TexCoord2, Token, Vector3,
};
use geom23_core::math::Vec3;

/// 拓扑：面 → 点 的 CSR 关系。三角网格只是 counts 全为 3 的特例（§7）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Topology {
    /// 每面顶点数。必须 ≥3；n-gon 原样保留。
    pub face_vertex_counts: Vec<u32>,
    /// 展开的顶点索引，长度 = Σ counts。
    pub face_vertex_indices: Vec<u32>,
    /// 每个面的起始偏移（前缀和缓存），长度 = counts.len()。
    pub offsets: Vec<u32>,
}

impl Topology {
    /// 由面顶点数与展开索引构造，并校验 `counts` 全部 ≥3、`Σ counts == indices.len()`。
    pub fn new(
        face_vertex_counts: Vec<u32>,
        face_vertex_indices: Vec<u32>,
    ) -> Result<Self, &'static str> {
        let total: u32 = face_vertex_counts.iter().copied().sum();
        if total != face_vertex_indices.len() as u32 {
            return Err("sum(face_vertex_counts) must equal face_vertex_indices.len()");
        }
        if face_vertex_counts.iter().any(|&c| c < 3) {
            return Err("every face needs at least 3 vertices");
        }
        let mut offsets = Vec::with_capacity(face_vertex_counts.len());
        let mut acc = 0u32;
        for &c in &face_vertex_counts {
            offsets.push(acc);
            acc += c;
        }
        Ok(Self {
            face_vertex_counts,
            face_vertex_indices,
            offsets,
        })
    }

    /// 重算 offset 前缀和。
    pub fn recompute_offsets(&mut self) {
        self.offsets.clear();
        self.offsets.reserve(self.face_vertex_counts.len());
        let mut acc = 0u32;
        for &c in &self.face_vertex_counts {
            self.offsets.push(acc);
            acc += c;
        }
    }

    pub fn face_count(&self) -> usize {
        self.face_vertex_counts.len()
    }

    /// 面角总数 = Σ counts。
    pub fn corner_count(&self) -> usize {
        self.face_vertex_counts.iter().sum::<u32>() as usize
    }

    /// 第 i 个面的起点（offset）；越界返回 `None`。
    pub fn face_start(&self, i: usize) -> Option<usize> {
        self.offsets.get(i).map(|&v| v as usize)
    }

    pub fn is_triangle_mesh(&self) -> bool {
        !self.face_vertex_counts.is_empty() && self.face_vertex_counts.iter().all(|&c| c == 3)
    }

    /// 校验拓扑：J3 `indices[k] < point_count`；越界面丢弃并记 `usd.err.index.oob`。
    /// 返回 `true` 表示全部合法。
    pub fn validate(&self, point_count: usize, path: &str, diags: &mut Diagnostics) -> bool {
        let mut ok = true;
        let mut i = 0usize;
        for (fi, &c) in self.face_vertex_counts.iter().enumerate() {
            if c < 3 {
                ok = false;
                diags.fatal(
                    "usd.err.topology.count",
                    path,
                    format!("face {fi} has {c} vertices (< 3)"),
                );
            }
            let Some(start) = self.face_start(fi) else {
                ok = false;
                diags.fatal(
                    "usd.err.topology.offsets",
                    path,
                    format!("face {fi} has no offset entry"),
                );
                continue;
            };
            if start + c as usize > self.face_vertex_indices.len() {
                ok = false;
                diags.fatal(
                    "usd.err.topology.count",
                    path,
                    format!("face {fi} runs past face_vertex_indices"),
                );
                continue;
            }
            for k in 0..c as usize {
                let vi = self.face_vertex_indices[start + k];
                if vi as usize >= point_count {
                    ok = false;
                    diags.recoverable(
                        "usd.err.index.oob",
                        path,
                        format!("face {fi} corner {k} index {vi} >= point count {point_count}"),
                    );
                }
            }
            i += c as usize;
        }
        let _ = i;
        ok
    }
}

/// 一条几何属性的值（SoA，按 role 分型）。
#[derive(Clone, Debug, PartialEq)]
pub enum PrimvarValues {
    Point(Vec<Point3>),
    Normal(Vec<Normal3>),
    Vector(Vec<Vector3>),
    TexCoord(Vec<TexCoord2>),
    Color(Vec<ColorLinear>),
    Scalar(Vec<f32>),
}

impl PrimvarValues {
    pub fn len(&self) -> usize {
        match self {
            Self::Point(v) => v.len(),
            Self::Normal(v) => v.len(),
            Self::Vector(v) => v.len(),
            Self::TexCoord(v) => v.len(),
            Self::Color(v) => v.len(),
            Self::Scalar(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 与 role 声明的类型是否匹配（§2 Role 决定可用 USD 类型）。
    pub fn matches_role(&self, role: Role) -> bool {
        matches!(
            (self, role),
            (Self::Point(_), Role::Point)
                | (Self::Normal(_), Role::Normal)
                | (Self::Vector(_), Role::Vector)
                | (Self::TexCoord(_), Role::TexCoord)
                | (Self::Color(_), Role::Color)
                | (Self::Scalar(_), Role::Scalar)
        )
    }
}

/// 一条几何属性。值可以常量、逐面、逐点或逐面角（§7）。
#[derive(Clone, Debug, PartialEq)]
pub struct Primvar {
    /// 属性名：`points` / `normals` / `st` / `st1` / `color` …
    pub name: Token,
    /// 语义角色，决定变换规则。
    pub role: Role,
    /// 粒度。`FaceVarying` 时 values 长度 = Σ counts。
    pub interpolation: super::types::Interpolation,
    /// 值（SoA，按 role 分型）。已是内部单位（米）与线性色彩。
    pub values: PrimvarValues,
    /// 独立索引。`Some` 表示值与点解耦（逐面角 UV 的正解）。
    pub indices: Option<Vec<u32>>,
}

impl Primvar {
    /// 期望值个数（按插值域与拓扑；J4）。
    pub fn expected_len(
        &self,
        face_count: usize,
        point_count: usize,
        corner_count: usize,
    ) -> usize {
        match self.interpolation {
            super::types::Interpolation::Constant => 1,
            super::types::Interpolation::Uniform => face_count,
            super::types::Interpolation::Vertex => point_count,
            super::types::Interpolation::FaceVarying => corner_count,
        }
    }

    /// 校验 J4（值个数与插值域匹配）与 J5（独立索引不越界）。
    pub fn validate(
        &self,
        face_count: usize,
        point_count: usize,
        corner_count: usize,
        path: &str,
        diags: &mut Diagnostics,
    ) -> bool {
        let mut ok = true;
        let want = self.expected_len(face_count, point_count, corner_count);
        let got = self.values.len();
        if got != want {
            ok = false;
            diags.fatal(
                "usd.err.primvar.domain",
                path,
                format!(
                    "primvar {} has {got} values, interpolation expects {want}",
                    self.name
                ),
            );
        }
        if !self.values.matches_role(self.role) {
            ok = false;
            diags.recoverable(
                "usd.err.primvar.role",
                path,
                format!("primvar {} value variant does not match role", self.name),
            );
        }
        if let Some(idx) = &self.indices {
            if let Some(&bad) = idx.iter().find(|&&i| i as usize >= got) {
                ok = false;
                diags.recoverable(
                    "usd.err.index.oob",
                    path,
                    format!("primvar {} index {bad} >= value count {got}", self.name),
                );
            }
        }
        ok
    }
}

/// 包围盒，局部空间，米。构造时算一次，导出必写 USD `extent`（§7）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds3 {
    pub min: Point3,
    pub max: Point3,
}

impl Bounds3 {
    pub const EMPTY: Self = Self {
        min: Point3(Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY)),
        max: Point3(Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY)),
    };

    pub fn from_points(points: &[Point3]) -> Self {
        let mut b = Self::EMPTY;
        for &p in points {
            b.expand(p);
        }
        b
    }

    pub fn expand(&mut self, p: Point3) {
        self.min.0.x = self.min.0.x.min(p.0.x);
        self.min.0.y = self.min.0.y.min(p.0.y);
        self.min.0.z = self.min.0.z.min(p.0.z);
        self.max.0.x = self.max.0.x.max(p.0.x);
        self.max.0.y = self.max.0.y.max(p.0.y);
        self.max.0.z = self.max.0.z.max(p.0.z);
    }

    pub fn is_valid(&self) -> bool {
        self.min.0.x <= self.max.0.x
            && self.min.0.y <= self.max.0.y
            && self.min.0.z <= self.max.0.z
    }

    /// J9：包围盒覆盖所有点。
    pub fn contains(&self, p: Point3) -> bool {
        let (lo, hi) = (self.min.0, self.max.0);
        p.0.x >= lo.x
            && p.0.x <= hi.x
            && p.0.y >= lo.y
            && p.0.y <= hi.y
            && p.0.z >= lo.z
            && p.0.z <= hi.z
    }

    pub fn center(&self) -> Point3 {
        Point3(Vec3::new(
            0.5 * (self.min.0.x + self.max.0.x),
            0.5 * (self.min.0.y + self.max.0.y),
            0.5 * (self.min.0.z + self.max.0.z),
        ))
    }
}

/// `indices` 的含义：面索引还是点索引。禁止混用（§7）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementType {
    Face,
    Point,
}

/// 子集：面或点的命名分组。材质绑定挂在面上（§7）。
#[derive(Clone, Debug, PartialEq)]
pub struct Subset {
    /// 子集名，导出为 prim 名。
    pub name: Token,
    /// 家族名。材质绑定固定 `materialBind`。USD: `familyName`。
    pub family: Token,
    /// `indices` 的含义。禁止混用。
    pub element_type: ElementType,
    /// 索引数组。
    pub indices: Vec<u32>,
    /// 该子集上的材质绑定（对应 USD `GeomSubset` 上的 `material:binding` 关系，§9.3 / B5）。
    /// 规范 §7 的结构未列此字段，这里作为绑定关系的载体补上，默认 `None`。
    pub material: Option<super::types::MaterialId>,
}

impl Subset {
    /// 材质绑定子集（`familyName = materialBind`）。
    pub fn material_bind(name: &str, element_type: ElementType, indices: Vec<u32>) -> Self {
        Self {
            name: Token::intern(name),
            family: Token::intern("materialBind"),
            element_type,
            indices,
            material: None,
        }
    }

    /// 在子集上挂材质（B5：子集绑定强于整体绑定）。
    pub fn with_material(mut self, material: super::types::MaterialId) -> Self {
        self.material = Some(material);
        self
    }

    pub fn validate(
        &self,
        face_count: usize,
        point_count: usize,
        path: &str,
        diags: &mut Diagnostics,
    ) -> bool {
        let bound = match self.element_type {
            ElementType::Face => face_count,
            ElementType::Point => point_count,
        };
        if let Some(&bad) = self.indices.iter().find(|&&i| i as usize >= bound) {
            diags.recoverable(
                "usd.err.index.oob",
                path,
                format!("subset {} index {bad} >= {bound}", self.name),
            );
            return false;
        }
        true
    }
}

/// 绕序手性。`LeftHanded` 在导入时必须翻转绕序 `(a,b,c)→(a,c,b)`（§7）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Orientation {
    #[default]
    RightHanded,
    LeftHanded,
}

/// 细分方案。只有 `None` 是完整支持（§7）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Subdivision {
    #[default]
    None,
    CatmullClark,
    Loop,
    Bilinear,
}

/// 网格资产。SoA 布局：拓扑一处，属性各一条，各自插值域（§7）。
#[derive(Clone, Debug)]
pub struct MeshAsset {
    /// 资产路径，作为稳定身份。
    pub path: ScenePath,
    /// 拓扑。
    pub topology: Topology,
    /// 属性表。`points` 必存在。
    pub primvars: Vec<Primvar>,
    /// 子集。空 = 整块绑一个材质。
    pub subsets: Vec<Subset>,
    /// 局部包围盒。必须覆盖所有 points（J9）。
    pub bounds: Bounds3,
    /// 绕序手性。导出必须显式写。
    pub orientation: Orientation,
    /// 双面。只表达材质语义，禁止用它掩盖绕序错误。
    pub double_sided: bool,
    /// 细分方案。
    pub subdivision: Subdivision,
}

impl MeshAsset {
    /// 构造并自动计算 bounds（J9）。
    pub fn new(path: ScenePath, topology: Topology, primvars: Vec<Primvar>) -> Self {
        let bounds = primvars
            .iter()
            .find(|p| p.name == Token::intern("points"))
            .and_then(|p| match &p.values {
                PrimvarValues::Point(v) => Some(Bounds3::from_points(v)),
                _ => None,
            })
            .unwrap_or(Bounds3::EMPTY);
        Self {
            path,
            topology,
            primvars,
            subsets: Vec::new(),
            bounds,
            orientation: Orientation::RightHanded,
            double_sided: false,
            subdivision: Subdivision::None,
        }
    }

    pub fn primvar(&self, name: &str) -> Option<&Primvar> {
        let tok = Token::intern(name);
        self.primvars.iter().find(|p| p.name == tok)
    }

    pub fn points(&self) -> Option<&[Point3]> {
        match &self.primvars.iter().find(|p| p.name == Token::intern("points"))?.values {
            PrimvarValues::Point(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    pub fn point_count(&self) -> usize {
        self.points().map_or(0, |p| p.len())
    }

    /// 校验 J3 / J4 / J5 / J9 与 `points` 必须存在；返回是否全部合法。
    pub fn validate(&self, diags: &mut Diagnostics) -> bool {
        let path = self.path.as_str();
        let mut ok = true;
        let points = match self.points() {
            Some(p) if !p.is_empty() => p,
            _ => {
                diags.fatal("usd.err.geom.points", path, "mesh has no `points` primvar");
                return false;
            }
        };
        let point_count = points.len();
        let face_count = self.topology.face_count();
        let corner_count = self.topology.corner_count();
        ok &= self.topology.validate(point_count, path, diags);
        for pv in &self.primvars {
            ok &= pv.validate(face_count, point_count, corner_count, path, diags);
        }
        // J9: bounds 覆盖所有 points
        let computed = Bounds3::from_points(points);
        if !self.bounds.is_valid()
            || !computed.min.0.is_finite()
            || !computed.max.0.is_finite()
            || self.bounds.min.0.x > computed.min.0.x + 1e-6
            || self.bounds.min.0.y > computed.min.0.y + 1e-6
            || self.bounds.min.0.z > computed.min.0.z + 1e-6
            || self.bounds.max.0.x < computed.max.0.x - 1e-6
            || self.bounds.max.0.y < computed.max.0.y - 1e-6
            || self.bounds.max.0.z < computed.max.0.z - 1e-6
        {
            ok = false;
            diags.recoverable(
                "usd.err.geom.bounds",
                path,
                "bounds do not cover all points (J9)",
            );
        }
        for s in &self.subsets {
            s.validate(face_count, point_count, path, diags);
        }
        ok
    }
}

impl Orientation {
    /// USD `orientation` token。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::RightHanded => "rightHanded",
            Self::LeftHanded => "leftHanded",
        }
    }
}

impl Subdivision {
    /// USD `subdivisionScheme` token。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::CatmullClark => "catmullClark",
            Self::Loop => "loop",
            Self::Bilinear => "bilinear",
        }
    }
}

impl ElementType {
    /// USD `elementType` token（`GeomSubset`）。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::Face => "face",
            Self::Point => "point",
        }
    }
}
