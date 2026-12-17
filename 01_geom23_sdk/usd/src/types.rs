// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §1 基础类型与 §2 值容器。
//! 参数和返回：角色类型（`Point3` / `Normal3` / `Vector3` / `TexCoord2` / `ColorLinear` /
//! `ColorLinearA`）、路径与记号（`AssetPath` / `Token` / `ScenePath`）、动画容器
//! （`Animated<T>` / `Interp` / `Interpolation`）与各类枚举。
//! 一般用法：跨模块传参、进场景、进文件一律用角色类型，禁止裸 `Vec3`（§1 条 1.1）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§1（1.1–1.7）、§2（2.1–2.4）。

use geom23_core::math::{Mat3, Mat4, Vec2, Vec3};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

/// 位置点。受变换矩阵 M 作用；单位米。
/// A surface point. Transformed by M; stored in meters.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point3(pub Vec3);

impl Point3 {
    pub const ORIGIN: Self = Self(Vec3::new(0.0, 0.0, 0.0));

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self(Vec3::new(x, y, z))
    }

    pub const fn from_vec3(v: Vec3) -> Self {
        Self(v)
    }

    /// 受 M 作用：`p' = M · p`（列向量约定）。
    pub fn transform(self, m: &Mat4) -> Self {
        Self(m.transform_point3(self.0))
    }
}

/// 法线。受 `(M⁻¹)ᵀ` 作用并归一；若 M 只有旋转 + 均匀正缩放可退化为纯旋转。
/// A normal. Transformed by (M⁻¹)ᵀ then normalized.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Normal3(pub Vec3);

impl Normal3 {
    pub const Z: Self = Self(Vec3::new(0.0, 0.0, 1.0));

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self(Vec3::new(x, y, z))
    }

    /// 法线变换：`n' = normalize((M⁻¹)ᵀ · n)`（§5.3.4）。矩阵奇异时退化用线性部分。
    pub fn transform(self, m: &Mat4) -> Self {
        let nm = Mat3::normal_matrix(m);
        Self(nm.mul_vec3(self.0).normalized_or_zero())
    }
}

/// 方向/切向。只受 M 的线性部分，不平移。
/// A direction/tangent. Affected by M's linear part only, never translated.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vector3(pub Vec3);

impl Vector3 {
    pub const ZERO: Self = Self(Vec3::new(0.0, 0.0, 0.0));
    pub const ONE: Self = Self(Vec3::new(1.0, 1.0, 1.0));

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self(Vec3::new(x, y, z))
    }

    pub const fn from_vec3(v: Vec3) -> Self {
        Self(v)
    }

    /// 只乘线性部分，忽略平移。
    pub fn transform(self, m: &Mat4) -> Self {
        Self(m.transform_dir3(self.0))
    }

    /// 归一化；零向量返回零向量。
    pub fn normalized(self) -> Self {
        Self(self.0.normalized_or_zero())
    }
}

/// 纹理坐标。左下原点，U 右，V 上；不参与任何变换，**永不翻 V**（§16.4）。
/// Texture coordinate. Origin at lower-left, U right, V up; never transformed.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TexCoord2(pub [f32; 2]);

impl TexCoord2 {
    pub const ZERO: Self = Self([0.0, 0.0]);

    pub const fn new(u: f32, v: f32) -> Self {
        Self([u, v])
    }
}

/// 线性颜色，可 >1（HDR 必须能表达）；不参与变换。
/// Linear color, may exceed 1.0 (HDR); never transformed.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ColorLinear(pub [f32; 3]);

impl ColorLinear {
    pub const BLACK: Self = Self([0.0, 0.0, 0.0]);
    pub const WHITE: Self = Self([1.0, 1.0, 1.0]);

    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self([r, g, b])
    }
}

/// 线性颜色 + alpha，分量均为线性。
/// Linear color with linear alpha.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ColorLinearA(pub [f32; 4]);

impl ColorLinearA {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self([r, g, b, a])
    }
}

/// 资源相对路径（如 `./textures/wood_a1b2c3d4.png`）。禁止绝对路径、盘符、`file://`。
/// Relative asset path. Absolute paths, drive letters and file:// are forbidden.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AssetPath(String);

impl AssetPath {
    /// 严格构造：必须是相对路径，且不含 `..`、盘符、`file:` / `http:` 等 scheme（§25.5.7）。
    /// 不合法返回 `None`；UI 层要把「原样保留 + 诊断」与「拒绝加载」分开处理。
    pub fn new(s: &str) -> Option<Self> {
        if s.is_empty() {
            return None;
        }
        if s.starts_with('/') || s.starts_with('\\') {
            return None;
        }
        // 盘符（C:）与任何 scheme（file: / http: / s3:）都按「含冒号」拒绝。
        if s.contains(':') {
            return None;
        }
        if s.split(['/', '\\']).any(|seg| seg == ".." || seg == "~") {
            return None;
        }
        Some(Self(s.to_string()))
    }

    /// 内部使用：原样保留已读入的路径字符串（可能不合法，只用于保留清单 / 诊断）。
    pub fn verbatim(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_valid_relative(&self) -> bool {
        Self::new(&self.0).is_some()
    }
}

impl fmt::Display for AssetPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

// ============================================================================
// Token：数字 id 用于比较，原名用于原样写回未知值（§1）。
// ============================================================================

struct Interner {
    map: HashMap<Arc<str>, Token>,
    names: Vec<Arc<str>>,
}

static INTERNER: OnceLock<Mutex<Interner>> = OnceLock::new();

fn interner() -> &'static Mutex<Interner> {
    INTERNER.get_or_init(|| {
        Mutex::new(Interner {
            map: HashMap::new(),
            names: Vec::new(),
        })
    })
}

/// 内部驻留字符串。数字 id 用于比较，原名用于原样写回未知值。
/// Interned token: numeric id for comparison, original name for lossless write-back.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Token(u32);

impl Token {
    /// 驻留一个名字；同名返回同一个 `Token`。空名允许（表示未命名）。
    pub fn intern(name: &str) -> Self {
        let mut guard = interner().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = guard.map.get(name) {
            return *t;
        }
        let id = guard.names.len() as u32;
        let tok = Self(id);
        let arc: Arc<str> = Arc::from(name);
        guard.names.push(arc.clone());
        guard.map.insert(arc, tok);
        tok
    }

    /// 原串名字（用于写回与诊断）。
    pub fn name(self) -> Arc<str> {
        let guard = interner().lock().unwrap_or_else(|e| e.into_inner());
        guard
            .names
            .get(self.0 as usize)
            .cloned()
            .unwrap_or_else(|| Arc::from(""))
    }

    /// 原串名字的 `String` 形式。
    pub fn as_string(self) -> String {
        self.name().to_string()
    }

    pub fn id(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

// ============================================================================
// ScenePath：绝对路径，段名必须匹配 ^[A-Za-z_][A-Za-z0-9_]*$（§1.4 / §4.2）。
// ============================================================================

/// 路径段是否合法：C++ 标识符风格，字母或下划线开头，仅字母数字下划线。
pub fn is_valid_segment(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenePathError {
    /// 不是绝对路径（不以 `/` 开头）。
    NotAbsolute,
    /// 空段（`//`）或结尾多余的 `/`。
    EmptySegment,
    /// 段名不合法（含 `.` / `:` / 空白等）。
    InvalidSegment,
    /// `/` 之外为空串。
    Empty,
}

impl fmt::Display for ScenePathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAbsolute => f.write_str("path must start with '/'"),
            Self::EmptySegment => f.write_str("path contains an empty segment"),
            Self::InvalidSegment => f.write_str("path segment is not a valid identifier"),
            Self::Empty => f.write_str("path is empty"),
        }
    }
}

/// 节点身份。绝对路径，稳定，可跨文件引用。
/// Node identity: an absolute path, stable, referenceable across files.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScenePath {
    /// 完整串，如 `/World/Assets/Chair/Leg_01`。
    full: String,
    /// 段 id 链，用于前缀匹配与父路径推导。
    segments: Vec<Token>,
}

impl ScenePath {
    /// 解析绝对路径。根伪路径 `/` 合法（`segments` 为空）。
    pub fn parse(s: &str) -> Result<Self, ScenePathError> {
        if s.is_empty() {
            return Err(ScenePathError::Empty);
        }
        if !s.starts_with('/') {
            return Err(ScenePathError::NotAbsolute);
        }
        if s == "/" {
            return Ok(Self {
                full: "/".to_string(),
                segments: Vec::new(),
            });
        }
        if s.ends_with('/') {
            return Err(ScenePathError::EmptySegment);
        }
        let mut segments = Vec::new();
        for seg in s[1..].split('/') {
            if seg.is_empty() {
                return Err(ScenePathError::EmptySegment);
            }
            if !is_valid_segment(seg) {
                return Err(ScenePathError::InvalidSegment);
            }
            segments.push(Token::intern(seg));
        }
        Ok(Self {
            full: s.to_string(),
            segments,
        })
    }

    /// 由父路径 + 子名拼接。名不合法返回 `None`。
    pub fn child(&self, name: &str) -> Option<Self> {
        if !is_valid_segment(name) {
            return None;
        }
        let full = if self.is_root() {
            format!("/{name}")
        } else {
            format!("{}/{}", self.full, name)
        };
        let mut segments = self.segments.clone();
        segments.push(Token::intern(name));
        Some(Self { full, segments })
    }

    /// 根伪路径 `/`。
    pub fn root() -> Self {
        Self {
            full: "/".to_string(),
            segments: Vec::new(),
        }
    }

    pub fn is_root(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn as_str(&self) -> &str {
        &self.full
    }

    pub fn segments(&self) -> &[Token] {
        &self.segments
    }

    pub fn depth(&self) -> usize {
        self.segments.len()
    }

    /// 最后一段的名字；根路径返回 `None`。
    pub fn name(&self) -> Option<Token> {
        self.segments.last().copied()
    }

    /// 是否为本路径的祖先（前缀且段边界对齐：`/A/B` 不是 `/A/BC` 的前缀）。
    /// 严格祖先：`/A` 是 `/A/B` 的祖先，但不是自己的祖先。
    pub fn is_ancestor_of(&self, other: &ScenePath) -> bool {
        if self.segments.len() >= other.segments.len() {
            return false;
        }
        self.segments
            .iter()
            .zip(other.segments.iter())
            .all(|(a, b)| a == b)
    }

    /// 父路径；`/World` 的父为 `/`；根的父为 `None`。
    pub fn parent(&self) -> Option<ScenePath> {
        if self.segments.is_empty() {
            return None;
        }
        if self.segments.len() == 1 {
            return Some(Self::root());
        }
        let mut segments = self.segments.clone();
        segments.pop();
        let mut full = String::new();
        for seg in &segments {
            full.push('/');
            full.push_str(&seg.name());
        }
        Some(Self { full, segments })
    }

    /// 以本路径为前缀的子路径拼接。
    pub fn join(&self, relative: &[&str]) -> Option<ScenePath> {
        let mut p = self.clone();
        for seg in relative {
            p = p.child(seg)?;
        }
        Some(p)
    }
}

impl fmt::Display for ScenePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.full)
    }
}

// ============================================================================
// 标识符（池下标）。资产只在池里，节点持 id（§13.3 / J10）。
// ============================================================================

macro_rules! pool_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[repr(transparent)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub u32);

        impl $name {
            pub const fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

pool_id!(
    /// 节点下标。
    NodeId
);
pool_id!(
    /// 网格池下标。
    MeshId
);
pool_id!(
    /// 材质池下标。
    MaterialId
);
pool_id!(
    /// 贴图池下标。
    TextureId
);
pool_id!(
    /// 灯池下标。
    LightId
);
pool_id!(
    /// 相机池下标。
    CameraId
);
pool_id!(
    /// 实例器下标。
    InstancerId
);
pool_id!(
    /// 层下标。
    LayerId
);

// ============================================================================
// 枚举（§2 / §3 / §4 / §5 / §6）
// ============================================================================

/// 帧间插值。区间外钳到端点，不外推、不循环。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    Linear,
    Held,
}

/// 几何属性的粒度。由属性自己决定，不由对象类型决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    /// 整个网格 1 个值。
    Constant,
    /// 每个面 1 个值。
    Uniform,
    /// 每个点 1 个值。
    Vertex,
    /// 每个面角 1 个值（长度 = Σ faceVertexCounts）。
    FaceVarying,
}

/// 值的语义角色。决定变换规则与可用的 USD 类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Point,
    Normal,
    Vector,
    Color,
    TexCoord,
    Scalar,
    Int,
    Bool,
    Token,
}

/// 上轴取值。我们只产出 `Z`；读到 `Y` 时在第 1 类转换点转一次。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpAxis {
    Y,
    Z,
}

/// 显示用途。渲染只取 `Default` 与 `Render`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Purpose {
    #[default]
    Default,
    Render,
    Proxy,
    Guide,
}

impl Purpose {
    /// 是否参与渲染（V3：只取 `default` + `render`）。
    pub const fn is_renderable(self) -> bool {
        matches!(self, Self::Default | Self::Render)
    }
}

/// 可见性，三态（这里两值 + 继承由父链求与表示）。有效值沿父链取与。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Visibility {
    #[default]
    Inherited,
    Invisible,
}

/// 装配层级语义，决定「这块能不能整体替换」。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Assembly,
    Component,
    Group,
}

// ============================================================================
// 值容器：Animated<T>（§2）
// ============================================================================

/// 线性插值。所有可动画值都实现它，供 `Animated::eval` 使用。
pub trait Lerp: Clone {
    fn lerp(&self, other: &Self, t: f32) -> Self;
}

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Lerp for f32 {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        lerp_f32(*self, *other, t)
    }
}

impl Lerp for Point3 {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        Self(Vec3::new(
            lerp_f32(self.0.x, other.0.x, t),
            lerp_f32(self.0.y, other.0.y, t),
            lerp_f32(self.0.z, other.0.z, t),
        ))
    }
}

impl Lerp for Normal3 {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        Self(Vec3::new(
            lerp_f32(self.0.x, other.0.x, t),
            lerp_f32(self.0.y, other.0.y, t),
            lerp_f32(self.0.z, other.0.z, t),
        ))
    }
}

impl Lerp for Vector3 {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        Self(Vec3::new(
            lerp_f32(self.0.x, other.0.x, t),
            lerp_f32(self.0.y, other.0.y, t),
            lerp_f32(self.0.z, other.0.z, t),
        ))
    }
}

impl Lerp for ColorLinear {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        Self([
            lerp_f32(self.0[0], other.0[0], t),
            lerp_f32(self.0[1], other.0[1], t),
            lerp_f32(self.0[2], other.0[2], t),
        ])
    }
}

impl Lerp for ColorLinearA {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        Self([
            lerp_f32(self.0[0], other.0[0], t),
            lerp_f32(self.0[1], other.0[1], t),
            lerp_f32(self.0[2], other.0[2], t),
            lerp_f32(self.0[3], other.0[3], t),
        ])
    }
}

impl Lerp for Vec3 {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        Vec3::new(
            lerp_f32(self.x, other.x, t),
            lerp_f32(self.y, other.y, t),
            lerp_f32(self.z, other.z, t),
        )
    }
}

impl Lerp for Visibility {
    /// visibility 按阶跃语义插值（t < 0.5 取前者，否则取后者），不产生中间态。
    fn lerp(&self, other: &Self, t: f32) -> Self {
        if t < 0.5 {
            *self
        } else {
            *other
        }
    }
}

impl Lerp for Vec2 {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        Vec2::new(lerp_f32(self.x, other.x, t), lerp_f32(self.y, other.y, t))
    }
}

impl Lerp for [f32; 4] {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        [
            lerp_f32(self[0], other[0], t),
            lerp_f32(self[1], other[1], t),
            lerp_f32(self[2], other[2], t),
            lerp_f32(self[3], other[3], t),
        ]
    }
}


/// 值是否随时间变化。所有可动画属性都用它，禁止另加 `*_anim` 字段（§2.1）。
#[derive(Clone, Debug, PartialEq)]
pub enum Animated<T> {
    /// 常量。求值与时间无关。
    Const(T),
    /// 时间采样。`times` 为时间码，严格递增。
    Samples {
        times: Vec<f64>,
        values: Vec<T>,
        interp: Interp,
    },
}

impl<T: Clone + Lerp> Animated<T> {
    /// 求值：区间内按 `interp` 插值，区间外钳端点（§2.2）。
    /// `Samples` 必须非空（构造 / 校验时保证，J6）。
    pub fn eval(&self, time: f64) -> T {
        match self {
            Self::Const(v) => v.clone(),
            Self::Samples {
                times,
                values,
                interp,
            } => {
                if times.is_empty() || values.is_empty() {
                    panic!("Animated::Samples must not be empty (J6)");
                }
                let n = times.len().min(values.len());
                if !time.is_finite() || time <= times[0] || n == 1 {
                    return values[0].clone();
                }
                if time >= times[n - 1] {
                    return values[n - 1].clone();
                }
                // times 严格递增：partition_point 找第一个 > time 的位置。
                let hi = times[..n].partition_point(|&t| t <= time);
                let i = hi.saturating_sub(1);
                match interp {
                    Interp::Held => values[i].clone(),
                    Interp::Linear => {
                        let span = times[hi] - times[i];
                        let t = if span > 0.0 {
                            ((time - times[i]) / span) as f32
                        } else {
                            0.0
                        };
                        values[i].lerp(&values[hi], t)
                    }
                }
            }
        }
    }
}

impl<T> Animated<T> {
    pub fn is_const(&self) -> bool {
        matches!(self, Self::Const(_))
    }

    pub fn sample_count(&self) -> usize {
        match self {
            Self::Const(_) => 0,
            Self::Samples { times, .. } => times.len(),
        }
    }

    /// 校验 J6：`times` 严格递增、有限；`times.len() == values.len()`；采样数不超上限。
    pub fn validate(&self, max_samples: usize) -> Result<(), &'static str> {
        if let Self::Samples {
            times, values, ..
        } = self
        {
            if times.len() != values.len() {
                return Err("times/values length mismatch");
            }
            if times.len() > max_samples {
                return Err("too many time samples");
            }
            let mut prev = f64::NEG_INFINITY;
            for &t in times {
                if !t.is_finite() {
                    return Err("non-finite time code");
                }
                if t <= prev {
                    return Err("time codes must be strictly increasing");
                }
                prev = t;
            }
        }
        Ok(())
    }
}

/// USD `xformOp` 种类。每个 op 是一个独立属性（`xformOp:<name>`），各有自己的时间采样——
/// 这是 USD Xformable 的原生语义（§23.1 逐属性采样），不再用固定三字段压缩成一个结构。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum XformOpKind {
    Translate,
    RotateXYZ,
    RotateX,
    RotateY,
    RotateZ,
    Orient,
    Scale,
}

impl XformOpKind {
    /// USD 属性名（含 `xformOp:` 前缀），即 `xformOpOrder` 数组里的条目。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::Translate => "xformOp:translate",
            Self::RotateXYZ => "xformOp:rotateXYZ",
            Self::RotateX => "xformOp:rotateX",
            Self::RotateY => "xformOp:rotateY",
            Self::RotateZ => "xformOp:rotateZ",
            Self::Orient => "xformOp:orient",
            Self::Scale => "xformOp:scale",
        }
    }

    /// 由 USD 属性名解析（不含 `!resetXformStack!`）。
    pub fn from_usd_token(s: &str) -> Option<Self> {
        match s {
            "xformOp:translate" => Some(Self::Translate),
            "xformOp:rotateXYZ" => Some(Self::RotateXYZ),
            "xformOp:rotateX" => Some(Self::RotateX),
            "xformOp:rotateY" => Some(Self::RotateY),
            "xformOp:rotateZ" => Some(Self::RotateZ),
            "xformOp:orient" => Some(Self::Orient),
            "xformOp:scale" => Some(Self::Scale),
            _ => None,
        }
    }
}

/// USD `!resetXformStack!` 占位符：出现在 `xformOpOrder` 里表示切断父变换继承（§5.1 T4）。
pub const RESET_XFORM_STACK: &str = "!resetXformStack!";

/// 一个 `xformOp`：种类 + 各自的时间采样/常量值（USD 逐属性采样，§23.1）。
#[derive(Clone, Debug, PartialEq)]
pub enum XformOp {
    /// `xformOp:translate`（米）。
    Translate(Animated<Vec3>),
    /// `xformOp:rotateXYZ`（度）：`R = Rz·Ry·Rx`。
    RotateXYZ(Animated<Vec3>),
    /// `xformOp:rotateX`（度）。
    RotateX(Animated<f32>),
    /// `xformOp:rotateY`（度）。
    RotateY(Animated<f32>),
    /// `xformOp:rotateZ`（度）。
    RotateZ(Animated<f32>),
    /// `xformOp:orient`（四元数 `(w, x, y, z)`，USD 同序）。
    Orient(Animated<[f32; 4]>),
    /// `xformOp:scale`。
    Scale(Animated<Vec3>),
}

impl XformOp {
    pub fn kind(&self) -> XformOpKind {
        match self {
            Self::Translate(_) => XformOpKind::Translate,
            Self::RotateXYZ(_) => XformOpKind::RotateXYZ,
            Self::RotateX(_) => XformOpKind::RotateX,
            Self::RotateY(_) => XformOpKind::RotateY,
            Self::RotateZ(_) => XformOpKind::RotateZ,
            Self::Orient(_) => XformOpKind::Orient,
            Self::Scale(_) => XformOpKind::Scale,
        }
    }

    /// 该 op 在时刻 `time` 的矩阵（列向量约定，直接对应 USD 单 op 的变换）。
    pub fn matrix_at(&self, time: f64) -> Mat4 {
        match self {
            Self::Translate(v) => Mat4::translation(v.eval(time)),
            Self::RotateXYZ(v) => {
                let [rx, ry, rz] = v.eval(time).to_array();
                // USD rotateXYZ(θx,θy,θz) ≡ Rz(θz)·Ry(θy)·Rx(θx)（§5.2）。
                Mat4::rotation_z(rz.to_radians())
                    * Mat4::rotation_y(ry.to_radians())
                    * Mat4::rotation_x(rx.to_radians())
            }
            Self::RotateX(v) => Mat4::rotation_x(v.eval(time).to_radians()),
            Self::RotateY(v) => Mat4::rotation_y(v.eval(time).to_radians()),
            Self::RotateZ(v) => Mat4::rotation_z(v.eval(time).to_radians()),
            Self::Orient(q) => {
                let [w, x, y, z] = q.eval(time);
                // USD quat 是 (w, x, y, z)；core 的 `Quat::new` 是 (x, y, z, w)。
                let q = geom23_core::math::Quat::new(x, y, z, w);
                Mat4::from_quat(q.normalized())
            }
            Self::Scale(v) => Mat4::scale_non_uniform(v.eval(time)),
        }
    }

    /// 常量构造器（静态值）。
    pub fn translate(v: Vec3) -> Self {
        Self::Translate(Animated::Const(v))
    }
    pub fn rotate_xyz(deg: Vec3) -> Self {
        Self::RotateXYZ(Animated::Const(deg))
    }
    pub fn scale(v: Vec3) -> Self {
        Self::Scale(Animated::Const(v))
    }
}

/// 局部变换（相对父）。`ops` 的顺序**就是** USD `xformOpOrder`（从左到右相乘，§5.1 T2/T5），
/// 允许重复 op、允许任意顺序；`reset_xform_stack` 对应 `!resetXformStack!` 出现在 order 中（T4）。
#[derive(Clone, Debug, PartialEq)]
pub struct Xform {
    /// 按 `xformOpOrder` 从左到右排列的 op 列表。
    pub ops: Vec<XformOp>,
    /// `!resetXformStack!`：父矩阵按单位阵算，父关系仍保留（§5.3.2）。
    pub reset_xform_stack: bool,
}

impl Default for Xform {
    fn default() -> Self {
        Self::identity()
    }
}

impl Xform {
    /// 空 op 列表 = 单位变换。
    pub fn identity() -> Self {
        Self {
            ops: Vec::new(),
            reset_xform_stack: false,
        }
    }

    /// USD 缺省顺序 `["xformOp:translate","xformOp:rotateXYZ","xformOp:scale"]`
    /// ⇒ `M = T·R·S`（§5.1 T3）。这是构造便捷方法，不是唯一表示——顺序仍是数据。
    pub fn trs(translate: Vec3, rotate_deg: Vec3, scale: Vec3) -> Self {
        Self {
            ops: vec![
                XformOp::translate(translate),
                XformOp::rotate_xyz(rotate_deg),
                XformOp::scale(scale),
            ],
            reset_xform_stack: false,
        }
    }

    /// 任意顺序构造（顺序即数据，§5.1 T5）。
    pub fn from_ops(ops: Vec<XformOp>) -> Self {
        Self {
            ops,
            reset_xform_stack: false,
        }
    }

    /// 标记切断父变换栈（对应 USD `!resetXformStack!`）。
    pub fn with_reset(mut self, reset: bool) -> Self {
        self.reset_xform_stack = reset;
        self
    }

    /// `xformOpOrder` 的 USD 条目（`reset` 时把占位符放最前）。
    pub fn xform_op_order(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.ops.len() + 1);
        if self.reset_xform_stack {
            out.push(RESET_XFORM_STACK.to_string());
        }
        for op in &self.ops {
            out.push(op.kind().usd_token().to_string());
        }
        out
    }

    /// 在时刻 `time` 的局部矩阵：`∏ op_k`（按列表从左到右相乘，T2）。
    pub fn matrix_at(&self, time: f64) -> Mat4 {
        let mut m = Mat4::IDENTITY;
        for op in &self.ops {
            m = m * op.matrix_at(time);
        }
        m
    }

    /// 静态矩阵（常量 op）。若含采样，取时间 0（请改用 `matrix_at`）。
    pub fn matrix(&self) -> Mat4 {
        self.matrix_at(0.0)
    }

    /// 是否单位变换（无 op 或全部是单位值）。
    pub fn is_identity(&self) -> bool {
        self.ops.is_empty()
    }

    /// 所有 op 的时间采样是否合法（J6）：逐 op 校验。
    pub fn validate(&self, max_samples: usize) -> Result<(), &'static str> {
        for op in &self.ops {
            match op {
                XformOp::Translate(a) | XformOp::RotateXYZ(a) | XformOp::Scale(a) => {
                    a.validate(max_samples)?
                }
                XformOp::RotateX(a) | XformOp::RotateY(a) | XformOp::RotateZ(a) => {
                    a.validate(max_samples)?
                }
                XformOp::Orient(a) => a.validate(max_samples)?,
            }
        }
        Ok(())
    }
}

// ============================================================================
// USD 原生 token 映射（语义层面一切以 USD 为准，不另造名字）
// ============================================================================

impl Interp {
    /// USD `timeSamples` 不存 interp；该值映射到 `held` 语义（仅 Held 有 USD 对应物，
    /// Linear 为显式线性，默认）。这里给出 usda 里可写的 token。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Held => "held",
        }
    }
}

impl Interpolation {
    /// USD `interpolation` token。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::Constant => "constant",
            Self::Uniform => "uniform",
            Self::Vertex => "vertex",
            Self::FaceVarying => "faceVarying",
        }
    }
}

impl UpAxis {
    /// USD `upAxis` token。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }
}

impl Purpose {
    /// USD `purpose` token。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Render => "render",
            Self::Proxy => "proxy",
            Self::Guide => "guide",
        }
    }
}

impl Visibility {
    /// USD `visibility` token（`inherited` 为回退值）。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::Inherited => "inherited",
            Self::Invisible => "invisible",
        }
    }
}

impl Kind {
    /// USD `kind` token（model hierarchy）。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Self::Assembly => "assembly",
            Self::Component => "component",
            Self::Group => "group",
        }
    }
}
