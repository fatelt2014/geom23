// USD 符合性待核：未过契约 §21 三闸
//! `00_scene::00_model` —— 一切皆模型，且**模型就是一份 USD 舞台**。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（场景组织）。
//!
//! 结构（仿 `03_geom23_demo/usd` 案例：真值一份 `Stage`，其余全是派生）：
//!
//! | 模块 | 是什么 | 真值还是派生 |
//! |---|---|---|
//! | [`stage`] | `ModelStage`：一份 `geom23_usd::Stage` + 网格 / 材质两份派生缓存；导出 / 导入 `.usda` | **真值**（唯一） |
//! | [`materials`] | 金属 / 非金属 / 透射三族共 13 项预设（只读表）| 建场景时的**数值源** |
//! | [`procedural`] | `Shape` 按参数织网格、`Generator` 把「形状 + 摆放 + 材质」写成一个 prim | 写入者 |
//! | [`library`] | `Showcase`：石膏地台 + 13 颗材质球 + 4 个形状，连开窗壳、性能参数面板与 `main` | 装配样例 |
//! | 本文件 | `Material`（材质 → 消费者的唯一转换点）、`Aim`、`HandleSet` | 类型定义 |
//!
//! 旧写法里对象表是 `Vec<Model>`（号 / 摆放 / 可见性 / 材质 / 网格各存一份），那是第二份真值：
//! 文档一导出再导入就要对账。现在摆放 `xformOp`、可见性 `visibility`、材质 `Looks` 里的
//! `UsdPreviewSurface` + `rel material:binding`、几何 `Assets` 里的 `Mesh`——全在舞台上，
//! 一条不落（§13 / §15）。身份是 prim 路径，名字只是 `displayName`（`00_必读/06` 条 19）。
//!
//! `MeshView` / `TextureSet` 仍是待实现——只钉名字，不预造字段。

use geom23_core::math::{Color, Mat3, Quat, Rgba, Vec3};
use geom23_render::pipeline::SurfaceParams;
use geom23_usd::{ColorLinear, Source, Surface, SurfaceConst, fold_surface};

/// 模型库的展示样例：石膏地台 + 13 颗材质球 + 4 个形状，连开窗壳与 `main` 一起
/// （`library/example/`，`cargo run -p geom23-demo-light --bin geom23-library-showcase`）。
///
/// `library/` 只做一层容器：里面的 `example/` 既是场景又是案例入口，不另在 `00_scene/example/` 起第二个目录。
#[path = "library/example/mod.rs"]
pub mod library;
pub mod materials;
pub mod procedural;
pub mod stage;

pub use library::Showcase;
pub use materials::{Family, GLASS_IOR, GLASS_REFRACTION, Preset};
pub use procedural::{CUBE_FACES, DEFAULT_SEGMENTS, Generator, MIN_SEGMENTS, Shape};
pub use stage::{
    ImportReport, Model, ModelStage, material_of, pack_mesh, unpack_mesh,
};

/// 朝向从哪来：物体自己说了算，还是「盯着一个点」派生。
///
/// 名字取 `Aim`（瞄准）而不是 `Orientation`：本仓的「朝向」一词已经有主人——灯的
/// `LampField::AimElev` / `AimAzim` 就是两个朝向角；同一个概念一个词（`11` §一）。
/// `LookAt` 与 `Camera::from_look_at` / `Mat4::look_at_rh` 同义同拼。
///
/// 为什么它是一个数据字段而不是 `if 是灯 { … }`：灯的朝向、相机的朝向、模型的朝向各有各的
/// 写入路径，但**「写了算不算」**这件事对所有对象是同一套判据——`LookAt` 时旋转是派生量，
/// 拖旋转把手不改任何真值。把它放进对象表，`anchor()` / `handle::build` / 壳都不必知道种类。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    /// 自由朝向：`Mat4` 的旋转分量就是真值，拖旋转把手直接改它。
    Free,
    /// 盯着 `target`（世界点）：朝向 = `normalize(target - position)`，是**派生量**，不是真值。
    ///
    /// 存点而不是存对象号：今天场景里的东西都不动，盯物与盯点没有差别；
    /// 等目标会动（帧动画 / 拖别的物体）再改成 `ObjId` 每帧查位置——**不预造**（`00_必读/11` 条 6）。
    LookAt { target: Vec3 },
}

impl Aim {
    /// 是不是派生朝向。写入路径用它短路（旋转把手在 `LookAt` 时不写真值）。
    pub const fn is_look_at(&self) -> bool {
        matches!(self, Aim::LookAt { .. })
    }

    /// 从「当前位置」算出朝向方向：`LookAt` 给单位向量，`Free` 给 `None`。
    ///
    /// 位置与目标重合时也返回 `None`：方向没有定义，此时**保留上一帧的旋转**，
    /// 不做 `normalize(0)`（那会出一堆 `NaN`，一路污染到矩阵与像素）。
    pub fn direction_from(&self, position: Vec3) -> Option<Vec3> {
        let Aim::LookAt { target } = *self else {
            return None;
        };
        let d = target - position;
        let len = d.length();
        if !(len.is_finite() && len > 1e-6) {
            return None;
        }
        Some(d * (1.0 / len))
    }

    /// `LookAt` 的旋转四元数：**本地 `−Z` 对齐 `direction`**（相机视线 / 灯的发射方向都是局部 `−Z`），
    /// 本地 `+Y` 尽量朝世界 `+Z`（up）。
    ///
    /// USD规范要求：相机以局部 `−Z` 为视线、`+Y` 为上；灯沿局部 `−Z` 发射（规范 §11 / §10 / §27.1–27.2）。
    /// 因此「看向 direction」必须让局部 `−Z` 指向 direction（即局部 `+Z` = `−direction`）；
    /// 早先把 `+Z` 对齐 direction 会让灯/相机背对目标，是 USD 语义错误。
    ///
    /// 为什么不用 `Quat::from_rotation_to`：那个解绕前向的滚转是任意的——灯是旋转对称体看不出来，
    /// 相机 / 盒子符号会突然翻个面。这里显式构造正交基：`z = −f`（`f = dir` 为单位向量）、
    /// `x = normalize(up × z)`、`y = z × x`，列为 `(x, y, z)`（右手正交，`X×Y=Z`）。
    /// `dir` 与 `up` 平行时（正上 / 正下看）退回 `+Y` 当 up，避免叉乘为零。
    pub fn look_at_quat(direction: Vec3) -> Option<Quat> {
        let len = direction.length();
        if !(len.is_finite() && len > 1e-6) {
            return None;
        }
        let f = direction * (1.0 / len);
        // USD规范要求：局部 −Z 是前向（相机视线 / 灯发射方向），所以局部 +Z = −f。
        let z = f * -1.0;
        let up = if f.z.abs() > 0.999 {
            Vec3::new(0.0, 1.0, 0.0)
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        let x = up.cross(z);
        let x = x * (1.0 / x.length().max(1e-6));
        let y = z.cross(x);
        // 矩阵按列 = `(x, y, z)`：本地 +X → x、+Y → y（近世界 up）、+Z → −f ⇒ 本地 −Z → f。
        Some(Quat::from_mat3(&Mat3::from_cols(
            [x.x, x.y, x.z],
            [y.x, y.y, y.z],
            [z.x, z.y, z.z],
        )))
    }
}

/// 一个对象**能出哪几把把手**：能力声明，可多选。
///
/// 三个常量与 [`geom23_handler::Mode`] 的 `Move` / `Rotate` / `Scale` **同名**：
/// 同一个概念只有一个词（`11` §一）。不用 `TRANSLATE`——那是第二个词，且与 `Mode::Move` 打架。
///
/// 为什么不是 `mode: Mode` 单值：单值等于「一个对象一个模式」，灯（要拖要转）和相机（要拖）
/// 都装不进去，接进来那天就得回头改 `anchor()`——那正是「对象表多一行」这句承诺被打破的地方。
///
/// 为什么手写位集而不是 `bitflags`：全仓零三方依赖（`00_必读/05`），为一个三位的集合拉一个 crate
/// 不划算；三个 `const` + `has` 已经够用，`Mode` ↔ `HandleSet` 的映射只在一处（`07_handle::tool_of`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandleSet(u8);

impl HandleSet {
    /// 一把都不出（只画选中盒）。
    pub const NONE: Self = Self(0);
    /// 移动：三根箭头。
    pub const MOVE: Self = Self(0b001);
    /// 旋转：三个圆环（灯的方向、相机的视角都靠它）。
    pub const ROTATE: Self = Self(0b010);
    /// 缩放：带方块头的轴 + 平面把手。
    pub const SCALE: Self = Self(0b100);

    /// 并集（`MOVE.union(ROTATE)`）：声明「这两把都能出」。
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// 有没有这一把。
    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// 一把都没有。
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// 一个模型的材质：USD `UsdPreviewSurface`（`geom23_usd::Surface`）的真值容器。
///
/// USD规范要求：材质真值是 `geom23_usd::Surface`（规范 §8）——16 个 `UsdPreviewSurface`
/// 输入齐备、按 `inputs:*` 命名；这里直接持有它，不再另立 `diffuse_color / metallic /
/// roughness / tint` 的精简结构。各访问器读写的是同一份 `Surface` 里的 `Source::Const*`，
/// 不是第二份字段。
///
/// 透射：`UsdPreviewSurface` 没有透射输入，`inputs:opacity` 是镂空/透明（§8 禁止用透射
/// 冒充）。玻璃预设把折射率写进 USD `inputs:ior`（`surface.ior`），并把渲染器私有的
/// 折射界面权重写进 `refraction`；消费者直接读参数（`ior()` / `refraction()`），
/// 不靠「材质自报种类」。
///
/// 为什么字段是私有的：每一项都必须走 **一对** get / set（如 [`Material::metallic`] /
/// [`Material::set_metallic`]）。字段公开 = 谁都能写一个 `2.5` 的金属度绕过量程检查，
/// 到了渲染器再出现「同一种材质两个数值」；私有之后量程只有一处，面板与案例拿到的是同一个数。
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    /// USD `UsdPreviewSurface` 表面模型（§8.4：15 个输入 + 1 个工作流开关）。
    surface: Surface,
    /// 渲染器私有折射界面权重（`0..=1`，0 = 不折射）。
    /// **不是** USD `inputs:opacity`（§8 禁止用透射冒充 opacity）；折射率在 `surface.ior`。
    refraction: f32,
}

/// 按 USD `UsdPreviewSurface` 默认值建一份常量表面（给 `const` 常量与 [`Material::new`] 用）。
///
/// 与 `Surface::default()` 逐字段一致（单测钉住）：只替换 `diffuseColor` / `metallic` /
/// `roughness` 三个输入，其余取规范默认值。
const fn const_surface(diffuse_color: ColorLinear, metallic: f32, roughness: f32) -> Surface {
    Surface {
        diffuse_color: Source::ConstColor(diffuse_color),
        metallic: Source::Const(metallic),
        roughness: Source::Const(roughness),
        specular_color: Source::Const(0.5),
        use_specular_workflow: false,
        clearcoat: Source::Const(0.0),
        clearcoat_roughness: Source::Const(0.01),
        ior: Source::Const(1.5),
        opacity: Source::Const(1.0),
        opacity_threshold: Source::Const(0.0),
        normal: None,
        occlusion: Source::ConstColor(ColorLinear([1.0, 1.0, 1.0])),
        occlusion_strength: Source::Const(1.0),
        displacement: None,
        emissive_color: Source::ConstColor(ColorLinear([0.0, 0.0, 0.0])),
        emissive_strength: Source::Const(1.0),
    }
}

impl Material {
    /// 白色、全粗糙、非金属：只算漫反射那一档的最小材质。
    pub const WHITE_ROUGH: Material = Material {
        surface: const_surface(ColorLinear::WHITE, 0.0, 0.9),
        refraction: 0.0,
    };

    /// 白色、光滑金属：基色与全粗糙那档相同，只有反射不同。
    ///
    /// 案例用它和 [`Material::WHITE_ROUGH`] 成对摆在一起：同一盏太阳下，一个哑一个亮，
    /// 「材质属性真的接上了」才看得见。
    pub const WHITE_METAL: Material = Material {
        surface: const_surface(ColorLinear::WHITE, 1.0, 0.35),
        refraction: 0.0,
    };

    /// 通用构造：sRGB 显示色 + USD `metallic` + `roughness`，其余输入取 `UsdPreviewSurface` 默认值。
    ///
    /// USD规范要求：`inputs:diffuseColor` 是**线性**值（§8.4 / M15）；sRGB 解码只在进 `Surface`
    /// 这一处做（`Rgba::from_srgb8`），不把 sRGB 值塞进线性字段。
    pub fn new(diffuse_color: Color, metallic: f32, roughness: f32) -> Self {
        let lin = Rgba::from_srgb8(diffuse_color);
        Self {
            surface: const_surface(ColorLinear([lin.r, lin.g, lin.b]), metallic, roughness),
            refraction: 0.0,
        }
    }

    /// USD `UsdPreviewSurface` 表面（材质真值）。
    ///
    /// USD规范要求：返回 `geom23_usd::Surface`（§8），不是渲染器精简参数。
    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    /// 由一份 USD 表面 + 渲染器私有折射权重建材质：**舞台 → 消费者**的唯一转换点。
    ///
    /// 两个量各有来源、各有量程：表面原样收下（§8 的输入本来就在量程内），
    /// 折射权重在 `set_refraction` 里夹一次——和 [`Material::new`] 走同一个守门人，
    /// 不出现「从文件读回来的值绕过检查」。
    pub fn from_surface(surface: Surface, refraction: f32) -> Self {
        let mut m = Self {
            surface,
            refraction: 0.0,
        };
        m.set_refraction(refraction);
        m
    }

    /// 常量折叠后的 USD 表面参数（`geom23_usd::fold_surface`，§8.4.4 无贴图快路径）。
    /// 任一输入不是常量（贴图图）时返回 `None`。
    pub fn folded(&self) -> Option<SurfaceConst> {
        fold_surface(&self.surface)
    }

    /// 折成渲染器视口的精简参数（只有 `metallic` / `roughness`）。
    ///
    /// 这是材质 → 渲染器参数的**唯一**转换点：**逐条**从 USD 表面折叠，不要求整棵树都是常量。
    /// 为什么不能整棵折叠：贴图基色（`diffuseColor = Tex`）的材质整棵树不是常量，
    /// `folded()` 会给 `None`，若这里退成 `SurfaceParams::default()`，贴图材质的金属度 /
    /// 粗糙度会静默变成 0 / 0.5——面板改了不生效，就是第二个假旋钮。
    pub fn render_surface(&self) -> SurfaceParams {
        let spec = self
            .surface
            .specular_color
            .const_color()
            .map(|c| c.0)
            .unwrap_or(SurfaceParams::DEFAULT_SPECULAR_COLOR);
        SurfaceParams::new(
            self.surface.metallic.const_scalar().unwrap_or(0.0),
            self.surface.roughness.const_scalar().unwrap_or(0.5),
        )
        .with_specular(
            self.surface.ior.const_scalar().unwrap_or(SurfaceParams::DEFAULT_IOR),
            spec,
            self.surface.use_specular_workflow,
        )
    }

    // -----------------------------------------------------------------------
    // 逐项 get / set：每一项都必须成对存在，量程只在 set 里守一次
    // -----------------------------------------------------------------------

    /// USD `inputs:diffuseColor`（线性真值在 [`Material::surface`] 里；这里回转成 sRGB 显示色）。
    pub fn diffuse_color(&self) -> Color {
        let c = self
            .surface
            .diffuse_color
            .const_color()
            .unwrap_or(ColorLinear::WHITE);
        Rgba::rgb(c.0[0], c.0[1], c.0[2]).to_srgb8()
    }

    /// 改 `diffuseColor`：sRGB → 线性后写进 `Surface`（颜色本身没有非法值，原样收下）。
    pub fn set_diffuse_color(&mut self, diffuse_color: Color) {
        let lin = Rgba::from_srgb8(diffuse_color);
        self.surface.diffuse_color = Source::ConstColor(ColorLinear([lin.r, lin.g, lin.b]));
    }

    /// USD `inputs:metallic`（`0..=1`）。
    pub fn metallic(&self) -> f32 {
        self.surface.metallic.const_scalar().unwrap_or(0.0)
    }

    /// 改 `metallic`：夹到 `0..=1`，`NaN` 忽略（保留上一档）。
    pub fn set_metallic(&mut self, metallic: f32) {
        if metallic.is_finite() {
            self.surface.metallic = Source::Const(metallic.clamp(0.0, 1.0));
        }
    }

    /// USD `inputs:roughness`（`0..=1`）。
    pub fn roughness(&self) -> f32 {
        self.surface.roughness.const_scalar().unwrap_or(0.0)
    }

    /// 改 `roughness`：夹到 `0..=1`，`NaN` 忽略。
    pub fn set_roughness(&mut self, roughness: f32) {
        if roughness.is_finite() {
            self.surface.roughness = Source::Const(roughness.clamp(0.0, 1.0));
        }
    }

    /// USD `inputs:ior`（折射率，默认 `1.5` = 玻璃）。
    pub fn ior(&self) -> f32 {
        self.surface
            .ior
            .const_scalar()
            .unwrap_or(geom23_render::scene::IOR_GLASS)
    }

    /// 改 `ior`：下限 `1.0`（真空），`NaN` 忽略。
    pub fn set_ior(&mut self, ior: f32) {
        if ior.is_finite() {
            self.surface.ior = Source::Const(ior.max(1.0));
        }
    }

    /// 渲染器私有折射界面权重（`0..=1`，0 = 不折射）。
    /// **不是** USD `inputs:opacity`（§8）；折射率走 [`Material::ior`]。
    pub fn refraction(&self) -> f32 {
        self.refraction
    }

    /// 改折射权重：夹到 `0..=1`，`NaN` 忽略。
    pub fn set_refraction(&mut self, refraction: f32) {
        if refraction.is_finite() {
            self.refraction = refraction.clamp(0.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_presets_differ_only_in_reflection() {
        let rough = Material::WHITE_ROUGH;
        let metal = Material::WHITE_METAL;
        assert_eq!(rough.diffuse_color(), metal.diffuse_color(), "两份都是白：差别只在反射");
        let r = rough.folded().expect("常量表面");
        let m = metal.folded().expect("常量表面");
        assert_eq!(r.diffuse_color, m.diffuse_color, "两份基色相同");
        assert_eq!(r.ior, m.ior, "两份折射率相同（默认 1.5）");
        assert_ne!(
            (r.metallic, r.roughness),
            (m.metallic, m.roughness),
            "金属度/粗糙度必须真的不同"
        );
        assert_eq!(r.metallic, 0.0);
        assert_eq!(m.metallic, 1.0);
        assert_eq!(rough.render_surface().metallic, 0.0);
        assert_eq!(metal.render_surface().metallic, 1.0);
    }

    #[test]
    fn surface_is_the_only_mapping() {
        // USD规范要求：`surface()` 返回 `geom23_usd::Surface`（UsdPreviewSurface），
        // 渲染器的 `SurfaceParams` 由 `render_surface()` 从常量折叠派生，不另存第二份。
        let m = Material::new(Color::rgb(0x40, 0x80, 0xC0), 0.25, 0.75);
        let s: &Surface = m.surface();
        assert_eq!(s.metallic.const_scalar(), Some(0.25));
        assert_eq!(s.roughness.const_scalar(), Some(0.75));
        let lin = Rgba::from_srgb8(Color::rgb(0x40, 0x80, 0xC0));
        assert_eq!(
            s.diffuse_color.const_color(),
            Some(ColorLinear([lin.r, lin.g, lin.b])),
            "USD diffuseColor 存线性值（§8.4 / M15）"
        );
        let f = m.folded().expect("常量表面");
        assert_eq!(f.metallic, 0.25);
        assert_eq!(f.roughness, 0.75);
        assert_eq!(m.render_surface(), SurfaceParams::new(0.25, 0.75));
    }

    /// USD规范要求：`Surface` 的 16 个输入齐备（§8.4.6）；本模块的常量构造与 `Surface::default()` 一致。
    #[test]
    fn surface_has_every_usd_preview_surface_input() {
        assert_eq!(
            const_surface(ColorLinear([0.18, 0.18, 0.18]), 0.0, 0.5),
            Surface::default(),
            "常量表面的默认值必须与 geom23_usd::Surface::default() 逐字段一致"
        );
        let m = Material::new(Color::WHITE, 0.0, 0.5);
        let s = m.surface();
        assert_eq!(s.ior.const_scalar(), Some(1.5));
        assert_eq!(s.opacity.const_scalar(), Some(1.0), "opacity 默认不透明（不是透射）");
        assert!(s.is_untextured(), "纯数值材质整棵树是常量");
    }

    /// 每一项都要有 get / set：写进去读得回来，且读的是写进去的那个数。
    #[test]
    fn every_material_field_has_a_getter_and_a_setter() {
        let mut m = Material::WHITE_ROUGH;
        let blue = Color::rgb(0x10, 0x20, 0x30);

        m.set_diffuse_color(blue);
        assert_eq!(m.diffuse_color(), blue);

        m.set_metallic(0.4);
        assert!((m.metallic() - 0.4).abs() < 1e-6);

        m.set_roughness(0.2);
        assert!((m.roughness() - 0.2).abs() < 1e-6);

        m.set_ior(1.8);
        assert!((m.ior() - 1.8).abs() < 1e-6);

        m.set_refraction(0.6);
        assert!((m.refraction() - 0.6).abs() < 1e-6);

        // 读写的是同一份 `UsdPreviewSurface`：set 之后 `surface()` / `folded()` 立刻能读到。
        assert_eq!(m.surface().metallic.const_scalar(), Some(0.4));
        assert_eq!(m.surface().roughness.const_scalar(), Some(0.2));
        assert_eq!(m.surface().ior.const_scalar(), Some(1.8));
        assert_eq!(m.render_surface().metallic, 0.4);
        assert_eq!(m.render_surface().roughness, 0.2);
    }

    /// 量程只在 set 里守：越界夹住、`NaN` 忽略，不会写进渲染器。
    #[test]
    fn setters_clamp_and_ignore_invalid_values() {
        let mut m = Material::WHITE_ROUGH;

        m.set_metallic(3.0);
        assert_eq!(m.metallic(), 1.0);
        m.set_metallic(-1.0);
        assert_eq!(m.metallic(), 0.0);

        m.set_roughness(f32::NAN);
        assert!((m.roughness() - 0.9).abs() < 1e-6, "NaN 不该改动上一档");

        m.set_ior(0.5);
        assert_eq!(m.ior(), 1.0, "折射率下限 1.0");
        m.set_ior(f32::NAN);
        assert_eq!(m.ior(), 1.0, "NaN 不该改动上一档");

        m.set_refraction(2.0);
        assert_eq!(m.refraction(), 1.0);
        m.set_refraction(-1.0);
        assert_eq!(m.refraction(), 0.0);
        m.set_refraction(f32::INFINITY);
        assert_eq!(m.refraction(), 0.0, "非有限忽略");
    }

    /// 朝向：`Free` 不派生，`LookAt` 派生单位方向；位置与目标重合时给 `None`（不是 `NaN`）。
    #[test]
    fn aim_derives_a_unit_direction_from_the_position() {
        let free = Aim::Free;
        assert!(!free.is_look_at());
        assert_eq!(free.direction_from(Vec3::ZERO), None, "自由朝向不派生方向");

        let look = Aim::LookAt {
            target: Vec3::new(0.0, 3.0, 4.0),
        };
        assert!(look.is_look_at());
        let d = look.direction_from(Vec3::ZERO).expect("该派生出方向");
        assert!((d.length() - 1.0).abs() < 1e-6, "必须归一化：{d:?}");
        assert!(
            (d.y - 0.6).abs() < 1e-6 && (d.z - 0.8).abs() < 1e-6,
            "3-4-5：{d:?}"
        );

        // 站在目标上：方向无定义，返回 None（调用方保留上一帧旋转，不许写 NaN）。
        assert_eq!(look.direction_from(Vec3::new(0.0, 3.0, 4.0)), None);
    }

    /// USD规范要求：`look_at_quat` 的**本地 `−Z`** 必须指向 `dir`（相机视线 / 灯发射方向），
    /// 本地 `+Y` 朝上、正交基不许退化。
    #[test]
    fn look_at_quat_points_local_minus_z_at_the_direction() {
        for dir in [
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.3, -0.5, 0.8),
            Vec3::new(0.0, 0.0, -1.0), // 正下方：up 要退回 +Y，不能叉乘成零
        ] {
            let q = Aim::look_at_quat(dir).expect("有限方向必有解");
            let minus_z = q.rotate_vec3(Vec3::new(0.0, 0.0, -1.0));
            let expect = dir.normalized();
            assert!(
                (minus_z - expect).length() < 1e-5,
                "本地 −Z 该指向 {expect:?}，实得 {minus_z:?}"
            );
            // 旋转不许带缩放 / 剪切：长度保持 1。
            assert!((minus_z.length() - 1.0).abs() < 1e-5);
            // 本地 +Y 与世界 +Z 的夹角为锐角（非退化时 up 朝上）。
            let y = q.rotate_vec3(Vec3::Y);
            assert!(y.z > -1e-4, "本地 +Y 不该朝下：{y:?}");
        }
        assert_eq!(Aim::look_at_quat(Vec3::ZERO), None, "零方向没有解");
    }

    /// 能力集：并集、包含、空集三个判断就是全部。
    #[test]
    fn handle_set_declares_which_handles_exist() {
        let lamp = HandleSet::MOVE.union(HandleSet::ROTATE);
        assert!(lamp.has(HandleSet::MOVE));
        assert!(lamp.has(HandleSet::ROTATE));
        assert!(!lamp.has(HandleSet::SCALE), "没声明缩放就不许出缩放把手");
        assert!(!lamp.is_empty());
        assert!(HandleSet::NONE.is_empty());
        // 并集幂等：同样的声明写两遍不会变出第三把。
        assert_eq!(lamp.union(HandleSet::MOVE), lamp);
    }
}
