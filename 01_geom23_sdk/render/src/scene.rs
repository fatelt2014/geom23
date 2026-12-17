// 部分符合USD标准：差在 §4.3 的图元（只有 `Sphere`/`Cube`/`Plane`，缺 `Mesh`/`Instancer`）、§5 的变换（固定 T·R·S，装不下 `xformOpOrder`）、§8.4 的材质（缺 6 个 `UsdPreviewSurface` 输入）
// 见 00_doc/00_必读/03_geom23 USD 规范.md §4 / §5 / §8
//! 是什么：全库唯一的场景数据模型——对象（图元 + 摆放 + 六通道材质 + 可见性三态）、灯表、场景级环境光、天空。
//! 参数和返回：`Scene { objects, lights, sky }`（环境照明由 `lights` 里的 `Dome` 承担，§10.4）；`Object::{prim, transform, material, visibility}`，有效可见性用 `Object::visible_in(父可见)` 取；
//!   `Prim::{Sphere, Cube, Plane}`；`Material` 的六个 `MapSlot`。
//! 一般用法：场景层只管「有什么」，一个 `Scene` 喂给三档渲染：光栅化按 `Prim` 生成网格 + `Object` 摆位，
//!   光线追踪按 `Prim` 的解析形求交，视线路径只换求交方式，不换场景。
//! 用在案例：3D 案例 的 `sence::World`；`3D::render::raytrace` 的场景编译。
//!
//! 为什么长这样：渲染求值用的场景（图元 + USD 灯表 + 天空/Dome 纹理）；
//! 场景真值以 USD `Stage`（`geom23-usd`）为准，`Material` 字段按 UsdPreviewSurface 输入命名，
//! 环境照明只能来自 `Dome` 灯（§10.4）。
//!
//! 方向与符号约定：`Transform` 是**列主序右乘** `p_world = T·R·S·p_local`，`rotation_deg` 按右手法则、
//! 绕世界轴；`Prim::Plane` 的局部平面是 `XY`、法线 `+Z`；`Material.normal` 在切线空间（`+X` 切线、
//! `+Y` 副切线、`+Z` 法线）；`Sun.dir` 指向光源（`L`）、`Spot.travel` 是发射方向（`t`，灯局部 `−Z`）（见 `light.rs` 与 06）。

use geom23_core::math::{Color, EulerOrder, Mat4, Quat, Vec2, Vec3};

use crate::light::{Dome, Light};

/// 纹理池里的编号（真实纹理在场景宿主手里，`01` 只记编号，不持有像素）。
pub type TextureId = u32;

/// 是什么：一次 UV 采样的变换：平铺、偏移、旋转、取哪一套 UV。
/// 用在哪：`MapSlot.uv`；**只在采样器里算一次**，着色器与烘培都从这儿取，不许各写一份。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvTransform {
    /// 缩放前的平移（UV 单位）。
    pub offset: Vec2,
    /// 平铺次数：`1` = 原样，`2` = 铺两遍。
    pub tiling: Vec2,
    /// 在 UV 平面内绕 `(0.5, 0.5)` 的旋转（度），正向为 `+U` 转向 `+V`。
    pub rotation_deg: f32,
    /// UV 通道号（`0` = `uv0`，本项目只生成 `uv0`）。
    pub channel: u8,
}

impl UvTransform {
    /// 恒等变换（不缩放、不平移、不旋转，取 `uv0`）。
    pub const IDENTITY: Self = Self {
        offset: Vec2::ZERO,
        tiling: Vec2::ONE,
        rotation_deg: 0.0,
        channel: 0,
    };

    /// 是什么：把图元自带的 `uv0` 变成这条通道实际采样的 UV。
    /// 返回：`Vec2`。用在哪：软光栅采样、光照贴图、光线追踪的纹理取值——全库唯一实现。
    pub fn apply(&self, uv: Vec2) -> Vec2 {
        // 先绕 (0.5, 0.5) 旋转，再平铺，最后平移。
        let rad = self.rotation_deg.to_radians();
        let (s, co) = (rad.sin(), rad.cos());
        let p = Vec2::new(uv.x - 0.5, uv.y - 0.5);
        let r = Vec2::new(co * p.x - s * p.y, s * p.x + co * p.y);
        Vec2::new(
            r.x * self.tiling.x + 0.5 + self.offset.x,
            r.y * self.tiling.y + 0.5 + self.offset.y,
        )
    }
}

impl Default for UvTransform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// 是什么：一个贴图通道：贴图（可空）+ 采样变换 + 标量因子 + 纯色值。
/// 用在哪：`Material` 的每个颜色/灰度输入都是它；纯色就是 `texture = None` + `color` 带颜色。
///
/// 颜色口径（§1.3 / §8.4）：`color` 存**线性** RGB，场景里不存 sRGB。
/// sRGB 只在进场景那一刻解码一次（`color_of_srgb`），`from_hex` 只留在 UI 层——旧写法把 u8 sRGB
/// 存进场景，每次着色再解码一遍，舞台 `diffuseColor` 与场景基色永远差一次转换。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapSlot {
    /// `None` = 不贴图，只用 `color` / `factor`。纯色 = `None` + `color` 取那个颜色。
    pub texture: Option<TextureId>,
    /// 这条通道自己的 UV 变换（每通道各一份，不共用）。
    pub uv: UvTransform,
    /// 标量因子：颜色通道里是乘数（纯色时 1.0），灰度通道里就是那个常量。
    pub factor: f32,
    /// 颜色通道的纯色值，**线性** RGB；灰度通道为 `[1, 1, 1]`。
    pub color: [f32; 3],
}

impl MapSlot {
    /// 是什么：纯色（不贴图），颜色已经是线性值。
    pub const fn color_of_linear(color: [f32; 3]) -> Self {
        Self {
            texture: None,
            uv: UvTransform::IDENTITY,
            factor: 1.0,
            color,
        }
    }

    /// 是什么：纯色（不贴图），入参是 sRGB 显示色——**唯一**允许解码的地方。
    pub fn color_of_srgb(color: Color) -> Self {
        Self::color_of_linear(linear_of_srgb(color))
    }

    /// 是什么：纯灰度（`metallic` / `roughness` / `occlusion` 那类标量输入）。
    pub const fn gray(value: f32) -> Self {
        Self {
            texture: None,
            uv: UvTransform::IDENTITY,
            factor: value,
            color: [1.0, 1.0, 1.0],
        }
    }

    /// 是什么：贴图通道，`factor` 做乘数（颜色通道用 `[1,1,1]` 表示不染色）。
    pub fn textured(id: TextureId) -> Self {
        Self {
            texture: Some(id),
            uv: UvTransform::IDENTITY,
            factor: 1.0,
            color: [1.0, 1.0, 1.0],
        }
    }

    /// 是什么：这条通道的线性颜色（`color × factor`）。
    pub fn linear_color(&self) -> [f32; 3] {
        [
            self.color[0] * self.factor,
            self.color[1] * self.factor,
            self.color[2] * self.factor,
        ]
    }
}

/// 是什么：sRGB 显示色 → 线性 RGB（逐分量，IEC 61966-2-1 折线）。
/// 用在哪：`MapSlot::color_of_srgb` 与案例把面板颜色塞进场景的那一刻；别的地方不该出现。
pub fn linear_of_srgb(color: Color) -> [f32; 3] {
    let l = geom23_core::math::Rgba8::from(color).to_linear();
    [l.r, l.g, l.b]
}

/// 玻璃折射率：`Material::ior` 的默认值。**全库只此一处**——光追侧 `raytrace::IOR_DEFAULT`
/// 与 `pbr::Material::default().ior` 都取这一份，免得三处各写一个 1.5。
pub const IOR_GLASS: f32 = 1.5;

/// 材质：字段名按 USD `UsdPreviewSurface` 输入命名，**16 个输入齐备**（§8.4.6）：
/// `diffuse_color` / `metallic` / `roughness` / `normal` / `occlusion` / `displacement` / `opacity` /
/// `opacity_threshold` / `emissive_color` / `emissive_strength` / `ior` / `specular_color` /
/// `use_specular_workflow` / `clearcoat` / `clearcoat_roughness` / `occlusion_strength`。
///
/// 为什么补齐这 6 个：缺 `specularColor` 与 `useSpecularWorkflow`，specular workflow 的材质到了渲染侧
/// 就退化成 metallic，舞台里写的镜面色没人读；缺 `clearcoat*` / `occlusionStrength` / `emissiveStrength`
/// 同理——值能在 `.usda` 里来回，却进不了着色。
///
/// `refraction` 是渲染器私有折射开关，**不是** USD `inputs:opacity`（§8）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub diffuse_color: MapSlot,
    pub metallic: MapSlot,
    pub roughness: MapSlot,
    pub normal: MapSlot,
    pub occlusion: MapSlot,
    pub displacement: MapSlot,
    /// USD `inputs:opacity`（0..1，1 = 不透明；镂空/透明）。
    pub opacity: MapSlot,
    /// USD `inputs:opacityThreshold`（低于该值的 opacity 被裁掉；0 = 不裁）。
    pub opacity_threshold: f32,
    /// USD `inputs:emissiveColor`（线性）。
    pub emissive_color: MapSlot,
    /// USD `inputs:emissiveStrength`（默认 1）。
    pub emissive_strength: MapSlot,
    /// 折射率（USD `inputs:ior`，默认 1.5 = 玻璃）。
    pub ior: f32,
    /// USD `inputs:specularColor`（线性，默认 `0.5` 灰，与 `SurfaceConst` 同值）。
    pub specular_color: MapSlot,
    /// USD `inputs:useSpecularWorkflow`（`false` = metallic workflow，默认）。
    pub use_specular_workflow: bool,
    /// USD `inputs:clearcoat`（默认 0）。
    pub clearcoat: MapSlot,
    /// USD `inputs:clearcoatRoughness`（默认 0.01）。
    pub clearcoat_roughness: MapSlot,
    /// USD `inputs:occlusionStrength`（默认 1）。
    pub occlusion_strength: MapSlot,
    /// 渲染器私有折射权重 0..1（默认 0）；**不是** USD 输入（§8 禁止用 transmit 冒充 opacity）。
    pub refraction: f32,
}

impl Material {
    /// 是什么：温和的默认材质（浅灰、非金属、半粗糙、无贴图）。
    /// 参数 `color`：sRGB 显示色（面板色），进场景时解码成线性存下来。
    pub fn solid(color: Color) -> Self {
        Self {
            diffuse_color: MapSlot::color_of_srgb(color),
            metallic: MapSlot::gray(0.0),
            roughness: MapSlot::gray(0.6),
            normal: MapSlot::gray(1.0),
            occlusion: MapSlot::gray(1.0),
            displacement: MapSlot::gray(0.0),
            opacity: MapSlot::gray(1.0),
            opacity_threshold: 0.0,
            emissive_color: MapSlot::color_of_linear([0.0, 0.0, 0.0]),
            emissive_strength: MapSlot::gray(1.0),
            // 界面标量的「不存在」取值：折射率仍是玻璃的 1.5（改 refraction 时才生效），折射权重 0。
            ior: IOR_GLASS,
            specular_color: MapSlot::color_of_linear([0.5, 0.5, 0.5]),
            use_specular_workflow: false,
            clearcoat: MapSlot::gray(0.0),
            clearcoat_roughness: MapSlot::gray(0.01),
            occlusion_strength: MapSlot::gray(1.0),
            refraction: 0.0,
        }
    }

    /// 是什么：线性反照率（`[r, g, b]`，0..1），光线追踪与烘培要用。
    /// 说明：场景里已经是线性值，**不再解码**（旧写法在这里做 sRGB 解码，等于把 u8 口径带进场景）。
    pub fn linear_diffuse_color(&self) -> [f32; 3] {
        self.diffuse_color.linear_color()
    }
}

impl Default for Material {
    fn default() -> Self {
        Self::solid(Color::from_hex(0xB0B8C4))
    }
}

/// 是什么：`xformOpOrder` 里认得的三种算子（USD `xformOp:translate` / `xformOp:rotateXYZ` / `xformOp:scale`）。
///
/// 为什么要有这个东西：变换的**顺序是数据**，不是常量。`T·R·S` 与 `S·R·T` 对同一组数值给出
/// 不同的矩阵（先缩放再平移 ≠ 先平移再缩放），而旧结构把顺序写死在 `from_trs` 里，
/// 舞台里写的 `xformOpOrder` 一到渲染侧就被丢弃，怎么排都出同一张图。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum XformOp {
    /// `xformOp:translate`（米）。
    Translate,
    /// `xformOp:rotateXYZ`（度，右手法则）。
    RotateXyz,
    /// `xformOp:scale`。
    Scale,
}

impl XformOp {
    /// USD 属性名（回写舞台时逐项写 `xformOpOrder = [...]`）。
    pub const fn usd_name(self) -> &'static str {
        match self {
            XformOp::Translate => "xformOp:translate",
            XformOp::RotateXyz => "xformOp:rotateXYZ",
            XformOp::Scale => "xformOp:scale",
        }
    }

    /// 读 USD 属性名；本层不认的算子（`xformOp:orient` / `xformOp:transform` / `!resetXformStack!` 等）返回 `None`。
    pub fn from_usd_name(name: &str) -> Option<Self> {
        match name {
            "xformOp:translate" => Some(XformOp::Translate),
            "xformOp:rotateXYZ" => Some(XformOp::RotateXyz),
            "xformOp:scale" => Some(XformOp::Scale),
            _ => None,
        }
    }
}

/// 是什么：算子顺序（`xformOpOrder`），`1..=3` 个互不重复的算子，按**书写顺序依次右乘**。
/// 方向与符号约定：`p_world = op₀ · op₁ · op₂ · p_local`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OpOrder {
    ops: [XformOp; 3],
    len: u8,
}

impl OpOrder {
    /// USD 的常规顺序：`["xformOp:translate", "xformOp:rotateXYZ", "xformOp:scale"]`。
    pub const TRS: Self = Self {
        ops: [XformOp::Translate, XformOp::RotateXyz, XformOp::Scale],
        len: 3,
    };

    /// 是什么：按给定顺序建一份；空列表、超过 3 项、出现重复算子都返回 `None`。
    pub fn new(ops: &[XformOp]) -> Option<Self> {
        if ops.is_empty() || ops.len() > 3 {
            return None;
        }
        let mut out = [XformOp::Scale; 3];
        for (i, op) in ops.iter().enumerate() {
            if ops[..i].contains(op) {
                return None;
            }
            out[i] = *op;
        }
        Some(Self {
            ops: out,
            len: ops.len() as u8,
        })
    }

    /// 是什么：按书写顺序排列的算子。
    pub fn as_slice(&self) -> &[XformOp] {
        &self.ops[..self.len as usize]
    }
}

impl Default for OpOrder {
    fn default() -> Self {
        Self::TRS
    }
}

/// 是什么：摆放。数值三件（平移 / 欧拉旋转 / 缩放）+ **顺序**（`xformOpOrder`）；图元自己永远在局部原点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// 平移（米）。
    pub translation: Vec3,
    /// 欧拉旋转（度，`XYZ` 顺序，右手法则）。
    pub rotation_deg: Vec3,
    /// 各轴缩放（相对图元的本征尺寸，`1` = 原样）。
    pub scale: Vec3,
    /// 算子的相乘顺序（默认 `T·R·S`，与 USD 常规写法一致）。
    pub order: OpOrder,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation_deg: Vec3::ZERO,
        scale: Vec3::ONE,
        order: OpOrder::TRS,
    };

    pub const fn at(translation: Vec3) -> Self {
        Self {
            translation,
            rotation_deg: Vec3::ZERO,
            scale: Vec3::ONE,
            order: OpOrder::TRS,
        }
    }

    /// 是什么：换一份算子顺序（舞台写的是 `S·R·T` 就照它算，不悄悄改回 `T·R·S`）。
    pub const fn with_order(self, order: OpOrder) -> Self {
        Self {
            translation: self.translation,
            rotation_deg: self.rotation_deg,
            scale: self.scale,
            order,
        }
    }

    /// 是什么：按 `order` 依次右乘出来的模型矩阵（列主序右乘）。
    /// 方向与符号约定：默认 `p_world = T·R·S·p_local`，正角按右手法则；顺序由 `self.order` 决定。
    pub fn matrix(&self) -> Mat4 {
        let r = self.rotation_deg * (std::f32::consts::PI / 180.0);
        let rot = Quat::from_euler(EulerOrder::Xyz, r.x, r.y, r.z);
        let mut m = Mat4::IDENTITY;
        for op in self.order.as_slice() {
            let step = match op {
                XformOp::Translate => Mat4::from_trs(self.translation, Quat::IDENTITY, Vec3::ONE),
                XformOp::RotateXyz => Mat4::from_trs(Vec3::ZERO, rot, Vec3::ONE),
                XformOp::Scale => Mat4::from_trs(Vec3::ZERO, Quat::IDENTITY, self.scale),
            };
            m = m * step;
        }
        m
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// 是什么：网格池下标（`Scene::meshes`）。舞台里一个 `Mesh` prim 对应池里一份 `MeshData`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MeshId(pub u32);

/// 是什么：材质池下标（`Scene::materials`）。舞台里一个 `Material` 对应池里一份，多个 drawer 共用。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MaterialId(pub u32);

/// 是什么：图元的**形状**。这里只写「多大、什么形状」，**不写织多密**。
///
/// 分界线（`00_doc/00_必读/03_geom23 USD 规范.md` 与 `3D::geom::ops` 同一条规矩）：
///
/// - **形状**（半径、半边、半宽）属于模型，落在这里——它决定「这个物体是什么」；
/// - **密度与细分**（球织几条经线、平面切几格、倒角切几段）属于**操作**，落在生成网格
///   那一侧（`3D::geom::ops` 或案例自己的建模代码），并且可以被随时换掉而不改场景内容。
///
/// 为什么之前这里有 `segments` / `rings` / `cells`：那是把它们当成了「图元的旋钮」。
/// 后果是模型里存着一份**没有任何人读**的密度数字（网格其实由案例侧生成），
/// 既误导读者「改这里就能改面数」，又让序列化出来的场景带着一个假的负载参数。
/// 现在这些字段全部删掉：要万面球，是「用更细的操作生成网格」，不是「换一个图元」。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prim {
    /// 球：半径在局部单位里，球心在局部原点。
    Sphere { radius: f32 },
    /// 立方体：半边长，中心在局部原点，边长 `2 × half`。
    Cube { half: f32 },
    /// 平面：局部 `XY` 平面上的一块，法线为局部 `+Z`。
    Plane { half: Vec2 },
    /// 三角网格：形状在 `Scene::meshes` 里（装配层把舞台 `Mesh` prim 折成一份 `MeshData`）。
    ///
    /// 为什么要有它：舞台里绝大多数东西是 `Mesh`。只认三种解析形，网格模型到了渲染侧就没有落点，
    /// 装配层只能把它们「翻译」成球/立方体近似，或者干脆丢掉。
    Mesh { mesh: MeshId },
}

impl Prim {
    /// 是什么：球（只给半径）。
    pub const fn sphere(radius: f32) -> Self {
        Self::Sphere { radius }
    }

    /// 是什么：立方体（只给半边）。
    pub const fn cube(half: f32) -> Self {
        Self::Cube { half }
    }

    /// 是什么：水平面（只给半宽）。
    pub const fn plane(half: f32) -> Self {
        Self::Plane {
            half: Vec2::new(half, half),
        }
    }

    /// 是什么：网格（只给池下标）。
    pub const fn mesh(mesh: MeshId) -> Self {
        Self::Mesh { mesh }
    }

    /// 是不是解析形（球 / 立方体 / 平面）。光追的解析求交只走这三种，网格走三角求交。
    pub const fn is_analytic(&self) -> bool {
        !matches!(self, Prim::Mesh { .. })
    }

    /// 是什么：解析包围球（`center` + `radius`），剔除与光线追踪共用。
    /// 返回：网格图元返回 `None`——它的包围盒在池里，用 `Scene::world_bounds` 取。
    pub fn bounds(&self) -> Option<(Vec3, f32)> {
        match *self {
            Prim::Sphere { radius } => Some((Vec3::ZERO, radius)),
            Prim::Cube { half } => Some((Vec3::ZERO, half * 3.0_f32.sqrt())),
            Prim::Plane { half } => Some((Vec3::ZERO, half.length())),
            Prim::Mesh { .. } => None,
        }
    }

    /// 是什么：图元在**局部坐标系**里的网格（半径 / 半边已经落进顶点，§4.3.4）。
    ///
    /// 为什么放这儿：形状只有一个真值——`Prim` 的 `radius` / `half`。网格按它生成一次，
    /// 模型矩阵只做 TRS。旧写法把球的半径乘进模型矩阵，解析球按 `radius`、网格球按 1 米，
    /// 换条渲染路径球就变大；现在网格球与解析球读同一个 `radius`。
    ///
    /// 分段数是**密度**、不是形状（同 `3D::geom::ops` 的分界），这里取「够看」的固定档；
    /// 要更密由操作侧自己生成网格，不走这个便利口。网格图元返回 `None`（它在池里）。
    pub fn mesh_data(&self) -> Option<crate::mesh::generate::MeshData> {
        match *self {
            Prim::Sphere { radius } => Some(
                crate::mesh::generate::sphere_segments(48, 24).scaled(radius.max(0.0)),
            ),
            Prim::Cube { half } => Some(crate::mesh::generate::cube(half)),
            Prim::Plane { half } => Some(crate::mesh::generate::plane([half.x, half.y])),
            Prim::Mesh { .. } => None,
        }
    }
}

/// 是什么：可见性三态（USD `visibility`，§6 V1：`inherited` / `visible` / `invisible`）。
///
/// 为什么不能压成 `bool`：`bool` 只能表达"现在看不看得见"，丢掉了"这条是不是自己写的"。
/// 压平之后回写舞台只能写 `visible`：父节点一关，本来只是跟随的子节点就被固化成"显式可见"，
/// 父子关系断了；反过来，子节点写 `inherited` 也表达不出来。三态是**登记值**，有效值沿父链取与。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Visibility {
    /// 没写：跟随父链（根节点视父为可见）。
    #[default]
    Inherited,
    /// 显式可见：父被藏也照样出现。
    Visible,
    /// 显式不可见：只藏自己与自己的子树。
    Invisible,
}

impl Visibility {
    /// 是否在舞台里登记过（`Inherited` = 没登记，回写时不该凭空写一条 `visible`）。
    pub const fn is_authored(self) -> bool {
        !matches!(self, Visibility::Inherited)
    }

    /// 有效可见性：`Inherited` 跟随 `parent_visible`，另两态自己说了算（§6「沿父链取与」）。
    pub const fn effective_in(self, parent_visible: bool) -> bool {
        match self {
            Visibility::Visible => true,
            Visibility::Invisible => false,
            Visibility::Inherited => parent_visible,
        }
    }

    /// USD 令牌（`.usda` 里 `visibility = "inherited"` 那一列）。
    pub const fn usd_token(self) -> &'static str {
        match self {
            Visibility::Inherited => "inherited",
            Visibility::Visible => "visible",
            Visibility::Invisible => "invisible",
        }
    }

    /// 读 USD 令牌；不认识的返回 `None`（调用方决定是报错还是退回 `Inherited`）。
    pub fn from_usd_token(token: &str) -> Option<Self> {
        match token {
            "inherited" => Some(Visibility::Inherited),
            "visible" => Some(Visibility::Visible),
            "invisible" => Some(Visibility::Invisible),
            _ => None,
        }
    }
}

/// 是什么：场景里的一个对象：一个图元 + 世界矩阵 + 材质池下标 + 可见性。
/// 说明：**没有"地面对象"这种语义**——地面就是第一个 `Prim::Plane` 对象，一样能被选中/移动/改色。
///
/// 为什么材质不再是内联字段：舞台里一个 `Material` 被多个 drawer 共用（`material:binding` 是引用，
/// 不是拷贝）。内联之后「同一份材质」在场景里变成 N 份，改一处只改到一份，材质池是 §8 的绑定语义。
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub prim: Prim,
    /// 世界矩阵：装配层直接给舞台 `XformCache` 算好的矩阵；手搓场景由 `Transform::matrix()` 乘出来。
    pub world: Mat4,
    /// 材质池下标（`Scene::materials`）；`Scene::material(id)` 取。
    pub material: MaterialId,
    /// 登记值（三态）；有效值用 `visible_in(父是否可见)` 现算，别在这里压平。
    pub visibility: Visibility,
}

impl Object {
    /// 是什么：手搓对象——摆放用 `Transform`（含 `xformOpOrder`），材质按下标引用。
    pub fn new(prim: Prim, transform: Transform, material: MaterialId) -> Self {
        Self::with_world(prim, transform.matrix(), material)
    }

    /// 是什么：装配对象——世界矩阵已经是舞台上算好的那一个（含父链、`xformOpOrder`、非 TRS 算子）。
    pub fn with_world(prim: Prim, world: Mat4, material: MaterialId) -> Self {
        Self {
            prim,
            world,
            material,
            visibility: Visibility::Inherited,
        }
    }

    /// 是什么：有效可见性——把登记值沿父链取与。
    ///
    /// 参数 `parent_visible`：父节点（或舞台 `ForwardCache`）算出来的有效值；根节点传 `true`。
    /// 为什么不缓存成字段：缓存就得在父节点改动时同步刷新整棵子树，装配前拍平的 `bool` 正是旧写法丢 `inherited` 的原因。
    pub fn visible_in(&self, parent_visible: bool) -> bool {
        self.visibility.effective_in(parent_visible)
    }

    /// 是什么：世界矩阵（**只做摆放**，不含图元本征尺寸、不含半径——§4.3.4 / §5）。
    pub fn model(&self) -> Mat4 {
        self.world
    }
}

/// 是什么：天空（只有光线会打到天上的那条路看得见）。
/// 参数：天顶色、地平色（线性 RGB）。
///
/// 归属：天空**不是**场景级字段，而是 `DomeLight` 的程序化贴图参数（sidecar，§10.4）——
/// 存进 [`Dome::sky`](crate::light::Dome::sky)，从 [`Scene::sky`] 取回。这样环境亮度与天空颜色
/// 只有一个来源（穹顶灯），不会出现「灯调暗了天空还亮着」。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub horizon: [f32; 3],
    pub zenith: [f32; 3],
}

impl Sky {
    /// 是什么：直接给两色（`const` 用；面板与舞台写进来时走这里）。
    pub const fn new(horizon: [f32; 3], zenith: [f32; 3]) -> Self {
        Self { horizon, zenith }
    }

    /// 缺省天空（与 `Default` 同一份数值，`const` 可达）。
    pub const DEFAULT: Sky = Sky {
        horizon: [0.255, 0.300, 0.380],
        zenith: [0.030, 0.058, 0.125],
    };

    /// 没有天空：两色全黑。场景里没有穹顶灯时 `Scene::sky()` 给这一份。
    pub const NONE: Sky = Sky {
        horizon: [0.0; 3],
        zenith: [0.0; 3],
    };

    /// 是什么：按「视线上扬量」取天空色。参数 `up` = 视线方向的 `+Z` 分量（已归一化，`-1..=1`）。
    /// 返回：线性 RGB。地平线以下（`up < 0`）一律取地平色——地面由几何盖住，不该出现第二条地平线。
    /// 用在哪：光栅档的天空填充（`sky::fill_soft`）与光追档的 `radiance` 兜底，**同一份取色**。
    pub fn color_at(&self, up: f32) -> [f32; 3] {
        let t = up.clamp(0.0, 1.0);
        [
            self.horizon[0] + (self.zenith[0] - self.horizon[0]) * t,
            self.horizon[1] + (self.zenith[1] - self.horizon[1]) * t,
            self.horizon[2] + (self.zenith[2] - self.horizon[2]) * t,
        ]
    }
}

impl Default for Sky {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// 是什么：场景：网格池 + 材质池 + 对象表 + USD 灯表（含 `Dome` 环境灯，天空是它的 sidecar）。
/// 说明：环境照明与天空都由 `lights` 里的 `Dome` 提供（§10.4）；相机不在场景里，由 `CameraRig` 持有。
///
/// 为什么池化：舞台的 `Mesh` / `Material` 都是**被引用**的东西。池化之后「同一份材质被两个对象共用」
/// 才表达得出来（改一次全变），装配层也不必为每个 drawer 复制一份几何。
///
/// 为什么没有 `sky` 字段：天空是 `DomeLight` 的程序化贴图参数，只能有一个环境来源。
/// 留一个场景级 `sky` 字段就等于「灯调暗了天空还亮着」的第二个真值（§10.4 / §24.1）；
/// 需要天空的读者走 [`Scene::sky`]，需要改天空的写入者走 [`Scene::set_sky`]。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub meshes: Vec<crate::mesh::generate::MeshData>,
    pub materials: Vec<Material>,
    pub objects: Vec<Object>,
    pub lights: Vec<Light>,
}

impl Scene {
    /// 是什么：空场景（没有网格、没有材质、没有灯）。
    pub fn empty() -> Self {
        Self::default()
    }

    /// 是什么：往网格池放一份几何。
    pub fn push_mesh(&mut self, mesh: crate::mesh::generate::MeshData) -> MeshId {
        self.meshes.push(mesh);
        MeshId((self.meshes.len() - 1) as u32)
    }

    /// 是什么：往材质池放一份材质。
    pub fn push_material(&mut self, material: Material) -> MaterialId {
        self.materials.push(material);
        MaterialId((self.materials.len() - 1) as u32)
    }

    /// 是什么：按上下标取材质（越界返回 `None`，别静默给默认值）。
    pub fn material(&self, id: MaterialId) -> Option<&Material> {
        self.materials.get(id.0 as usize)
    }

    /// 是什么：按上下标取网格。
    pub fn mesh(&self, id: MeshId) -> Option<&crate::mesh::generate::MeshData> {
        self.meshes.get(id.0 as usize)
    }

    /// 是什么：手搓一个对象（材质值顺手进池），返回对象下标。
    pub fn push_object(&mut self, prim: Prim, transform: Transform, material: Material) -> usize {
        let mid = self.push_material(material);
        self.objects.push(Object::new(prim, transform, mid));
        self.objects.len() - 1
    }

    /// 是什么：场景里的 `DomeLight`（环境照明唯一来源，§10.4）。
    pub fn dome(&self) -> Option<&Dome> {
        self.lights.iter().find_map(|l| match l {
            Light::Dome(d) => Some(d),
            _ => None,
        })
    }

    /// 把 `dome` 作为 `DomeLight` 入灯表（§10.4：没有场景级 ambient 标量）。
    pub fn push_dome(&mut self, dome: Dome) {
        self.lights.push(Light::Dome(dome));
    }

    /// 场景天空（`DomeLight` 的 sidecar 参数）。
    ///
    /// 为什么从灯里取：天空与环境亮度必须是同一盏灯的两种表现，否则调暗穹顶背景仍然亮。
    /// 没有穹顶灯时给 `Sky::NONE`（黑）：没有环境光就不该有一条自亮的天空。
    pub fn sky(&self) -> Sky {
        self.dome().map(|d| d.sky).unwrap_or(Sky::NONE)
    }

    /// 改场景天空：没有穹顶灯就先补一盏（默认色、全强度），再把两色写进它的 sidecar。
    pub fn set_sky(&mut self, sky: Sky) {
        match self.lights.iter_mut().find_map(|l| match l {
            Light::Dome(d) => Some(d),
            _ => None,
        }) {
            Some(dome) => dome.sky = sky,
            None => self.push_dome(Dome {
                sky,
                ..Dome::default()
            }),
        }
    }

    /// 环境辐照度（线性 RGB），来自 `Dome`；没有 Dome 时为 0。
    pub fn environment(&self) -> [f32; 3] {
        self.dome().map(|d| d.irradiance()).unwrap_or([0.0; 3])
    }

    /// 环境标量（由 `Dome` 派生的亮度，供旧式标量着色路径使用）。
    pub fn ambient(&self) -> f32 {
        let e = self.environment();
        (0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2]).clamp(0.0, 1.0)
    }

    /// 是什么：可见对象的下标表（渲染、拾取都从这里取）。
    /// 说明：根层按父可见取与（`Inherited` 在根上等于可见）；父子关系由装配层带下来。
    pub fn visible(&self) -> impl Iterator<Item = (usize, &Object)> {
        self.objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.visible_in(true))
    }

    /// 是什么：第一个可见的 `Prim::Plane`——阴影与光追的承接面。
    /// 说明：这不是"地面语义"，只是"取列表里第一块平面当承接面"（07 §二）。
    pub fn receiver(&self) -> Option<(usize, &Object)> {
        self.visible()
            .find(|(_, o)| matches!(o.prim, Prim::Plane { .. }))
    }

    /// 是什么：某个对象的世界包围球 `(center, radius)`。
    /// 说明：解析形读 `Prim::bounds`，网格读池里那份几何的包围盒再按世界矩阵缩放。
    /// 用在哪：视锥剔除、拾取初筛、光追 BVH。
    pub fn world_bounds(&self, index: usize) -> Option<(Vec3, f32)> {
        let object = self.objects.get(index)?;
        let (local_min, local_max, local_r) = match object.prim {
            Prim::Mesh { mesh } => {
                let (min, max) = self.mesh(mesh)?.bounds();
                let r = (0..3)
                    .map(|k| (max[k] - min[k]).abs() * 0.5)
                    .fold(0.0f32, f32::max);
                (Vec3::from(min), Vec3::from(max), r * 3.0_f32.sqrt())
            }
            _ => {
                let (_, r) = object.prim.bounds()?;
                (Vec3::ZERO, Vec3::ZERO, r)
            }
        };
        let center = object
            .world
            .transform_point3(Vec3::new(
                (local_min.x + local_max.x) * 0.5,
                (local_min.y + local_max.y) * 0.5,
                (local_min.z + local_max.z) * 0.5,
            ));
        let (_, _, s) = object.world.decompose();
        let scale = s.x.abs().max(s.y.abs()).max(s.z.abs());
        Some((center, local_r * scale))
    }

    /// 是什么：**主太阳**——灯表里强度最大的那盏平行光。
    /// 为什么不是「第一盏」：场景里可能有补光太阳（见 `03` 的 `stage::lights`），
    /// 天空亮斑、阴影方向、环境光曲线必须跟着**最亮的那盏**走；跟着「第一盏」时，
    /// 谁在列表前面谁说了算，加删补光就会让整片天空换个太阳。
    pub fn primary_sun(&self) -> Option<&crate::light::Distant> {
        self.lights
            .iter()
            .filter_map(|l| match l {
                crate::light::Light::Distant(s) => Some(s),
                _ => None,
            })
            .max_by(|a, b| a.intensity.total_cmp(&b.intensity))
    }

    /// 是什么：太阳方向（取**主太阳**，指向光源）。
    /// 方向与符号约定：返回的是 `L`（指向光源），不是光线行进方向。
    pub fn sun_dir(&self) -> Option<Vec3> {
        self.primary_sun().map(|s| s.dir.normalized_or_zero())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_is_translate_rotate_scale() {
        let t = Transform {
            translation: Vec3::new(1.0, 2.0, 3.0),
            rotation_deg: Vec3::ZERO,
            scale: Vec3::splat(2.0),
            ..Transform::IDENTITY
        };
        let p = t.matrix().transform_point3(Vec3::new(1.0, 0.0, 0.0));
        assert!((p - Vec3::new(3.0, 2.0, 3.0)).length() < 1e-5);
    }

    #[test]
    fn op_order_is_data() {
        // §5：`xformOpOrder` 是数据，调换它出图不同（验收 `op_order_is_data`）。
        let t = Transform {
            translation: Vec3::new(10.0, 0.0, 0.0),
            rotation_deg: Vec3::ZERO,
            scale: Vec3::splat(2.0),
            ..Transform::IDENTITY
        };
        let p = Vec3::new(1.0, 0.0, 0.0);

        // 默认 T·R·S：先缩放再平移 → 2 + 10 = 12。
        assert!(t.order == OpOrder::TRS, "默认顺序是 USD 常规写法");
        let trs = t.matrix().transform_point3(p);
        assert!((trs.x - 12.0).abs() < 1e-5, "{trs:?}");

        // 同一组数值，改成 S·T（先平移再缩放）→ (1 + 10) × 2 = 22。
        let srt = OpOrder::new(&[XformOp::Scale, XformOp::Translate]).expect("两项合法");
        let t2 = t.with_order(srt);
        let out = t2.matrix().transform_point3(p);
        assert!((out.x - 22.0).abs() < 1e-5, "顺序换了图就该变：{out:?}");
        assert!((out - trs).length() > 1e-3, "同一组数值换顺序必须出不同点");

        // 数值没动，只有顺序动：这才是「顺序是数据」。
        assert_eq!(t2.translation, t.translation);
        assert_eq!(t2.scale, t.scale);

        // 顺序的合法性与 USD 名字往返。
        assert!(OpOrder::new(&[]).is_none(), "空顺序不合法");
        assert!(
            OpOrder::new(&[XformOp::Scale, XformOp::Scale]).is_none(),
            "重复算子不合法"
        );
        assert!(
            OpOrder::new(&[
                XformOp::Translate,
                XformOp::RotateXyz,
                XformOp::Scale,
                XformOp::Translate
            ])
            .is_none(),
            "超过 3 项不合法"
        );
        for op in [XformOp::Translate, XformOp::RotateXyz, XformOp::Scale] {
            assert_eq!(XformOp::from_usd_name(op.usd_name()), Some(op));
        }
        assert_eq!(XformOp::from_usd_name("xformOp:orient"), None, "不认的算子不硬塞");
        assert_eq!(
            OpOrder::TRS.as_slice()[0].usd_name(),
            "xformOp:translate",
            "默认顺序首项是 translate"
        );
    }

    #[test]
    fn uv_transform_identity_is_a_no_op() {
        let uv = Vec2::new(0.25, 0.75);
        let out = UvTransform::IDENTITY.apply(uv);
        assert!((out - uv).length() < 1e-6);
    }

    #[test]
    fn uv_tiling_repeats_around_the_center() {
        let t = UvTransform {
            tiling: Vec2::splat(2.0),
            ..UvTransform::IDENTITY
        };
        let out = t.apply(Vec2::new(0.5, 0.5));
        assert!((out - Vec2::new(0.5, 0.5)).length() < 1e-6, "中心点不动");
        assert!((t.apply(Vec2::new(1.0, 0.5)).x - 1.5).abs() < 1e-6);
    }

    #[test]
    fn solid_material_has_no_textures_and_readable_basecolor() {
        let m = Material::solid(Color::from_hex(0x808080));
        assert!(m.diffuse_color.texture.is_none());
        assert!(m.metallic.factor.abs() < 1e-6);
        let a = m.linear_diffuse_color();
        assert!(a[0] > 0.1 && a[0] < 0.5);
    }

    #[test]
    fn material_holds_all_sixteen_usdpreviewsurface_inputs() {
        // §8.4.6 / 验收「16 输入往返 `.usda` 逐字段相等」的渲染侧那一半：
        // 缺一个输入，舞台里写的值就无处可落。
        let m = Material::default();
        let names = [
            ("diffuseColor", m.diffuse_color.color[0].is_finite()),
            ("metallic", m.metallic.factor.is_finite()),
            ("roughness", m.roughness.factor.is_finite()),
            ("normal", m.normal.texture.is_none()),
            ("occlusion", m.occlusion.factor.is_finite()),
            ("displacement", m.displacement.factor.is_finite()),
            ("opacity", m.opacity.factor.is_finite()),
            ("opacityThreshold", m.opacity_threshold.is_finite()),
            ("emissiveColor", m.emissive_color.color[0].is_finite()),
            ("emissiveStrength", m.emissive_strength.factor.is_finite()),
            ("ior", m.ior.is_finite()),
            ("specularColor", m.specular_color.color[0].is_finite()),
            ("useSpecularWorkflow", !m.use_specular_workflow),
            ("clearcoat", m.clearcoat.factor.is_finite()),
            ("clearcoatRoughness", m.clearcoat_roughness.factor.is_finite()),
            ("occlusionStrength", m.occlusion_strength.factor.is_finite()),
        ];
        assert_eq!(names.len(), 16, "UsdPreviewSurface 是 16 个输入");
        for (name, ok) in names {
            assert!(ok, "{name} 没接上");
        }

        // 新增那 6 个输入的默认值与 `geom23_usd::eval::SurfaceConst::default()` 逐项同值
        // （两处各写一份就必须对得上；`diffuse_color` / `roughness` 是场景自己的默认，不比）。
        assert!((m.specular_color.color[0] - 0.5).abs() < 1e-6, "镜面色默认 0.5 灰");
        assert!(!m.use_specular_workflow, "默认 metallic workflow");
        assert!((m.clearcoat.factor).abs() < 1e-6);
        assert!((m.clearcoat_roughness.factor - 0.01).abs() < 1e-6);
        assert!((m.occlusion_strength.factor - 1.0).abs() < 1e-6);
        assert!((m.emissive_strength.factor - 1.0).abs() < 1e-6);
        assert!((m.ior - IOR_GLASS).abs() < 1e-6);
    }

    #[test]
    fn scene_colors_are_linear_not_srgb() {
        // §1.3 / 验收「场景里的基色与舞台 `diffuseColor` 数值相等」：
        // 场景里存线性值，`0x808080` 的 sRGB 0.502 解码后应约 0.2158，而不是 0.502。
        let m = Material::solid(Color::from_hex(0x808080));
        let stored = m.diffuse_color.color[0];
        assert!((stored - 0.2158).abs() < 2e-3, "存的必须是线性值：{stored}");
        assert!((m.linear_diffuse_color()[0] - stored).abs() < 1e-6, "取值不再解码一次");

        // 直接给线性值的通道原样保存（装配层从 `SurfaceConst` 过来就是线性）。
        let slot = MapSlot::color_of_linear([0.18, 0.18, 0.18]);
        assert_eq!(slot.color, [0.18, 0.18, 0.18]);
        assert_eq!(slot.linear_color(), [0.18, 0.18, 0.18]);

        // 因子参与乘算：`color × factor`。
        let tinted = MapSlot {
            factor: 0.5,
            ..MapSlot::color_of_linear([0.4, 0.2, 0.1])
        };
        assert_eq!(tinted.linear_color(), [0.2, 0.1, 0.05]);
    }

    #[test]
    fn sphere_radius_not_in_matrix() {
        // §4.3.4 / 验收 `sphere_radius_not_in_matrix`：改半径不改矩阵，网格球与解析球读同一个 `radius`。
        let t = Transform::at(Vec3::new(1.0, 2.0, 3.0));
        let small = Object::new(Prim::sphere(0.5), t, MaterialId(0));
        let big = Object::new(Prim::sphere(2.0), t, MaterialId(0));
        assert_eq!(small.model(), big.model(), "半径不许进模型矩阵");
        assert_eq!(small.model(), t.matrix(), "模型矩阵只做 TRS");

        // 半径真的落在网格顶点上：包围盒高度 = 2 × radius。
        let (min, max) = big.prim.mesh_data().expect("解析球有网格").bounds();
        assert!((max[2] - 2.0).abs() < 1e-4, "球顶应在 z=+2：{max:?}");
        assert!((min[2] + 2.0).abs() < 1e-4, "球底应在 z=-2：{min:?}");

        // 解析包围球也读同一份半径。
        assert!((big.prim.bounds().expect("解析球").1 - 2.0).abs() < 1e-6);
        assert!((small.prim.bounds().expect("解析球").1 - 0.5).abs() < 1e-6);
    }

    #[test]
    fn cube_and_plane_mesh_carry_their_own_size() {
        let c = Prim::cube(0.5).mesh_data().expect("解析立方体有网格");
        let (min, max) = c.bounds();
        assert!((max[0] - 0.5).abs() < 1e-6 && (min[0] + 0.5).abs() < 1e-6);
        assert_eq!(c.faces(), 12, "立方体 6 面 × 2 三角");

        let p = Prim::plane(3.0).mesh_data().expect("解析平面有网格");
        assert_eq!(p.faces(), 2);
        let (min, max) = p.bounds();
        assert!((max[0] - 3.0).abs() < 1e-6 && (min[1] + 3.0).abs() < 1e-6);
        assert!(p.nrm.iter().all(|n| (n[2] - 1.0).abs() < 1e-6), "平面法线 +Z");
    }

    #[test]
    fn prim_mesh_points_into_the_pool() {
        // §4.3 / 验收 `prim_kind_matches_stage`：舞台的 `Mesh` 落到 `Prim::Mesh { mesh }`，
        // 形状只有池里那一份，解析形与网格形在同一张对象表里共存。
        let mut scene = Scene::empty();
        let mid = scene.push_mesh(crate::mesh::generate::cube(0.25));
        let mat = scene.push_material(Material::default());
        scene.objects.push(Object::with_world(
            Prim::mesh(mid),
            Mat4::IDENTITY,
            mat,
        ));
        scene.objects.push(Object::new(
            Prim::sphere(1.0),
            Transform::IDENTITY,
            mat,
        ));

        let object = &scene.objects[0];
        assert!(!object.prim.is_analytic(), "网格不是解析形");
        assert!(object.prim.bounds().is_none(), "网格的包围盒在池里");
        match object.prim {
            Prim::Mesh { mesh } => {
                assert_eq!(mesh, mid);
                let (min, max) = scene.mesh(mesh).expect("池里有这份网格").bounds();
                assert!((max[0] - 0.25).abs() < 1e-6);
                assert!((min[0] + 0.25).abs() < 1e-6);
            }
            other => panic!("应是网格：{other:?}"),
        }
        // 同一份材质被两个对象共用：改材料只改池里那一份。
        assert_eq!(scene.objects[0].material, scene.objects[1].material);
        assert_eq!(scene.materials.len(), 1);

        // 世界包围球：网格读池里的盒子，解析形读 `Prim::bounds`。
        let (center, r) = scene.world_bounds(0).expect("对象 0 有包围球");
        assert!(center.length() < 1e-6, "立方体中心在原点：{center:?}");
        assert!(r > 0.0 && r < 1.0, "半径应是立方体量级：{r}");
        let (_, sphere_r) = scene.world_bounds(1).expect("对象 1 有包围球");
        assert!((sphere_r - 1.0).abs() < 1e-6);
        assert!(scene.world_bounds(9).is_none(), "越界给 None，不静默造一个");
    }

    #[test]
    fn visibility_is_three_state_not_a_bool() {
        // §6 V1：`inherited` 是登记值，有效值沿父链取与。
        assert!(!Visibility::Inherited.effective_in(false), "父关 + 子跟随 = 子不可见");
        assert!(Visibility::Inherited.effective_in(true));
        assert!(!Visibility::Invisible.effective_in(true), "子自己关：只藏自己");
        assert!(Visibility::Visible.effective_in(false), "子显式可见：父关也出现");

        // 登记值能存能取（回写舞台不丢 authored/inherited 的区别）。
        assert!(!Visibility::Inherited.is_authored());
        assert!(Visibility::Invisible.is_authored());
        for v in [Visibility::Inherited, Visibility::Visible, Visibility::Invisible] {
            assert_eq!(Visibility::from_usd_token(v.usd_token()), Some(v));
        }
        assert_eq!(Visibility::from_usd_token("nonsense"), None);

        // 根层：`Inherited` 视父为可见；显式 `Invisible` 从 `visible()` 里消失。
        let mut scene = Scene::empty();
        scene.push_object(Prim::cube(0.5), Transform::default(), Material::default());
        scene.push_object(Prim::sphere(1.0), Transform::default(), Material::default());
        assert_eq!(scene.visible().count(), 2);
        scene.objects[0].visibility = Visibility::Invisible;
        assert_eq!(scene.visible().count(), 1);
        // 根层的父可见性由装配层传下来：同一对象在「父被藏」的子树里不可见。
        assert!(!scene.objects[1].visible_in(false));
    }

    #[test]
    fn receiver_is_just_the_first_visible_plane() {
        let mut scene = Scene::empty();
        scene.push_object(
            Prim::sphere(0.5),
            Transform::at(Vec3::new(0.0, 0.0, 0.5)),
            Material::default(),
        );
        assert!(scene.receiver().is_none());
        scene.push_object(Prim::plane(12.0), Transform::IDENTITY, Material::default());
        assert_eq!(scene.receiver().map(|(i, _)| i), Some(1));
    }

    #[test]
    fn only_sun_lights_expose_a_direction() {
        let mut scene = Scene::default();
        scene.lights.push(Light::default());
        assert!(scene.sun_dir().is_some());
        let mut sc = Scene::default();
        sc.lights.push(Light::Sphere(crate::light::Sphere::new(
            Vec3::new(0.0, 0.0, 2.0),
            2.0,
            Color::WHITE,
            1.0,
        )));
        assert!(sc.sun_dir().is_none());
    }

    #[test]
    fn primary_sun_is_the_brightest_one_not_the_first() {
        // 补光太阳排在前面：主太阳必须是**强度最大**的那盏，否则加删补光会换掉整片天空。
        let mut dim = crate::light::Distant::from_angles(22.0, 120.0);
        dim.intensity = 0.2;
        let mut bright = crate::light::Distant::from_angles(45.0, 305.0);
        bright.intensity = 0.9;
        let mut scene = Scene::default();
        scene.lights.push(Light::Distant(dim));
        scene.lights.push(Light::Distant(bright));
        let primary = scene.primary_sun().copied().expect("有两盏平行光");
        assert!((primary.intensity - 0.9).abs() < 1e-6);
        assert!(
            (primary.angles().0 - 45.0).abs() < 1e-4,
            "主太阳是 45° 那盏"
        );
        // `sun_dir` 跟主太阳一致：阴影 / 直射 / 天空亮斑对着同一个太阳。
        let dir = scene.sun_dir().expect("有太阳");
        assert!(dir.z > 0.0);
    }

    #[test]
    fn sky_color_at_clamps_below_the_horizon() {
        let sky = Sky {
            horizon: [0.4, 0.5, 0.6],
            zenith: [0.1, 0.2, 0.3],
        };
        // 端点精确（t 夹到 0 / 1 时直接落在端色上）；中间单调过渡。
        assert_eq!(sky.color_at(0.0), sky.horizon);
        // 地平以下不出现第二条地平线：视线朝下仍是地平色。
        assert_eq!(sky.color_at(-0.7), sky.horizon);
        // 中间是单调过渡（端点用近似比较：`h + (z - h) * t` 在 t=1 处差一个舍入）。
        let mid = sky.color_at(0.5);
        assert!(mid[2] < sky.horizon[2] && mid[2] > sky.zenith[2]);
        let up = sky.color_at(1.0);
        assert!((up[2] - sky.zenith[2]).abs() < 1e-6);
    }
}
