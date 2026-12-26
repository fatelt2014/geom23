//! USD 契约（Experimental，`00_doc/00_契约.md` §7）。
//!
//! 要点：`UsdReader` / `UsdWriter` / `HydraDelegate` 三 trait 分离；
//! `ComposeLevel` 显式；不支持的特性返回 [`crate::error::ContractError::Unsupported`]，
//! **禁止静默降级**。
//!
//! 边界（2026-12-25 定稿，替掉原「stage 句柄待定」的 TODO）：
//!
//! - **名字与值域**在契约里：[`SdfPath`]、[`Value`] —— 跨 crate 都要认的 USD 词汇，
//!   按 §10-12「一个名词一处定义」只在这里定义一份，实作 crate 只再导出。
//! - **stage / prim / attr 句柄**不进契约：它们携带各实现的会话状态（层栈、脏位、缓存），
//!   契约只承诺 [`UsdReader`] 这类入口，句柄类型留在 `geom23_usd` 自己的模块里。

use core::fmt;

use crate::base::{Color4, Quat};
use crate::error::{ContractError, Result};

/// 组合强度：调用方必须显式说明要哪一层，不做隐式 `UsdStage::Open` 语义。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposeLevel {
    /// 只看当前层（不含引用与 payload）。
    LocalOnly,
    /// 层栈 + 引用 + payload，不含 session 层。
    Full,
    /// 全组合，含 session 层的编辑。
    FullWithSession,
}

/// 读：纯 Rust 路径，不应携带 C++ 依赖。
pub trait UsdReader {
    /// 以 `level` 打开一个 stage，`locator` 由 `io` 解释。
    fn open(&mut self, locator: &str, level: ComposeLevel) -> Result<()>;

    /// 取 stage 声明的空间约定（§2.1 的 upAxis / metersPerUnit 等）。
    fn space(&self) -> Option<crate::space::SpaceConvention>;
}

/// 写：经 C++ 桥接，只写不改读路径。
pub trait UsdWriter {
    /// 新建可写 stage。
    fn create(&mut self, locator: &str) -> Result<()>;

    /// 写出；`version` 为 USD 目标版本标签。
    fn save(&mut self, version: &str) -> Result<()>;
}

/// Hydra 委托：把场景交给 Hydra 渲染时只需同步，不暴露 Hydra 类型。
pub trait HydraDelegate {
    /// 把当前脏数据同步给委托。
    fn sync(&mut self) -> Result<()>;
}

/// USD 路径（`SdfPath` 语义子集）：绝对 / 相对、prim 段、变体选择、末段属性。
///
/// 认这些写法：
///
/// - 绝对 `/World/Geom/Cube`，相对 `Geom/Cube`（源层内查子节点用）；
/// - 相对路径里可用 `..` 回退一段，绝对路径不许出现 `..`；
/// - 变体选择 `{set=variant}` 跟在本段之后，如 `/World/Cube{modeling=v2}`；
/// - 属性只在末段、用 `.` 分隔，如 `/World/Cube.size`。
///
/// 段名按 USD 的 prim 名规则：`[A-Za-z_][A-Za-z0-9_]*`；其余字符一律拒绝，
/// 避免「看起来能过、到 `geom23_usd` 才炸」。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SdfPath(String);

impl SdfPath {
    /// 建路径并校验；非法写法返回 [`ContractError::Backend`]（契约不做错误分类学）。
    pub fn new(text: impl Into<String>) -> Result<Self> {
        let text = text.into();
        if text == "/" {
            return Ok(Self(text));
        }
        let parts: Vec<String> = text.split('/').map(str::to_owned).collect();
        let absolute = text.starts_with('/');
        let body: &[String] = if absolute { &parts[1..] } else { &parts[..] };
        if body.is_empty() || body.iter().any(|part| part.is_empty()) {
            return Err(invalid(&text, "路径有空段"));
        }
        let last = body.len() - 1;
        for (index, part) in body.iter().enumerate() {
            if part == ".." {
                if absolute {
                    return Err(invalid(&text, "绝对路径不许用 .."));
                }
                continue;
            }
            let (prim, property) = split_property(part);
            if index != last && property.is_some() {
                return Err(invalid(&text, "属性只能出现在末段"));
            }
            check_prim_segment(&text, prim)?;
            if let Some(property) = property {
                check_property_name(&text, property)?;
            }
        }
        Ok(Self(text))
    }

    /// 原样取回文本。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 是否绝对路径（以 `/` 起头）。
    pub fn is_absolute(&self) -> bool {
        self.0.starts_with('/')
    }

    /// 是否属性路径（末段带 `.`）。
    pub fn is_property(&self) -> bool {
        split_property(self.last_segment()).1.is_some()
    }

    /// 末段 prim 名（去掉变体选择；属性路径返回 `None`）。
    pub fn name(&self) -> Option<&str> {
        let (prim, property) = split_property(self.last_segment());
        if property.is_some() {
            return None;
        }
        Some(prim.split_once('{').map_or(prim, |(name, _)| name))
    }

    /// 末段属性名（不是属性路径返回 `None`）。
    pub fn property(&self) -> Option<&str> {
        split_property(self.last_segment()).1
    }

    /// 父路径；根路径 `/` 与只剩一段的相对路径返回 `None`。
    ///
    /// 绝对路径去掉末段后仍是绝对路径（`/World/Cube` → `/World`，`/World` → `/`）。
    pub fn parent(&self) -> Option<Self> {
        if self.0 == "/" {
            return None;
        }
        let index = self.0.rfind('/')?;
        let parent = &self.0[..index];
        if parent.is_empty() {
            return Some(Self("/".to_owned()));
        }
        Some(Self(parent.to_owned()))
    }

    /// 挂一个子节点，名字按 prim 名规则校验。
    pub fn child(&self, name: &str) -> Result<Self> {
        check_name(&self.0, name)?;
        let joined = if self.0.ends_with('/') {
            format!("{}{}", self.0, name)
        } else {
            format!("{}/{}", self.0, name)
        };
        Self::new(joined)
    }

    /// 当前段落的文本（最后一段，含变体与属性）。
    fn last_segment(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// 根路径文本。
    pub const ROOT_TEXT: &'static str = "/";

    /// 根路径 `/`。
    #[must_use]
    pub fn root() -> Self {
        Self(Self::ROOT_TEXT.to_owned())
    }

    /// 是否根路径。
    #[must_use]
    pub fn is_root(&self) -> bool {
        self.0 == Self::ROOT_TEXT
    }

    /// 解析一条**绝对**路径；相对写法一律拒绝。
    ///
    /// 这是实作 crate 对外的建路径入口：USD 场景里对外暴露的路径必须绝对，
    /// 相对的「源层内查子节点」写法只在读侧内部用 [`Self::new`]。
    pub fn parse(text: &str) -> Result<Self> {
        if !text.starts_with('/') {
            return Err(invalid(text, "绝对路径必须以 / 起头"));
        }
        Self::new(text)
    }

    /// 属性路径所属的 prim 路径（`/World/M.points` → `/World/M`）；非属性路径原样返回。
    ///
    /// 注意 [`Self::parent`] 对属性路径返的是**祖父**（属性段前那个 `/` 之后整段都是末段），
    /// 所以连接目标（`outputs:surface` 之类）一律走这里取 prim。
    #[must_use]
    pub fn prim_path(&self) -> Self {
        if !self.is_property() {
            return self.clone();
        }
        match self.0.rfind('/') {
            Some(index) => {
                let head = &self.0[..index];
                let segment = &self.0[index + 1..];
                Self(format!("{head}/{}", split_property(segment).0))
            }
            None => self.clone(),
        }
    }

    /// 逐段名字（不含根与空段）。
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|part| !part.is_empty())
    }

    /// 是否为另一条路径的祖先（严格包含，不含自身）。
    #[must_use]
    pub fn is_ancestor_of(&self, other: &Self) -> bool {
        if self.is_root() {
            return !other.is_root() && other.is_absolute();
        }
        other.0.len() > self.0.len()
            && other.0.starts_with(&self.0)
            && other.0.as_bytes()[self.0.len()] == b'/'
    }
}

impl fmt::Display for SdfPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 按最后一处 `.` 拆出 (prim 段, 属性名)；没有 `.` 时属性为 `None`。
fn split_property(segment: &str) -> (&str, Option<&str>) {
    match segment.rsplit_once('.') {
        Some((prim, property)) if !property.is_empty() => (prim, Some(property)),
        _ => (segment, None),
    }
}

/// 校验一段 prim 写法：名字 + 可选变体选择。
fn check_prim_segment(text: &str, segment: &str) -> Result<()> {
    let (name, variants) = match segment.split_once('{') {
        Some((name, rest)) => match rest.strip_suffix('}') {
            Some(inner) => (name, Some(inner)),
            None => return Err(invalid(text, "变体选择缺右花括号")),
        },
        None => (segment, None),
    };
    check_name(text, name)?;
    if let Some(inner) = variants {
        let Some((set, value)) = inner.split_once('=') else {
            return Err(invalid(text, "变体选择缺 ="));
        };
        check_name(text, set)?;
        check_name(text, value)?;
    }
    Ok(())
}

/// USD prim 名：`[A-Za-z_][A-Za-z0-9_]*`。
fn check_name(text: &str, name: &str) -> Result<()> {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return Err(invalid(text, "段名必须以字母或下划线起头")),
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(invalid(text, "段名只许字母数字下划线"));
    }
    Ok(())
}

/// USD 属性名：`[A-Za-z_][A-Za-z0-9_:]*`——命名空间分隔 `:` 合法（`primvars:st`）。
fn check_property_name(text: &str, name: &str) -> Result<()> {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return Err(invalid(text, "属性名必须以字母或下划线起头")),
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':') {
        return Err(invalid(text, "属性名只许字母数字下划线与命名空间分隔 :"));
    }
    Ok(())
}

/// 造一条「非法 SdfPath」错误。
fn invalid(text: &str, why: &str) -> ContractError {
    ContractError::Backend(format!("非法 SdfPath（{why}）：{text}"))
}

/// USD 属性值域（`SdfValueTypeName` 的常用子集）。
///
/// 一类数组（`*2` / `*3` / `*4`）在 USD 里靠**类型名**区分 point / vector / normal，
/// 值本身都是同宽浮点；契约只保值域与类型名两块，语义由用到的 schema 决定。
/// 通用量（`Quat` / `Color4`）不另写一份，直接用 [`crate::base`] 的交换类型（§10-12）。
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `bool`。
    Bool(bool),
    /// `int`。
    Int(i32),
    /// `int64`。
    Int64(i64),
    /// `uint`。
    UInt(u32),
    /// `uint64`。
    UInt64(u64),
    /// `float`。
    Float(f32),
    /// `double`。
    Double(f64),
    /// `float2`（`point2f` / `vector2f` / `texCoord2f` 也走这里；存 f64 不丢精度）。
    Vec2([f64; 2]),
    /// `float3`（`point3f` / `vector3f` / `normal3f` 也走这里）。
    Vec3([f64; 3]),
    /// `float4`（`point4f` / `vector4f` 也走这里）。
    Vec4([f64; 4]),
    /// `quatd`（单位四元数，`(w, x, y, z)`，§2.2）。
    Quat(Quat),
    /// `color3f`。
    Color3([f64; 3]),
    /// `color4f`（线性、非预乘，§2.3）。
    Color4(Color4),
    /// `matrix4d`（行主序，行向量左乘 `p' = p · M`）。
    Matrix4d([[f64; 4]; 4]),
    /// `string`。
    String(String),
    /// `token`（元数据与枚举用，语义上不可本地化）。
    Token(String),
    /// `asset`（资源定位串）。
    Asset(String),
    /// `path` 类引用（关系目标的单值形式）。
    Path(SdfPath),
    /// `int[]`。
    IntArray(Vec<i32>),
    /// `float[]`。
    FloatArray(Vec<f32>),
    /// `float2[]`。
    Vec2Array(Vec<[f64; 2]>),
    /// `float3[]`。
    Vec3Array(Vec<[f64; 3]>),
    /// `string[]`。
    StringArray(Vec<String>),
    /// `token[]`。
    TokenArray(Vec<String>),
    /// `timecode`。
    TimeCode(f64),
}

impl Value {
    /// 对应的 `SdfValueTypeName` 文本（与 `SdfValueTypeNames` 同名）。
    ///
    /// 一种存储可能对应多个类型名（`Vec3` 可为 `float3` / `point3f` / `color3f`），
    /// 这里只回最中性的一档；精确类型名由写出的 schema 决定。
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Bool(_) => "bool",
            Self::Int(_) => "int",
            Self::Int64(_) => "int64",
            Self::UInt(_) => "uint",
            Self::UInt64(_) => "uint64",
            Self::Float(_) => "float",
            Self::Double(_) => "double",
            Self::Vec2(_) => "float2",
            Self::Vec3(_) => "float3",
            Self::Vec4(_) => "float4",
            Self::Quat(_) => "quatd",
            Self::Color3(_) => "color3f",
            Self::Color4(_) => "color4f",
            Self::Matrix4d(_) => "matrix4d",
            Self::String(_) => "string",
            Self::Token(_) => "token",
            Self::Asset(_) => "asset",
            Self::Path(_) => "path",
            Self::IntArray(_) => "int[]",
            Self::FloatArray(_) => "float[]",
            Self::Vec2Array(_) => "float2[]",
            Self::Vec3Array(_) => "float3[]",
            Self::StringArray(_) => "string[]",
            Self::TokenArray(_) => "token[]",
            Self::TimeCode(_) => "timecode",
        }
    }

    /// 是否 USD 数组属性（类型名以 `[]` 收尾）。
    #[must_use]
    pub fn is_array(&self) -> bool {
        self.type_name().ends_with("[]")
    }

    /// 元素个数（标量为 1，数组为长度）。
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::IntArray(values) => values.len(),
            Self::FloatArray(values) => values.len(),
            Self::Vec2Array(values) => values.len(),
            Self::Vec3Array(values) => values.len(),
            Self::StringArray(values) => values.len(),
            Self::TokenArray(values) => values.len(),
            _ => 1,
        }
    }

    /// 空数组（标量永远不为空）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.is_array() && self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_and_relative_paths() {
        let absolute = SdfPath::new("/World/Geom/Cube").unwrap();
        assert!(absolute.is_absolute());
        assert_eq!(absolute.name(), Some("Cube"));
        let relative = SdfPath::new("Geom/Cube").unwrap();
        assert!(!relative.is_absolute());
        assert_eq!(relative, SdfPath::new("Geom/Cube").unwrap());
    }

    #[test]
    fn parent_walks_up_to_root() {
        let cube = SdfPath::new("/World/Geom/Cube").unwrap();
        assert_eq!(cube.parent().unwrap().as_str(), "/World/Geom");
        let root = SdfPath::new("/World").unwrap().parent().unwrap();
        assert_eq!(root.as_str(), "/");
        assert!(root.parent().is_none());
    }

    #[test]
    fn child_appends_and_validates() {
        let world = SdfPath::new("/World").unwrap();
        assert_eq!(world.child("Cube").unwrap().as_str(), "/World/Cube");
        assert!(world.child("1 Cube").is_err());
        assert_eq!(
            SdfPath::new("/").unwrap().child("A").unwrap().as_str(),
            "/A"
        );
    }

    #[test]
    fn property_paths_only_in_last_segment() {
        let size = SdfPath::new("/World/Cube.size").unwrap();
        assert!(size.is_property());
        assert_eq!(size.property(), Some("size"));
        assert_eq!(size.name(), None);
        assert!(SdfPath::new("/World.size/Cube").is_err());
    }

    #[test]
    fn variant_selection_is_accepted() {
        let path = SdfPath::new("/World/Cube{modeling=v2}").unwrap();
        assert_eq!(path.name(), Some("Cube"));
        assert!(SdfPath::new("/World/Cube{modeling}").is_err());
        assert!(SdfPath::new("/World/Cube{modeling=v2").is_err());
    }

    #[test]
    fn rejects_bad_segments() {
        assert!(SdfPath::new("").is_err());
        assert!(SdfPath::new("/World//Cube").is_err());
        assert!(SdfPath::new("/World/2Cube").is_err());
        assert!(SdfPath::new("/World/..").is_err());
        assert!(SdfPath::new("../World").is_ok());
    }

    #[test]
    fn value_type_names_follow_usd() {
        assert_eq!(Value::Bool(true).type_name(), "bool");
        assert_eq!(Value::Token("x".into()).type_name(), "token");
        assert_eq!(Value::Vec3([0.0; 3]).type_name(), "float3");
        assert_eq!(Value::Matrix4d([[0.0; 4]; 4]).type_name(), "matrix4d");
        assert_eq!(Value::Quat(Quat::default()).type_name(), "quatd");
        assert_eq!(Value::Color4(Color4::default()).type_name(), "color4f");
        assert!(!Value::Vec3([0.0; 3]).is_array(), "float3 是标量属性");
        assert!(!Value::String("s".into()).is_array());
    }

    #[test]
    fn array_values_report_length_and_emptiness() {
        let points = Value::Vec3Array(vec![[0.0; 3]; 4]);
        assert!(points.is_array());
        assert_eq!(points.len(), 4);
        assert!(!points.is_empty());
        let empty = Value::IntArray(Vec::new());
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
        assert_eq!(Value::Double(1.0).len(), 1);
    }

    #[test]
    fn path_values_carry_the_contract_path_type() {
        let target = SdfPath::new("/World/Mat").unwrap();
        let value = Value::Path(target.clone());
        assert_eq!(value.type_name(), "path");
        assert_eq!(value, Value::Path(target));
    }

    #[test]
    fn parse_requires_absolute_but_new_allows_relative() {
        assert!(SdfPath::parse("/World/Cube").is_ok());
        assert!(SdfPath::parse("World/Cube").is_err());
        assert!(SdfPath::new("World/Cube").is_ok(), "相对写法只给读侧内部用");
    }

    #[test]
    fn property_names_may_be_namespaced() {
        let st = SdfPath::new("/World/Cube.primvars:st").unwrap();
        assert_eq!(st.property(), Some("primvars:st"));
    }

    #[test]
    fn prim_path_strips_the_property_segment() {
        let output = SdfPath::parse("/World/Looks/Mat/PreviewSurface.outputs:surface").unwrap();
        assert_eq!(
            output.prim_path(),
            SdfPath::parse("/World/Looks/Mat/PreviewSurface").unwrap()
        );
        assert_eq!(
            output.parent().unwrap(),
            SdfPath::parse("/World/Looks/Mat").unwrap()
        );
    }

    #[test]
    fn root_segments_and_ancestry() {
        let root = SdfPath::root();
        assert!(root.is_root());
        assert_eq!(root.as_str(), SdfPath::ROOT_TEXT);
        assert_eq!(root.segments().count(), 0);
        assert!(root.is_ancestor_of(&SdfPath::parse("/World").unwrap()));
        let world = SdfPath::parse("/World").unwrap();
        let worldwide = SdfPath::parse("/Worldwide").unwrap();
        let cube = SdfPath::parse("/World/Cube").unwrap();
        assert!(world.is_ancestor_of(&cube));
        assert!(!world.is_ancestor_of(&worldwide), "前缀不是祖先");
        assert!(!world.is_ancestor_of(&world));
        assert_eq!(cube.segments().collect::<Vec<_>>(), ["World", "Cube"]);
    }
}
