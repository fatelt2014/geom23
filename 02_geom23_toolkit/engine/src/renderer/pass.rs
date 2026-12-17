// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染器分层（渲染器 → 大类 → 小类 → 参数）的公共层：四层名词、输入快照、插件契约、分发器。
//! 参数和返回：`Pass::new(plugins)` + renderer/set_renderer/classes/set_class/subs/set_sub/params/set_param/frame/stats/progress/on_kind/invalidate。
//! 一般用法：装配点组一份 [`Input`]，调一次 `Pass::frame(input, target)`，按 [`Out`] 决定继续画还是整帧接管。
//! 用在案例：3D 案例 的整幅画面（光栅化 / 光线追踪）；鸿蒙与最小案例按同一契约实现自己的插件
//! 公式：本文件不写任何公式（公式唯一实现在 `02_geom23_toolkit/3D/src/render`）
//! 符号：方向一律 `L` 指向光源（`00_doc/00_必读/03_geom23 USD 规范.md` §二）；承接面法线 `+Z` 朝上
//! 核心思想：01 给能力、02 给契约与公式、03 只做「谁接管整帧」的实现与登记；后端与渲染器正交，任一渲染器 × 任一后端都必须能出图
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（本文只实现它，不另立口径）
//!
//! 登记表为什么由调用方给：`plugins()` 要点名具体实现，而实现在 `03`（或别的下游）。
//! 契约若反向引用实现，引擎就得依赖案例——所以这里是 `Pass::new(plugins)`，
//! 「有哪些渲染器」的唯一来源仍是下游那一个 `plugins()` 函数，不许散落两处。

use geom23_core::math::{Color, Mat4, Vec3};
use geom23_render::light::Light;
use geom23_render::material::texture::TextureSet;
use geom23_render::soft::{MeshView, SoftRenderer};
use geom23_render::{Camera, GpuApi, GpuViewport};

// ── 后端（与渲染器正交）───────────────────────────────────────

/// 后端：只决定「谁来算」，不改渲染器语义。
///
/// 面板上叫「渲染方式」。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cpu,
    Vulkan,
    Gles,
}

impl Kind {
    /// 全部后端，顺序即面板顺序（CPU 在前：无显卡也能出图）。
    pub const ALL: [Kind; 3] = [Kind::Cpu, Kind::Vulkan, Kind::Gles];

    /// 面板文案。
    pub fn label(self) -> &'static str {
        match self {
            Kind::Cpu => "CPU",
            Kind::Vulkan => "GPU(Vulkan)",
            Kind::Gles => "GPU(GLES)",
        }
    }

    /// 环境变量与本帧记录用的短名（`cpu` / `vulkan` / `gles`）。
    pub fn key(self) -> &'static str {
        match self {
            Kind::Cpu => "cpu",
            Kind::Vulkan => "vulkan",
            Kind::Gles => "gles",
        }
    }

    /// 这一档要用的 GPU 接口（CPU 档为 `None`）。
    pub fn api(self) -> Option<GpuApi> {
        match self {
            Kind::Cpu => None,
            Kind::Vulkan => Some(GpuApi::Vulkan),
            Kind::Gles => Some(GpuApi::Gles),
        }
    }

    /// 从 `GEOM23_KIND` / `GEOM23_DRIVER` 解析（大小写与空白不敏感）。
    pub fn from_key(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "cpu" | "soft" => Some(Kind::Cpu),
            "vulkan" | "vk" | "gpu" => Some(Kind::Vulkan),
            "gles" | "gl" => Some(Kind::Gles),
            _ => None,
        }
    }

    /// 该档此刻可用吗（问 SDK，不在案例里重抄「谁可用」）。
    pub fn available(self) -> bool {
        match self {
            Kind::Cpu => true,
            Kind::Vulkan => GpuViewport::available()[0],
            Kind::Gles => GpuViewport::available()[1],
        }
    }

    /// 案例起手档：**GPU 优先**（12-14 用户定：所有渲染器默认 GPU）。
    ///
    /// 顺序是「先问设备再决定」：Vulkan 可用就用它（主链），否则 GLES，两个都不行才落回 CPU 软光栅。
    /// 与「无条件写 `Kind::Vulkan` 再靠渲染失败兜底」的区别：这里第一帧的面板与标题就是对的
    /// （不会先写 `GPU（Vulkan）` 再在下一帧改成 `CPU`）。
    ///
    /// 要强制某档：`GEOM23_KIND=cpu|vulkan|gles`。
    pub fn default_kind() -> Self {
        match (Kind::Vulkan.available(), Kind::Gles.available()) {
            (true, _) => Kind::Vulkan,
            (false, true) => Kind::Gles,
            (false, false) => Kind::Cpu,
        }
    }

    /// 这一档有没有软光栅（CPU 档有、GPU 两档没有）。
    pub fn has_soft(self) -> bool {
        matches!(self, Kind::Cpu)
    }
}

// ── 四层名词─────────────────────────────────────────────────

/// 大类：渲染器内部的一条产线，判据是**产物形态**（不是参数）。
#[derive(Clone, Copy, Debug)]
pub struct Class {
    pub key: &'static str,
    pub label: &'static str,
}

/// 小类：大类下的一支算法口径，一支一套独立参数、一支一支公式。
#[derive(Clone, Copy, Debug)]
pub struct Sub {
    pub key: &'static str,
    pub label: &'static str,
}

/// 一行可调参数：左栏滑条直接吃它，**不需要案例知道它是哪个小类的数字**。
///
/// `key` 只带小类前缀（`pcf_*` / `beauty_*`），不掺渲染器名、不掺大类名。
#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub key: &'static str,
    pub label: &'static str,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub unit: &'static str,
    /// 只读行（派生量 / 诊断读数）：面板不给滑条，值按整数显示、写回一律拒绝。
    pub readonly: bool,
}

impl Param {
    /// 值文案（滑条右边那一列）：按量程自动选小数位，避免 `0.0006` 被进位成 `0.00`。
    pub fn text(&self) -> String {
        if self.readonly {
            // 只读行的 `unit` 两种用法：数值后缀（`px`）或整句现状（`整幅直贴`）。
            // 后者不给数值单位，就直接把话写进值列，别拼成 `0整幅直贴`。
            if self.unit.is_empty() {
                return String::new();
            }
            if self.unit.starts_with(|c: char| !c.is_ascii()) && self.min == self.max {
                return self.unit.to_owned();
            }
            return format!("{:.0}{}", self.value, self.unit);
        }
        let span = (self.max - self.min).abs();
        let decimals = if span <= 0.05 {
            4
        } else if span <= 2.0 {
            2
        } else {
            1
        };
        let mut text = format!("{:.*}", decimals, self.value);
        // 无单位且量程大（格数 / 分辨率）时不必带小数尾巴。
        if decimals == 1 && self.unit.is_empty() {
            text = format!("{:.0}", self.value);
        }
        if self.unit.is_empty() {
            text
        } else {
            format!("{text}{}", self.unit)
        }
    }
}

// ── 场景侧的两个只读视图（装配点填，插件只读）──────────────────────────────

/// 一个投射体：网格 + 模型矩阵 + **材质**。
///
/// 案例从自己的场景里取（`ball.model_matrix()` + `mesh.view()` + 该物体的 USD 材质），
/// 渲染器不认识场景类型。
///
/// **为什么带材质**：网格体是**唯一**能装任意形状的场景图元，光栅与光追都要按它的材质
/// 着色。以前这里只有几何没有材质，于是「全货架没有一台渲染器消费 `Input.bodies`」——
/// 三角网格没有材质通道，谁画都只能画白模。材质字段的语义与 [`Occluder`] 同口径，
/// 都从 USD `UsdPreviewSurface` 折过来（`diffuseColor` / `metallic` / `roughness` / `ior`）。
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    pub view: MeshView<'a>,
    pub model: Mat4,
    /// 线性反照率（USD `UsdPreviewSurface.inputs:diffuseColor` 折过来的线性值）。
    pub diffuse_color: [f32; 3],
    /// 金属度 `0..=1`（`inputs:metallic`）。
    pub metallic: f32,
    /// 粗糙度 `0..=1`（`inputs:roughness`）。
    pub roughness: f32,
    /// 折射率（`inputs:ior`）。
    pub ior: f32,
    /// USD `inputs:specularColor`（线性，默认 0.5 灰）：镜面工作流的 F0 = 0.08·specularColor。
    pub specular_color: [f32; 3],
    /// USD `inputs:useSpecularWorkflow`：true = 镜面工作流（F0 = 0.08·specularColor）。
    pub use_specular_workflow: bool,
    /// 折射界面权重 `0..1`：`> 0` 表示这一侧是折射界面。
    /// **不是** USD `inputs:opacity`（§8）。
    pub refraction: f32,
    /// 这套材质的 PBR 贴图在 [`Input::textures`] 里的下标；`-1` = 纯数值材质。
    pub tex: i32,
}

impl<'a> Body<'a> {
    /// 只有几何的构造（材质取默认：白、纯电介质、全粗糙）——给「不关心材质」的调用方。
    pub const fn new(view: MeshView<'a>, model: Mat4) -> Self {
        Self {
            view,
            model,
            diffuse_color: [1.0; 3],
            metallic: 0.0,
            roughness: 1.0,
            ior: 1.5,
            specular_color: [0.5; 3],
            use_specular_workflow: false,
            refraction: 0.0,
            tex: -1,
        }
    }

    /// 带 USD 材质的构造（案例从自己的 `UsdPreviewSurface` 折过来填这里）。
    #[allow(clippy::too_many_arguments)]
    pub const fn with_material(
        view: MeshView<'a>,
        model: Mat4,
        diffuse_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ior: f32,
        refraction: f32,
        tex: i32,
    ) -> Self {
        Self {
            view,
            model,
            diffuse_color,
            metallic,
            roughness,
            ior,
            specular_color: [0.5; 3],
            use_specular_workflow: false,
            refraction,
            tex,
        }
    }

    /// 带完整 USD 材质的构造（含镜面工作流两项，`brdf::f0_of` 的全部输入）。
    #[allow(clippy::too_many_arguments)]
    pub const fn with_surface(
        view: MeshView<'a>,
        model: Mat4,
        diffuse_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ior: f32,
        specular_color: [f32; 3],
        use_specular_workflow: bool,
        refraction: f32,
        tex: i32,
    ) -> Self {
        Self {
            view,
            model,
            diffuse_color,
            metallic,
            roughness,
            ior,
            specular_color,
            use_specular_workflow,
            refraction,
            tex,
        }
    }
}

/// 一颗解析球：光照贴图与管线追踪用它算遮挡/求交（球面求交是闭式解，比三角网格快一个量级）。
///
/// 反照率线性、金属度/粗糙度 `0..=1`，与场景球同口径；隐藏的球由案例递半径 0。
#[derive(Clone, Copy, Debug)]
pub struct Occluder {
    pub center: Vec3,
    pub radius: f32,
    pub diffuse_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    /// 折射率（场景材质的界面属性；`refraction > 0` 才有意义）。
    pub ior: f32,
    /// USD `inputs:specularColor`（线性，默认 0.5 灰）。
    pub specular_color: [f32; 3],
    /// USD `inputs:useSpecularWorkflow`（镜面工作流 F0 = 0.08·specularColor）。
    pub use_specular_workflow: bool,
    /// 折射界面权重 0..1：`> 0` 表示这一侧是折射界面（光追会把这条球当玻璃追）。
    /// **不是** USD `inputs:opacity`（§8）。
    pub refraction: f32,
    /// **材质的另一半**：这套球用的 PBR 贴图在 [`Input::textures`] 里的下标。
    /// `-1` = 纯数值材质（只用 `diffuse_color/metallic/roughness`）；`>= 0` = 取场景那张表的第 i 套。
    ///
    /// 语义边界：下标是**场景**编的号，不是渲染器的私有槽位。渲染器支持贴图就按它取图采样，
    /// 不支持就退回数值——案例与渲染器只通过本结构交接，换渲染器不用改场景。
    pub tex: i32,
}

impl Occluder {
    /// 射线与球求交：返回最近的正向交线长（`None` = 不相交）。
    /// 单位米；`dir` 需已归一。用在光照贴图烘焙与自阴影。
    pub fn hit(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        if self.radius <= 0.0 {
            return None;
        }
        let oc = origin - self.center;
        let b = oc.dot(dir);
        let c = oc.dot(oc) - self.radius * self.radius;
        let disc = b * b - c;
        if disc < 0.0 {
            return None;
        }
        let root = disc.sqrt();
        let t0 = -b - root;
        let t1 = -b + root;
        if t0 > 1e-3 {
            Some(t0)
        } else if t1 > 1e-3 {
            Some(t1)
        } else {
            None
        }
    }

    /// 点 `p` 看向 `dir` 时被这颗球挡掉的比例 `0..=1`（硬遮挡，供烘焙用）。
    pub fn occlusion(&self, p: Vec3, dir: Vec3) -> f32 {
        if self.hit(p, dir).is_some() { 1.0 } else { 0.0 }
    }
}

// ── 渲染器输入快照（多一个字段都要先改规范）─────────────────────

/// 每帧递给渲染器的一份**只读**快照：构造后不可变，插件不许跨帧持有。
pub struct Input<'a> {
    /// 本帧视图投影矩阵（列主序，右乘）。
    pub view_projection: &'a Mat4,
    /// 本帧相机（管线追踪发主射线用）。
    pub camera: &'a Camera,
    /// 场景灯表**折算后**的 USD 六种灯（全库唯一折算点，见 `Gfx::dir_lights`）；
    /// 环境照明是其中的 `DomeLight`（§10.4），不再有场景级 ambient 标量。
    pub lights: &'a [Light],
    /// 天空两端色（场景级，唯一来源是 `sky::SkyLight` 写进 `scene.sky`；渲染器不许自带）。
    pub sky: geom23_render::Sky,
    /// 主光**指向光源**的单位方向。
    // 方向与符号约定：全模块只认这一种方向（`L`，见 `11` §二）；默认值 `Vec3::Z` 是「正上方有个光源」（`11` §一：世界上方向 `+Z`）。
    // 各族把「取负成传播方向」的职责各自留在函数内一次，本字段永远不改语义。
    pub dir: Vec3,
    /// 承接面网格（来自场景里那个 `Prim::Plane` 对象，不是「地面」这个语义）。
    pub ground: MeshView<'a>,
    /// 承接面基色（来自同一对象的 `diffuse_color`）：渲染器不许自带承接面色。
    pub ground_diffuse_color: Color,
    /// 承接面金属度（来自同一对象的 `material.metallic`，0..1）。
    pub ground_metallic: f32,
    /// 承接面粗糙度（来自同一对象的 `material.roughness`，`ROUGHNESS_MIN`..=1）。
    pub ground_roughness: f32,
    /// 投射体（三角网格）。
    pub bodies: &'a [Body<'a>],
    /// 解析球（光照贴图 / 管线追踪用）。
    pub occluders: &'a [Occluder],
    /// **场景的贴图表**（案例持有）：材质里的 `Occluder::tex` 就是这个表的下标。
    ///
    /// 为什么放在场景里、不放渲染器里：贴图是**材质的一部分**——模型带材质，材质要么是数值
    /// （`diffuse_color/metallic/roughness`），要么指一套贴图。渲染器只负责「按材质取到图并采样」，
    /// 不许自己攒一个资产槽位再让案例按渲染器的口径编号（那就成了渲染器持资产）。
    /// 空切片 = 场景里没有任何贴图，所有材质走纯数值分支。
    pub textures: &'a [std::sync::Arc<TextureSet>],
    /// 场景版本号：**唯一失效信号**（相机不进 stamp）。
    pub stamp: u64,
    /// 承接面半边长（米），光照贴图的烘区。
    pub ground_half: f32,
    /// 承接面高度（米，`11` §一：`+Z` 向上，所以是 `z = plane_z` 的 XY 平面）。
    pub plane_z: f32,
    /// 视口客户区像素（追图分辨率上限由它算）。
    pub pixels: (u32, u32),
    /// 本帧后端。
    pub kind: Kind,
    /// **后期开关**（案例选，所有渲染器共用一份形状与一份实现 `geom23_render::post::Chain`）：
    /// 降噪 / 抗锯齿 / 曝光。渲染器收尾时调 `input.post.apply(img, w, h)` 即可，
    /// 不做后期就原样交图——全关时它是一次立即返回的 no-op。
    pub post: &'a geom23_render::post::Chain,
}

/// 面板一行读数：`(三角形数, 口径说明)`。
pub type Stats = (usize, &'static str);

// ── 出图目标与结果（`frame` 的三种返回）─────────────────────────

/// 本帧可写的目标：**后端句柄**，不含任何语义。
pub enum Target<'a> {
    /// 软光栅（CPU 档）。
    Soft(&'a mut SoftRenderer),
    /// GPU 视口（Vulkan / GLES 档）。
    Gpu(&'a mut GpuViewport),
}

/// 一层要画的几何：网格 + 模型阵 + 亮度系数（基色恒为承接面基色）。
///
/// `brightness` 是本层亮度系数 `a_k`（承影层/贴片的明暗），**不是**环境光：
/// 环境照明仍只来自灯表里的 `DomeLight`（规范 §10.4）；这里只乘在基色上。
pub struct Layer<'a> {
    pub view: MeshView<'a>,
    pub model: Mat4,
    /// 本层亮度系数 `a_k`（0..=1）；乘在承接面基色上，不是场景级 ambient。
    pub brightness: f32,
}

/// 接管本帧时交给案例的一**片**几何：数据 + 基色，不带借用。
///
/// 为什么自带而不借用：GPU 档一帧只允许一次提交，插件备好的底层必须活到案例那次提交之后；
/// 借插件的缓冲会让案例的 `&mut gfx` 被占住。
///
/// **为什么是 `Arc<Vec<…>>` 而不是 `Vec<…>`**：这三块数据每帧都要交一次，但内容几乎不变
/// （阴影承接面、烘好的阴影层、追图贴片）。用 `Vec` 就得每帧深拷一遍——早期案例 实测
/// 1.67 + 1.67 + 3.30 = **6.6 MB/帧**，而且**地址每帧都变**：GPU 视口的几何缓存键是
/// 「切片地址 + 长度」（`geometry_key`），地址一变就永远不命中，摊平（139,079 顶点）每帧重跑
/// 3.5 ms。换成 `Arc`：交出去的是一次引用计数（纳秒），缓冲地址在整个场景生命周期里恒定，
/// 缓存才真的命中。插件那一侧本来就把层网格烘一次存在自己身上，`Arc` 只是把「借」换成
/// 「共享所有权」，不改变数据寿命。
pub struct Part {
    pub positions: std::sync::Arc<Vec<[f32; 3]>>,
    pub normals: std::sync::Arc<Vec<[f32; 3]>>,
    pub indices: std::sync::Arc<Vec<u32>>,
    /// 对象到世界。
    pub model: Mat4,
    /// 这一片的基色（逐片一条，与片一一对应）。
    pub base: Color,
    /// 是否高亮（选中态）。
    pub selected: bool,
    /// 表面反射参数（金属度/粗糙度）。由渲染器产出的批次（地面、阴影层、追图）一律用缺省值，
    /// 只有案例的真实实例才带材质——渲染器不许替业务方编材质。
    pub surface: geom23_render::SurfaceParams,
}

/// `frame` 的三种返回，**不许有第四种**（没有「部分完成」让调用方猜）。
pub enum Out {
    /// 已画进本帧目标（案例照常继续画场景）。
    Done,
    /// 接管本帧：案例按批次把这几个批次画出去。
    ///
    /// `whole = true` → 整帧归渲染器（光追画的是整幅图），案例不再画网格与实例；
    /// `whole = false` → 只接管底层（承接面 + 阴影覆盖层），网格、实例、描边仍由案例画在上层。
    Takeover { parts: Vec<Part>, whole: bool },
    /// 出不了图：给原因（案例显示原因并保留上一帧，不黑屏、不 panic）。
    Err(String),
}

// ── 插件契约─────────────────────────────────────────────────

/// 一个渲染器必须实现的全部方法，**只实现这些**。
pub trait Renderer {
    /// 名字：`geom23_render_*`，UI / 环境变量 / 目录同源。
    fn id(&self) -> &'static str;
    /// 面板显示名（与 `id` 相同，不另造短名）。
    fn label(&self) -> &'static str {
        self.id()
    }
    /// 本渲染器的大类表（1..n，顺序即面板顺序）。
    fn classes(&self) -> Vec<Class>;
    /// 当前大类 key。
    fn class(&self) -> &'static str;
    /// 切大类：返回 `false` = 没有这个大类。
    fn set_class(&mut self, key: &str) -> bool;
    /// 支持的后端集合（必须 = 三档全通）。
    fn kinds(&self) -> Vec<Kind> {
        Kind::ALL.to_vec()
    }
    /// 当前大类的小类按钮表。
    fn subs(&self) -> Vec<Sub>;
    /// 当前小类 key。
    fn sub(&self) -> &'static str;
    /// 切小类：返回 `false` = 没有这个小类。
    fn set_sub(&mut self, key: &str) -> bool;
    /// 当前小类的参数行（条数 = 该小类参数个数）。
    ///
    /// 这是**只读的读数表**（键盘步进、日志、读数用）。面板上的可调控件不走这张表：
    /// 渲染器自己画，见 [`Renderer::ui`]。
    fn params(&self) -> Vec<Param>;
    /// 参数分组：`(节标题, 该节行数)`，按序拼起来必须正好覆盖 `params()` 的全部行。
    ///
    /// 空表 = 不分组（面板平铺）。分组只决定「标题画在哪」，**不改参数顺序**。
    fn groups(&self) -> Vec<(&'static str, usize)> {
        Vec::new()
    }
    /// 写回一行参数：不认识的 key 返回 `false`（不静默吞）。
    fn set_param(&mut self, key: &str, value: f32) -> bool;
    /// 画这一帧：只吃快照与目标，不读场景、不读面板。
    fn frame(&mut self, input: &Input<'_>, target: Target<'_>) -> Out;
    /// 面板读数：`(三角形数, 口径文案)`。
    fn stats(&self) -> Stats;
    /// 进度：`None` = **这一档没有「进度」这个概念**，`Some(p)` = 真实进度 `0..=1`。
    ///
    /// 为什么是 `Option` 而不是恒返回 `f32`：旧签名里 `1.0` 同时表示三件相反的事——
    /// 「同步算完」（光栅化 `map`）、「无工作可做」（光栅化 `none` 无阴影）、「整幅一次算完」
    /// （光追 GPU）。面板拿到 `1.0` 分不出「已经好了」和「这一档压根没有进度」，
    /// 进度条会满格却什么都没发生。空档一律 `None`，`Some(1.0)` 只表示「真的完成了」。
    fn progress(&self) -> Option<f32> {
        Some(1.0)
    }
    /// 后端切档回调：作废本渲染器全部缓存，**不清参数**。
    fn on_kind(&mut self, _kind: Kind) {}
    /// 作废全部缓存（场景 stamp 变化、换大类时也走这条）。
    fn invalidate(&mut self) {}

    // **本渲染器自己的参数面板——只交数据，不画**：`params()` 给行、`groups()` 给分组。
    //
    // 为什么参数归渲染器、画不归渲染器：每个渲染器的参数集、量程、分组、联动都不一样
    // （光栅化有 PCF 核、光追有采样/反弹），案例若按「通用参数行」去画，就得知道
    // 哪一行是开关、哪一行是枚举、哪一行必须联动；这些知识只存在于实现里。但**像素怎么画**
    // 是另一件事：覆盖层的窗口、字体、行距、滚动一律由 `demo_ui` 一处负责
    // （`00_doc/00_必读/03_geom23 USD 规范.md §四`）。渲染器里**不许**出现任何 UI 框架类型，换 egui / ArkUI
    // 与本层无关；约定 `params` / `groups` 只**读写自己的字段**，不碰场景、不碰 `Pass`。

    /// 整幅位图 `(像素, 图宽, 图高)`：本帧结果交给案例**直接贴进软目标**（1:1 上屏）。
    ///
    /// 为什么需要这一条：SDK 还没有「整幅纹理上屏」的入口，而 `Part` 铺片要靠 draw call 数
    /// 换清晰度，铺到一万多片就顶不住了。软目标本来就能整幅写（`SoftTarget::pixels_mut`），
    /// 计算在后端、呈现走软目标，既不丢像素也不增加提交次数。
    ///
    /// 约定：返回 `Some` 时本帧 `frame()` 必须返回 `Takeover{parts: 空, whole: true}`。
    fn image(&self) -> Option<(&[u32], usize, usize)> {
        None
    }
}

/// 总入口：持全部插件，按当前渲染器分发。
pub struct Pass {
    plugins: Vec<Box<dyn Renderer>>,
    index: usize,
    kind: Kind,
}

impl Pass {
    /// 装配：`plugins` 来自下游唯一的登记表（顺序 = 面板按钮顺序）。
    /// 开局定位：`GEOM23_RENDERER` / `GEOM23_CLASS` / `GEOM23_SUB` / `GEOM23_KIND`（运行期以面板为准）。
    pub fn new(plugins: Vec<Box<dyn Renderer>>) -> Self {
        let mut pass = Self {
            plugins,
            index: 0,
            kind: Kind::Cpu,
        };
        if let Ok(text) = std::env::var("GEOM23_RENDERER") {
            pass.set_renderer(text.trim());
        }
        if let Ok(text) = std::env::var("GEOM23_CLASS") {
            pass.set_class(text.trim());
        }
        if let Ok(text) = std::env::var("GEOM23_SUB") {
            pass.set_sub(text.trim());
        }
        if let Ok(text) = std::env::var("GEOM23_KIND").or_else(|_| std::env::var("GEOM23_DRIVER"))
            && let Some(kind) = Kind::from_key(&text)
        {
            pass.on_kind(kind);
        }
        // 启动日志默认关：避免测试/多视口场景刷屏；排障时设 `GEOM23_RENDERER_LOG=1`。
        if std::env::var_os("GEOM23_RENDERER_LOG").is_some() {
            eprintln!(
                "render: renderer={} class={} sub={}",
                pass.renderer(),
                pass.class(),
                pass.sub()
            );
        }
        pass
    }

    /// 全部渲染器按钮（`key` = `id`，`label` = `label`）。
    pub fn renderers(&self) -> Vec<Sub> {
        self.plugins
            .iter()
            .map(|p| Sub {
                key: p.id(),
                label: p.label(),
            })
            .collect()
    }

    /// 当前渲染器名。
    pub fn renderer(&self) -> &'static str {
        self.plugins
            .get(self.index)
            .map(|p| p.id())
            .unwrap_or("geom23_render_raster")
    }

    /// 切渲染器：返回 `false` = 没有这一款。
    ///
    /// 真换了渲染器就作废一次缓存：新渲染器的缓存里可能是上一轮的图（参数各自保留，
    /// 不跟着清），不作废会先出一帧旧图再自纠。
    pub fn set_renderer(&mut self, key: &str) -> bool {
        let Some(i) = self.plugins.iter().position(|p| p.id() == key) else {
            return false;
        };
        if i != self.index {
            self.index = i;
            self.invalidate();
            eprintln!("render: 渲染器 -> {}", self.renderer());
        }
        true
    }

    /// 当前渲染器的大类表。
    pub fn classes(&self) -> Vec<Class> {
        self.plugins
            .get(self.index)
            .map(|p| p.classes())
            .unwrap_or_default()
    }

    /// 当前大类 key。
    pub fn class(&self) -> &'static str {
        self.plugins.get(self.index).map(|p| p.class()).unwrap_or("")
    }

    /// 切大类：**只作废接手大类的缓存**（由插件自己落实）。
    pub fn set_class(&mut self, key: &str) -> bool {
        match self.plugins.get_mut(self.index) {
            Some(p) => p.set_class(key),
            None => false,
        }
    }

    /// 当前大类下的小类表。
    pub fn subs(&self) -> Vec<Sub> {
        self.plugins
            .get(self.index)
            .map(|p| p.subs())
            .unwrap_or_default()
    }

    /// 当前小类 key。
    pub fn sub(&self) -> &'static str {
        self.plugins.get(self.index).map(|p| p.sub()).unwrap_or("")
    }

    /// 切小类：**只作废接手小类的缓存**。
    pub fn set_sub(&mut self, key: &str) -> bool {
        match self.plugins.get_mut(self.index) {
            Some(p) => p.set_sub(key),
            None => false,
        }
    }

    /// 当前小类的参数行。
    pub fn params(&self) -> Vec<Param> {
        self.plugins
            .get(self.index)
            .map(|p| p.params())
            .unwrap_or_default()
    }

    /// 当前小类的参数分组（见 [`Renderer::groups`]）。
    pub fn groups(&self) -> Vec<(&'static str, usize)> {
        self.plugins
            .get(self.index)
            .map(|p| p.groups())
            .unwrap_or_default()
    }

    /// 写回一行参数。
    pub fn set_param(&mut self, key: &str, value: f32) -> bool {
        match self.plugins.get_mut(self.index) {
            Some(p) => p.set_param(key, value),
            None => false,
        }
    }

    /// 画这一帧：唯一入口，返回「完 / 接管 / 出错(原因)」。
    pub fn frame(&mut self, input: &Input<'_>, target: Target<'_>) -> Out {
        let kind = self.kind;
        let Some(p) = self.plugins.get_mut(self.index) else {
            return Out::Err("没有登记任何渲染器".to_string());
        };
        // 声明即兑现的反面：没声明的后端**不接**，绝不静默画出半成品。
        if !p.kinds().contains(&kind) {
            return Out::Err(format!("{} 没有声明 {} 档", p.id(), kind.label()));
        }
        // 快照里的后端必须与本帧目标自洽：软光栅只配 `has_soft` 档，GPU 档不许塞软光栅。
        let soft_target = match &target {
            Target::Soft(_) => true,
            Target::Gpu(_) => false,
        };
        if soft_target != input.kind.has_soft() {
            return Out::Err(format!(
                "{} 的目标与后端 {} 不一致",
                p.id(),
                input.kind.label()
            ));
        }
        p.frame(input, target)
    }

    /// 本帧整幅位图（见 [`Renderer::image`]）。
    pub fn image(&self) -> Option<(&[u32], usize, usize)> {
        self.plugins.get(self.index).and_then(|p| p.image())
    }

    /// 面板读数。
    pub fn stats(&self) -> Stats {
        self.plugins
            .get(self.index)
            .map(|p| p.stats())
            .unwrap_or((0, "-"))
    }

    /// 进度：`None` = 当前渲染器这一档没有进度概念（与 `Renderer::progress` 同义）。
    pub fn progress(&self) -> Option<f32> {
        self.plugins
            .get(self.index)
            .and_then(|p| p.progress())
    }

    /// 后端切档：**作废全部缓存，但不清参数**。
    pub fn on_kind(&mut self, kind: Kind) {
        if self.kind == kind {
            return;
        }
        self.kind = kind;
        for p in self.plugins.iter_mut() {
            p.on_kind(kind);
        }
    }

    /// 作废全部缓存。
    pub fn invalidate(&mut self) {
        for p in self.plugins.iter_mut() {
            p.invalidate();
        }
    }
}

impl Default for Pass {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

/// 一个平铺的贴片网格（渲染器实现用）：只带位置/法线/索引，颜色由调用点的基色决定。
pub struct QuadMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl QuadMesh {
    pub fn new(capacity_quads: usize) -> Self {
        Self {
            positions: Vec::with_capacity(capacity_quads * 4),
            normals: Vec::with_capacity(capacity_quads * 4),
            indices: Vec::with_capacity(capacity_quads * 6),
        }
    }

    /// 加一片朝上的四边形：`z = z_height` 固定的 XY 平面内（逆时针，从 `+Z` 俯视）。
    pub fn push_quad(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, z_height: f32) {
        let base = self.positions.len() as u32;
        for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
            self.positions.push([x, y, z_height]);
            // `11` §一：朝上的贴片法线是 `+Z`。
            self.normals.push([0.0, 0.0, 1.0]);
        }
        // 从 `+Z` 俯视逆时针：0（左下）→ 1（右下）→ 2（右上），再由 0 → 2 → 3 拼第二片。
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// 只读视图（喂给 `Part` 或 `MeshView` 参数）。
    pub fn view(&self) -> MeshView<'_> {
        MeshView::new(&self.positions, &self.normals, &self.indices)
    }

    /// 三角形数（面板读数）。
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// 清空（复用本帧缓冲，不重新分配）。
    pub fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        self.indices.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试用假插件：只证明「契约能被打包成 Vec<Box<dyn Renderer>> 并分发」。
    struct Stub {
        kinds: Vec<Kind>,
    }

    impl Renderer for Stub {
        fn id(&self) -> &'static str {
            "geom23_render_stub"
        }
        fn classes(&self) -> Vec<Class> {
            vec![Class {
                key: "one",
                label: "一",
            }]
        }
        fn class(&self) -> &'static str {
            "one"
        }
        fn set_class(&mut self, key: &str) -> bool {
            key == "one"
        }
        fn kinds(&self) -> Vec<Kind> {
            self.kinds.clone()
        }
        fn subs(&self) -> Vec<Sub> {
            Vec::new()
        }
        fn sub(&self) -> &'static str {
            ""
        }
        fn set_sub(&mut self, _key: &str) -> bool {
            false
        }
        fn params(&self) -> Vec<Param> {
            Vec::new()
        }
        fn set_param(&mut self, _key: &str, _value: f32) -> bool {
            false
        }
        fn frame(&mut self, _input: &Input<'_>, _target: Target<'_>) -> Out {
            Out::Done
        }
        fn stats(&self) -> Stats {
            (0, "-")
        }
    }

    /// 登记表为空时不许 panic，且读数给可解释的缺省。
    #[test]
    fn empty_registry_is_harmless() {
        let mut pass = Pass::new(Vec::new());
        assert_eq!(pass.stats(), (0, "-"));
        // 空登记表 = 没有渲染器 = 没有「进度」这个概念，所以是 `None` 而不是 `1.0`。
        assert_eq!(pass.progress(), None);
        assert!(!pass.set_renderer("geom23_render_none"));
        assert!(pass.renderers().is_empty());
        // 没有大类时名称为空，面板不该画出空按钮
        assert_eq!(pass.class(), "");
    }

    /// 面板切层必须真的落到插件上：认识的回 `true`、不认识的回 `false`。
    #[test]
    fn panel_switches_reach_the_plugin() {
        let mut pass = Pass::new(vec![Box::new(Stub {
            kinds: Kind::ALL.to_vec(),
        })]);
        assert_eq!(pass.renderer(), "geom23_render_stub");
        assert_eq!(pass.renderers().len(), 1);
        assert!(pass.set_class("one"));
        assert!(!pass.set_class("two"));
        assert_eq!(pass.classes().len(), 1);
    }

    /// 「声明即兑现」：没声明的后端不许出图，必须回 `Err` 而不是画半成品。
    #[test]
    fn undeclared_backend_is_refused() {
        let mut pass = Pass::new(vec![Box::new(Stub {
            kinds: vec![Kind::Cpu],
        })]);
        pass.on_kind(Kind::Vulkan);
        // 用一个 1×1 的软光栅冒充目标（只为走到拒绝分支，不会真画）
        let mut soft = SoftRenderer::new(1, 1);
        let camera = Camera::from_eye_target(Vec3::ZERO, -Vec3::Z, Vec3::Z, 1.0);
        let vp = Mat4::IDENTITY;
        let post = geom23_render::post::Chain::default();
        let input = Input {
            view_projection: &vp,
            camera: &camera,
            lights: &[],
            sky: geom23_render::Sky::default(),
            dir: Vec3::Z,
            ground: MeshView::new(&[], &[], &[]),
            ground_diffuse_color: Color::BLACK,
            ground_metallic: 0.0,
            ground_roughness: 1.0,
            bodies: &[],
            occluders: &[],
            textures: &[],
            stamp: 0,
            ground_half: 1.0,
            plane_z: 0.0,
            pixels: (1, 1),
            kind: Kind::Vulkan,
            post: &post,
        };
        match pass.frame(&input, Target::Soft(&mut soft)) {
            Out::Err(_) => {}
            _ => panic!("未声明的后端不该出图"),
        }
    }
}
