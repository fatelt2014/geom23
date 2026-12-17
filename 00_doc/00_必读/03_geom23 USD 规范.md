# 03_geom23 USD 规范

> **唯一规范（2026-12-16 单规范收口）**：全仓只有这一份规范文档，位置 `00_doc/00_必读/03_geom23 USD 规范.md`。
> 需求最高指导见 `00_必读/01_需求与目标.md`；本规范是架构、语义与方向契约的唯一标准。
> 语义层、方向契约、三棵树一律用 USD 原生定义，不自造语义、不另立口径；原分散的规范文档已合并或归档（见 §28）。

一份文档，三层：**注释里的语义**（每个字段是什么、朝哪、什么单位、对应 USD 哪个属性）→ **结构本身**（Rust 定义）→ **规则与对照表**。

USD 里有**三棵树**，规则各不相同，不许混：

| 树 | 由什么构成 | 边是什么 | 能否有环 | 求值结果 |
|---|---|---|---|---|
| **场景树** | Prim（`SdfPath` 命名空间） | 父子（唯一父） | 不能 | 「谁在哪里、叫什么」 |
| **变换树** | Prim 上的 `Xformable` | 父子 + `xformOpOrder` | 不能（`resetXformStack` 切断） | 世界矩阵 |
| **材质节点树** | Shader / NodeGraph Prim | 连接（output → input） | 不能（DAG） | 表面参数 / BRDF |

共同点：**都在同一个 Prim 命名空间里**（材质节点也是 Prim）、**身份都是路径**、**求值都单向**。

---

## §1 基础类型

```rust
// ============================================================================
// 角色类型 / Role types
// 同样宽度的 float3，语义不同，变换规则不同。禁止用裸 Vec3 跨层传递。
// Same-width float3 with different semantics and different transform rules.
// ============================================================================

/// 位置点。受变换矩阵 M 作用；单位米。
/// A surface point. Transformed by M; stored in meters.
#[repr(transparent)] pub struct Point3(pub Vec3);

/// 法线。受 (M⁻¹)ᵀ 作用并归一；若 M 只有旋转 + 均匀正缩放可退化为纯旋转。
/// A normal. Transformed by (M⁻¹)ᵀ then normalized.
#[repr(transparent)] pub struct Normal3(pub Vec3);

/// 方向/切向。只受 M 的线性部分，不平移。
/// A direction/tangent. Affected by M's linear part only, never translated.
#[repr(transparent)] pub struct Vector3(pub Vec3);

/// 纹理坐标。左下原点，U 右，V 上；不参与任何变换。
/// Texture coordinate. Origin at lower-left, U right, V up; never transformed.
#[repr(transparent)] pub struct TexCoord2(pub [f32; 2]);

/// 线性颜色，可 >1（HDR 必须能表达）；不参与变换。
/// Linear color, may exceed 1.0 (HDR); never transformed.
#[repr(transparent)] pub struct ColorLinear(pub [f32; 3]);

/// 线性颜色 + alpha，分量均为线性。
/// Linear color with linear alpha.
#[repr(transparent)] pub struct ColorLinearA(pub [f32; 4]);

/// 资源相对路径（如 `./textures/wood_a1b2c3d4.png`）。禁止绝对路径、盘符、file://。
/// Relative asset path. Absolute paths, drive letters and file:// are forbidden.
pub struct AssetPath(String);

/// 内部驻留字符串。数字 id 用于比较，原名用于原样写回未知值。
/// Interned token: numeric id for comparison, original name for lossless write-back.
#[derive(Clone, Copy, PartialEq, Eq, Hash)] pub struct Token(u32);

/// 节点身份。绝对路径，稳定，可跨文件引用。
/// Node identity: an absolute path, stable, referenceable across files.
pub struct ScenePath {
    /// 完整串，如 `/World/Assets/Chair/Leg_01`。
    /// Full string, e.g. `/World/Assets/Chair/Leg_01`.
    full: String,

    /// 段 id 链，用于前缀匹配与父路径推导。
    /// Segment ids for prefix matching and parent derivation.
    segments: Vec<Token>,
}

impl ScenePath {
    /// 是否为本路径的祖先（前缀且段边界对齐：`/A/B` 不是 `/A/BC` 的前缀）。
    /// Whether this path is an ancestor: prefix with a segment boundary.
    pub fn is_ancestor_of(&self, other: &ScenePath) -> bool;

    /// 父路径；`/World` 的父为 `/`。
    /// Parent path; the parent of `/World` is `/`.
    pub fn parent(&self) -> Option<ScenePath>;
}
```

| # | 条款 |
|---|---|
| 1.1 | 跨模块传参、进场景、进文件，**必须**用角色类型，不得裸 `Vec3` |
| 1.2 | `Vec2` 只表示二维几何尺寸；UV 必须 `TexCoord2` |
| 1.3 | 颜色进场景必须 `ColorLinear`；u8 只允许出现在 UI 与截图 |
| 1.4 | 段名必须匹配 `^[A-Za-z_][A-Za-z0-9_]*$`；导入时不合法**必须**替换为 `_` 并记诊断 |
| 1.5 | 路径全舞台唯一；冲突时后者加 `_01` 后缀并记诊断 |
| 1.6 | **禁止**两个路径只差大小写（跨平台歧义） |
| 1.7 | 路径**禁止**含时间戳、哈希、内存地址 |

## §2 值容器

```rust
/// 值是否随时间变化。所有可动画属性都用它，禁止另加 `*_anim` 字段。
/// Whether a value varies over time. Every animatable property uses this.
pub enum Animated<T> {
    /// 常量。求值与时间无关。
    /// Constant. Evaluation is time-independent.
    Const(T),

    /// 时间采样。`times` 为时间码，严格递增。
    /// Time samples. `times` are time codes, strictly increasing.
    Samples {
        times: Vec<f64>,
        values: Vec<T>,
        interp: Interp,
    },
}

/// 帧间插值。区间外钳到端点，不外推、不循环。
/// Interpolation between samples; clamped outside the range, never extrapolated.
pub enum Interp { Linear, Held }

/// 几何属性的粒度。由属性自己决定，不由对象类型决定。
/// Granularity of a geometry attribute; decided per attribute, not per object.
pub enum Interpolation {
    /// 整个网格 1 个值。
    /// One value for the whole mesh.
    Constant,
    /// 每个面 1 个值。
    /// One value per face.
    Uniform,
    /// 每个点 1 个值。
    /// One value per point.
    Vertex,
    /// 每个面角 1 个值（长度 = Σ faceVertexCounts）。硬边 UV/法线靠它。
    /// One value per face-vertex (length = Σ faceVertexCounts). Holds hard-edge UV/normals.
    FaceVarying,
}

/// 值的语义角色。决定变换规则与可用的 USD 类型。
/// Semantic role of a value; drives transform rule and USD type.
pub enum Role { Point, Normal, Vector, Color, TexCoord, Scalar, Int, Bool, Token }

/// 图像色彩空间。决定解码后是否做 sRGB→线性。
/// Image color space; decides whether sRGB→linear is applied after decode.
pub enum ColorSpace {
    /// sRGB 编码。基色、自发光、AO 用它。
    /// sRGB encoded. Used by diffuse, emissive, AO.
    Srgb,
    /// 线性数据。法线、粗糙度、金属度、置换必须用它，禁止走 gamma。
    /// Linear data. Mandatory for normal/roughness/metallic/displacement.
    Linear,
    /// 原样，不做任何转换。
    /// Pass-through, no conversion.
    Raw,
}

/// 采样越界行为。四档全支持。
/// Out-of-range sampling behavior; all four modes supported.
pub enum WrapMode { Repeat, Mirror, Clamp, Black }
```

| # | 条款 |
|---|---|
| 2.1 | 任何可动画的量都用 `Animated<T>`，**禁止**为「以后做动画」另加 `_anim` 字段 |
| 2.2 | `Samples` 求值：区间内按 `interp` 插值，区间外钳端点 |
| 2.3 | 「文件里可能没有」的字段必须是 `Option<T>`——「没写」≠「写了等于默认值」 |
| 2.4 | 未知枚举保留 `Unknown(Token)`，保证原样写回 |

## §3 舞台

```rust
/// 舞台级元数据。所有长度、时间、上轴的唯一声明处。
/// Stage-level metadata: the single declaration of up axis, scale and time.
pub struct StageMeta {
    /// 世界上方向。恒为 `Z`。USD: `upAxis = "Z"`。
    /// World up. Always `Z`. USD: `upAxis = "Z"`.
    pub up: UpAxis,

    /// 一个场景单位等于多少米。恒为 `1.0`。USD: `metersPerUnit = 1.0`。
    /// 注意 USD 的回退值是 0.01，不写会把物体缩成 1/100。
    /// Meters per scene unit. Always `1.0`. USD fallback is 0.01.
    pub meters_per_unit: f32,

    /// 时间码密度（每秒多少时间码）。按文件值读，禁止假设 24。
    /// Time codes per second. Read from file; never assume 24.
    pub time_codes_per_second: f64,

    /// 场景起始时间码。缺省取最早采样。
    /// Start time code; defaults to the earliest sample.
    pub start_time_code: f64,

    /// 场景结束时间码。缺省取最晚采样。
    /// End time code; defaults to the latest sample.
    pub end_time_code: f64,

    /// 打开文件的入口节点。恒为 `/World`。USD: `defaultPrim = "World"`。
    /// Entry prim when opening the stage. Always `/World`. USD: `defaultPrim`.
    pub default_prim: ScenePath,
}

/// 上轴取值。我们只产出 `Z`；读到 `Y` 时在第 1 类转换点转一次。
/// Up axis. We only emit `Z`; a `Y` file is converted once at import.
pub enum UpAxis { Y, Z }
```

## §4 场景树（namespace）

### 4.1 USD 的硬规则

| # | 规则 | 含义 |
|---|---|---|
| N1 | 每个 Prim 有**唯一父**，根是伪根 `/` | 树，不是图；没有多父 |
| N2 | 路径是**绝对路径**，段与段之间 `/` | `/World/Assets/Chair/Leg_01` |
| N3 | 同一父下**名字唯一** | 冲突必须由作者改名 |
| N4 | Prim 名必须是 **C++ 标识符**：字母或下划线开头，仅含字母、数字、下划线 | 见 4.2 |
| N5 | 子树可 `active = false` **整体剪掉**（不加载、不参与求值） | 不是隐藏，是不存在 |
| N6 | 子节点顺序由 `reorder` 元数据决定，不是字典序 | 影响遍历与导出顺序 |
| N7 | 组合强度 **LIVRPS**：Local > Inherits > VariantSets > References > Payload > Specializes | 决定「同名属性谁赢」 |
| N8 | `instanceable = true` 下的 Prim 是**实例代理**，只读 | 同一资产多处摆放 |
| N9 | `def` / `over` / `class`：定义、覆盖、类 | `over` 只能改已存在的 prim |

### 4.2 名字字符集（最容易踩的一条）

| 字符 | Prim 名 | 属性名 | 说明 |
|---|---|---|---|
| `A-Z a-z 0-9 _` | 允许（数字不能开头） | 允许 | — |
| `.` | **禁止** | 允许（`prim.attr` 的分隔） | 出现在 prim 名里会被解析成属性 |
| `:` | **禁止** | 允许（`inputs:roughness` 的命名空间） | 出现在 prim 名里会被解析成命名空间 |
| `/` | 禁止 | 禁止 | 层级分隔符 |
| 空白、`@`、`<`、`>` | 禁止 | 禁止 | 有语法含义 |

我们的命名（`Obj_%03d`、`Mesh`、`Sun`、`Camera`、`Mat_%03d`）全部合法。

### 4.3 节点

```rust
/// 节点内容种类。未知 `typeName` 原样保留，保证往返不丢信息。
/// Node payload kind. Unknown `typeName` is preserved verbatim.
pub enum NodeKind {
    /// 空组，只提供层级与变换。
    /// Empty group; provides hierarchy and transform only.
    Group,

    /// 三角/多边形网格，引用网格池。
    /// Polygon mesh referencing the mesh pool.
    Mesh(MeshId),

    /// 球。`radius` 单位米。USD: `UsdGeomSphere.radius`。
    /// Sphere; radius in meters.
    Sphere { radius: f32 },

    /// 立方体。`half` 是半边长（米）；USD 的 `size` 是全长，导出 size = 2·half。
    /// Cube; half edge length. USD `size` is full length: size = 2·half.
    Cube { half: f32 },

    /// 平面。`half` 是两条半边（米）；局部法线恒 +Z，导出必须写 `axis="Z"`
    /// （USD 默认 `Y`，XZ 平面，差 90°）。
    /// Plane; local normal is always +Z; export must write `axis="Z"`.
    Plane { half: Vec2 },

    /// 圆柱。轴恒 +Z。USD: `UsdGeomCylinder{radius, height, axis="Z"}`。
    /// Cylinder, axis +Z.
    Cylinder { radius: f32, height: f32 },

    /// 圆锥。轴恒 +Z，底面在下。USD: `UsdGeomCone{radius, height, axis="Z"}`。
    /// Cone, axis +Z, base at bottom.
    Cone { radius: f32, height: f32 },

    /// 胶囊。轴恒 +Z。USD: `UsdGeomCapsule{radius, height, axis="Z"}`。
    /// Capsule, axis +Z.
    Capsule { radius: f32, height: f32 },

    /// 灯，引用灯池。
    /// Light referencing the light pool.
    Light(LightId),

    /// 相机，引用相机池。
    /// Camera referencing the camera pool.
    Camera(CameraId),

    /// 未知 schema。`Token` 保留原名，写出时原样回写。
    /// Unknown schema; the token keeps its original name for write-back.
    Unknown(Token),
}

/// 显示用途。渲染只取 `Default` 与 `Render`。
/// Display purpose. Rendering takes `Default` and `Render` only.
pub enum Purpose { Default, Render, Proxy, Guide }

/// 可见性，三态。有效值沿父链取与。
/// Visibility, three states. Effective value is the AND along the parent chain.
pub enum Visibility { Inherited, Invisible }

/// 装配层级语义，决定「这块能不能整体替换」。
/// Asset granularity; decides whether a block can be swapped as a whole.
pub enum Kind { Assembly, Component, Group }

/// 场景树的一项。
/// One item of the scene tree.
pub struct Node {
    /// 稳定身份路径；全舞台唯一。
    /// Stable path; unique within the stage.
    pub path: ScenePath,

    /// 父节点下标。不变式：parent < self，保证 O(N) 求值与无环。
    /// Parent index. Invariant: parent < self.
    pub parent: Option<u32>,

    /// 局部变换（相对父）。世界矩阵由求值得到，不在此存储。
    /// Local transform. World matrix is derived, never stored here.
    pub xform: Animated<Xform>,

    /// 可见性。
    /// Visibility.
    pub visible: Animated<Visibility>,

    /// 用途。USD: `purpose`。
    /// Purpose. USD: `purpose`.
    pub purpose: Purpose,

    /// 装配体/构件/组。只在有明确值时写 USD `kind`。
    /// Assembly/component/group; written to `kind` only when known.
    pub kind: Option<Kind>,

    /// 内容。
    /// Payload.
    pub payload: NodeKind,

    /// 材质绑定（关系，不是字段）。空 = 继承或默认材质。
    /// Material bindings (relationships, not fields).
    pub bindings: Vec<Binding>,
}
```

| # | 条款 |
|---|---|
| 4.3.1 | `nodes` 必须拓扑序（`parent < self`）；导入时先排序再入表 |
| 4.3.2 | 节点顺序 = `nodes` 数组顺序（导出一致），**禁止**依赖 `HashMap` 迭代序 |
| 4.3.3 | `active=false` 的子树**整棵不建**，与「不可见」是两回事 |
| 4.3.4 | 参数体尺寸存在 `NodeKind` 里，**禁止**折进变换矩阵 |
| 4.3.5 | `Unknown(Token)` 保证不认识的 schema 往返后仍在 |

## §5 变换树（Xformable）

### 5.1 求值规则

| # | 规则 | 公式 / 含义 |
|---|---|---|
| T1 | 世界矩阵 = **父世界矩阵 × 本节点局部矩阵**，父在左 | \(W_i = W_{p}\cdot L_i\) |
| T2 | 局部矩阵 = 按 `xformOpOrder` **从左到右**依次相乘 | \(\prod_k \mathrm{op}_k\) |
| T3 | 缺省顺序 `["translate","rotateXYZ","scale"]` | 即 \(T\cdot R\cdot S\) |
| T4 | `!resetXformStack!` 出现在 order 里 ⇒ 父矩阵置单位阵 | 世界空间锚点 |
| T5 | op 的**顺序是数据**：同样三个 op 换顺序，结果不同 | 读入按文件 order，不许重排 |
| T6 | 同一 Prim 上同名 op 只能有一个 | 重复 → 后者覆盖 + 诊断 |
| T7 | `orient` 是四元数，`rotateXYZ` 是三元组（度） | 二者可共存，按 order 相乘 |
| T8 | 变换是**局部**的；几何尺寸不进矩阵 | 半径、边长存在节点参数里 |
| T9 | 求值必须缓存；只重算脏子树 | 等价 `UsdGeomXformCache` |

### 5.2 数值等价（必须验过再写代码）

\[
\texttt{rotateXYZ}(\theta_x,\theta_y,\theta_z) \equiv R_z(\theta_z)\,R_y(\theta_y)\,R_x(\theta_x)
\]
（列向量约定；USD 用行向量写 \(R_xR_yR_z\)，转置后等价）

\[
M = T\cdot R\cdot S \quad\Longleftrightarrow\quad \texttt{xformOpOrder} = [\texttt{translate},\texttt{orient},\texttt{scale}]
\]

**这条对了，「同一模型在 usdview 与我们视口姿态一致」才有基础；错了就是每组角度差一个符号的顽症。**

### 5.3 实现

```rust
/// 局部变换（相对父）。参数独立存放，禁止把尺寸折进矩阵。
/// Local transform relative to parent. Parameters stored separately.
pub struct Xform {
    /// 平移，米。
    /// Translation in meters.
    pub translate: Vec3,

    /// 欧拉角，度，XYZ 顺序，右手法则：R = Rz·Ry·Rx。
    /// Euler angles in degrees, XYZ order, right-handed.
    pub rotate_deg: Vec3,

    /// 各轴缩放。非均匀缩放时法线必须用 (M⁻¹)ᵀ。
    /// Per-axis scale. Non-uniform scale requires (M⁻¹)ᵀ for normals.
    pub scale: Vec3,
}

impl Xform {
    /// M = T · R · S（列向量右乘），与 USD `xformOpOrder` 同序。
    /// M = T · R · S, same order as USD `xformOpOrder`.
    pub fn matrix(&self) -> Mat4;
}

/// 世界矩阵缓存。与 nodes 同长，一次前向遍历填满；失效只重算后缀。
/// World-matrix cache: same length as nodes, filled in one forward pass.
pub struct XformCache {
    world: Vec<Mat4>,
    /// 最小脏下标；None = 全干净。
    /// Smallest dirty index; None means fully clean.
    dirty_from: Option<usize>,
}

impl XformCache {
    /// W[i] = W[parent(i)] · L(i)；父必须先于子。
    /// W[i] = W[parent(i)] · L(i); parents must precede children.
    pub fn update(&mut self, nodes: &[Node], time: f64);

    /// 取世界矩阵；越界返回单位阵并记诊断，禁止 panic。
    /// World matrix by index; out-of-range returns identity plus a diagnostic.
    pub fn world(&self, i: u32) -> Mat4;
}
```

| # | 条款 |
|---|---|
| 5.3.1 | 求值**禁止**递归（深层级爆栈）；**必须**下标前向遍历 |
| 5.3.2 | `resetXformStack` 命中时父矩阵按单位阵算，但**父关系仍保留**（可见性、用途还靠它） |
| 5.3.3 | **禁止**同时存局部与世界（双份真值必然漂移） |
| 5.3.4 | 法线变换必须用 \(M^{-T}\)：\(n' = \mathrm{normalize}((M^{-1})^{\mathsf T} n)\) |

## §6 可见性、用途

| # | 规则 | 我们怎么做 |
|---|---|---|
| V1 | `visibility` 三态：`inherited`（默认）/ `invisible`；有效值沿父链取与，`invisible` 短路 | `Visibility` + 前向传播 |
| V2 | `purpose` 四值，**继承自最近的已 authored 祖先**，不是逐级叠加 | 前向传播时「有值则覆盖」 |
| V3 | 渲染只取 `default` + `render`；`proxy` 是低模；`guide` 不成像 | 装配时过滤 |
| V4 | `proxyPrim` 是**双向关系** | 成对校验，不配对记诊断 |
| V5 | `kind` 属于 model hierarchy | 只在有值时写 |

```rust
/// 沿父链求有效可见性与用途：与变换缓存同一次前向遍历。
/// Resolve effective visibility and purpose in the same forward pass.
pub struct Resolved {
    /// 有效可见性：父链任一 `Invisible` 即为 `Invisible`。
    /// Effective visibility: any `Invisible` in the chain wins.
    pub visible: bool,

    /// 有效用途：最近一个 authored 的值，未 authored 时继承。
    /// Effective purpose: the nearest authored value.
    pub purpose: Purpose,
}
```

| # | 条款 |
|---|---|
| 6.1 | 有效可见性 = 沿父链的与；**禁止**只看自身 |
| 6.2 | 有效用途 = 最近 authored；**禁止**取「第一个非默认」 |
| 6.3 | 不可见节点**仍然求变换**（相机、灯、集合可能引用它），只是不进绘制列表 |

## §7 几何

```rust
/// 拓扑：面 → 点 的 CSR 关系。三角网格只是 counts 全为 3 的特例。
/// Topology: face-to-point CSR. A triangle mesh is where all counts equal 3.
pub struct Topology {
    /// 每面顶点数。必须 ≥3；n-gon 原样保留。
    /// Vertex count per face. Must be ≥3; n-gons are preserved.
    pub face_vertex_counts: Vec<u32>,

    /// 展开的顶点索引，长度 = Σ counts。每个值必须 < points.len()。
    /// Flattened indices, length = Σ counts. Each must be < points.len().
    pub face_vertex_indices: Vec<u32>,

    /// 每个面的起始偏移（前缀和缓存），长度 = counts.len()。
    /// Per-face start offset (prefix-sum cache).
    pub offsets: Vec<u32>,
}

/// 一条几何属性。值可以常量、逐面、逐点或逐面角。
/// One geometry attribute; values may be constant, per-face, per-point or per-corner.
pub struct Primvar {
    /// 属性名：`points` / `normals` / `st` / `st1` / `color` …
    /// Attribute name.
    pub name: Token,

    /// 语义角色，决定变换规则。
    /// Semantic role; drives the transform rule.
    pub role: Role,

    /// 粒度。`FaceVarying` 时 values 长度 = Σ counts。
    /// Granularity; with `FaceVarying` the length equals Σ counts.
    pub interpolation: Interpolation,

    /// 值（SoA，按 role 分型）。已是内部单位（米）与线性色彩。
    /// Values (SoA, typed by role), already in meters and linear color.
    pub values: PrimvarValues,

    /// 独立索引。`Some` 表示值与点解耦——「同一顶点在不同面有不同 UV」的正解。
    /// Independent indices; the correct way to express per-corner UVs.
    pub indices: Option<Vec<u32>>,
}

pub enum PrimvarValues {
    Point(Vec<Point3>),
    Normal(Vec<Normal3>),
    Vector(Vec<Vector3>),
    TexCoord(Vec<TexCoord2>),
    Color(Vec<ColorLinear>),
    Scalar(Vec<f32>),
}

/// 包围盒，局部空间，米。构造时算一次，导出必写 USD `extent`。
/// Local-space bounds in meters; computed once and always exported as `extent`.
pub struct Bounds3 { pub min: Point3, pub max: Point3 }

/// 子集：面或点的命名分组。材质绑定挂在面上。
/// Subset: named group of faces or points; material bindings attach to faces.
pub struct Subset {
    /// 子集名，导出为 prim 名。
    /// Subset name, exported as the prim name.
    pub name: Token,

    /// 家族名。材质绑定固定 `materialBind`。USD: `familyName`。
    /// Family name; `materialBind` for materials.
    pub family: Token,

    /// `indices` 的含义：面索引还是点索引。禁止混用。
    /// Meaning of `indices`: face or point; never mix.
    pub element_type: ElementType,

    /// 索引数组。`Face` 时 < 面数；`Point` 时 < 点数。
    /// Index array bounded by the corresponding count.
    pub indices: Vec<u32>,
}

pub enum ElementType { Face, Point }

/// 绕序手性。`LeftHanded` 在导入时必须翻转绕序 (a,b,c)→(a,c,b)。
/// Winding handedness; `LeftHanded` must be reversed on import.
pub enum Orientation { RightHanded, LeftHanded }

/// 细分方案。只有 `None` 是完整支持；其他按控制网格导入并记诊断。
/// Subdivision scheme; only `None` is fully supported.
pub enum Subdivision { None, CatmullClark, Loop, Bilinear }

/// 网格资产。SoA 布局：拓扑一处，属性各一条，各自插值域。
/// Mesh asset in SoA layout: one topology, one entry per attribute, each with its domain.
pub struct MeshAsset {
    /// 资产路径，作为稳定身份。
    /// Asset path, used as stable identity.
    pub path: ScenePath,

    /// 拓扑。
    /// Topology.
    pub topology: Topology,

    /// 属性表。`points` 必存在；`normals` 缺失时按面积加权生成（硬边 60° 断开）。
    /// Attribute list. `points` is mandatory; missing `normals` are generated.
    pub primvars: Vec<Primvar>,

    /// 子集。空 = 整块绑一个材质。
    /// Subsets. Empty means a single material for the whole mesh.
    pub subsets: Vec<Subset>,

    /// 局部包围盒。必须覆盖所有 points。
    /// Local bounds; must cover all points.
    pub bounds: Bounds3,

    /// 绕序手性。导出必须显式写。
    /// Winding handedness; always written explicitly.
    pub orientation: Orientation,

    /// 双面。只表达材质语义，禁止用它掩盖绕序错误。
    /// Double-sided flag; material semantics only.
    pub double_sided: bool,

    /// 细分方案。
    /// Subdivision scheme.
    pub subdivision: Subdivision,
}
```

| # | 条款 |
|---|---|
| 7.1 | **禁止**再用「打包顶点」（AoS）作为场景存储；渲染需要时在装配层临时打包 |
| 7.2 | 四档插值域**必须**全支持，`faceVarying` 不许靠拆点绕过 |
| 7.3 | `indices` 越界的面**必须**丢弃 + `usd.err.index.oob` |
| 7.4 | n-gon 保留；装配时扇形三角化 + `usd.warn.ngon.tessellated` |
| 7.5 | `LeftHanded` 翻绕序，**禁止**靠 `doubleSided` 掩盖 |
| 7.6 | `bounds` 覆盖所有点，导出必写 |

## §8 材质节点树（UsdShade）

### 8.1 结构

```
def Material "Mat"                       ← 材质是 Prim，有 outputs:surface
├── token outputs:surface.connect = ...  ← 指向一个 Shader 的输出
├── def Shader "Surface"                 ← info:id = "UsdPreviewSurface"
│   ├── inputs:diffuseColor.connect = </.../UV.outputs:rgb>
│   ├── float inputs:roughness = 0.4     ← 直接值（无连接）
│   └── token outputs:surface
├── def Shader "UV"                      ← info:id = "UsdUVTexture"
│   ├── asset inputs:file = @./textures/wood_a1b2c3d4.png@
│   ├── float2 inputs:st.connect = </.../Reader.outputs:result>
│   ├── token inputs:sourceColorSpace = "sRGB"
│   └── float3 outputs:rgb
└── def Shader "Reader"                  ← info:id = "UsdPrimvarReader_float2"
    ├── token inputs:varname = "st"
    └── float2 outputs:result
```

**读法**：材质 → 表面 Shader → 每个 input 要么是值、要么指向另一个 Shader 的 output → 一路到叶子（常量或贴图）。这是一棵以「表面 Shader」为根的 **DAG**。

### 8.2 规则

| # | 规则 | 说明 |
|---|---|---|
| M1 | 每个 Shader **必须有** `info:id`（token），它是节点类型 | 缺 id 无法解析 |
| M2 | `info:id` 由 **Sdr 注册表**解析；未注册的 id 不保证能求值 | 未注册 ≠ 错误，但我们算不了 |
| M3 | `info:implementationSource`：`id` / `sourceAsset` / `sourceCode` | 我们只支持 `id` |
| M4 | 连接**写在 input 上**：`inputs:x.connect = </path.outputs:y>`；目标必须是 output | 方向不可反 |
| M5 | 一个 input **最多一个**连接；一个 output **可以**扇出到多个 input | 扇出合法，扇入不合法 |
| M6 | input 可**同时**有值和连接 → **连接优先**，值是回退 | 求值先看连接 |
| M7 | 图必须是 **DAG**，禁止环 | 环 ⇒ 无法求值 |
| M8 | 类型兼容：`float`→`float3` 允许广播；反向不允许 | 精确匹配或加宽 |
| M9 | 材质可有**接口输入** `Material.inputs:x`；Shader 连到它；绑定时注入 | 「一处改参数、多物体生效」 |
| M10 | 多渲染上下文：`outputs:surface` 通用；`outputs:<ctx>:surface` 按渲染器分 | 只认通用 |
| M11 | `NodeGraph` 是可嵌套容器，对外像一个大节点 | 我们拆平 |
| M12 | 读 UV 必须经 `UsdPrimvarReader_float2`（`varname` 决定哪套） | 不许硬编码 `st` |
| M13 | UV 变换用 `UsdTransform2D`（绕**原点**） | 与我们绕中心不同，须折算 |
| M14 | `UsdUVTexture` 关键输入：`file`/`st`/`sourceColorSpace`/`wrapS`/`wrapT`/`scale`/`bias`/`fallback` | 逐项映射 |
| M15 | 颜色空间**只由** `sourceColorSpace` 决定；缺省按 `raw` | 缺省不猜 sRGB |
| M16 | 输出为 token 的表面着色器只能有一个接到 `outputs:surface` | 多接 → 取第一个 + 诊断 |

### 8.3 三条硬约束

1. **连接只在 input 上写**；值是 input 的另一个来源，不是 output 的。
2. **`info:id` 是唯一种类标识**；`def Shader "Surface"` 里的名字只是名字。
3. **材质不是「一堆参数」**，是「一个带输出的子图」；参数在 Shader 上，Material 上只有接口输入与 outputs。

### 8.4 实现

```rust
/// UV 变换。绕 UV 中心 (0.5, 0.5) 旋转，再平铺，再平移。
/// p' = R(θ)(p − 0.5) ⊙ t + 0.5 + o
/// USD 的 UsdTransform2D 绕原点：p' = s ⊙ R(θ)p + τ，导出须折算：
/// τ = o + t ⊙ R(θ)(0.5, 0.5) − (0.5, 0.5)
/// UV transform rotating about the UV center. USD rotates about the origin,
/// so export must convert via τ = o + t ⊙ R(θ)(0.5,0.5) − (0.5,0.5).
pub struct UvTransform {
    /// 平移，UV 空间（1 = 一整张贴图）。
    /// Offset in UV space.
    pub offset: Vec2,

    /// 平铺倍率，每轴独立。
    /// Per-axis tiling.
    pub tiling: Vec2,

    /// 旋转角，度，绕 UV 中心。
    /// Rotation in degrees about the UV center.
    pub rotation_deg: f32,

    /// 使用第几套 UV（0 = `st`，1 = `st1`）。对应 `UsdPrimvarReader_float2.inputs:varname`。
    /// Which UV set to use (0 = `st`, 1 = `st1`).
    pub channel: u8,
}

/// 贴图资产。
/// Texture asset.
pub struct TextureAsset {
    /// 相对资源路径。USD: `UsdUVTexture.inputs:file`。
    /// Relative asset path.
    pub path: AssetPath,

    /// 解码后的像素。`px[0]` 必须是 V=0 那一行（底行）；翻行只发生在解码处。
    /// Decoded pixels. `px[0]` must be the V=0 row (bottom).
    pub image: ImageRef,

    /// 色彩空间。法线/粗糙度等必须 `Raw`。
    /// Color space; normal/roughness must use `Raw`.
    pub space: ColorSpace,

    /// U/V 两轴的越界行为。
    /// Wrap modes for U and V.
    pub wrap: [WrapMode; 2],

    /// 采样失败时的回退值。
    /// Fallback value when sampling fails.
    pub fallback: [f32; 4],

    /// 采样结果乘数。USD: `inputs:scale`。
    /// Multiplier on the sampled value.
    pub scale: f32,

    /// 采样结果偏置。USD: `inputs:bias`。
    /// Bias added to the sampled value.
    pub bias: f32,
}

/// 取哪个通道。粗糙度常只取 G。
/// Which channel to read; roughness typically uses G.
pub enum Channel { R, G, B, A, Rgb }

/// 材质图节点。叶子是常量或贴图，内部节点是运算。
/// 求值只有一个入口：`shade::eval`。
/// Node of the material graph. One evaluation entry point.
pub enum Source {
    /// 标量常量。
    /// Scalar constant.
    Const(f32),

    /// 线性颜色常量。
    /// Linear color constant.
    ConstColor(ColorLinear),

    /// 贴图采样；UV 先经 `uv` 变换，再按 `channel` 取通道。
    /// Texture sample; UV goes through `uv`, then `channel` selects a component.
    Tex { texture: TextureId, uv: UvTransform, channel: Channel, space: ColorSpace },

    /// 逐通道相乘，即图里的「贴图 × 颜色」。
    /// Component-wise multiply; the usual "texture × color".
    Mul(Box<Source>, Box<Source>),

    /// 逐通道相加。
    /// Component-wise add.
    Add(Box<Source>, Box<Source>),

    /// 线性混合：t=0 取 a，t=1 取 b。
    /// Linear blend.
    Mix(Box<Source>, Box<Source>, Box<Source>),

    /// 点积。
    /// Dot product.
    Dot(Normal3, Normal3),

    /// 法线贴图解码（切线空间 → 世界）。缺切线时不可用。
    /// Normal map decode; requires tangents.
    NormalMap { map: Box<Source>, scale: f32 },
}

/// 表面模型，对应 USD `UsdPreviewSurface` 的 15 个输入 + 1 个工作流开关。
/// 每个输入既可以是常量也可以是图。
/// Surface model: the 15 UsdPreviewSurface inputs plus the workflow switch.
pub struct Surface {
    /// 漫反射基色，线性。USD: `inputs:diffuseColor`。
    /// Base color, linear.
    pub diffuse_color: Source,

    /// 金属度 0..1。USD: `inputs:metallic`。
    /// Metallic 0..1.
    pub metallic: Source,

    /// 粗糙度 0..1。GGX 的 α = roughness²（冻结，不许改成 α = r）。
    /// Roughness; GGX α = roughness² (frozen).
    pub roughness: Source,

    /// 介质镜面颜色；`use_specular_workflow` 为真时生效。
    /// 默认 0.5 ⇒ F0 = 0.08 × 0.5 = 0.04。USD: `inputs:specularColor`。
    /// Dielectric specular color; F0 = 0.08 × 0.5 = 0.04 by default.
    pub specular_color: Source,

    /// 是否使用镜面颜色工作流。USD: `inputs:useSpecularWorkflow`。
    /// Whether the specular-color workflow is active.
    pub use_specular_workflow: bool,

    /// 清漆强度。USD: `inputs:clearcoat`。
    /// Clearcoat weight.
    pub clearcoat: Source,

    /// 清漆粗糙度。USD: `inputs:clearcoatRoughness`。
    /// Clearcoat roughness.
    pub clearcoat_roughness: Source,

    /// 折射率，默认 1.5。USD: `inputs:ior`。
    /// Index of refraction, default 1.5.
    pub ior: Source,

    /// 不透明度 0..1（1 = 不透明）。语义是镂空/透明，**不是**界面透射。
    /// USD: `inputs:opacity`。禁止用 transmit 冒充。
    /// Opacity. Means cut-out/transparency, NOT transmission.
    pub opacity: Source,

    /// 不透明度阈值。USD: `inputs:opacityThreshold`。
    /// Opacity cut-out threshold.
    pub opacity_threshold: Source,

    /// 法线（切线空间）。无切线时跳过并记诊断。USD: `inputs:normal`。
    /// Tangent-space normal; skipped with a diagnostic when tangents are missing.
    pub normal: Option<Source>,

    /// 环境光遮蔽。USD: `inputs:occlusion`。
    /// Ambient occlusion.
    pub occlusion: Source,

    /// 遮蔽强度。无标准输入时写 `customData`。
    /// Occlusion strength; written to `customData` where no standard input exists.
    pub occlusion_strength: Source,

    /// 置换。只存储，不参与求值。USD: `inputs:displacement`。
    /// Displacement; stored only.
    pub displacement: Option<Source>,

    /// 自发光颜色，线性。USD: `inputs:emissiveColor`。
    /// Emissive color, linear.
    pub emissive_color: Source,

    /// 自发光强度。USD: `inputs:emissiveStrength`。
    /// Emissive strength.
    pub emissive_strength: Source,
}

/// 材质资产。
/// Material asset.
pub struct MaterialAsset {
    /// 稳定路径，导出写在 `/World/Looks/` 下。
    /// Stable path; exported under `/World/Looks`.
    pub path: ScenePath,

    /// 表面模型。
    /// Surface model.
    pub surface: Surface,
}

/// 求值上下文。切线缺失时 `normal` 输入必须跳过并记诊断。
/// Evaluation context. Missing tangents force skipping the `normal` input.
pub struct ShadingContext<'a> {
    /// 表面点与法线（世界空间）。
    /// Surface point and normal, world space.
    pub point: Point3,
    pub normal: Normal3,

    /// 指向观察者的方向（已在世界空间归一）。
    /// Direction to the viewer, world space, normalized.
    pub view: Vector3,

    /// 可用 UV 套数；0 表示没有 `st`，贴图必须回退。
    /// Number of available UV sets; 0 forces texture fallback.
    pub uv_sets: u8,

    /// 贴图池。
    /// Texture pool.
    pub textures: &'a [TextureAsset],
}
```

| # | 条款 |
|---|---|
| 8.4.1 | 读：把图**化简**成 `Source` 树；化简不了（未知 `info:id`、环、类型冲突、`sourceCode`）→ 该输入回退常量 + `usd.warn.graph.unsupported`（带 id 原文） |
| 8.4.2 | 写：`Source` 树**必须**展开成真实 Shader 图；常量写值，贴图写 `UsdUVTexture` + `UsdPrimvarReader_float2` + 可选 `UsdTransform2D` |
| 8.4.3 | 树深上限 32；超过视为不可化简 |
| 8.4.4 | 常量折叠后整棵树是常量 → 走无贴图快路径 |
| 8.4.5 | **禁止**在 `render` 侧认识 `info:id`；也禁止在 USD 侧求值 |
| 8.4.6 | 16 个字段**必须**齐备；缺哪个就承认不支持，不许删字段 |

## §9 绑定

| # | 规则 | 说明 |
|---|---|---|
| B1 | 绑定是**关系**：`rel material:binding`，且 Prim 上必须挂 `MaterialBindingAPI` | 光有关系不挂 API 不会被识别 |
| B2 | 按用途绑定：`rel material:binding:full` / `:preview` / `:render` | 不同用途可用不同材质 |
| B3 | 绑定**强度**：`weakerThanDescendants`（默认）/ `strongerThanDescendants` | 决定子树能否覆盖 |
| B4 | 集合绑定：`CollectionAPI` 上绑材质 | 我们降级为逐个成员写 |
| B5 | 子集（`GeomSubset`）上的绑定**强于**整体绑定 | 装配时先查子集 |
| B6 | 有效材质 = 沿父链取**最强**绑定 | 不是「最近的那一个」 |

```rust
/// 材质绑定（关系）。多个共存时按「用途 + 强度」择一。
/// Material binding. Purpose and strength select the winner.
pub struct Binding {
    /// 目标材质。
    /// Target material.
    pub material: MaterialId,

    /// 生效用途。
    /// Purpose this binding applies to.
    pub purpose: Purpose,

    /// 强度：1.0 = 强于后代，0.0 = 弱于后代。
    /// Strength: 1.0 = stronger than descendants, 0.0 = weaker.
    pub strength: f32,
}

/// 求有效绑定：先子集、再自身、再父链；同级取强度大的。
/// Resolve: subsets first, then self, then ancestors; the stronger wins.
pub fn resolve_binding(
    node: &Node,
    subset: Option<&Subset>,
    stage: &Stage,
    purpose: Purpose,
) -> Option<MaterialId>;
```

| # | 条款 |
|---|---|
| 9.1 | 无绑定 → 默认材质，**必须**记 `usd.warn.material.missing`（不许静默变灰） |
| 9.2 | 导出：有绑定必写 `rel material:binding` + `MaterialBindingAPI` |
| 9.3 | 导出：子集绑定写在 `GeomSubset` 上，不写在 Mesh 上 |

## §10 光

```rust
/// 灯的种类。六种，与 USD 一一对应。
/// Light kinds, one-to-one with USD.
pub enum LightKind {
    /// 平行光。USD: `DistantLight`。参数：`angle_deg`（角直径，默认 0.53）。
    /// Distant light; angular diameter in degrees, default 0.53.
    Distant,
    /// 球光。USD: `SphereLight`。参数：`radius`（发光球半径，**不是**衰减参考半径）。
    /// Sphere light; emitter radius, NOT a falloff reference radius.
    Sphere,
    /// 矩形面光。USD: `RectLight`。参数：`width`/`height`（全长）。
    /// Rect light; full width and height.
    Rect,
    /// 圆盘面光。USD: `DiskLight`。
    /// Disk light.
    Disk,
    /// 柱面光。USD: `CylinderLight`。
    /// Cylinder light.
    Cylinder,
    /// 穹顶环境光。USD: `DomeLight`。极轴 +Z。
    /// Dome environment light; pole axis +Z.
    Dome,
}

/// 锥形整形。任何灯都能挂，不再有单独的「聚光灯」类型。
/// Cone shaping; usable by any light. There is no separate spot type.
pub struct Shaping {
    /// 锥**半角**，度，从轴量起。默认 90（= 半球，不收缩）。禁止当全角用。
    /// Cone half-angle in degrees measured from the axis; default 90.
    pub cone_angle_deg: f32,

    /// 边缘软化 0..1。内角 = 外角 × (1 − softness)。
    /// Edge softness; inner angle = outer × (1 − softness).
    pub cone_softness: f32,

    /// 强度衰减焦距（可选）。
    /// Optional focus distance for intensity falloff.
    pub focus: Option<f32>,
}

/// 灯的专属参数，按种类取用。
/// Per-kind light parameters.
pub enum LightParams {
    Distant { angle_deg: f32 },
    /// `radius` 是发光体半径（米），不是衰减参考半径。
    /// `radius` is the emitter radius in meters.
    Sphere { radius: f32, treat_as_point: bool },
    Rect { width: f32, height: f32 },
    Disk { radius: f32 },
    Cylinder { radius: f32, height: f32 },
    Dome { texture: Option<TextureId>, color: ColorLinear },
}

/// 灯资产。
/// Light asset.
pub struct LightAsset {
    /// 稳定路径。
    /// Stable path.
    pub path: ScenePath,

    /// 种类。
    /// Kind.
    pub kind: LightKind,

    /// 位姿。发射方向恒为局部 −Z；朝向只由这里决定，禁止另设 dir 字段。
    /// Pose. Emission is always local −Z; orientation comes only from here.
    pub xform: Animated<Xform>,

    /// 颜色，线性。
    /// Color, linear.
    pub color: Animated<ColorLinear>,

    /// 强度。含义由 `normalize` 决定：true 时 1.0 = 满档；false 时是物理亮度（尼特）。
    /// 面板滑杆上限不属于这里。
    /// Intensity; with normalize = true, 1.0 is full; otherwise physical nits.
    pub intensity: Animated<f32>,

    /// 曝光指数，实际亮度再乘 2^exposure。
    /// Exposure index; final brightness multiplied by 2^exposure.
    pub exposure: f32,

    /// 强度是否归一化。决定 intensity 是相对还是物理；两种都要实现。
    /// Whether intensity is normalized (relative vs physical).
    pub normalize: bool,

    /// 锥形整形，`None` = 不收缩。
    /// Cone shaping; `None` means no narrowing.
    pub shaping: Option<Shaping>,

    /// 种类专属参数。
    /// Kind-specific parameters.
    pub params: LightParams,
}
```

| # | 条款 |
|---|---|
| 10.1 | **禁止**给每种灯一个私有 `dir` 字段；朝向统一由 `xform` + 局部 `−Z` 决定 |
| 10.2 | `cone_angle_deg` 是半角，回退 90；**禁止**用 `angle > 0` 判「是否聚光」 |
| 10.3 | 物理→线性亮度用唯一常量 `1/50_000`，**只**在 `normalize = false` 时用 |
| 10.4 | 环境照明**必须**是 `Dome`，**禁止**场景级 `ambient` 标量 |

## §11 相机

```rust
/// 镜头。真相是焦距 + 片基，FOV 是派生量——这样往返无损。
/// 单位是「场景单位的 1/10」，换算成米要再乘 meters_per_unit / 10。
/// Lens. Truth is focal length plus filmback; FOV is derived, making round-trip lossless.
/// Units are one tenth of a scene unit.
pub struct Lens {
    /// 焦距。USD: `focalLength`（默认 50）。
    /// Focal length; default 50.
    pub focal_length: f32,

    /// 水平片基。USD: `horizontalAperture`（默认 20.955）。
    /// Horizontal aperture; default 20.955.
    pub h_aperture: f32,

    /// 垂直片基。USD: `verticalAperture`（默认 15.29）。
    /// Vertical aperture; default 15.29.
    pub v_aperture: f32,

    /// 水平移轴。USD: `horizontalApertureOffset`。
    /// Horizontal lens shift.
    pub h_offset: f32,

    /// 垂直移轴。USD: `verticalApertureOffset`。
    /// Vertical lens shift.
    pub v_offset: f32,
}

impl Lens {
    /// θy = 2·atan(v / (2f))，θx = 2·atan(h / (2f))；只用比值，与单位无关。
    /// θy = 2·atan(v/(2f)), θx = 2·atan(h/(2f)); ratio only.
    pub fn fov_y_rad(&self) -> f32;
    pub fn fov_x_rad(&self) -> f32;
}

/// 投影类型。USD: `projection`。
/// Projection type.
pub enum Projection { Perspective, Orthographic }

/// 相机资产。局部轴：视线 −Z、上 +Y、右 +X（与 USD 一致，禁止照抄 glTF）。
/// Camera asset. Local axes: forward −Z, up +Y, right +X (same as USD).
pub struct CameraAsset {
    /// 稳定路径。
    /// Stable path.
    pub path: ScenePath,

    /// 位姿。视图矩阵 = 世界矩阵的逆。
    /// Pose; the view matrix is the inverse of the world matrix.
    pub xform: Animated<Xform>,

    /// 镜头。
    /// Lens.
    pub lens: Lens,

    /// 近/远裁剪面，米。默认 (0.1, 1000)。USD 回退是 (1, 1e6)，导出必须写实际值。
    /// Near/far clipping in meters, default (0.1, 1000). USD falls back to (1, 1e6).
    pub clipping: (f32, f32),

    /// 投影类型。
    /// Projection.
    pub projection: Projection,
}
```

| # | 条款 |
|---|---|
| 11.1 | **禁止**把 `fov_y` 存成原始字段；它**必须**由 `Lens` 派生 |
| 11.2 | 宽高比唯一来源是 `RenderSettings.resolution`；冲突时按分辨率裁，记 `usd.warn.aspect.mismatch` |
| 11.3 | 深度口径（反向 Z）是渲染器私有，**禁止**进场景数据或文件 |

## §12 出图

```rust
/// 出图设置。分辨率是宽高比的唯一来源。
/// Render settings. Resolution is the single source of aspect ratio.
pub struct RenderSettings {
    /// 使用的相机。USD: `rel camera`。
    /// Camera to render from.
    pub camera: Option<CameraId>,

    /// 像素分辨率 (宽, 高)。USD: `resolution`。
    /// Pixel resolution.
    pub resolution: (u32, u32),
}
```

## §13 场景根

```rust
/// 整个场景。树 + 池：节点表达层级，资产集中存放并被引用。
/// The whole stage: a tree plus pools.
pub struct Stage {
    /// 元数据。
    /// Metadata.
    pub meta: StageMeta,

    /// 节点表。不变式：拓扑序，`parent < self`。
    /// Node list; topologically ordered.
    pub nodes: Vec<Node>,

    /// 网格池。插入顺序 = 文件首次出现顺序，保证导出幂等。
    /// Mesh pool; insertion order follows first appearance for idempotent export.
    pub meshes: Vec<MeshAsset>,

    /// 材质池，按内容哈希去重。
    /// Material pool, deduplicated by content hash.
    pub materials: Vec<MaterialAsset>,

    /// 贴图池，按图像内容哈希去重。
    /// Texture pool, deduplicated by image content hash.
    pub textures: Vec<TextureAsset>,

    /// 灯池。
    /// Light pool.
    pub lights: Vec<LightAsset>,

    /// 相机池。
    /// Camera pool.
    pub cameras: Vec<CameraAsset>,

    /// 灯光链接集合。空 = 所有灯照所有物体。
    /// Light-link sets; empty means every light affects everything.
    pub light_sets: Vec<LightSet>,

    /// 出图设置。
    /// Render settings.
    pub render: RenderSettings,
}

/// 灯光链接：`lights` 只照亮 `targets`。
/// Light link: `lights` illuminate `targets` only.
pub struct LightSet { pub lights: Vec<LightId>, pub targets: Vec<NodeId> }
```

根布局（我们的约定，读写共用一组常量）：

```
/World
├── Looks      材质池
├── Assets     场景物体
├── Lights     灯
├── Cameras    相机
└── Render     RenderSettings
```

| # | 条款 |
|---|---|
| 13.1 | 五个分组名定义在 `constants.rs` 一处，**禁止**两处各写一遍字符串 |
| 13.2 | 不在五组内的节点按其路径原样写出 |
| 13.3 | 资产**必须**池化，节点只持 id；**禁止** `Rc`/`Arc`（场景是数据，不是对象图） |

## §14 诊断

```rust
/// 一条诊断。每条丢弃/降级/近似都必须产生一条，禁止静默。
/// One diagnostic. Every drop, downgrade or approximation must emit one.
pub struct Diagnostic {
    /// 级别。
    /// Severity.
    pub severity: Severity,

    /// 稳定码，只加不改，UI 与测试按它筛选。
    /// Stable code, append-only.
    pub code: &'static str,

    /// 人可读路径（不是句柄），如 `/World/Assets/Obj_000/Mesh`。
    /// Human-readable path, never a handle.
    pub path: String,

    /// 一句话原因，含关键数值。
    /// One-line reason including key numbers.
    pub detail: String,
}

pub enum Severity {
    /// 无法继续，返回 Err，不产生半个场景。
    /// Cannot continue; returns Err and never a half-built stage.
    Fatal,
    /// 局部坏，跳过该处继续。
    /// Locally broken; skip and continue.
    Recoverable,
    /// 合法但不支持，记录后继续。
    /// Legal but unsupported; record and continue.
    Ignored,
}
```

| # | 条款 |
|---|---|
| 14.1 | 每条诊断可定位到路径 + 属性 + 原因 |
| 14.2 | `code` 稳定，只加不改 |
| 14.3 | **禁止**任何「丢掉但不记录」的路径 |
| 14.4 | `Ignored` 必须 UI 可见（状态栏 + 可展开），只在日志里不算 |

## §15 装配态（派生，不是真值）

```rust
/// 渲染器只吃这份。由 Stage 单向派生，禁止回写、禁止成为真值。
/// The renderer consumes only this. Derived one-way from Stage.
pub struct DrawScene {
    /// 已 AoS 打包、已算世界矩阵、已折叠材质常量的绘制项。
    /// Draw items: AoS-packed, world transforms applied, material constants folded.
    pub draws: Vec<DrawItem>,

    /// GPU 灯参数（已按 normalize/exposure 折算）。
    /// GPU light parameters, resolved with normalize and exposure.
    pub lights: Vec<GpuLight>,

    /// 当前相机（视角矩阵 + 派生 FOV）。
    /// Active camera (view matrix plus derived FOV).
    pub camera: Camera,

    /// 环境贴图或纯色。
    /// Environment map or flat color.
    pub env: EnvBinding,
}
```

## §16 求值顺序（三棵树怎么配合）

```
1. 建树：nodes 拓扑排序（父先于子）
2. 一次前向遍历：算 W[i]、有效 visible、有效 purpose
3. 按 purpose + visible 过滤 → 候选绘制集
4. 每个候选：解析有效材质绑定（子集 > 自身 > 父链）
5. 材质图求值：贴图采样用第 channel 套 UV（缺则回退）
6. 产出 DrawScene
```

| # | 条款 |
|---|---|
| 16.1 | 第 2 步**必须**一次遍历完成三件事，禁止三次遍历（会不一致） |
| 16.2 | 第 3 步过滤**不允许**影响第 2 步结果（不可见节点的变换仍要算） |
| 16.3 | 第 4 步**必须**在装配层做，**禁止**在渲染器里查父链 |
| 16.4 | 第 5 步贴图采样**必须**遵守 `px[0] = V=0`，禁止翻 V |

## §17 不变式

| # | 不变式 | 检查时机 |
|---|---|---|
| J1 | `nodes[i].parent` 存在时必 `< i`（拓扑序、无环） | 构造 / 导入排序后 |
| J2 | 路径全舞台唯一且段名合法 | 插入时 |
| J3 | `face_vertex_indices[k] < points.len()` | 导入校验 |
| J4 | `values.len()` 与 `interpolation` 匹配：`Constant`=1、`Uniform`=面数、`Vertex`=点数、`FaceVarying`=Σcounts | 构造时 |
| J5 | `primvar.indices` 若存在，其值 `< values.len()` | 构造时 |
| J6 | `Animated::Samples.times` 严格递增 | 导入排序去重后 |
| J7 | 所有长度量单位是米 | 类型 + 第 1 类转换点 |
| J8 | 颜色全部线性（`ColorLinear`） | 类型系统 |
| J9 | `bounds` 覆盖所有 `points` | 构造时 |
| J10 | 资产只在池里，节点持 id | 类型系统 |
| J11 | 世界矩阵缓存与 `nodes` 同长 | 每次 update 后 |
| J12 | 有效可见性 = 父链与 | 前向遍历后 |
| J13 | 材质图无环、深度 ≤ 32、类型兼容 | 导入化简后 |
| J14 | 每个 Shader 有 `info:id`（读入时） | 解析时 |
| J15 | 一个 input 最多一个连接 | 解析时 |
| J16 | 绑定目标材质存在 | 解析后 |
| J17 | `Stage` 中无渲染器私有量（深度、BRDF 参数化、采样率） | 评审 + grep |
| J18 | `DrawScene` 不参与序列化 | 类型系统（无导出实现） |
| J19 | 原型路径存在且位于 `/World/Prototypes` 下 | 组合后 |
| J20 | `proto_indices[i] < prototypes.len()`；`proto_indices`/`positions`/`orientations`/`scales` 等长 | 构造 / 导入后 |
| J21 | `invisible_ids` 的每个值都是某个实例的 **id** | 构造时 |
| J22 | 集合成员路径存在（悬空成员已剔除） | 解析后 |
| J23 | 保留清单只增不减；bag 内无与建模字段同名的条目 | 每次编辑后 |
| J24 | sidecar 的内容哈希与当前 USD 文件一致 | 打开时 |
| J25 | 所有解析上限来自 `limits.rs` 一处常量，模块内无魔法数 | 评审 + `grep` |
| J26 | 外部字符串**永不进入执行路径**（无 GLSL 编译、无 dll 加载、无脚本求值） | 评审 + `grep` |
| J27 | 同一几何在任何两条出图路径上可见三角形集合相同（§29.2） | 单元测试 / 探针 |
| J28 | 灯表整表进路径；超上限必须显式声明，不许静默少灯（§29.3） | 评审 + 面板读数 |
| J29 | CPU / GPU 的像素差只落在 §29.4 白名单内（§29.4） | 探针逐点对账 |

## §18 USD 属性对照

| 我们的字段 | 类型 | USD 属性 | 换算 / 注意 |
|---|---|---|---|
| `meta.up` | `UpAxis` | `upAxis` | 恒 `"Z"` |
| `meta.meters_per_unit` | `f32` | `metersPerUnit` | 恒 `1.0`；USD 回退 0.01 |
| `meta.time_codes_per_second` | `f64` | `timeCodesPerSecond` | — |
| `meta.default_prim` | `ScenePath` | `defaultPrim` | 恒 `World` |
| `Node.path` | `ScenePath` | `SdfPath` | 段名 `[A-Za-z_][A-Za-z0-9_]*` |
| `Node.parent` | `Option<u32>` | prim 层级 | 拓扑序 |
| `Node.xform.translate` | `Vec3` | `xformOp:translate` | 米 |
| `Node.xform.rotate_deg` | `Vec3` | `xformOp:rotateXYZ` | 度；`R = Rz·Ry·Rx` |
| `Node.xform.scale` | `Vec3` | `xformOp:scale` | — |
| — | — | `xformOpOrder` | `["translate","orient","scale"]` |
| reset 语义 | — | `!resetXformStack!` | 切断父继承 |
| `Node.visible` | `Visibility` | `visibility` | `inherited` / `invisible` |
| `Node.purpose` | `Purpose` | `purpose` | 四值，最近 authored 继承 |
| `Node.kind` | `Option<Kind>` | `kind` | 只在有值时写 |
| `Node.bindings` | `Binding` | `rel material:binding` + `MaterialBindingAPI` + `bindingStrength` | 关系，不是字段 |
| `topology.face_vertex_counts` | `Vec<u32>` | `faceVertexCounts` | `int[]` |
| `topology.face_vertex_indices` | `Vec<u32>` | `faceVertexIndices` | `int[]` |
| `primvars["points"]` | `Point3` | `points` | 米 |
| `primvars["normals"]` | `Normal3` | `normals` | 带 `interpolation` |
| `primvars["st"]` / `["st1"]` | `TexCoord2` | `primvars:st` / `:st1` | 左下原点，**不翻 V** |
| `primvar.indices` | `Vec<u32>` | `primvars:st:indices` | 独立索引 |
| `bounds` | `Bounds3` | `extent` | `float3[2]`，米 |
| `orientation` | `Orientation` | `orientation` | `rightHanded` 默认 |
| `double_sided` | `bool` | `doubleSided` | — |
| `subdivision` | `Subdivision` | `subdivisionScheme` | 只完整支持 `none` |
| `Sphere.radius` | `f32` | `UsdGeomSphere.radius` | 直传 |
| `Cube.half` | `f32` | `UsdGeomCube.size` | `size = 2·half` |
| `Plane.half` | `Vec2` | `UsdGeomPlane{width,length}` | `width=2h.x`、`length=2h.y`、`axis="Z"` |
| `Cylinder`/`Cone`/`Capsule` | — | 同名 schema | `axis = "Z"` |
| `Subset.indices` | `Vec<u32>` | `GeomSubset.indices` | `elementType="face"`、`familyName="materialBind"` |
| `Surface.diffuse_color` | `Source` | `inputs:diffuseColor` | 线性 |
| `Surface.metallic` | `Source` | `inputs:metallic` | — |
| `Surface.roughness` | `Source` | `inputs:roughness` | α = r² |
| `Surface.specular_color` | `Source` | `inputs:specularColor` | `F0 = 0.08·s` |
| `Surface.use_specular_workflow` | `bool` | `inputs:useSpecularWorkflow` | — |
| `Surface.clearcoat` / `_roughness` | `Source` | `inputs:clearcoat` / `:clearcoatRoughness` | — |
| `Surface.ior` | `Source` | `inputs:ior` | 默认 1.5 |
| `Surface.opacity` | `Source` | `inputs:opacity` | **不是** transmit |
| `Surface.opacity_threshold` | `Source` | `inputs:opacityThreshold` | — |
| `Surface.normal` | `Option<Source>` | `inputs:normal` | 需切线 |
| `Surface.occlusion` | `Source` | `inputs:occlusion` | — |
| `Surface.occlusion_strength` | `Source` | —（`customData`） | 无标准输入 |
| `Surface.displacement` | `Option<Source>` | `inputs:displacement` | 只存不拓 |
| `Surface.emissive_color` / `_strength` | `Source` | `inputs:emissiveColor` / `:emissiveStrength` | — |
| `TextureAsset.path` | `AssetPath` | `UsdUVTexture.inputs:file` | 相对 |
| `TextureAsset.space` | `ColorSpace` | `sourceColorSpace` | 法线等必须 `raw` |
| `TextureAsset.wrap` | `[WrapMode;2]` | `wrapS` / `wrapT` | 四档 |
| `TextureAsset.scale` / `bias` | `f32` | `inputs:scale` / `:bias` | — |
| `UvTransform` | — | `UsdTransform2D` | 绕原点，须折算 τ |
| `UvTransform.channel` | `u8` | `UsdPrimvarReader_float2.inputs:varname` | 哪套 UV |
| 材质求值入口 | `Surface` | `Material.outputs:surface` 的连接 | — |
| 材质接口输入 | — | `Material.inputs:*` | P1 |
| `LightKind::Distant` | — | `DistantLight` | `angle` 默认 0.53 |
| `LightParams::Distant.angle_deg` | `f32` | `inputs:angle` | 角直径，度 |
| `LightKind::Sphere` | — | `SphereLight` | `radius` 是发光半径 |
| `LightParams::Sphere.radius` | `f32` | `inputs:radius` | 发光球半径（米），不是衰减参考半径 |
| `LightParams::Sphere.treat_as_point` | `bool` | `inputs:treatAsPoint` | 点光源开关 |
| `LightKind::Rect` / `Disk` / `Cylinder` | — | `RectLight` / `DiskLight` / `CylinderLight` | — |
| `LightParams::Rect.width` / `.height` | `f32` | `inputs:width` / `inputs:height` | 全长（米） |
| `LightParams::Disk.radius` | `f32` | `inputs:radius` | 圆盘半径（米） |
| `LightParams::Cylinder.radius` / `.height` | `f32` | `inputs:radius` / `inputs:height` | 半径 / 全长（米） |
| `LightKind::Dome` | — | `DomeLight` | 极轴 `+Z` |
| `LightParams::Dome.texture` | `Option<TextureId>` | `inputs:texture:file` | `asset` 路径，取 `stage.textures`；无贴图不写 |
| `LightParams::Dome.color` | `ColorLinear` | `inputs:color`（基类） | 不再写自造 `geom23:domeColor`；旧名兼容读取并记 `usd.warn.light.legacy` |
| `LightAsset.intensity` | `Animated<f32>` | `inputs:intensity` | 看 `normalize` |
| `LightAsset.exposure` | `f32` | `inputs:exposure` | 乘 2^e |
| `LightAsset.normalize` | `bool` | `inputs:normalize` | 相对 / 物理 |
| `Shaping.cone_angle_deg` | `f32` | `shaping:cone:angle` | **半角**，默认 90 |
| `Shaping.cone_softness` | `f32` | `shaping:cone:softness` | — |
| `Shaping.focus` | `Option<f32>` | `shaping:focus` | 聚焦距离（可选） |
| `Lens.focal_length` | `f32` | `focalLength` | 单位 = 场景单位/10 |
| `Lens.h_aperture` / `v_aperture` | `f32` | `horizontalAperture` / `verticalAperture` | 20.955 / 15.29 |
| `Lens.h_offset` / `v_offset` | `f32` | `horizontalApertureOffset` / `verticalApertureOffset` | — |
| `CameraAsset.clipping` | `(f32,f32)` | `clippingRange` | 米；回退 (1,1e6) |
| `CameraAsset.projection` | `Projection` | `projection` | — |
| `RenderSettings.camera` | `Option<CameraId>` | `rel camera` | — |
| `RenderSettings.resolution` | `(u32,u32)` | `resolution` | 宽高比唯一来源 |
| `Animated<T>` | — | `timeSamples` | 时间码，严格递增 |
| `meta.frames_per_second` | `f64` | `framesPerSecond` | 与 `timeCodesPerSecond` 通常相等 |
| `Layer.path` / `Layer.sublayers` | — | `subLayers` | 前面更强；`subLayerOffsets` 折算时间 |
| `Layer.offset` | `LayerOffset` | `subLayerOffsets` | `out = offset + scale × in` |
| `Arc{Reference}` | — | `references` | `@asset@<prim>` + `arc offset` |
| `Arc{Payload}` | — | `payload` | 我们立即加载全量 |
| `Arc{Inherit}` | — | `inherits` | `class` prim 不产节点 |
| `Arc{Variant}` | — | `variantSet` + `variantSelections` | 缺省取第一个变体 |
| `Provenance` | — | 不导出 | 可选写 `customData` 作调试 |
| `Instancing::Prim` | — | `instanceable = true` | 原型在 `/World/Prototypes` |
| `Instancer.prototypes` | `Vec<NodeId>` | `rel prototypes` | 次序即 `protoIndices` 取值域 |
| `Instancer.proto_indices` | `Vec<u32>` | `protoIndices` | `int[]` |
| `Instancer.positions` | `Vec<Point3>` | `positions` | `point3f[]`，米 |
| `Instancer.orientations` | `Vec<[f32;4]>` | `orientations` | `quatf[]`，`(w,x,y,z)`，归一 |
| `Instancer.scales` | `Vec<Vector3>` | `scales` | `float3[]`，缺省 `(1,1,1)` |
| `Instancer.ids` | `Option<Vec<i64>>` | `ids` | `int64[]`；缺省 = 下标且不写 |
| `Instancer.invisible_ids` | `Vec<i64>` | `invisibleIds` | 是 **id** 不是下标 |
| `Collection.includes` | `Vec<CollectionRef>` | `collection:<n>:includes` + `prepend apiSchemas = ["CollectionAPI:<n>"]` | 平铺路径数组，语义并集 |
| `Collection.excludes` | `Vec<CollectionRef>` | `collection:<n>:excludes` | 同上 |
| `Collection.expand_includes` | `bool` | `collection:<n>:expandIncludes` | 与 `includeRoot` 成对读写 |
| `Collection.include_root` | `bool` | `collection:<n>:includeRoot` | — |
| `Collection{name:"lightLink"}` | — | `CollectionAPI:lightLink` | 取代旧 `LightSet` |
| `UnknownAttr.name` / `.type_name` | `Token` / `TypeName` | 任意属性名及其原串类型 | 原样写回 |
| `UnknownAttr.interpolation` | `Option<Interpolation>` | primvar 的 `interpolation` | 仅有 primvar |
| `Meta.asset_info` | `Vec<(Token, UnknownValue)>` | `assetInfo` | 字典，键序保留 |
| `Meta.hidden` | `bool` | `hidden` | — |
| `Meta.display_name` | `Option<Arc<str>>` | `displayName` | — |
| `Meta.documentation` | `Option<Arc<str>>` | `documentation` | — |
| `ApiSchema.name` / `.known` | `Token` / `bool` | `apiSchemas`（追加项） | 不认识的也原样保留 |
| `BakePolicy` | — | 采样生成参数 | **不进文件**，只指导导出 |
| `Sidecar` | — | 不导出 | 同目录 `x.geom23.json` |

## §19 验收

| 测试 | 断言 |
|---|---|
| `tree_is_topo_ordered` | 导入乱序文件后 `parent < self` 恒成立 |
| `world_matrix_matches_usd` | 三层父链 + 非均匀缩放与 usdview 一致（1e-6） |
| `reset_xform_stack_cuts_parent` | 含 `!resetXformStack!` 的节点不含父变换 |
| `op_order_is_data` | 交换 `scale`/`translate` 顺序后结果不同 |
| `rotation_sign_consistency` | 三轴 90° 循环正确 |
| `normal_under_nonuniform_scale` | `scale=(1,1,4)` 下法线与解析值一致 |
| `visibility_inherits` | 父 `invisible` ⇒ 子不可见 |
| `purpose_nearest_authored` | 祖先 `proxy`、子未 authored ⇒ 子为 `proxy` |
| `nodraw_when_invisible` | 不可见节点不进 DrawScene，但变换仍被算 |
| `material_graph_rewires` | 贴图 → 颜色 → 表面 三级图化简成 `Source` 树 |
| `graph_cycle_rejected` | 环图 ⇒ 回退常量 + 诊断 |
| `input_single_connection` | 两连接指同一 input ⇒ 取第一条 + 诊断 |
| `binding_subset_wins` | 子集绑定覆盖整体绑定 |
| `binding_strength` | 强绑定覆盖更弱的后代绑定 |
| `alpha_is_roughness_squared` | `r=0.5` ≡ `α=0.25` |
| `st_never_flipped` | UV 进出不变 |
| `image_row0_is_bottom` | `px[0]` 为 V=0 |
| `cube_size_is_twice_half` | `half=1 → size=2` |
| `plane_axis_is_z` | 导出含 `axis="Z"` |
| `sphere_radius_not_in_matrix` | 半径在参数里，矩阵是纯 TRS |
| `light_emits_along_minus_z` | 四类灯导出后方向一致 |
| `cone_angle_is_half_angle` | `angle=30, softness=0` ⇒ 内=外=30° |
| `focal_length_roundtrip` | `f=50,v=15.29 → 17.41° → 50`（1e-3） |
| `opacity_is_not_transmit` | 导出无 `opacity`，有 `customData` |
| `facevarying_roundtrip` | 逐面角 UV 相等 |
| `roundtrip_bit_identical` | 两次导出字节相同 |
| `no_silent_drop` | 带蒙皮 + 时间采样的文件两类码都出现 |
| `instance_arrays_equal_length` | 五条数组长度不一致 ⇒ Fatal |
| `instancer_roundtrip` | 1e4 实例导出再导入，`protoIndices`/`positions` 相等，文件 < 2 MB |
| `instance_override_rejected` | 实例内部单独绑材质 ⇒ `usd.err.instance.override` |
| `invisible_ids_are_ids` | `ids=[100,200]`、`invisibleIds=[200]` ⇒ 第二个不可见 |
| `nested_instancer_degraded` | instancer 套 instancer ⇒ 展开一层 + 诊断 |
| `collection_light_link` | `lightLink` 往返后被照物集合一致 |
| `collection_expand_includes` | 引用父 prim + `expandIncludes=true` ⇒ 子 prim 全进集合 |
| `collection_stale_member` | 成员路径不存在 ⇒ 剔除 + `usd.warn.collection.stale` |
| `bag_roundtrip_bit_identical` | 未建模属性 + `customData` 往返字节一致 |
| `bag_conflict_known_wins` | bag 与建模字段同名 ⇒ 建模字段赢 + 一条诊断 |
| `bag_clamped_not_fatal` | 超限 bag ⇒ `usd.warn.bag.clamped`，其余照常 |
| `composition_flatten` | 三层 reference + 一层 sublayer 展平后节点数正确 |
| `variant_default_first` | 未选变体 ⇒ 取第一个 + 诊断 |
| `sublayer_time_offset` | `offset=100` ⇒ 采样整体平移 100 |
| `meters_per_unit_conflict` | 子层 0.01 ⇒ 几何按 100 倍换算 |
| `composition_cycle_fatal` | A↔B 互相 reference ⇒ Fatal |
| `usd_z_up_no_axis_convert` | 全程 `upAxis="Z"`，导出不含任何轴交换 |
| `wave_baked_dense_enough` | 1 Hz 正弦在 30 fps 下每周期 ≥ 16 点 |
| `undersampled_is_reported` | 采样不足 ⇒ `usd.warn.anim.undersampled` |
| `frames_vs_timecodes_mismatch` | `tps=24, fps=30` 两个值都保留 + 诊断 |
| `layer_offset_folded_on_import` | 弧时间偏移已在导入时折算，运行时不带偏移 |
| `animated_points_degraded` | 带变形的 `points` 采样 ⇒ 取首帧 + `usd.warn.geom.animated` |
| `animated_shader_input_degraded` | 材质 input 有采样 ⇒ 取首帧 + 诊断 |
| `sidecar_hash_mismatch` | sidecar 哈希不符 ⇒ 不加载 + 诊断 |
| `sidecar_missing_ok` | 只有 `usda` ⇒ 正常打开，取默认 |
| `edge_pick_reparsed_by_points` | 边选择存点对，重导入后能命中 |
| `unsupported_geom_preserved` | `Points` prim 往返仍在，类型名不变 |
| `ocio_recorded_not_applied` | `colorConfiguration` 保留，UI 标「未应用」 |
| `no_build_script_network` | 断开网络 `cargo build --offline` 成功 |
| `limits_from_one_file` | 所有上限只来自 `limits.rs`，模块内无字面量 |
| `huge_array_rejected` | 声明 1e9 元素的 `faceVertexIndices` ⇒ `usd.err.security.limit`，不 OOM |
| `deep_composition_rejected` | 65 层 reference 链 ⇒ Fatal，不爆栈 |
| `usdz_zip_slip_rejected` | 含 `../../etc/passwd` 条目 ⇒ 拒绝 + 安全码 |
| `zip_bomb_rejected` | 压缩比 200:1 ⇒ 拒绝 |
| `absolute_asset_rejected` | `@C:\x.png@` / `/etc/x.png` ⇒ 不当贴图加载，保留字符串 + 诊断 |
| `source_code_never_executed` | `info:sourceCode` 含 GLSL ⇒ 只进 bag，不编译 |
| `plugin_manifest_ignored` | 文件旁放 `plugInfo.json` ⇒ 不加载 |
| `nan_timecode_rejected` | `timeSamples` 含 `NaN` / `Inf` ⇒ Fatal |
| `double_sided_keeps_the_same_visible_set_on_every_path` | 同网格同机位，`doubleSided` 真假两态各跑 A/B/C/D，可见三角形集合相等 |
| `lamp_table_is_whole_and_caps_are_loud` | 3 盏灯进路径：要么全算，要么产生「N 盏里算了 M 盏」读数，不许静默少灯 |
| `no_progress_is_distinct_from_done` | 「无进度」档与「完成」不同值；中途档 `0 < p < 1` |

## §20 保留清单（不认识也不许丢）

一条原则：**读进来的每一份数据，只有三种结局——被字段建模、进保留清单、Fatal。没有第四种。**

| 情形 | 结局 | 例子 |
|---|---|---|
| 我们建了模 | 进对应字段 | `points` / `xformOp:rotateXYZ` / `inputs:roughness` |
| 合法但不认识 | 进 `UnknownAttr` / `Meta.other` / `ApiSchema`，**原样写回** | `primvars:custom_ao`、`assetInfo.version`、`PhysicsCollisionAPI` |
| 破坏一致性 | Fatal，不产半成品 | 数组长度不符、路径非法、弧循环 |

```rust
// ============================================================================
// 保留清单 / Preservation bag
// 建了模的走字段，没建模的走这里；两者都不许「读进来就算了」。
// Modeled data goes into fields; everything else goes here. Nothing is dropped.
// ============================================================================

/// USD 值类型名的原样字符串（`float3[]`、`token`、`matrix4d` …）。
/// 不解析、不归一化、不改写——`float3` 与 `vector3f` 语义不同，改了就错。
/// Verbatim USD value type name; never parsed, normalized or rewritten.
pub struct TypeName(pub Arc<str>);

/// 任意 USD 值。必须装得下 USD 的全部基础与复合值；装不下就是丢数据。
/// Any USD value. Must hold every USD scalar and composite value; failing to is data loss.
pub enum UnknownValue {
    Bool(bool),
    Int(i32),
    Int64(i64),
    Half(f16),
    Float(f32),
    Double(f64),
    /// 字符串。`Arc<str>` 以免大段 `documentation` 被复制。
    /// String, shared to avoid copying long `documentation` blobs.
    String(Arc<str>),
    Token(Token),
    /// 资源路径。绝对路径也保留（只记诊断），不许静默改写。
    /// Asset path; absolute paths are kept verbatim with a diagnostic.
    Asset(AssetPath),
    Vec2f([f32; 2]),
    Vec3f([f32; 3]),
    Vec4f([f32; 4]),
    Vec2d([f64; 2]),
    Vec3d([f64; 3]),
    Vec4d([f64; 4]),
    Mat2d([f64; 4]),
    Mat3d([f64; 9]),
    Mat4d([f64; 16]),
    /// 四元数 `(w, x, y, z)`，与 USD `quatf/quatd` 同序。
    /// Quaternion `(w, x, y, z)`, same order as USD.
    Quatf([f32; 4]),
    Quatd([f64; 4]),
    TimeCode(f64),
    Path(ScenePath),
    /// 数组。元素类型由 `TypeName` 的 `[]` 后缀决定，这里不重复存。
    /// Array; the element type lives in the `[]` suffix of `TypeName`.
    Array(Vec<UnknownValue>),
    /// 字典（`customData` / `assetInfo` / 元数据）。键序保留。
    /// Dictionary; key order preserved.
    Dict(Vec<(Token, UnknownValue)>),
    /// 装不进上面任何一支时的原文片段（只写不读）。
    /// Raw usda text when nothing else fits; write-only.
    Opaque(Arc<str>),
}

/// 一条没建模的属性。
/// One unmodeled property.
pub struct UnknownAttr {
    /// 属性名，命名空间原文保留：`primvars:foo`、`inputs:roughness`、`xformOp:translate`。
    /// Property name with its namespace verbatim.
    pub name: Token,

    /// USD 类型名，含 `[]` 后缀。
    /// USD type name including any `[]` suffix.
    pub type_name: TypeName,

    /// 语义角色（能认出就填，供法线变换等使用；认不出填 `None`）。
    /// Semantic role when recognizable; `None` otherwise.
    pub role: Option<Role>,

    /// 仅 primvar 有：插值域。非 primvar 一律 `None`。
    /// Interpolation domain, primvars only.
    pub interpolation: Option<Interpolation>,

    /// 值或时间采样。`Const` 表示文件里没有 `timeSamples`。
    /// Value or samples; `Const` means no `timeSamples` was authored.
    pub value: Animated<UnknownValue>,

    /// 属性自身的元数据（`customData`、`displayName`、`hidden`、`documentation` …）。
    /// Property metadata.
    pub metadata: Vec<(Token, UnknownValue)>,
}

/// 一个 applied API schema。`name` 含实例名：`CollectionAPI:lightLink`。
/// An applied API schema; `name` includes the instance name.
pub struct ApiSchema {
    pub name: Token,

    /// 是否由我们的代码 apply（`true` = 认识；`false` = 只保留、不理解）。
    /// Whether we understand it; `false` means preserved but not interpreted.
    pub known: bool,
}

/// prim 级元数据。四个高频项单独建字段，其余全进 `other`。
/// Prim metadata: four frequent keys get fields, everything else goes to `other`.
pub struct Meta {
    /// USD: `displayName`。
    /// Display name.
    pub display_name: Option<Arc<str>>,

    /// USD: `documentation`。
    /// Documentation string.
    pub documentation: Option<Arc<str>>,

    /// USD: `hidden`（UI 可见性，与 `visibility` **不是一回事**）。
    /// Hidden in UI; distinct from `visibility`.
    pub hidden: bool,

    /// USD: `assetInfo`（`name` / `version` / `identifier` 等）。
    /// Asset info dictionary.
    pub asset_info: Vec<(Token, UnknownValue)>,

    /// 其余元数据，含 `customData`。键序保留。
    /// Remaining metadata including `customData`; order preserved.
    pub other: Vec<(Token, UnknownValue)>,

    /// 未建模的属性。
    /// Unmodeled properties.
    pub attrs: Vec<UnknownAttr>,
}

/// 一个 prim 的保留清单：元数据 + 未建模属性 + applied schema。
/// Preservation bag for one prim.
pub struct Bag {
    pub meta: Meta,
    pub schemas: Vec<ApiSchema>,
}
```

| # | 条款 |
|---|---|
| 20.1 | **三不丢**：未建模属性、未建模元数据、未知 `typeName` 的 prim，一律进 bag 且原样写回 |
| 20.2 | 写回顺序 = 读入顺序（属性与元数据都按位置比较；顺序变了 diff 全是噪音） |
| 20.3 | `TypeName` 用原字符串，**禁止**归一化（`float3` 不许写回成 `vector3f`） |
| 20.4 | `UnknownValue` 必须覆盖 USD 全部基础/复合值；覆盖不了的落 `Opaque` 原文，不许猜成近似类型 |
| 20.5 | bag **只增不减**：任何编辑操作都不许删 bag 条目（除用户显式「清理未知数据」） |
| 20.6 | bag 不参与求值、不进 `DrawScene`、不受 §17 除 J23 外的任何不变式约束 |
| 20.7 | bag 与建模字段撞名：建模字段赢 + `usd.warn.bag.conflict`，**禁止**两处都写 |
| 20.8 | 上限：单 prim 属性 4096 条、单数组 1e6 元素、整包 32 MB；超限截断 + `usd.warn.bag.clamped` |
| 20.9 | 进 bag 的时间采样保留原 `interp`（`held` 不许被改成线性） |
| 20.10 | bag 里的 `xformOp:*` 不参与变换求值（变换只认 `Xform`），但写回时必须原样带出 |
| 20.11 | `displayName` / `documentation` / `hidden` / `assetInfo` 有专字段，不许重复进 `other` |
| 20.12 | 未理解的 `apiSchemas` 项必须写回原串，**禁止**因为我们不认识就删掉 |

## §21 组合与层

**读**：多文件、多弧 → 展平成一棵树，保留来源。**写**：永远单层单文件，不产生任何弧。

```rust
// ============================================================================
// 层与组合 / Layers and composition
// 读：多文件 + 多弧 → 展平成一棵树，保留 provenance。
// 写：永远单层，不写 reference / payload / variant / sublayer。
// Read: many files and arcs → one flattened tree with provenance.
// Write: always a single layer; never emits any arc.
// ============================================================================

/// 一个物理文件（`usda` / `usdc` / `usdz` 里的一个层）。
/// One physical file: a layer inside usda / usdc / usdz.
pub struct Layer {
    /// 文件路径。顶层层可绝对；子层相对顶层层所在目录。
    /// File path. The root layer may be absolute; sublayers are relative to it.
    pub path: AssetPath,

    /// 子层，按声明顺序。**前面的更强**。
    /// Sublayers in declaration order; earlier entries are stronger.
    pub sublayers: Vec<LayerId>,

    /// 该层的时间映射，来自 `subLayerOffsets`。
    /// Time mapping from `subLayerOffsets`.
    pub offset: LayerOffset,

    /// 该层是否 authored 过 `def`（纯 `over` 层不产生新 prim）。
    /// Whether the layer has any `def`; pure `over` layers create no prims.
    pub has_defs: bool,
}

/// 时间映射：`out = offset + scale × in`。
/// Time mapping: out = offset + scale × in.
pub struct LayerOffset {
    pub offset: f64,
    pub scale: f64,
}

/// 组合弧种类。强度顺序见 21.1。
/// Composition arc kinds; strength order in 21.1.
pub enum ArcKind {
    Local,
    Inherit,
    Variant,
    Reference,
    Payload,
    Specialize,
}

/// 一条弧。`asset == None` 表示同一文件内的内部弧。
/// One arc; `asset == None` means an internal arc.
pub struct Arc {
    pub kind: ArcKind,

    /// 外部文件；`None` = 本文件内。
    /// External file; `None` means within this file.
    pub asset: Option<AssetPath>,

    /// 目标 prim 路径。
    /// Target prim path.
    pub prim: ScenePath,

    /// 目标的时间偏移。
    /// Time offset applied to the target.
    pub offset: LayerOffset,

    /// 仅变体弧有：`(变体集名, 选中项)`。
    /// Variant arcs only: (set name, chosen variant).
    pub variant: Option<(Token, Token)>,
}

/// 节点的来源。只读；默认不导出（可选写 `customData` 作调试）。
/// Provenance of a node. Read-only; not exported except as optional debug data.
pub struct Provenance {
    /// 首次定义该 prim 的层。
    /// Layer that first defined the prim.
    pub layer: AssetPath,

    /// 该层里的原始路径（展平后可能已改名）。
    /// Original path in that layer; may differ after flattening.
    pub prim: ScenePath,

    /// 从根到本 prim 的弧链，按强弱顺序。
    /// Arc chain from root, strongest first.
    pub arcs: Vec<Arc>,

    /// 被多少个更强层用 `over` 改写过。
    /// How many stronger layers overrode it with `over`.
    pub overrides: u32,
}
```

| # | 条款 |
|---|---|
| 21.1 | 强度 **LIVRPS**：Local > Inherits > Variant > Reference > Payload > Specialize；同类多条按 authored 顺序，**前面的更强** |
| 21.2 | 读策略：**全展平**。payload 也立即加载（不做延迟/卸载），记 `usd.info.payload.loaded` |
| 21.3 | 变体：未 authored 选择时取该 `variantSet` 的**第一个**变体，记 `usd.info.variant.defaulted`；选择结果进 sidecar，不写回 USD |
| 21.4 | `over` 只改属性/元数据/关系，不改 prim 类型与子结构；找不到 `def` 的 `over` 丢弃 + `usd.warn.over.orphan` |
| 21.5 | `class` prim 不产生节点，只作 `inherits` 来源 |
| 21.6 | 属性冲突**逐属性**按最强 authored 值取；弱值整条不参与，**禁止**逐分量混合 |
| 21.7 | 弧上的 `LayerOffset` 在**导入时**折进采样时间（`t_out = offset + scale × t_in`），运行时不再带偏移 |
| 21.8 | `metersPerUnit` 冲突以**最强层**为准；子层不同则该层几何按比值换算，**禁止**忽略 |
| 21.9 | `upAxis` 冲突按 §1 在导入时转一次；导出恒 `Z` |
| 21.10 | `instanceable = true` 的 prim 按原型读入（见 §22），不展开成 N 份 |
| 21.11 | 弧循环必须检测，深度上限 64，超限 Fatal（`usd.err.composition.depth`） |
| 21.12 | 指向不存在 prim 的弧：忽略该弧 + `usd.warn.arc.missing` |
| 21.13 | 导出**永远单层单文件**，必写 `defaultPrim` / `upAxis` / `metersPerUnit`；不写任何弧 |
| 21.14 | 导出前若 `Provenance.arcs` 非空，记 `usd.info.composition.flattened`——引用关系一旦导出就没了，必须让用户知道 |

`Stage` 的增量字段（不改 §13 的定义，全部可选、默认为空）：

| 新字段 | 类型 | 何时非空 |
|---|---|---|
| `layers` | `Vec<Layer>` | 读入后、导出前存在；是来源记录，不是真值 |
| `collections` | `Vec<(NodeId, Collection)>` | 有任一集合时（见 §22） |
| `instancers` | `Vec<Instancer>` | 有点实例器时（见 §22） |
| `bag` | `Vec<(ScenePath, Bag)>` | 有不认识的舞台级元数据或属性时 |
| `bake` | `Option<BakePolicy>` | 导出前由 UI 给出；**不进文件**（见 §23） |

**我们项目里这一层缺什么**：

| 需求 | USD 的做法 | 我们现在 | 缺口 |
|---|---|---|---|
| 同一资产多处摆放 | `reference` + `instanceable` | 复制节点 | §22 |
| 多人分层编辑 | `sublayer` + EditTarget | `collab_server` 的 `snapshot.rs` 是整树快照 | 未建模 |
| 资产库版本 | `assetInfo.version` + `payload` | 无 | §20 `asset_info` |
| 颜色/尺寸变体 | `variantSet` | 无 | 读时取默认 |
| 原生保存格式 | — | `.geom23` 只做过性能预算 | §24：原生 = `usda` + sidecar |

## §22 实例与集合

**实例不是优化，是语义**：一处声明 N 个摆放，文件里就只有一份。用完就展开成 N 个 prim，文件体积和 diff 都会炸。

```rust
// ============================================================================
// 实例化 / Instancing
// 两种形态 USD 都有标准表达；用「复制节点」代替是禁止的。
// Two standard forms; duplicating nodes instead is forbidden.
// ============================================================================

/// 实例化方式。
/// Instancing form.
pub enum Instancing {
    /// 单 prim 实例：`instanceable = true`，原型在同文件内。
    /// Single-prim instance with an internal prototype.
    Prim {
        /// 原型路径，必须落在 `/World/Prototypes` 下。
        /// Prototype path; must live under `/World/Prototypes`.
        prototype: ScenePath,
    },

    /// 点实例器：一处声明 N 个实例。
    /// Point instancer: N instances declared in one place.
    Instancer(InstancerId),
}

/// 点实例器。除 `invisible_ids` 外，所有数组等长 = 实例数。
/// Point instancer. All arrays except `invisible_ids` have the instance count.
pub struct Instancer {
    pub path: ScenePath,

    /// 原型节点列表，次序即 `proto_indices` 的取值域。USD: `rel prototypes`。
    /// Prototype list; order defines the range of `proto_indices`.
    pub prototypes: Vec<NodeId>,

    /// 每个实例用哪个原型，值必须 `< prototypes.len()`。USD: `protoIndices`。
    /// Prototype index per instance; must be < prototypes.len().
    pub proto_indices: Vec<u32>,

    /// 位置，实例器局部空间，米。USD: `positions`（`point3f[]`）。
    /// Positions in meters, instancer-local.
    pub positions: Animated<Vec<Point3>>,

    /// 朝向，四元数 `(w, x, y, z)`，必须归一；缺省全为单位四元数。
    /// Orientations as normalized quaternions (w,x,y,z); identity by default.
    pub orientations: Animated<Vec<[f32; 4]>>,

    /// 缩放，缺省全 `(1,1,1)`。变换顺序：先缩放、再旋转、再平移。
    /// Scales, default (1,1,1). Order: scale → rotate → translate.
    pub scales: Animated<Vec<Vector3>>,

    /// 稳定 id，缺省 = 下标且导出不写。USD: `ids`（`int64[]`）。
    /// Stable ids; default to the index and are not written.
    pub ids: Option<Vec<i64>>,

    /// 被隐藏的实例 **id**（不是下标）。USD: `invisibleIds`（`int64[]`）。
    /// Hidden instance **ids**, not indices.
    pub invisible_ids: Vec<i64>,
}

// ============================================================================
// 集合 / Collections
// USD 里「一组 prim」的标准写法；灯链接、材质集合、渲染可见集共用它。
// The standard way to name a set of prims; shared by light links, material
// collections and render visibility.
// ============================================================================

/// 集合成员。三种形态对应 USD 的三种 target。
/// Collection member; three forms matching USD targets.
pub enum CollectionRef {
    /// 整个 prim。子树是否算成员由 `expand_includes` 决定。
    /// A whole prim; the subtree joins only when `expand_includes` is set.
    Prim(ScenePath),

    /// 属性路径（`prim.attr`）。
    /// A property path.
    Property(ScenePath),

    /// 元素级子集（我们只在材质绑定上用）。
    /// Element-level subset, used only for material binds.
    Subset { prim: ScenePath, subset: Token },
}

/// 标准集合。`name` 同时是 `CollectionAPI` 的实例名。
/// Standard collection; `name` is the CollectionAPI instance name.
pub struct Collection {
    /// 实例名：`lightLink` / `shadowLink` / `materialBind` / `renderVisibility`。
    /// Instance name.
    pub name: Token,

    /// 包含关系。**平铺路径数组，语义是并集**——不是矩阵、不是交集。
    /// Includes: a flat path array, union semantics. Not a matrix, not an intersection.
    pub includes: Vec<CollectionRef>,

    /// 排除关系，语义同上；最终成员 = 展开(includes) − 展开(excludes)。
    /// Excludes with the same semantics; members = expand(includes) − expand(excludes).
    pub excludes: Vec<CollectionRef>,

    /// 是否把 `Prim` 引用递归展开到子 prim。USD: `expandIncludes`。
    /// Whether `Prim` references expand into the subtree.
    pub expand_includes: bool,

    /// 是否把集合所有者自身算作成员。USD: `includeRoot`。
    /// Whether the collection owner itself is a member.
    pub include_root: bool,
}
```

| # | 条款 |
|---|---|
| 22.1 | 原型**必须**在 `/World/Prototypes` 下；导出时 `prototypes` 关系指向它 |
| 22.2 | 实例节点的变换由实例自身给；原型内部层级照常累乘，**禁止**把实例位置写进原型 |
| 22.3 | 材质绑定跟随原型；实例内部署单独绑定 = 错误（`usd.err.instance.override`） |
| 22.4 | `proto_indices` / `positions` / `orientations` / `scales` 必须等长，不等长 Fatal |
| 22.5 | `orientations` 必须归一；零四元数按单位四元数处理 + 诊断 |
| 22.6 | `invisible_ids` 是 **id 域**，**禁止**拿下标塞进去 |
| 22.7 | `ids` 必须唯一；缺省 = 下标，导出时**不写** |
| 22.8 | 组合顺序 `T(position) · R(orientation) · S(scale)`，再乘实例器自身世界矩阵 |
| 22.9 | 上万实例**必须**保留 instancer，**禁止**展平成 N 个 Mesh prim |
| 22.10 | 嵌套 instancer 降级：展开一层 + `usd.warn.instance.nested` |
| 22.11 | `Stage` 里一个 instancer 一个节点；`DrawScene` 里才展开成 N 个 draw item |
| 22.12 | `instanceable` 但找不到原型 ⇒ 按普通节点处理 + `usd.warn.instance.prototype_missing` |
| 22.13 | 单 instancer 上限 1e7 实例；超限 + `usd.warn.instance.clamped` |
| 22.14 | `Collection.includes` / `excludes` 是平铺数组、并集语义；**禁止**按「数组的数组」理解 |
| 22.15 | `expand_includes` 与 `include_root` 必须成对读写，不许只写一个 |
| 22.16 | 灯光链接：`lightLink` 集合挂在灯的祖先（通常 `/World/Lights`）上，`includes` 列被照亮 prim |
| 22.17 | 旧 `LightSet{lights, targets}` **废弃**，一律改 `Collection{name:"lightLink"}` |
| 22.18 | 集合绑定材质时，导出降级为逐成员 `material:binding`（弱于 `GeomSubset` 上的绑定） |
| 22.19 | 选中集**禁止**进 USD（属编辑态，见 §24） |
| 22.20 | 成员路径必须存在，悬空成员剔除 + `usd.warn.collection.stale`；导出按节点表顺序保证幂等 |

## §23 时间与烘焙

USD 只有采样，没有程序化表达式。`01_geom23_sdk/anim` 的 `Wave`（偏置/幅度/角速度/相位）与 `KeyedLayout` 必须走这一章。

```rust
// ============================================================================
// 时间与烘焙 / Time and baking
// 采样是逐属性的（USD 本来如此），所以「每属性一条时间轴」是合法且首选。
// Time samples are per-attribute in USD, so per-attribute timelines are legal
// and preferred.
// ============================================================================

/// 烘焙策略。程序化动画 → timeSamples 的唯一出口。**不进文件**。
/// Bake policy: the only route from procedural animation to timeSamples. Never stored.
pub struct BakePolicy {
    /// 采样步长（秒/帧），通常 `1 / frames_per_second`。
    /// Sample step in seconds; usually 1/fps.
    pub step: f64,

    /// 采样区间（秒）。`None` = 取动画自身的 min/max。
    /// Sampling range in seconds; `None` means the animation's own range.
    pub range: Option<(f64, f64)>,

    /// 烘焙后的插值。正弦/运动必须 `Linear`；阶跃必须 `Held`。
    /// Interpolation after baking; sine and motion use Linear, steps use Held.
    pub interp: Interp,

    /// 单属性采样数上限；超限按整数倍抽稀 + 诊断。
    /// Per-property sample cap; exceeding it decimates by an integer factor.
    pub max_samples: u32,

    /// 是否把程序化参数写进 `customData`（`geom23:wave`），以便再导入可恢复。
    /// Whether to write procedural parameters into customData for re-import.
    pub keep_procedural: bool,
}

/// 正弦一个周期至少多少个采样点。16 点 ⇒ 相位误差 ≤ 1/16 周期（22.5°）。
/// Minimum samples per sine period; 16 gives a phase error within 1/16 period.
pub const SAMPLES_PER_PERIOD: u32 = 16;
```

| # | 条款 |
|---|---|
| 23.1 | 采样逐属性：`KeyedLayout::PerNode`（每属性自己的时间轴）**天然合法**，导出不拆不并 |
| 23.2 | `KeyedLayout::FramePacked`（共享时间轴）导出时保留共享，不做逐属性复制 |
| 23.3 | `Wave` 必须烘焙；周期 `T` 的轴要满足 `k · fps · T ≥ SAMPLES_PER_PERIOD`，取最小整数 `k`，采样步长 `1/(k·fps)` |
| 23.4 | 采样不足 ⇒ `usd.warn.anim.undersampled`，**禁止**静默降级 |
| 23.5 | `interp`：运动/正弦 `Linear`，开关与可见性 `Held`；同一属性不许混 |
| 23.6 | `startTimeCode` / `endTimeCode` = 全部采样的 min/max（受 `BakePolicy.range` 覆盖）；空动画写 `0 / 0` |
| 23.7 | `timeCodesPerSecond` 写 `fps`；读入不等时**两个原值都保留**，采样按 `tps` 解释、播放按 `fps`，记 `usd.warn.time.mismatch` |
| 23.8 | 弧/子层的 `LayerOffset` 已在导入折进采样（§21.7），运行时不再带偏移 |
| 23.9 | 播放态（当前帧、暂停、倍速、循环、播放区间）**不进文件**，进 sidecar |
| 23.10 | 不写 `shutter:open/close`、不写 `motion:blurScale`：渲染器没有快门，写了就是骗人 |
| 23.11 | 上限：单属性 1e6 采样、整场景 512 MB 采样数据；超限抽稀 + 诊断 |
| 23.12 | 再导入时 `customData` 里有 `geom23:wave` 才允许恢复程序化；开关关闭时忽略（避免「看着是采样、其实是正弦」的错觉），恢复失败保留采样 + 诊断 |

**哪些量可动画**（其余一律取时间轴首帧 + 诊断）：

| 可动画 | 不可动画（取首帧 + 诊断） |
|---|---|
| `Xform` 三通道（`translate` / `rotate_deg` / `scale`） | 材质 `Surface` 的所有 input（`usd.warn.shading.animated`） |
| `visibility` | 几何 `primvars`（含 `points`，`usd.warn.geom.animated`） |
| 灯 `color` / `intensity` | `purpose`、绑定关系、`active` |
| `Instancer` 的五条数组 | 半径/边长/片基/裁剪面等参数 |
| 相机 `xform` | `Meta` / `Bag` 之外的元数据 |
| `UnknownAttr.value`（保留清单里的采样） | — |

## §24 边界与并置文件

一个量只有一条归属，判定问句是：**「这是 USD 语义，还是我们的编辑/引擎偏好，还是本次会话的状态？」**

| 第三栏判定 | 去处 | 例子 |
|---|---|---|
| USD 语义 | 进 `usda` | 变换、几何、材质图、灯、相机、`RenderSettings` |
| 我们的偏好 | 进 sidecar | 后期链、AA/AI、采样数、变体选择、质量档 |
| 会话状态 | 都不进 | 选中集、gizmo、导航（`Rig`/`Shot`）、面板布局、当前帧 |

```rust
// ============================================================================
// 并置文件 / Sidecar
// 与 `x.usda` 同目录的 `x.geom23.json`，只放 USD 语义之外的东西。
// `x.geom23.json` next to `x.usda`; holds only what is not USD semantics.
// ============================================================================

/// sidecar 顶层。
/// Sidecar root.
pub struct Sidecar {
    /// 格式版本，整数，只加不改。
    /// Format version, integer, append-only.
    pub version: u32,

    /// 关联的 USD 文件：路径 + 内容哈希。哈希不符就拒绝加载，防止错配。
    /// Linked USD file with a content hash; a mismatch rejects the sidecar.
    pub usd: (AssetPath, [u8; 32]),

    /// 选中集。
    /// Selection.
    pub selection: Vec<Pick>,

    /// 编辑模式与当前工具（对象/点/边/面，移动/旋转/缩放）。
    /// Edit mode and active tool.
    pub mode: (EditMode, Tool),

    /// 导航态（相机 rig 的枢轴/距离/偏航俯仰/拖动策略）。
    /// Navigation state; never in USD.
    pub nav: NavState,

    /// 后期链参数：bloom / denoise / exposure / AA / AI。
    /// Post chain parameters.
    pub post: Vec<(Token, UnknownValue)>,

    /// 渲染质量档、采样数、调试视图。
    /// Renderer quality, sample counts, debug views.
    pub render: Vec<(Token, UnknownValue)>,

    /// 导入时折掉的组合决策：`(prim, 变体集, 选中项)`。
    /// Composition decisions folded at import: (prim, set, variant).
    pub composition: Vec<(ScenePath, Token, Token)>,
}

/// 一条选择。只允许往返后还能重新解析的键。
/// One selection; only keys that survive a round-trip.
pub struct Pick {
    pub path: ScenePath,

    /// `None` = 整个对象。
    /// `None` means the whole object.
    pub elem: Option<ElemKind>,

    /// 元素索引。面 = 面号；点 = 点号；**边 = 两个点号升序对**。
    /// Element index. Faces and points use their own number; edges use an
    /// ascending point pair, never an EdgeId.
    pub idx: Option<[u32; 2]>,
}

pub enum ElemKind { Vertex, Edge, Face, Object }
```

| # | 条款 |
|---|---|
| 24.1 | 三栏归属唯一：USD 语义 → `usda`；引擎/编辑偏好 → sidecar；会话状态 → 都不进 |
| 24.2 | sidecar 绑定 USD 内容哈希；不符则**拒绝加载** + 诊断，**禁止**错配到另一个场景 |
| 24.3 | sidecar 缺失 ⇒ 一切取默认，**不许**因缺 sidecar 拒绝打开 USD |
| 24.4 | 键只能是 `SdfPath` + 元素序号；`EdgeId{a,b}` **禁止**当键（边由面环派生，往返必变），改存升序点对，重载时按点对重解析，命中不到就丢 + `geom23.warn.pick.stale` |
| 24.5 | 后期链、AA/AI、采样数、调试视图**只进 sidecar**，不写 `customData`（别人会把 `customData` 当语义读） |
| 24.6 | 导航态、选中集、gizmo、面板布局、当前帧：**永不进 USD** |
| 24.7 | 不支持的几何（`Points` / `BasisCurves` / `NurbsCurves` / `Volume` / `TetMesh`）：`Unknown` prim 保留 `typeName` + 全部属性进 bag，导出原样写回；不参与绘制、不进包围盒 |
| 24.8 | OCIO：stage `colorConfiguration` / `colorManagementSystem` 记录但**不应用**，UI 必须显示「色彩配置未应用」，禁止静默按 sRGB 猜 |
| 24.9 | `primvars:displayColor` / `displayOpacity` 映射到顶点色（线性）；`displayOpacity` 与材质 `opacity` **不是一回事**（前者只管视口显示） |
| 24.10 | 预览缩略图可选写 `UsdMediaAssetPreviewsAPI.defaultImage`（相对路径 `./thumbnails/<name>.png`）；失败不影响导出 |
| 24.11 | **不再发明第二套场景 JSON**：原生保存 = 一个 `usda` + 一个 sidecar；`.geom23` 之类自有格式只许承载性能预算，不许承载场景内容（否则两套真值必然漂移） |
| 24.12 | sidecar 只许文本 JSON（可 diff、可手改），禁止二进制 |

**现状对照（项目里每个模块归哪一栏）**：

| 模块 | 现状 | 归属 |
|---|---|---|
| `03_geom23_demo/02_post`（bloom/denoise/exposure/AA/AI） | 渲染器私有参数 | sidecar `post` |
| `03_geom23_demo/03_edit`（`Pick` / `EditSnapshot` / `PolygonTopology` 边） | 编辑态、边由面环派生 | sidecar `selection` / `mode`；边存点对 |
| `03_geom23_demo/00_scene/02_camera`（`Rig` / `Shot`） | 导航态 | sidecar `nav` |
| `03_geom23_demo/00_scene/01_light`（参数面板） | 灯参数 | `usda` |
| `03_geom23_demo/00_scene/snapshot.rs` | 截屏 | 可选 `defaultImage` |
| `03_geom23_demo/00_scene/image_import.rs` | 贴图导入 | `TextureAsset` |
| `01_geom23_sdk/anim`（`Wave` / `KeyedLayout`） | 程序化动画 | 烘焙成 `timeSamples` + 可选 `geom23:wave` |
| `05_geo`（instanced / meshlet / lod） | 案例级优化 | `Instancer` 或纯渲染器内部（不进文件） |
| `04_geom23_server/collab_server`（snapshot/permission/ordering） | 整树快照 | 未来用 `sublayer` + `EditTarget`，现为未建模 |

## §25 安全性检查（供应链与不可信输入）

本节的完整细则、判定表、libusd 依赖清单、供应链 11 闸门、`Limits` 17 项、入口 12 规则与零执行原则，**已统一移入 `00_必读/02_安全性保障.md`**（§2 防制裁与供应链安全、§1 零依赖、§3 适配国产）。本节只保留规范侧必须钉死的结论与检查，细则不再在此重复，避免两处真值漂移。

| # | 规范侧硬结论（细则见 `02_安全性保障.md`） |
|---|---|
| 25.1 | **不链接 libusd**。依 `04_架构与依赖规则.md` §3 零依赖底线与鸿蒙交叉目标，OpenUSD 的 20+ 三方库一个都不进我们的二进制。我们只依赖公开规范文本（AOUSD Core Spec / `UsdGeom` / `UsdShade` / `UsdLux`），按规范自研实现 |
| 25.2 | 新增依赖必须过供应链闸门（产地 / 许可证白名单 / 双哈希 / SBOM / `DependencyRecord`），登记权在 `04_架构与依赖规则.md` §3；本文不代改 |
| 25.3 | 不可信输入（USD 文件即攻击面）：上限集中一处、12 条入口规则、零执行原则。对应不变式 **J25 / J26**（§17）与 §19 的 9 个安全测试，检查口径见 `02_安全性保障.md` §2.6–§2.7 |
| 25.4 | 通用安全（内存 / 并发 / 崩溃 / 日志）以归档件为参考，不再立新规范；USD 侧以本文 + `02_安全性保障.md` 为准 |

> 一图看懂（供应链 / 不可信输入 / 零执行）：`00_必读/USD蓝图/13_安全性.html`。

## §27 方向契约（USD 原生，唯一口径）

> 由原 `02_设计规范/11_语义与口径统一规范.md` §一–§九 合并而来（2026-12-16 单规范收口），改写为 USD 原生表述。
> **方向、坐标、绕序、UV、矩阵、转换点只有这一个出处。** USD 自带的等价定义（右手系、相机 `−Z` 视线、灯沿局部 `−Z` 发射、`rotateXYZ ≡ Rz·Ry·Rx`、法线 `(M⁻¹)ᵀ`）原样采用，不另立一套。

### 27.1 世界系（= Stage 元数据）

| 项 | 值 | 落点 |
|---|---|---|
| 手性 | 右手系；`+X × +Y = +Z` | USD 规范 |
| 上轴 | `upAxis = "Z"`（`StageMeta.up = UpAxis::Z`） | `usd.rs::UP_AXIS` |
| 单位 | `metersPerUnit = 1.0`：1 单位 = 1 米；地面是 `Z = 0` 的 `XY` 平面 | `usd.rs::METERS_PER_UNIT` |
| 默认根 | `defaultPrim = "/World"` | `ROOT_PRIM` |

- 轴向：`+X` 右、`+Y` 前（远离观察者）、`+Z` 上。
- 视图朝向（与 Blender 小键盘一致）：前视图沿 `+Y` 看（观察者在 `−Y`）；右视图沿 `−X` 看（观察者在 `+X`）；顶视图沿 `−Z` 俯视（观察者在 `+Z`）。
- 正角：右手法则，沿 `+轴` 朝原点看逆时针为正。`R_z(+90°)` 把 `+X` 旋到 `+Y`、把 `+Y` 旋到 `−X`。
- 相机（USD 约定，§11）：自身 `−Z` 为视线方向、`+Y` 为上、`+X` 为右。世界 up 恒为 `+Z`，不随相机改变。
- 物体朝向：未 authored 任何 `xformOp` 时局部轴与世界轴对齐（`Xform::identity().is_identity()`）；「物体正面」指法线指向 `+Y` 的一侧。
- `xformOpOrder` 的组合顺序、`rotateXYZ` 的欧拉约定、`!resetXformStack!` 的截断语义一律按 §5，本章不复述；引 `usd.rs::XFORM_OP_ORDER` / `RESET_XFORM_STACK`。

### 27.2 角度与光照方向

- 方位角 `az`：从 `+X` 起，绕 `+Z` 按右手正向转向 `+Y`（`0°` 正 X、`90°` 正 Y、`180°` 负 X）。
- 仰角 `el`：从 `XY` 平面起，向 `+Z` 为正（`90°` 天顶、`−90°` 正下方）。
- 指向光源的单位向量：`L = (cos el·cos az, cos el·sin az, sin el)`。
- **灯沿局部 `−Z` 发射**（§10）：传播方向 `t = W_light.linear · (0,0,−1)`，与 `L` 严格反号 `t = −L`。
- 用 `az`/`el` 摆灯 ⇔ 给 `xformOp:rotateXYZ = (90°−el, 0, az)`：因 `rotateXYZ ≡ Rz·Ry·Rx`，有 `Rz(az)·Ry(0)·Rx(90°−el)·(−Ẑ) = −L`；这与 Blender Sun（局部 `−Z` 出光）设 `rotation_euler = (90°−el, 0, az)` 逐项相等。
- 命名强约束：字段/参数名为 `dir` / `L` / `toward_light` 的**必须**是 `L`（指向光源）；只有叫 `travel` / `to_scene` 的才是传播方向 `t`；取负只允许在函数内部一次赋值，该行必须注释 `// 指向光源 → 传播方向，全函数仅此一次`。
- 强度口径：`LIGHT_INTENSITY_SCALE = 1 / 50_000`、`exposure` 折算 `2^exposure`、`normalize` 见 §10；聚光灯 `shaping:cone:angle` 为半角，出光锥沿局部 `−Z`。

| `az` | `el` | 光源位置 | 影子方向（水平） |
|---|---|---|---|
| 0° | 45° | `+X` 上方 | `−X` |
| 90° | 45° | `+Y` 上方 | `−Y` |
| 45° | 90° | 正上方 | 无水平分量，只落脚下 |
| 0° | 0° | `+X` 地平线 | `−X`，且水平面掠射 |

**阴影空间**：光源空间的正向取传播方向 `t`；沿该轴的坐标 `s` 是**世界米数**，`bias` 直接写米；遮挡判据为「遮挡物在接收点之前」`s_occluder + bias < s_receiver`。

### 27.3 面朝向与绕序

- 正面：从外侧看**逆时针（CCW）**；等价于法线 `n = normalize((b−a)×(c−a))` 指向外侧（右手法则）。
- 默认剔除背面（CW），保留 CCW 正面；`Orientation`（§7）默认 `RightHanded`，`LeftHanded` 按 §7 枚举处理，不在此重定义。
- 双面（`doubleSided = true`，材质层，§8）：关闭剔除；着色时按 `n·(eye − p) < 0` 翻转法线，不靠画两遍。
- **API 映射（`render::soft::Cull`）**：枚举按屏幕空间有向面积定义；屏幕 `y` 向下，故世界 CCW 在屏幕上的有向面积为**负**。

| 意图（世界口径） | 写法 | 说明 |
|---|---|---|
| 剔背面（默认） | `Cull::Back` | 剔面积 `> 0`，保留世界 CCW |
| 剔正面（看内壁、反面） | `Cull::Front` | 剔面积 `< 0` |
| 法线外扩描边壳 | `Cull::Back`（**不是** `Front`） | 壳索引已反向，其屏幕 CCW 面是原网格远侧；写 `Front` 会得到实心外壳 |

- **后端差异**：Vulkan 把 `flip_y` 折进 MVP 后，世界 CCW 在 NDC 呈 CW ⇒ `front_face = COUNTER_CLOCKWISE`（指折之前）+ `cull_mode = BACK`，两者必须同改；GLES 不折 Y，开剔除必须 `GL_CCW + GL_BACK`，不开须注释写明靠深度测试保证遮挡。禁止两个后端各自「取反」：同一几何两档必须得到同一组可见三角形。

### 27.4 裁剪空间与屏幕

- **NDC**：`x, y ∈ [−1, 1]`，`+X` 右、`+Y` 上。
- **深度**：`z ∈ [0, 1]`，**反向 Z**——近平面为 `1`、远平面为 `0`；近平面断言 `znear < zfar`，投影内取反，不得在调用方取反。
- **透视除法与近平面**：裁剪空间 `w > 0` 才有效，`w ≤ ε`（`ε = 1e-6`）视为在相机后方。网格通路的顶点**带裁剪坐标**（`ScreenVertex::clip`），跨平面的三角形按 Sutherland–Hodgman 裁成多边形再扇形化（`clip_near_far`：近 `z_clip = w`、远 `z_clip = 0`），**不整块丢弃**——相机贴到/穿过表面时前方可见部分照常出图（`mesh_crossing_near_plane_still_rasterizes_visible_part`）。只有拿不到裁剪坐标的屏幕空间图元（线、填充矩形）按 `w ≤ ε` 整块丢弃。GPU 侧这段裁剪由硬件完成，三档可见集合一致（§29.2）。
- **像素级属性插值**：屏幕重心 `λ` 下，一切顶点属性（颜色、UV、深度）按透视校正插值
  `attr = Σλ(attrᵢ / wᵢ) / Σλ(1 / wᵢ)`。`1/w` 与各属性的 `attr/w` 在屏幕空间都是仿射函数，所以仍按边方程逐像素步进、像素阶段除一次 `1/w` 还原；`z_ndc` 本身就是 `z_clip/w`（公式里的 `attr/w` 项），直接线性累加，**不许**再除一次。正交投影 `w` 恒定，公式退化为屏幕重心线性插值（`perspective_correct_color_interpolation_uses_attr_over_w` / `orthographic_w_constant_degenerates_to_linear_barycentric`）。
- **颜色的插值域**：颜色必须在**线性光值**上插值，sRGB 编码只做**一次**且在像素阶段——顶点阶段交出线性色（可 `> 1`，**不夹取**），编码走全仓唯一内核 `core::math::color::linear_to_srgb8`（§29.1）。顶点阶段先编 sRGB 再插值是**另一个函数**：sRGB 传输函数非线性，高光跨三角形时会整段掉，顶点上被夹到 `1.0` 的 HDR 值也再也拉不回来。GPU 侧本来就是同口径：`scene.vert` 输出线性 `v_color`，硬件插值，`scene.frag` 编一次。
  
  **实测（`demo_mini` A↔B 同帧态，1800×1200、`GEOM23_MIN_FREEZE=1`、场景区 `x ≥ 0.22w`）**：A 改为线性插值前，球面内部（离任何颜色跳变 ≥5px）有 3.3 万像素差 >1 级、最大 29 级；改后**内部 0 个像素差 >1**，余下的差全部落在轮廓边缘 ±5px 内（像素覆盖归属，与着色无关）。守护：`linear_vertex_color_is_interpolated_before_encoding` / `hdr_vertex_color_is_not_clamped_at_the_vertex_stage` / `lit_mesh_vertices_carry_linear_color_and_keep_hdr`。
- **Vulkan 的 Y**：裁剪空间 `+Y` 朝下；在 CPU 侧把 `flip_y` 折进 `VP` **一次**，着色器只写 `mvp * pos`；GLES 不折。
- **屏幕映射**：原点左上、`y` 向下、像素中心 `+0.5`：`x_px = (½·n_x + ½)·W`，`y_px = (½ − ½·n_y)·H`。
- **深度比较**：反向 Z 下「大 = 近」；判据 `z <= depth → 丢弃并停止`；GLES 用 `GL_GEQUAL` 且 `clear_depth = 0`；Vulkan 加深度附件后必须 `GREATER_OR_EQUAL` + `clear 0`。
- **视口与剪刀**：与屏幕坐标同源（左上原点、像素单位），不得混用 GL 的左下原点。

### 27.5 UV

- 标准：原点**左下**、`U` 向右、`V` 向上、取值 `[0, 1]`；对应 USD `TexCoord2`（§1）与 `primvars:st`。不参与任何变换。
- 导入边界：glTF / OBJ 的 UV 是左上原点、`V` 向下，进场景前翻一次 `v' = 1 − v`；导出时在同一处翻回。下游（材质、烘焙、UI 贴图）一律只见左下原点。
- 采样边界：位图行序自上而下与 `V` 向上冲突，只在「上传前翻行」或「采样坐标里翻 V」中选**一个**，写进采样器注释。本仓 `ImageRef` 定 `row 0 = V0`（§8 `TextureAsset`），故行序与 V 同向、采样不再翻 V（`st_never_flipped_image_row0_is_bottom`）。
- `st` 指向的 UV 通道 / 缩放平移旋转（`UvTransform`）按 §8，不在采样器里再折算。

### 27.6 矩阵与变换

- 存储：列主序 `cols[列][行]`；向量右乘 `p' = mvp · p`，`mvp = P · V · M`（局部→世界→视图→裁剪），不跳级、不错配级别。
- 世界矩阵：`W_i = W_parent · L_i`（§5），`L_i` 由 `xformOpOrder` 顺序组合，`!resetXformStack!` 由缓存置单位父矩阵切断父链。
- 法线：`n' = normalize((M⁻¹)ᵀ · n)`（`Normal3::transform`）；仅 `M` 为「旋转 + 等比缩放」时允许用上 `3×3` 代替，非等比缩放必须走逆转置（`normal_under_nonuniform_scale`）。
- 欧拉：`xformOp:rotateXYZ ≡ Rz · Ry · Rx`（与 Blender 默认 XYZ 同序）；换顺序必须显式写成 `rotateX` / `rotateY` / `rotateZ` 或 `orient`。
- `orient` 四元数按 USD 序 `(w, x, y, z)` 落地，core 的 `Quat::new(x, y, z, w)` 参数序与之不同，转换只在构造处一次。

### 27.7 唯一转换点

「口径转换」只允许发生在下列四类边界，每类全仓**只有一处生效**：

| # | 边界 | 转换内容 |
|---|---|---|
| 1 | 模型导入 | Y-up 源 → Stage `upAxis="Z"`：`R_x(+90°)`，`(x,y,z) → (x,−z,y)`；同时 UV 翻 `V` |
| 2 | 模型导出 | 与 1 相反：`(x,y,z) → (x,z,−y)` |
| 3 | 渲染后端 | Vulkan 的 `flip_y`（只影响裁剪空间 `Y`，与世界 up 无关） |
| 4 | 图像采样 | 行序 / `V` 翻转，二者只选一个（本仓见 27.5） |

每个转换点必须有且只有一行注释：`// 唯一转换点：<内容>，全仓仅此一处`。

**禁止**：在相机、投影、光栅化、着色器内部改 up；在着色器里翻轴或翻 `Y`；在两处各转一次；把 27.7-3（裁剪空间）与 27.7-1（世界空间）混为一谈。

**验收（三条同时成立）**：① `(1,2,3)` 过一遍转换再回来误差 `< 1e-6`；② 太阳在 `+Z` 正上方时 `Z = 0` 平面受光、阴影落平面内无水平偏移；③ 屏幕中心发出的拾取射线方向与世界前向 `+Y` 同向。

### 27.8 符号自查（提交前逐条回答）

1. 我用的 up 是 `+Z` 吗？没有把相机的「上」当成世界 up 吧？
2. 我给出去的 `dir` 是指向光源的 `L` 吗？`t = −L` 的取负是否只发生一次？
3. 我有没有第二次翻 `Y`（`flip_y` 与投影里的 `y_flip` 只能用一个）？
4. 屏幕 `y` 向下这件事，我有没有又翻一次？
5. 判绕序用的是世界 CCW，还是屏幕有向面积？换算写对了吗？
6. 深度比较方向与反向 Z（大 = 近）一致吗？
7. 我是不是又写了一份投影 / 屏幕映射换算？（同一换算只允许一份实现）

### 27.9 Blender ↔ USD / 本仓对照

| Blender | USD / 本仓 |
|---|---|
| Front 视图（Numpad 1） | 沿 `+Y` 看 |
| Right 视图（Numpad 3） | 沿 `−X` 看 |
| Top 视图（Numpad 7） | 沿 `−Z` 看 |
| 相机 `−Z` 视线、`+Y` 上 | 完全一致（USD 约定，§11） |
| 面法线朝外（右手法则） | 正面 = 从外看 CCW |
| Sun `rotation_euler = (90°−el, 0, az)` | 灯的 `xformOp:rotateXYZ = (90°−el, 0, az)`；出光方向逐项相等 |
| 灯沿局部 `−Z` 出光 | 一致（§10） |
| UV 左下原点、`V` 向上 | 一致；仅在导入/导出边界翻 `V` |
| 1 unit = 1 m | `metersPerUnit = 1.0` |

### 27.10 检查

| 条款 | 守护 |
|---|---|
| 27.1 上轴 / 单位 / 默认根 | `stage_meta_defaults_are_usd_tokens`、`limits_defaults_and_paths` |
| 27.2 灯沿 `−Z`、锥半角、正角符号 | `light_emits_along_minus_z_and_cone_is_half_angle`、`rotation_sign_consistency` |
| 27.3 绕序与法线 | `normal_under_nonuniform_scale`、`facevarying_roundtrip_and_validations` |
| 27.4 相机 `−Z` 前 / 视图矩阵 | `focal_length_roundtrip`、代码落点 `core/src/math/projection.rs` |
| 27.5 UV 不翻、行 0 在底 | `st_never_flipped_image_row0_is_bottom` |
| 27.6 矩阵组合 / 顺序即数据 / reset | `world_matrix_matches_usd`、`op_order_is_data`、`reset_xform_stack_cuts_parent` |
| 27.7 唯一转换点 | 人工 review（只在四类边界各一处） |

## §28 单规范收口记录（2026-12-16）

全仓只保留这一份规范文档（`00_doc/00_必读/03_geom23 USD 规范.md`）。原 `01_功能支持/`、`02_设计规范/`、`03_知识库/` 的分散文档按下表处置；归档件在 `temporary_files/00_doc_backup_2026-12-16.zip`，只作历史查阅、不再具有规范效力，也不得再被引用。

| 原文档 | 处置 | 去向 |
|---|---|---|
| `02_设计规范/11_语义与口径统一规范.md` | **合并** | §一–§九 → §27 方向契约；§十–§十七（术语/权威矩阵/命名）→ 取消，命名一律用 USD 与代码本名（`usd.rs` 词汇表） |
| `02_设计规范/02_数据块与实体生命周期/17_场景对象模型规范.md` | **合并/废止** | 场景数据模型 → §3/§4/§5/§13/§18（`Stage`/`Node`/`Xform`/字段对照）；运行时生命周期条款不再作为规范（未落地，且与 USD `Stage` 身份=路径冲突） |
| `02_设计规范/02_数据块与实体生命周期/16_天空光照系统规范.md` | **合并/废止** | 天光 = USD `DomeLight`（§10、§13 `env`）；三层解耦取消，太阳/环境/大气一律为 `LightAsset` 节点 |
| `02_设计规范/05_渲染管线/{10,12,15,18}_*.md` | **废止** | 语义与数据契约在 §8/§10/§11/§12/§16；渲染实现细节不属本规范，归档查阅 |
| `02_设计规范/{21_案例接入规范,01_UI/*,00_性能优化/*,README}.md` | **废止** | 归档查阅；案例接入以 USD `Stage` 为准（`03_geom23_demo/*` 的 `README` 自行说明） |
| `01_功能支持/*.md`（30/40/50/60/70/80/README） | **废止** | 归档查阅；其中安全条目已由 §25 覆盖 |
| `03_知识库/三维软件性能优化方案.md` | **废止** | 归档查阅 |

**收口规则**：此后新增任何规范条款，一律写进本文件；不得再新建 `*_规范.md`，不得在别处定义第二套语义、口径或方向契约。文档索引、README 与代码注释对旧文档的引用全部改指本文件。

## §29 出图路径一致性（同一场景，四条路径同口径）

同一份 `Stage`、同一机位、同一帧，不论由哪条路径画，**可见几何与着色只许差 29.4 的白名单**；表外任何差异都是缺陷，不许记成「后端脾气」，也不许写进注释当「已知差异」。

本节只定口径与判据，不定实现：管线怎么建、装箱怎么排、缓冲区怎么分，属渲染实现（§28 已划出规范范围）。

路径代号冻结（与 `00_必读/08_API清单.md`、面板读数用同一套）：

| 代号 | 路径 | 出图方式 |
|---|---|---|
| A | 内置视口 · CPU 软光栅 | 直接画进软目标 |
| B | 内置视口 · Vulkan | 整幅画进交换链目标 |
| C | 内置视口 · GLES | 离屏画完回读进软目标 |
| D | 光线追踪 | 整帧接管 |

**本表即全仓唯一的渲染器集合**（2026-12-17）：`04` / `05` / `08` 点名「渲染器」的地方必须在本表有代号，表外不许再长出第五条。要新增一条路径，先在本表取代号、补 29.4 白名单项与 29.6 探针判据，再去改 `04` / `05` / `08`；顺序不能反。

> **货架 `raster` 不是第五条**（2026-12-17，定案）：`03_geom23_demo/01_renderer/raster`（`ID = geom23_render_raster`，阴影贴图 / 光照贴图 / 无阴影三个大类）判为**内置视口系（A）的一个实现**，不另立代号——它的出图方式与 A 相同（直接画进软目标），差别只在承接面阴影是**烘出来的**还是**算出来的**（产物形态），属实现细节，不构成一条路径，也不进 29.4 白名单。它仍实现 `Renderer` 契约、仍登记在 `plugins()`（`tools/render_case` 材质球阵与本 crate 自检用），但**案例不许拿它出图对账**（29.8）。`04` / `05` / `08` 不再把它列成一台渲染器。

> **C 是「有则同口径」，不是「必有」**（2026-12-17）：Windows 上 C 依赖运行期探到的 ANGLE（`libEGL` / `libGLESv2`，登记见 `00_必读/04_架构与依赖规则.md` §3 白名单、判定见 `00_必读/02_安全性保障.md` §1.3）。探到就必须与 A/B 同口径；探不到就是**没有 C 路径**，A / B 照常出图，**不算缺一格**——后端档位是「声明即兑现」，少报一档合规、谎报一档才算缺陷（`00_必读/05_AI代理规则契约.md` §〇）。

### 29.1 唯一数据源

- 材质（`diffuseColor` / metallic / roughness / `doubleSided`，§8）、灯表（§10）、天空两色与环境开关，**只有装配层那一份**；出图路径只读，不许自带默认值、不许筛灯、不许重排。
- 同一换算只有一份（`00_必读/05_AI代理规则契约.md` §三 第 9 条）：着色只调 `geom23_render::pbr`，灯表折算只调 `Lighting::fold` 一次；路径侧只允许乘一个写明「曝光标定」的常数。
- 路径侧出现第二份着色公式、第二份天光公式、第二份灯表折算，按「两份真值」处理（契约 §三 21 抽查口径）。

**检查**：`grep` 判据——`Lighting::fold` 与 `pbr::` 各自只有「定义处 + 唯一调用处」；多出一处即红。

### 29.2 剔除与双面

- 默认剔背面：`Cull::Back` ≡ Vulkan / GLES 的 `cull_mode = BACK`（§27.3）。
- 双面是**材质字段** `doubleSided`（§8）：关闭剔除，并在着色里按 `n·(eye − p) < 0` 翻法线（§27.3），**不许**用「画两遍」实现。
- 剔除口径随**每件材质**走，不是整帧：任何「整帧一个剔除档」只允许当排障覆盖（默认关闭、不进读数、不进口径）。
- 同一几何在任何两条路径上必须得到**同一组可见三角形**（§27.3 末条），不接受「各后端自己取反」。

**检查**：`double_sided_keeps_the_same_visible_set_on_every_path`（同网格、同机位，`doubleSided` 真假两态各跑 A/B/C/D，可见三角形集合相等）。

> **落地（2026-12-17）**：`SurfaceParams::double_sided` 是唯一生产点（`Part` 自动带着走）。A 在 `draw_mesh_surface` 里临时 `Cull::None` + 顶点闭包按 `n·(eye−p)<0` 翻法线、画完还原；B 逐实例在 `solid` / `solid_two` 两条管线间 `bind`（`record` 里同一材质连着画只绑一次）；C 缺省 `GL_CULL_FACE` + `GL_BACK` + `GL_CCW`，双面那件逐实例 `disable` 再还原；双面的「翻不翻法线」在 B/C 由推送常量 `sky.a` 的高位表达（`a = dir + 2·two`，256 字节已排满，见 `gpu::scene::PushConstants::sky`）。D 走 §27.3 的同一判据。

### 29.3 灯表整表

- 灯表**整表**进（契约 §〇）；点 / 聚 / 面可多盏（§10），不许做「只留一盏」的裁剪。
- 路径侧能算几盏是**参数** `max_lights`，get / set 成对、默认值具名（`00_必读/10_参数读写规范.md` §五）。
- 超出上限**不许静默少灯**：要么如实声明能力（面板与读数写明「N 盏里算了 M 盏」）并在 `00_必读/09_问题清单.md` 登记，要么这一帧不接管。
- 多盏 `Distant`（§10）时，**主光 = 强度最大的那一盏**；强度相等取先出现的那一盏（不许依赖容器迭代序，§4.3.2）。「灯表里第一盏」不是主光，拿第一盏当主光算缺陷。
- 灯表**不许占推送常量**：容量靠独立缓冲（Vulkan UBO / GLES uniform 数组）扩，因为推送常量 256 字节已排满（§27.9）。这是「整表」能成立的前提，回到推送常量就等于回到「只交主光」。

**检查**：`lamp_table_is_whole_and_caps_are_loud`（灯数超上限时必须产生读数或回落原因，静默出图即失败）、`light_table_carries_every_direct_light_in_order`（表内容与盏数逐槽对得上）、`gpu_slot_attenuation_matches_incident_for_every_kind`（灯槽交出去的衰减 = CPU `incident`，六种灯逐盏比）。

> **落地（2026-12-17，灯表整表）**：`max_lights` = `gpu::scene::LIGHT_CAP = 8`（`render::light::GPU_LIGHT_CAP` 转一次手，案例只引用不写数字）。唯一转换点 `render::light::gpu_light_table(lights)`：`Dome` 折进环境项不进直接光表，其余六种折成 `GpuLight`（64 B = 4×`vec4`：`place+kind` / `color+intensity` / `axis+num` / `cone+flags`），超 `LIGHT_CAP` 记进 `LightTable::dropped()`，`Env::lights_dropped` 与面板读数「· 灯表少 N 盏（上限 8）」同源。
>
> - **B（Vulkan）**：`ScenePass` 建一套 528 B UBO（表头 16 B + `items[8][4]`×64 B，`DescriptorSet 0 / Binding 0`，顶点阶段可见），`Presenter::set_lights` 每帧整表写一次；`scene.vert.spv` 把 8 槽**展开**成 8 段 `emit_light`（手写 SPIR-V 不能写循环），每条实体管线 `bind` 后绑一次描述符集，天空管线是零 set 布局**不绑**。
> - **C（GLES）**：`uniform vec4 u_lcount` + `uniform vec4 u_lights[32]`，每帧 2 次 `glUniform4fv`（不随实例），着色器用常量上界的 `for` + 循环变量下标（ES 1.00 的 constant-index-expression），逐盏累加；逐实例 uniform 从 13 槽降到 12 槽，`submit_calls(245) = 245×12 + 2 = 2942`。
> - **A（CPU）**：本来就读整表，本次只改读数口径——`lights_dropped` 从「总数减两盏」改成 `LightTable::dropped()`，两档同一处派生。
> - **验证**：`library-showcase` stage 1 三档同帧态下场景区（x<0.76w）采样 maxdiff = CPU↔Vulkan 0 / CPU↔GLES 0；`geom23-render` 新增 `gpu_slot_attenuation_matches_incident_for_every_kind`（把着色器算式照抄成 Rust，六种灯 × 四个点逐盏比，容差 2e-4）。

### 29.4 允许差异（白名单，仅此五项）

| # | 项 | 允许差 | 依据 |
|---|---|---|---|
| 1 | 8 位编码舍入（A 软件编码 vs 后端目标格式硬件编码） | 每通道 ≤ 1 级 | 本条（§27.4 只定坐标与深度，不定编码） |
| 2 | 抗锯齿 / 采样覆盖（MSAA / SSAA / 超采样） | 仅限开启 AA 时的边缘像素 | 本条 |
| 3 | 等深像素归属（CPU `z <= d → 丢弃`、后端 `GEQUAL` 通过） | 只允许出现在**不共面**几何上；共面必须用 `lift` / 偏移错开 | §27.4 |
| 4 | 驱动浮点实现差（同公式不同指令序） | 1 ulp 级，落到像素 ≤ 1 级 | 本条 |
| 5 | 分帧渐进的中途帧（D 的 CPU 累积） | 进度 < 1 的帧不算成品，不参与对账 | 29.5 |

超出本表 = 缺陷。禁止「因为改了后端所以画面可以变」这类表述。

> 本表只覆盖 A/B/C/D **四条路径之间**的差（2026-12-17）：货架 `raster` 不在四条路径里（§29 表下的注），它的 `lightmap` 分帧中途帧不进本表，也不参与任何对账。

**检查**：本表即判据；探针结果逐项比对，多一项即红。

### 29.5 进度读数的口径

- 每条路径都要能回答「这一帧是成品还是中途」：成品 = 明确完成；中途 = `0 < p < 1`。
- 「这一档没有进度概念」必须是**可区分的第三种**，不许和「完成」混成同一个数。
- 禁止：把「无工作」写成完成；把「中途」写成完成。

**检查**：`no_progress_is_distinct_from_done`。

### 29.6 探针判据（人工 + 脚本）

- 同一场景、同一相机、同一帧，A/B/C/D 各出一张整幅图；采样点是**固定点位表**（比例坐标），不许逐次改点。
- 三条判据同时成立：① 可见几何轮廓一致；② 背景 / 天空同色（每通道 ≤ 1 级）；③ 表外通道差为 0。
- 探针脚本与截图属 `temporary_files/`（契约 §四），不构成交付物；判据在本文。

**检查**：人工 review + 探针结果；结论回写 `00_必读/09_问题清单.md` 对应条目的状态。

### 29.7 检查

| 条款 | 守护 |
|---|---|
| 29.1 唯一数据源 | `grep`：`Lighting::fold` / `pbr` 各一处 |
| 29.2 剔除与双面 | `double_sided_keeps_the_same_visible_set_on_every_path` |
| 29.3 灯表整表 | `lamp_table_is_whole_and_caps_are_loud` / `light_table_carries_every_direct_light_in_order` / `gpu_slot_attenuation_matches_incident_for_every_kind` |
| 29.4 白名单 | 探针逐项比对，多一项即红 |
| 29.5 进度口径 | `no_progress_is_distinct_from_done` |
| 29.6 探针 | 人工 review（固定点位表 + 三判据） |
| 29.8 案例验收 | 每个案例的 `BOUNDARY.md` 验收表里必须有「四路径都能出图」+「抓图验收须同帧态」两条；缺一条即红 |

### 29.8 案例验收：四路径 + 同帧态（**所有案例的共同义务**）

**规则一：一个案例必须能出全 A/B/C/D，不能只绑一条。**

- 「案例只走光追」或「案例只走光栅」**不是设计选择，是缺判据**：灯表整表（29.3）、剔除与双面（29.2）、
  天空 pass、环境项这些口径的差异只在**同一场景的两条路径之间**看得见。只出一条路径的案例，
  等于没有比对基线——真出问题只能跑去别的案例借场景，借不到就查不出来。
- 落地方式由案例自定（本仓 `demo_mini` 用键 `1/2/3` 选执行链 + 键 `4` / `6` 选渲染器
  「内置视口 / 光线追踪」，A/B/C 走内置视口、D 走光追；键位、切换与读数卡上的渲染器名 / 提示行归渲染器货架
  `geom23_pipeline::shortcut::Switch`；开局可用 `GEOM23_MIN_RENDERER=viewport|raytrace`）；但**必须**：
  1. 四条路径都能在实机上出一张整幅图（`exit=0`，不许靠回落混过去）；
  2. 读数卡抬头跟着换渲染器名（唯一来源是 `Switch::profile()`，案例不自己拼名字）；
  3. 一条路径出错时**照实报**（回落原因 + 档位），不许静默换成另一条。
- 本表之外没有第五条路径（v5.12）：货架 `Raster` 已判为**内置视口系（A）的实现**（见 §29 表下的注），不再算一台渲染器、也不给代号；案例对外只许经 `BuiltinViewport`（A/B/C）与 `raytrace_v2`（D）出图，不许直接 `Raster::frame` 自排一帧。要给新路径代号，先改 §29 表、29.4 白名单、29.6 探针判据，再改 `04` / `05` / `08`。
- C（GLES）按 v5.9 的口径：本机探不到 ANGLE 时「没有 C 路径」不算缺一格，但 B/A/D 必须齐。

**规则二：抓图比对必须「同帧态」，否则结论无效。**

- 交互窗口被脚本抢到前台时，物理光标会落在客户区里；一次误触的按下 / 滚轮就能把相机转偏半圈。
  此时两张图各拍各的机位，逐像素差全落在「几何错了」上——**这是测量错误，不是渲染错误**。
  本轮实测：同一档（Vulkan）两次抓图 `maxdiff=234`。
- 因此抓图前必须冻结输入（`demo_mini` 用 `GEOM23_MIN_FREEZE=1`：第二帧起不读指针 / 按键），
  或其它等效手段（固定机位、禁输入、离屏抓）。
- 比对窗口要**排除 UI 区**（读数卡与其阴影、按钮列），只比场景区；判据按 29.6 的三条。

**检查**：每个案例 `BOUNDARY.md` 的验收表含上述两条（`grep`）；本条只规定义务与判据，
不规定开关名（各案例按自己的 `GEOM23_*` 命名）。

## §26 变更记录

| 版本 | 日期 | 变更 |
|---|---|---|
| v5.12 | 2026-12-17 | **货架 `raster` 定案：并入内置视口系，不立第五代号**。`geom23_pipeline::raster`（`ID = geom23_render_raster`，阴影贴图 / 光照贴图 / 无阴影三个大类）判为内置视口（A）的一个实现——出图方式与 A 相同（直接画进软目标），差别只在阴影覆盖层是烘还是算，属实现细节，故不给代号、不进 29.4 白名单；`04` / `05` / `08` 不再把它列成一台渲染器，只作 `01_renderer` 内部件（`tools/render_case` 材质球阵与自检用），案例不许拿它出图。§29 表下补硬约束「04 / 05 / 08 点名的渲染器必须在本表有代号」；29.4 第 5 项删掉「光栅 `lightmap` 分帧」并补一句「本表只覆盖四条路径之间」；29.8 那条按定案改写。验收：03 §29 表 / 05 §〇 / 08 清单三处的渲染器集合相等（A/B/C/D）。 |
| v5.10 | 2026-12-17 | **新增 §29.8 案例验收（所有案例的共同义务）**：① 一个案例必须能出全 A/B/C/D 四条路径 + 读数卡抬头跟着换 + 一条路径出错照实报（C 按 v5.9 的可用性口径）；② 抓图比对必须同帧态（冻结输入或等效），且比对窗口排除 UI 区——本轮实测「同一档两次抓图 `maxdiff=234`」是误触把相机转偏导致的测量错误。落地：`demo_mini` 出全四路径（A/B/C 走 `BuiltinViewport` + `MiniScene::plan()`、D 走 `raytrace.rs`、键 `4` / `6`、`GEOM23_MIN_RENDERER`、`GEOM23_MIN_FREEZE`），同帧态实测 A↔B / A↔C `maxdiff=108`（球面内部着色）、B↔C `maxdiff=1`（`>1` 的点 0）。§29.7 检查表加一条。 |
| v5.11 | 2026-12-17 | **案例侧撤掉第五条纹路**：`demo_mini` 原有一份 `raster.rs`（案例自己 `begin_frame` + 货架 `Raster::frame` + 逐件 `draw_mesh_surface`），在 §29 之外自排一帧，与 §29.1 唯一数据源、§29.4 白名单均不合，按 §29 与契约 §〇 撤下（文件删除、`Switch::with` 只接内置视口与光追、键 `5` 与 `GEOM23_MIN_RENDERER=raster` 失效）。§29 仍只有 A/B/C/D 四条路径；货架 `Raster` 的代号问题登记在 `00_必读/09_问题清单.md`「文档与规范一致性」。 |
| v5.9 | 2026-12-17 | **§29 补 C 路径的可用性口径**：C（GLES）冻结为「有则同口径、不是必有」——Windows 上依赖运行期探到的 ANGLE，探到必须与 A/B 同口径，探不到就是没有 C 路径、A/B 照常出图且**不算缺一格**（后端档位「声明即兑现」）。ANGLE 的登记与判定落在 `04_架构与依赖规则.md` §3 白名单 / `02_安全性保障.md` §1.3，本节只留硬结论。 |
| v5.8 | 2026-12-17 | **§29.3 灯表整表落地**：`max_lights` 由 2 改为 `LIGHT_CAP = 8`，灯表不再占推送常量——B 走 528 B UBO（`DescriptorSet 0 / Binding 0`，顶点阶段）+ SPIR-V 8 槽展开，C 走 `u_lcount` + `u_lights[32]` 每帧两次 `glUniform4fv` + ES 1.00 循环，A 读同一份 `LightTable`；`Env::lights_dropped` 与「· 灯表少 N 盏（上限 8）」改从 `LightTable::dropped()` 派生。新增守护 `light_table_carries_every_direct_light_in_order`、`gpu_slot_attenuation_matches_incident_for_every_kind`。 |
| v5.7 | 2026-12-17 | **§29 落地**：29.2 的双面口令接进三条光栅路径（A 临时关剔除 + `n·(eye−p)<0` 翻法线，B 逐实例 `solid`/`solid_two` 选管线、`sky.a` 高位带 `doubleSided`，C 缺省 `GL_CULL_FACE` + `GL_BACK` + `GL_CCW` 并逐实例关），补「落地」小注；29.3 的 `max_lights` 写实为 `GPU_LIGHT_CAP = 2`，主光改「强度最大、相等取先出现」，`Env::lights_dropped` + 读数行「灯表少 N 盏」。`09_问题清单` 第 57 / 58 条状态改「已修」。 |
| v5.6 | 2026-12-17 | **新增 §29 出图路径一致性**：四条路径代号冻结（A 软光栅 / B Vulkan / C GLES / D 光追）；29.1 唯一数据源（材质 / 灯表 / 天空只读装配层那一份，`pbr` 与 `Lighting::fold` 各一处）；29.2 剔除与双面按材质 `doubleSided` 走，禁止整帧剔除档当口径；29.3 灯表整表，`max_lights` 是参数且超上限不许静默少灯；29.4 允许差异白名单五项（8 位编码 ≤1 级、AA 边缘、等深像素、驱动 ulp、分帧中途帧）；29.5 进度读数三态可分；29.6 探针三判据。§17 增 J27–J29，§19 增 3 个测试。 |
| v5.5 | 2026-12-16 | **文档号调整**：安全篇与需求与目标互换位置（安全篇 `01`→`02`，需求与目标 `02`→`01`）；本规范文件号 03 不变，内容不变，全仓引用同步。 |
| v5.4 | 2026-12-16 | **安全内容集中 + 必读重编号**：§25 的细则（判定表、libusd 22 库清单、供应链 11 闸门、`Limits` 17 项、入口 12 规则、零执行原则）移入新篇 `00_必读/02_安全性保障.md`（实际文件 `02_安全性保障.md`），§25 只留硬结论与检查；不变式 J25/J26 与 §19 的 9 个安全测试原地保留。本规范文件号 02→03，其余必读 01–10 顺延为 02–11，全仓引用同步。 |
| v5.3 | 2026-12-16 | **单规范收口**：文档移入 `00_必读/03_geom23 USD 规范.md` 并成为全仓唯一规范；新增 §27 方向契约（合并原《语义与口径统一规范》§一–§九，改写为 USD 原生：`upAxis=Z`/`metersPerUnit=1`/相机 `−Z`/灯沿局部 `−Z`/`rotateXYZ≡Rz·Ry·Rx`/`(M⁻¹)ᵀ`/UV 左下/反向 Z/唯一转换点）；新增 §28 单规范收口记录，废止 `01_功能支持`、`02_设计规范`、`03_知识库` 全部分散文档。 |
| v5.2 | 2026-12-16 | 新增 §25 安全性检查：25.1 三档判据；25.2 链接 libusd 会拖进的 22 个第三方库逐条列产地/许可证/何时需要（唯一中国来源 RapidJSON-MIT），结论不链接、只依公开规范自研；25.3 纯 Rust 路线新增依赖表；25.4 供应链 11 条闸门 + `DependencyRecord`；25.5 不可信输入加固（`Limits` 17 项 + 12 条入口规则）；25.6 零执行原则（`info:sourceCode` 与 `plugInfo.json`）；25.7 与 `70`/`02 §5` 的分工。§17 增 J25–J26，§19 增 9 个安全测试。 |
| v5.1 | 2026-12-16 | 补「文件与组合」五章：§20 保留清单（`UnknownAttr` / `UnknownValue` / `Meta` / `ApiSchema`，12 条）；§21 组合与层（`Layer` / `LayerOffset` / `Arc` / `Provenance`，14 条 + `Stage` 增量）；§22 实例与集合（`Instancing` / `Instancer` / `Collection`，20 条，废弃 `LightSet`）；§23 时间与烘焙（`BakePolicy` / `SAMPLES_PER_PERIOD`，12 条 + 可动画白名单）；§24 边界与并置文件（`Sidecar` / `Pick`，12 条 + 现状对照）。§17 增 J19–J24，§18 增 33 行，§19 增 29 个测试。 |
| v5.0 | 2026-12-16 | 合并《数据结构规范 v4.0》与《场景树规范 v1.0》为一份：§1–§3 基础类型与舞台、§4–§6 场景树/变换树/可见性、§7 几何、§8–§9 材质节点树与绑定、§10–§13 光/相机/出图/场景根、§14–§15 诊断与装配态、§16 求值顺序、§17 不变式 18 条、§18 属性对照、§19 验收 27 条。 |
