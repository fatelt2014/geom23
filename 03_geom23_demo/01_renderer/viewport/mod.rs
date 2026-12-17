// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**内置视口渲染器**——光栅化、不计算阴影、三种显示模式（光照 / 纹理 / 线框），
//!   CPU 软光栅与 GPU（Vulkan / GLES）两条执行链，自带面板数据（不画控件）。
//! 参数和返回：`BuiltinViewport::new(kind, render)`（`render` = 渲染尺寸，含 SSAA 倍率）；
//!   `draw(frame, Plan) -> bool`（`true` = 本帧由 GPU 出图，调用方**不要**再贴屏）；
//!   `mode()/set_mode/cycle_mode()`、`kind()/set_kind()`、`bg()/set_bg()`、`soft()/soft_mut()`、`gpu()`；
//!   面板：`sections()` 出数据、`apply(acts)` 收动作（`00_doc/00_必读/03_geom23 USD 规范.md` §4.3）。
//! 一般用法：案例每帧拼一份 [`Plan`]（相机 + 实例 + 天空 + 灯 + 环境光）交进来，然后拿
//!   `soft().target()` 去跑抗锯齿、`present_bgra` 上屏。
//! 用在案例：`geom23-demo-min`（`W` 切换三模式、`1/2/3` 切换执行链）。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §二 条 4
//!
//! ## 三条边界（用户裁定，优先于任何旧文档）
//!
//! 1. **显示模式归本渲染器**，SDK 里没有模式表：SDK 只给原语（`draw_mesh_lit` /
//!    `draw_mesh_unlit` / `draw_mesh_wire`），声明、轮转、分派都在本文件与 [`Mode`]。
//! 2. **不算阴影**：阴影是「光栅化渲染器」的阴影贴图 / 光照贴图大类，不是视口的活。
//! 3. **默认观感**：天光系统关、只用环境光、暗灰背景（[`BG_VIEWPORT`] / [`AMBIENT_FLAT`]）；
//!    天光开时才画天空、带方向色环境光、给一盏太阳灯。
//!
//! ## 视口三层（[`Layer`]）：场景 → 3D 把手 → UI 覆盖
//!
//! 本渲染器只画**管内的两层**（[`PIPELINE`] = `Scene` → `Handles`）；
//! `Ui` 是**管线之外**的第三层，由宿主在拿到出图之后贴（`demo_ui::Overlay` / 将来 egui / ArkUI）。
//! UI 覆盖层绝不参与渲染管线：本文件不认它、不画它、也不许按它的矩形给谁留白（见 [`layer`]）。
//!
//! ## 为什么实例是 `Item` 而不是案例的 `Scene`
//!
//! 渲染器是货架件：它只认「网格 + 模型阵 + 基色 + 部位标签」，不认任何案例的场景结构。
//! 案例把场景折成 `&[Item]` 交进来，同一台渲染器就能给 `demo_min` 用，也能给下一个案例用。

pub mod gpu;
pub mod layer;
pub mod mode;

pub use gpu::SkyView;
pub use layer::{Layer, ORDER as LAYER_ORDER, PIPELINE as PIPELINE_LAYERS};
pub use mode::Mode;

use std::time::Instant;

use geom23_core::math::{Color, Mat4, Viewport};
use geom23_engine::app::Frame;
use geom23_engine::renderer::pass::Kind as EngineKind;
use geom23_engine::renderer::SceneItem;
use geom23_render::gpu::GpuApi;
use geom23_render::light::Light;
use geom23_render::material::texture::Image as TextureImage;
use geom23_render::pipeline::SurfaceParams;
use geom23_render::sky::SkyGradient;
use geom23_render::soft::{Cull, MeshView, SoftRenderer, SoftStats, SoftTarget};
use geom23_render::Camera;
use geom23_3d::render::outline::{paint_ring, Coverage};
use geom23_demo_ui::{Action, Choice, Row, Section};

use gpu::Gpu;

/// 面板数据键：显示模式。
pub const K_MODE: &str = "vp.mode";
/// 面板数据键：执行链。
pub const K_KIND: &str = "vp.kind";

/// 天光关时的背景：暗灰（`#26292C`）。案例可改，**默认值在这里**。
///
/// 为什么不是纯黑：纯黑会让「没打着灯的面」和「背景」连成一片，看不出轮廓；
/// 暗灰是「没有天空、也不假装有天空」的中性底。
pub const BG_VIEWPORT: Color = Color::from_hex(0x0026_292C);

/// 天光关时的环境光：一个标量亮度，没有方向、没有色温。
///
/// `0.45` 是实测值：再低（`0.22`）立方体背面近黑，看不出形体；再高就洗掉明暗交界。
pub const AMBIENT_FLAT: f32 = 0.45;

/// 执行链：`CPU` 软光栅 / `Vulkan` / `GLES`（后两条都走 GPU 光栅，只是交换链不同）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Cpu,
    Vulkan,
    Gles,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Cpu, Kind::Vulkan, Kind::Gles];

    /// 案例起手档：**GPU 优先**，但只在本机真能跑的时候（12-14 用户定：所有渲染器默认 GPU）。
    ///
    /// 「真能跑」问引擎（`GpuViewport::available()`，进程内只探一次），不是自己猜。
    /// 以前这里是 `const fn` 硬返 Vulkan：本机没有 Vulkan / 不是 Win32 窗口时，
    /// 每帧都往 GPU 链上撞一次、撞完静默回落 CPU——表现是「默认档写着 GPU、画面是 CPU」，
    /// 面板还列着两个选了就黑的档。回落仍然保留（驱动初始化失败这类运行期事故要能兜住），
    /// 只是不再把它当默认路径。
    ///
    /// 要强制某档：`GEOM23_<案例>_KIND=cpu|vulkan|gles`（早期案例 用 `GEOM23_KIND`）。
    ///
    /// 为什么是 Vulkan 而不是 GLES 当先手：两者都在 GPU 上画，Vulkan 那条是主链（交换链、
    /// 查询、纹理都在它上面跑过）；GLES 是给鸿蒙/老驱动的第二链，要显式点名才走。
    pub fn default_kind() -> Kind {
        [Kind::Vulkan, Kind::Gles]
            .into_iter()
            .find(|k| k.usable())
            .unwrap_or(Kind::Cpu)
    }

    /// 交给引擎那份 `Kind`（`02_geom23_toolkit/engine/src/renderer/pass.rs`）。
    ///
    /// **全 crate 唯一的一处换算**（`11` §八-7）：两套枚举只在这个函数里碰面，别处一律用本枚举。
    /// 引擎那份有 `available()` / `api()` / `key()`，本枚举有面板要的 `label()` 与 `id()`——
    /// 各留各的展示面，可用性与后端映射统一走引擎，免得两处各判断一次「本机能不能跑」。
    pub const fn engine(self) -> EngineKind {
        match self {
            Kind::Cpu => EngineKind::Cpu,
            Kind::Vulkan => EngineKind::Vulkan,
            Kind::Gles => EngineKind::Gles,
        }
    }

    /// 引擎那份 `Kind` 换回本枚举——**与 [`Kind::engine`] 同一处、成对出现**（`11` §八-7）。
    ///
    /// 为什么需要反向：案例的按键 / 环境变量按引擎那份存（它是渲染器契约的形状），
    /// 而本视口要的是自己这份。案例不许自己 `match` 一遍——那样两套枚举的碰面点就成了两处。
    pub const fn from_engine(kind: EngineKind) -> Self {
        match kind {
            EngineKind::Cpu => Kind::Cpu,
            EngineKind::Vulkan => Kind::Vulkan,
            EngineKind::Gles => Kind::Gles,
        }
    }

    /// 这一档本机能不能真跑。`false` 的档不进面板——列出来只能选到一个静默回落 CPU 的档。
    pub fn usable(self) -> bool {
        self.engine().available()
    }

    /// 面板上列哪几档：`CPU` 恒在，GPU 两档按本机实况筛。
    ///
    /// `sections()` 与 `apply()` **必须**共用它：面板按 `index` 回报选中项，
    /// 列表一处筛、另一处按全表取，就会「点 CPU 选中 Vulkan」。
    pub fn usable_all() -> Vec<Kind> {
        Kind::ALL.into_iter().filter(|k| k.usable()).collect()
    }

    pub const fn id(self) -> &'static str {
        match self {
            Kind::Cpu => "cpu",
            Kind::Vulkan => "vulkan",
            Kind::Gles => "gles",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Kind::Cpu => "CPU 软光栅",
            Kind::Vulkan => "GPU Vulkan",
            Kind::Gles => "GPU GLES",
        }
    }

    pub fn of_id(id: &str) -> Option<Self> {
        Kind::ALL
            .into_iter()
            .find(|k| k.id().eq_ignore_ascii_case(id.trim()))
    }

    fn api(self) -> GpuApi {
        match self {
            Kind::Gles => GpuApi::Gles,
            _ => GpuApi::Vulkan,
        }
    }
}


/// 一个实例：网格 + 模型阵 + 基色 + 材质。
///
/// **没有「部位」字段**：要只画其中几件（排障），由调用方在拼 `items` 时自己筛掉。
/// `Ground` / `Cube` / `Ball` 都是案例的语义，货架渲染器不认识它们。
#[derive(Clone, Copy)]
pub struct Item<'a> {
    pub mesh: MeshView<'a>,
    pub model: Mat4,
    pub base: Color,
    pub surface: SurfaceParams,
    /// 基色贴图（线性 RGBA）；`None` = 纯色（走原来的无贴图通路）。
    pub texture: Option<&'a TextureImage>,
    /// 贴图要乘的线性基色因子（材质 `diffuse_color` 的 RGB，glTF 默认 `[1,1,1]`）。
    /// 只在 `texture.is_some()` 时生效；纯色实例填 `[1.0, 1.0, 1.0]`。
    pub tint: [f32; 3],
}

/// 天空方向色：天顶色 ↔ 地平色。天光关时调用方给 `None`。
pub type SkyTint = Option<([f32; 3], [f32; 3])>;

/// 只画窗口里的一块（物理像素）：`origin` 是本块左上角在窗口里的位置，`full` 是整窗尺寸。
///
/// 为什么需要它：UI 面板是 CPU 侧的**不透明**覆盖层，被面板盖住的 3D 像素
/// 画了也没人看得见。给了 `ViewRect` 之后，软目标只按 `Plan::render`（= 这一块的尺寸）建、
/// 投影矩阵按块的偏移做一次 NDC 裁剪，案例只把这一块 `present_bgra_at` 贴回去——
/// 省掉的是「整屏填充 + 整屏搬移」这两笔最大的固定开销。
///
/// 调用方要保证：`cam` 的投影是按 `full` 的长宽比算的（裁剪是**取景框内的子矩形**，
/// 不是换一台相机），`render == (本块宽, 本块高)`，且 `skylight == false`
/// （天空是按整屏射线铺的，只适用于整窗）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewRect {
    /// 本块左上角在窗口内的物理像素坐标。
    pub origin: (i32, i32),
    /// 整窗物理像素尺寸（投影是按它算的）。
    pub full: (u32, u32),
}

impl ViewRect {
    /// 把「整窗 NDC」压成「本块 NDC」的矩阵：右乘到 `vp` 后面即可。
    ///
    /// 推导（`soft::project` 的口径：`x = (ndc+1)/2·W`、`y = (1-ndc)/2·H`）：
    /// `ndc' = ndc·(full/size) + (full - 2·origin)/size ∓ 1`。
    fn crop(self, size: (u32, u32)) -> Mat4 {
        let (cw, ch) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let (fw, fh) = (self.full.0.max(1) as f32, self.full.1.max(1) as f32);
        let (ox, oy) = (self.origin.0 as f32, self.origin.1 as f32);
        let a = fw / cw;
        let b = (fw - 2.0 * ox) / cw - 1.0;
        let c = fh / ch;
        let d = 1.0 - (fh - 2.0 * oy) / ch;
        // 列主序：x' = a·x + b·w，y' = c·y + d·w，z / w 原样。
        Mat4::from_cols(
            [a, 0.0, 0.0, 0.0],
            [0.0, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [b, d, 0.0, 1.0],
        )
    }
}

/// 本帧要画什么：**全部由调用方从同一份场景折算**，渲染器不读场景、也不读环境变量
/// （`GEOM23_KIND` / `GEOM23_SUB` 由案例与 `engine::Pass::new` 解析完再经构造参数交进来；
/// 本层只认 `Kind` / `Mode` 与这份 [`Plan`]，同进程里两台视口才能各选各的档）。
pub struct Plan<'a> {
    pub cam: &'a Camera,
    /// 软目标尺寸（含 SSAA 倍率）；给了 [`Plan::view`] 时它就是「那一块」的尺寸。
    pub render: (u32, u32),
    /// 上屏尺寸（客户区）。
    pub viewport: (u32, u32),
    /// 只画窗口里的一块（`ViewRect`）；`None` = 整窗。
    ///
    /// 只影响 CPU 软光栅这一条：GPU 链出的是整窗交换链，没有「只画一角」这回事。
    pub view: Option<ViewRect>,
    pub items: &'a [Item<'a>],
    pub sky: SkyGradient,
    /// 环境项的方向色（天顶 ↔ 地平）；`None` = 只用 `DomeLight` 的均匀辐照度。
    pub sky_tint: SkyTint,
    /// 天光系统是否开着。
    pub skylight: bool,
    /// 本帧的灯**整表**（灯的本体在场景里，这里只是快照）。
    ///
    /// 为什么是切片而不是「一盏太阳」：灯的种类（太阳 / 点 / 聚 / 面）与盏数是场景的语义，
    /// 渲染器只负责把这一组灯喂给 SDK 的着色原语。案例想只开太阳就传一条，想多灯就传多条；
    /// 「天光关」不等于「没灯」——那是调用方决定传什么进来（`skylight` 只管天空画不画）。
    pub lights: &'a [Light],
    /// 本帧的剔除档覆盖；`None` = **按材质**（缺省剔背面，`doubleSided` 的那件自己关，规范 §27.3 / §29.2）。
    ///
    /// 给 `Some(..)` 只当**排障覆盖**用（比如「看一眼背面」）：它会压过所有材质字段，
    /// 让 CPU 软光栅整帧用同一档。GPU 链没有「整帧覆盖」这回事（剔除是管线状态），传了也只影响 CPU。
    pub cull: Option<Cull>,
    /// 本帧的**把手层**（3D 视口几何：变换把手 / 选中描边 / 灯位外观 / 编辑模式点线面）。
    ///
    /// `None` 或空层 = 不画。两条链都认它：CPU 走 `draw_mesh_unlit`（不吃光照，Blender 的把手就是纯色），
    /// GPU 作为额外实例并入同一份提交（GPU 没有 unlit 顶点通道，颜色会被光照压暗，见 `09_问题清单`）。
    ///
    /// **导出终图必须传 `None`**（或 `Handler::for_export()`）：把手是编辑期标注，不许进终图。
    pub handles: Option<&'a geom23_handler::Handler>,
    /// 把手是否「压在最上层」（先清一次深度再画）。
    ///
    /// `true` = Blender 的把手观感：被物体挡住照样画（变换把手、选中描边就该这样）；
    /// `false` = 参与深度测试（编辑模式的点线面在关 X-Ray 时该被模型挡住）。
    /// 只影响 CPU 链：GPU 链没有「清深度」这一步（见 `09_问题清单`）。
    pub handles_on_top: bool,
}

impl Plan<'_> {
    /// 本帧有没有要画的把手（空层当没有，免得白跑一遍烘焙）。
    fn has_handles(&self) -> bool {
        self.handles.map(|h| !h.is_empty()).unwrap_or(false)
    }

    /// 是什么：本帧的**环境包**——四条出图路径读的同一份。
    /// 返回：`Env`（五项：天光开关 / 天顶 / 地平 / 环境光标量 / 主太阳）。
    /// 用在哪：CPU 分支的 `set_sky_tint` + 天空填充、GPU 分支的 `SkyView`；
    ///   **只允许这里折算一次**，任何后端都不许自己从 `sky` 或 `lights` 里再挑一遍。
    /// 为什么天顶/地平优先取 `sky_tint`：那是案例「折过暖调」的两端色，
    ///   环境项吃的是**辐照**（暖调已折进去），背景吃的是 `sky` 的外观渐变——同一份两色，
    ///   两个消费者（`demo_mini/mod.rs` 的装配注释也这么写）。
    pub fn env(&self) -> Env {
        let (zenith, horizon) = match self.sky_tint {
            Some((z, h)) => (z, h),
            None => (self.sky.zenith, self.sky.horizon),
        };
        Env {
            skylight: self.skylight,
            directional: self.skylight && self.sky_tint.is_some(),
            zenith,
            horizon,
            // 背景渐变吃的是**未折暖调**的原始两色 + 权重：`SkyGradient::color` 自己会乘
            // `warm(tint)`。上面那对已经折过，再乘一次就是两倍暖调（两条链都会错，但错得不一样）。
            sky_zenith: self.sky.zenith,
            sky_horizon: self.sky.horizon,
            tint: self.sky.tint,
            // §29.3：灯表现在**整表**进 GPU（8 槽 UBO § GLES 32×vec4），`sun` / `dome` 只剩
            // 「面板要显示哪盏做主光」这一个用处——着色不再只看它们。挑的必须是规范定义的
            // 那盏「强度最大，相等取先出现」，不能是「先出现的那盏」（`find` 会取错）。
            sun: primary_of(self.lights, |l| matches!(l, Light::Distant(_))),
            dome: primary_of(self.lights, |l| matches!(l, Light::Dome(_))),
            // 灯表里 GPU 提交不了的盏数（`0` = 整表都进去了）。**必须报出来**：规范 §29.3
            // 要求「超上限不许静默少灯」，读数行按它加一句，别让多灯场景静默变暗。
            // 与 GPU 上传的字节同源：数的是 `LightTable::dropped()`，不是「总数减主光」。
            lights_dropped: geom23_render::light::gpu_lights_dropped(self.lights),
        }
    }
}

/// GPU 侧灯表容量（= [`geom23_render::light::GPU_LIGHT_CAP`] = `gpu::scene::LIGHT_CAP` = 8 槽）。
///
/// 为什么不是「有多少传多少」也不再是 2：灯表走 UBO（Vulkan 528 B / GLES `vec4[32]`），
/// 不占推送常量的 256 字节，所以容量由 `LIGHT_CAP` 一处定，案例只引用不写数字。
/// 超上限的盏数由 [`Env::lights_dropped`] 报出来（**不静默**）。
pub const GPU_LIGHT_CAP: usize = geom23_render::light::GPU_LIGHT_CAP;

/// 同一类灯里挑「主光」：**强度最大那盏，相等取先出现**（§29.3 / §4.3.2：不依赖迭代序的稳定性）。
///
/// 只对同一类（`Distant` / `Dome`）比强度：太阳与 Dome 的强度不是同一个量纲（前者是辐照度、
/// 后者是环境亮度），混着比出来的「主光」没有物理含义。
fn primary_of(lights: &[Light], pick: impl Fn(&Light) -> bool) -> Option<Light> {
    let mut best: Option<Light> = None;
    for lamp in lights.iter().filter(|l| pick(l)) {
        match best {
            // 严格大于才换：相等的保留先出现的那盏（`>=` 会取到最后一盏）。
            Some(prev) if lamp.intensity() <= prev.intensity() => {}
            _ => best = Some(*lamp),
        }
    }
    best
}

/// 环境包：五项合称。**生产点只有 [`Plan::env`]**。
///
/// 为什么要有这个名字：以前 CPU 只读 `sky_tint`、GPU 只读 `horizon`+`ambient`，
/// 于是同一帧在两条链上拿到的是两份「差不多的」环境——用户看到的是「选中/不选中，
/// 画面一亮一暗」。合成一份之后，两边取不到第二份，差异只能来自实现（白名单内）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Env {
    /// 天光系统是否开着（决定背景画渐变还是铺底色）。
    pub skylight: bool,
    /// 环境项要不要带方向色（`false` = 只用 `DomeLight` 的均匀辐照度）。
    pub directional: bool,
    /// 天顶色（线性 RGB，已折暖调）。
    pub zenith: [f32; 3],
    /// 地平色（线性 RGB，已折暖调）。
    pub horizon: [f32; 3],
    /// 背景渐变的**天顶**色（未折暖调，`SkyGradient::zenith`）。
    pub sky_zenith: [f32; 3],
    /// 背景渐变的**地平**色（未折暖调，`SkyGradient::horizon`）。
    pub sky_horizon: [f32; 3],
    /// 背景渐变的暖调权重（`SkyGradient::tint`）：着色器自己乘 `warm(tint)`。
    pub tint: f32,
    /// 主太阳（§29.3：强度最大的那盏 `Light::Distant`）。
    pub sun: Option<Light>,
    /// 环境灯（USD `DomeLight`，§10.4）：环境照明唯一来源，随灯表一起给 GPU 档。
    pub dome: Option<Light>,
    /// 灯表里 GPU **提交不了**的盏数（§29.3 `max_lights` = [`GPU_LIGHT_CAP`]）。
    ///
    /// `0` = 整表都进去了；大于 0 就是「这一帧 GPU 比 CPU 少灯」，读数行必须说出来，
    /// 不许静默。CPU 链读整表，这个数对它没有意义（它不吃 `sun` / `dome` 这两项）。
    pub lights_dropped: u32,
}

/// 这一帧**为什么由 CPU 出图**：读数卡与回落日志都照这个说，不再靠猜。
///
/// 为什么要有它：以前只有一个「本帧是不是 GPU 直出」的布尔，于是「有把手 → 必须先清深度再画
/// unlit 标注，GPU 链没这条管线，整帧刻意走 CPU」与「GPU 真失败了」被印成同一句话
/// （`当前驱动：GPU（Vulkan）· 未出图`）——用户看到的是「GPU 坏了」，实际是设计。
/// **回落不许静默**不等于「回落不许分因」，两件事都要说清。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuReason {
    /// 用户自己选了 CPU 档（`1` 键）：不是回落。
    KindIsCpu,
    /// 本帧有把手：GPU 侧还没有「清深度 + unlit」的 overlay 批次，整帧交给 CPU 叠。
    HandlesOverlay,
    /// 本帧有带贴图的实例：GPU 顶点格式还没有 UV，塞进去会被画成纯基色。
    Texture,
    /// 显示模式不是光照（`tex` / `wire`）：GPU 侧只实现了 `lit` 一条。
    Mode,
    /// GPU 该出图却没出图（建链失败 / 画失败）：**只有这一种才叫「未出图」**。
    GpuFailed,
}

impl CpuReason {
    /// 稳定短名：进读数与日志，别处不拼字符串。
    pub const fn id(self) -> &'static str {
        match self {
            CpuReason::KindIsCpu => "cpu",
            CpuReason::HandlesOverlay => "handles",
            CpuReason::Texture => "texture",
            CpuReason::Mode => "mode",
            CpuReason::GpuFailed => "gpu-failed",
        }
    }

    /// 是不是「真出了问题」（只有这一种值得报错 / 值得在卡上写「未出图」）。
    pub const fn is_fault(self) -> bool {
        matches!(self, CpuReason::GpuFailed)
    }
}

/// 掩码 pass 的**哨兵色**：纯绿。
///
/// 为什么是纯绿：调色板里没有它（轴色 `#8BDC00` 差得远），也不可能是光照算出来的结果——
/// 这一遍走 `draw_mesh_unlit` 平涂，写进去的就是这个色，逐像素相等即可认出来。
const MASK_COLOR: Color = Color::from_hex(0x00FF00);

/// 一帧待合成的选中描边：覆盖掩码 + 宽度（**屏幕像素**）+ 颜色。
///
/// 为什么分成「场景前取掩码 / 把手层合成」两段：掩码必须在场景覆盖那些像素之前取，
/// 而遮挡判断要等场景深度写好之后才成立。中间只存掩码，不存整张图。
struct OutlineJob {
    coverage: Coverage,
    width_px: f32,
    color: Color,
}

/// 内置视口渲染器：一块软目标 + 一条可选 GPU 链 + 模式 / 执行链 / 背景。
pub struct BuiltinViewport {
    soft: SoftRenderer,
    gpu: Gpu,
    kind: Kind,
    mode: Mode,
    bg: Color,
    /// 本帧待合成的选中描边（掩码在场景之前取，环在把手层合成；见 [`OutlineJob`]）。
    outline: Option<OutlineJob>,
    /// 上一次 `draw` 是否真由 GPU 出图。
    painted: bool,
    /// 上一次 `draw` 是否**把 GPU 的图搬进了软目标**（GLES 档离屏读回）：像素在 CPU 手上。
    soft_filled: bool,
    /// 上一次 `draw` 由 CPU 出图的原因；`None` = 那一帧确实是 GPU 出的图。
    cpu_reason: Option<CpuReason>,
    /// 最近一帧光栅耗时（毫秒，CPU 档）。
    pub ms: f32,
}

impl BuiltinViewport {
    /// 建一台：软目标按 `render` 尺寸（含 SSAA 倍率），GPU 链按 `kind` 准备（CPU 档不建）。
    pub fn new(kind: Kind, render: (u32, u32)) -> Self {
        Self {
            soft: SoftRenderer::new(render.0.max(1), render.1.max(1)),
            gpu: Gpu::new(kind.api()),
            kind,
            mode: Mode::Lit,
            bg: BG_VIEWPORT,
            outline: None,
            painted: false,
            soft_filled: false,
            // 第一帧还没画过：CPU 档如实说「用户选的」，GPU 档「还没结论」。
            cpu_reason: (kind == Kind::Cpu).then_some(CpuReason::KindIsCpu),
            ms: 0.0,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// `W` 键：光照 → 纹理 → 线框 → 光照。
    pub fn cycle_mode(&mut self) -> Mode {
        self.mode = self.mode.next();
        self.mode
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// 换执行链：CPU ↔ GPU。切回 CPU 时把交换链交还，否则窗口上还压着 GPU 最后一帧。
    pub fn set_kind(&mut self, kind: Kind) {
        if kind == self.kind {
            return;
        }
        self.kind = kind;
        if kind == Kind::Cpu {
            self.gpu.release();
        } else {
            self.gpu.set_api(kind.api());
        }
        self.painted = false;
        self.soft_filled = false;
        // 换档之后「上一帧为什么走 CPU」不再是这一档的事实：CPU 档如实说用户选的，GPU 档等下一帧结论。
        self.cpu_reason = (kind == Kind::Cpu).then_some(CpuReason::KindIsCpu);
    }

    pub fn bg(&self) -> Color {
        self.bg
    }

    pub fn set_bg(&mut self, bg: Color) {
        self.bg = bg;
    }

    pub fn soft(&self) -> &SoftRenderer {
        &self.soft
    }

    pub fn soft_mut(&mut self) -> &mut SoftRenderer {
        &mut self.soft
    }

    /// 软目标（抗锯齿的输入）。
    pub fn target(&self) -> &SoftTarget {
        self.soft.target()
    }

    pub fn stats(&self) -> SoftStats {
        self.soft.stats()
    }

    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// 顶点着色器浮动位移：`t` 秒、每实例 `[振幅, 相位, 角速度]`。只作用于 GPU 档
    /// （CPU 软光栅没有这条通道）。参数由上游给全，本层只转发、不派生。
    /// 想两档都动，案例在 CPU 档改用模型矩阵——`demo_geometry_pipeline` 的「浮动计算：GPU / CPU」就是这件事。
    pub fn set_shader_anim(&mut self, t: f32, table: &[[f32; 3]]) {
        self.gpu.set_shader_anim(t, table);
    }

    /// 几何换了（换网格 / 改顶点数）：作废摊平缓存，下一帧重灌 GPU 缓冲。
    pub fn invalidate_geometry(&mut self) {
        self.gpu.invalidate_geometry();
    }

    /// 上一帧是否由 GPU 出图（GPU 档下 AA 与 `present_bgra` 都要跳过）。
    pub fn gpu_painted(&self) -> bool {
        self.painted
    }

    /// 尺寸变了：软目标重建；GPU 链由 `set_native` 自己在 `draw` 里按需重建。
    pub fn resize(&mut self, render: (u32, u32)) {
        if (render.0.max(1), render.1.max(1)) != (self.soft.target().width(), self.soft.target().height())
        {
            self.soft = SoftRenderer::new(render.0.max(1), render.1.max(1));
        }
    }

    /// 画一帧。返回 `true` = 本帧由 GPU 上交换链（调用方**不要**再 `present_bgra`）。
    pub fn draw(&mut self, frame: &mut Frame<'_>, plan: &Plan<'_>) -> bool {
        let t0 = Instant::now();
        // GPU 只认「光照模式」：纹理 / 线框是软光栅的两条轻通路，GPU 侧没有对应着色器。
        // 这不是「GPU 不支持」，而是**这张表由本渲染器定**——线框要单独画边、纹理要跳过光照，
        // 都在软光栅里有现成实现，GPU 侧要做到同样效果得再写两套管线，暂不做。
        //
        // 贴图同理：GPU 视口（`gpu/viewport.rs`）的顶点格式还没有 UV / 贴图采样，带贴图的
        // 实例进 GPU 会被静默画成纯 `base` 色——那比走 CPU 更糟。所以只要本帧有带贴图的实例，
        // 就整帧交给 CPU 软光栅（贴图通路已在 `soft::draw_mesh_*_textured` 落地）。
        let has_texture = plan.items.iter().any(|it| it.texture.is_some());
        // 把手层要「永远压在模型上方」：必须在场景画完之后**清深度**、并且**不吃光照**（纯色标注）。
        // GPU 链这段还没有 overlay 批次（没有「无深度测试 / unlit」那条管线），塞进普通受光实例的结果
        // 就是「被立方体挡住 + 被太阳照亮」——正是用户报的那个现象。所以本帧只要有把手，就整帧走 CPU：
        // 宁可慢一帧，也不给一个假把手。`handles_on_top` 的兑现点就在这里。
        let handles_need_overlay = plan.has_handles();
        // 环境包只折算一次：GPU 与 CPU 两条链读同一份。
        let env = plan.env();
        // 「这一帧要不要试 GPU」只有这一个判据，判完就记下**为什么不用**——
        // 卡与回落日志都读这条，不许在别处重新推一遍（推法一多就会有一处和这里不一样）。
        let skip = if self.kind == Kind::Cpu {
            Some(CpuReason::KindIsCpu)
        } else if handles_need_overlay {
            Some(CpuReason::HandlesOverlay)
        } else if has_texture {
            Some(CpuReason::Texture)
        } else if self.mode != Mode::Lit {
            Some(CpuReason::Mode)
        } else {
            None
        };
        if skip.is_none() {
            let n = plan.items.len();
            let mut items: Vec<SceneItem<'_>> = Vec::with_capacity(n);
            for it in plan.items {
                items.push(SceneItem {
                    mesh: it.mesh,
                    model: it.model,
                    selected: false,
                    surface: it.surface,
                });
            }
            let bases: Vec<Color> = plan.items.iter().map(|it| it.base).collect();
            let shadings: Vec<SurfaceParams> = plan.items.iter().map(|it| it.surface).collect();
            let view = SkyView {
                skylight: env.skylight,
                bg: self.bg,
                horizon: env.horizon,
                zenith: env.zenith,
                directional: env.directional,
                gradient: if env.skylight {
                    Some((env.sky_zenith, env.sky_horizon, env.tint))
                } else {
                    None
                },
                sun: env.sun,
                dome: env.dome,
                lights_dropped: env.lights_dropped,
            };
            let painted = self
                .gpu
                .draw(frame, &items, &bases, &shadings, plan.cam, plan.viewport, view);
            self.painted = painted;
            self.soft_filled = false;
            self.cpu_reason = None;
            self.ms = t0.elapsed().as_secs_f32() * 1e3;
            if painted {
                return true;
            }
            // GPU 算完了，但像素只能**离屏读回**（GLES 档没有本窗口的交换链）：
            // 搬进软目标，本帧由调用方走 CPU 贴后缓冲。不搬就是「窗口停在旧帧」。
            if self.gpu.copy_soft_into(self.soft.target_mut()) {
                self.soft_filled = true;
                self.ms = t0.elapsed().as_secs_f32() * 1e3;
                return false;
            }
            // GPU 没出图：下面那条 CPU 通路会交出呈现权，原因记成 `GpuFailed`（真故障）。
        }
        // 记下这一帧为什么交给 CPU：走到这里，`skip` 有值 ⇒ 按设计走；
        // `skip` 为 `None` ⇒ 试过 GPU 但没出图 ⇒ 这才是「回落」。
        self.cpu_reason = Some(skip.unwrap_or(CpuReason::GpuFailed));
        // 呈现权先明确交回平台：这一帧的像素在软目标里，贴屏是调用方的事。
        //
        // 只在「GPU 失败」那一支里交是不够的——切到 CPU 档、或切到纹理/线框（GPU 侧没有
        // 这两条通路，`:344` 直接跳过 GPU 链）时根本没进过 GPU，上一次的
        // `set_cpu_present(false)` 就一直挂着，平台照样跳过 `present_bgra`，窗口停在上一个
        // GPU 帧。以前是靠平台弹层顺手 BitBlt 兜住的（`window.rs` 的 `overlays.apply`），
        // 没弹层时就是黑屏。一个窗口只许一个呈现者，这句是「这一帧的呈现者是 CPU」的声明。
        // 真的交出交换链：上一帧由 GPU 直出的话，窗口的客户区还归那张链所有，
        // `set_cpu_present(true)` 只是「允许贴」，贴上去的像素照样被链盖着——
        // 观感就是「点了选中，画面一点没变，把手不出来」（CPU 画了，窗口没收到）。
        // 这条与上面那句是一对：**声明呈现者是 CPU**，必须先让 GPU 把窗口还回来。
        // `set_kind(Kind::Cpu)` 里已经有同一句；这里补的是「档位没变、但这一帧决定不用 GPU」那条路
        // （把手层叠加 / 贴图 / 线框），它以前是漏的。
        if self.painted {
            self.gpu.release();
        }
        frame.set_cpu_present(true);
        self.painted = false;
        self.soft_filled = false;
        self.draw_cpu(plan);
        self.ms = t0.elapsed().as_secs_f32() * 1e3;
        false
    }

    /// 上一帧是否**把 GPU 的图搬进了软目标**（GLES 档读回）：像素在 CPU 手上，必须由调用方贴屏。
    pub fn soft_filled(&self) -> bool {
        self.soft_filled
    }

    /// 上一帧由 CPU 出图的**原因**；`None` = 那一帧确实是 GPU 出的图。
    ///
    /// 读数卡与回落日志都读这一条：只有 [`CpuReason::is_fault`] 为真才叫「未出图」，
    /// 其余都是「按设计走 CPU」（把手层叠加 / 贴图 / 线框 / 用户选了 CPU 档）。
    pub fn cpu_reason(&self) -> Option<CpuReason> {
        self.cpu_reason
    }

    /// 只走 CPU 软光栅这一条：不碰 GPU 链、不改 `painted`。
    ///
    /// 用在两处：① 单测里没有 `Frame`，只想验「一通绘制真的写出像素」；
    /// ② 调用方自己已经有了宿主帧、只想借这台渲染器的软目标（例如编辑器叠加层）。
    pub fn draw_cpu_only(&mut self, plan: &Plan<'_>) {
        self.painted = false;
        self.draw_cpu(plan);
    }

    /// CPU 软光栅这一条：**按规定层序画两层**（`PIPELINE` = 场景 → 把手），第三层 UI 不在这里。
    ///
    /// 层序写成对这个常量的遍历，而不是「天空 → 实例 → 把手」三段顺着敲：
    /// 加一层 / 调顺序只改 [`layer`]，画面不会因为谁多画了一遍而互相盖住。
    /// `Layer::Ui` 永远不会出现在这里——它由宿主在出图之后贴（`Layer::in_pipeline()` 恒 `false`）。
    fn draw_cpu(&mut self, plan: &Plan<'_>) {
        // 天空是按**整屏射线**铺的（`fill_soft_rows` 吃整窗逆矩阵），只适用于整窗那一档。
        // 只画一块的调用方要的是「视口底色」，`skylight` 必须关——否则铺出来的天会错位。
        debug_assert!(
            plan.view.is_none() || !plan.skylight,
            "Plan.view 只支持整窗天空：裁块那一档必须 skylight = false"
        );

        let vp_full = *plan.cam.view_projection();
        // 环境包：与 GPU 分支同一个 `Plan::env()`，两边不许各挑一次。
        let env = plan.env();
        // 只画一块时，投影要跟着「取景框」走：整窗 NDC 压成本块 NDC（`ViewRect::crop` 的推导）。
        let vp = match plan.view {
            Some(v) => v.crop(plan.render) * vp_full,
            None => vp_full,
        };
        // 机位要交给软光栅：`shade_surface` 的高光项用 `to_eye`，默认 eye 在 1e3 之外，
        // 不设就是「高光永远在画面外」（金属 / 低粗糙度材质会整块发黑）。
        self.soft.set_eye(plan.cam.eye());
        // 剔除口径（规范 §27.3 / §29.2）：`None` = **按材质**，缺省就是剔背面；双面材质由
        // `draw_mesh_surface` 在那一件上临时关掉再还原。每帧都显式写一次，免得上一帧
        // （或上一台渲染器）留下的档跟着跑到这一帧。
        self.soft.set_cull(plan.cull.unwrap_or(Cull::Back));
        // 线框要给一块 Viewport 做早退判断：口径是本帧的**软目标**（含 SSAA 倍率），
        // 不是客户区——否则开 SSAA 时线框会被按客户区尺寸裁掉半幅。
        let wire_vp = Viewport::full(plan.render.0.max(1), plan.render.1.max(1));
        // 灯表原样（多灯 / 无灯都由调用方决定），渲染器只做「喂给原语」这一件事。
        let sun: &[Light] = plan.lights;

        for layer in layer::PIPELINE {
            match layer {
                Layer::Scene => {
                    // ── 场景层：天空 + 逐实例（吃光照、正常深度） ──────────────────────
                    if plan.skylight {
                        // 天空会把整屏每个像素都写一遍，那就不必先拿清屏色再盖掉：省一次整缓冲写
                        // （2560×1600 实测约 0.45 ms）。矩阵退化铺不满时照旧清屏，否则会看到上一帧的残留。
                        if plan.cam.inverse_view_projection().is_some() {
                            self.soft.begin_frame_keep_color();
                        } else {
                            self.soft.begin_frame(self.bg);
                        }
                        if let Some(inv) = plan.cam.inverse_view_projection() {
                            plan.sky.fill_soft_rows(self.soft.target_mut(), &inv);
                        }
                        // 环境光带方向色：天顶色 ↔ 地平色（与背景天空同一份两色），亮度仍由标量定。
                        // 开关与两端色都取 `Env`——GPU 分支读的是同一个 `Env`，两条链不许各挑一次。
                        self.soft.set_sky_tint(if env.directional {
                            Some((env.zenith, env.horizon))
                        } else {
                            None
                        });
                    } else {
                        // 天光关：背景是一块暗灰纯色，环境光退回单标量（不带方向色）。
                        self.soft.begin_frame(self.bg);
                        self.soft.set_sky_tint(None);
                    }
                    // ── 选中描边的**覆盖掩码**：场景之前先把选中物体单画一遍（哨兵色平涂），
                    //    抄出「哪些像素是它、各自有多近」，随后清掉这遍的深度，让场景重画这些像素。
                    //
                    //    为什么必须在场景之前：掩码要在物体**自己的**像素上取值，而场景 pass 会把
                    //    这些像素刷成正常着色，事后再画就分不清「这块是谁的」了。
                    //    为什么画完就清深度：那一遍写的深度不能留，否则场景里的同一个物体会因
                    //    反 Z 等值被拒（`z <= depth`），画面上出现一圈没着色的洞。
                    //    为什么不是外扩壳：零厚度面片沿法线外扩只是「同一块面片抬高」，翻绕序后
                    //    背对相机 ⇒ 一个像素都画不出（平面就是这样丢掉选中状态的）。
                    self.outline = None;
                    if let Some(hand) = plan.handles {
                        if !hand.outlines().is_empty() {
                            let prev = self.soft.cull();
                            self.soft.set_cull(Cull::None);
                            for o in hand.outlines() {
                                self.soft.draw_mesh_unlit(
                                    &o.mesh.view(),
                                    &Mat4::IDENTITY,
                                    &vp,
                                    MASK_COLOR,
                                );
                            }
                            self.soft.set_cull(prev);
                            // 立刻抄走掩码与深度：后面场景 pass 会覆盖这几千个像素。
                            let (rw, rh) = (plan.render.0 as usize, plan.render.1 as usize);
                            self.outline = Coverage::from_pixels(
                                self.soft.target().pixels(),
                                self.soft.target().depth(),
                                rw,
                                rh,
                                MASK_COLOR,
                            )
                            .map(|coverage| OutlineJob {
                                coverage,
                                width_px: hand.outline_width_px(),
                                // 多件同时选中时取第一件的颜色：一份画面只有一条描边口径
                                // （`Handler::outline_width_px` 是同一个理由）。
                                color: hand.outlines()[0].base,
                            });
                            self.soft.clear_depth();
                        }
                    }
                    for it in plan.items {
                        match self.mode {
                            Mode::Wire => self.soft.draw_mesh_wire(
                                &it.mesh,
                                &it.model,
                                &vp,
                                &wire_vp,
                                it.base,
                            ),
                            Mode::Tex => match it.texture {
                                Some(tex) => self.soft.draw_mesh_unlit_textured(
                                    &it.mesh,
                                    &it.model,
                                    &vp,
                                    it.tint,
                                    tex,
                                ),
                                None => {
                                    self.soft.draw_mesh_unlit(&it.mesh, &it.model, &vp, it.base)
                                }
                            },
                            // 材质必须走 `draw_mesh_surface`：`Item::surface` 是调用方声明的金属度 / 粗糙度，
                            // 用 `draw_mesh_lit`（= `SurfaceParams::default()`，完全粗糙的电介质）等于把这一项丢掉——
                            // 十二种质感会一起变成同一颗白塑料球，而这台渲染器的全部意义就是区分它们。
                            // 有基色贴图时走 `draw_mesh_surface_textured`：逐顶点光照 × 逐像素贴图反照率。
                            Mode::Lit => match it.texture {
                                Some(tex) => self.soft.draw_mesh_surface_textured(
                                    &it.mesh,
                                    &it.model,
                                    &vp,
                                    sun,
                                    it.tint,
                                    it.surface,
                                    tex,
                                ),
                                None => self.soft.draw_mesh_surface(
                                    &it.mesh,
                                    &it.model,
                                    &vp,
                                    sun,
                                    it.base,
                                    it.surface,
                                ),
                            },
                        }
                    }
                }
                // ── 3D 把手层：不吃光照（Blender 的把手是纯色标注），压在场景之后 ────────
                // `handles_on_top = true` 时先清深度再画（Blender 观感：被物体挡住照样显示）；
                // `false` 时不清深度、照常参与深度测试（被模型挡住就看不见）。
                Layer::Handles => {
                    if plan.has_handles() {
                        // ① 选中描边：**屏幕空间**合成，不再画外扩壳。
                        //    掩码在场景之前已经取好（`self.outline`），这里只做两件事：
                        //    「沿掩码边界往外长 `width_px` 像素」「被前面挡住的格子放弃」。
                        //    深度此刻还是场景的深度，所以遮挡判断成立；之后再清深度画把手。
                        //    为什么不用外扩壳：零厚度面片（`plane`）沿法线外扩只是把面片抬高，
                        //    翻绕序后正好背对相机，一个像素都画不出来——平面就是这样丢掉选中状态的。
                        if let Some(job) = self.outline.take() {
                            let ring = {
                                let scene_depth = self.soft.target().depth();
                                job.coverage.ring(job.width_px, scene_depth)
                            };
                            paint_ring(
                                self.soft.target_mut().pixels_mut(),
                                &ring,
                                job.color,
                            );
                        }
                        // ② 线段与三角形照旧：`handles_on_top = true` 时先清深度再画
                        //    （Blender 观感：被物体挡住照样显示）；`false` 时参与深度测试。
                        if plan.handles_on_top {
                            self.soft.clear_depth();
                        }
                        let hand = plan
                            .handles
                            .map(|h| h.bake(plan.cam, plan.render.1 as f32))
                            .unwrap_or_default();
                        for o in &hand {
                            self.soft
                                .draw_mesh_unlit(&o.mesh.view(), &Mat4::IDENTITY, &vp, o.base);
                        }
                    }
                }
                // UI 覆盖层不是管线的一层：宿主在拿到这张图之后自己贴。
                // 真走到这里说明 `PIPELINE` 被改了——那是把覆盖层拉进管线，直接炸出来。
                Layer::Ui => unreachable!(
                    "UI 覆盖层不参与渲染管线（`viewport/layer.rs`）：它由宿主在出图之后贴"
                ),
            }
        }
    }

    /// **本渲染器的面板数据**：模式、执行链、说明。**不画一个像素**。
    ///
    /// 案例把这两段并进自己那扇面板即可；以后换 ArkUI，这一条照样能用。
    pub fn sections(&self) -> Vec<Section> {
        let modes: Vec<Choice> = Mode::ALL
            .iter()
            .map(|m| Choice::new(m.label(), m.label(), *m == self.mode))
            .collect();
        let kinds: Vec<Choice> = Kind::usable_all()
            .into_iter()
            .map(|k| Choice::new(k.label(), k.label(), k == self.kind))
            .collect();
        let mut out = vec![Section::new("内置视口")
            .row(Row::Choices {
                key: K_MODE.to_owned(),
                items: modes,
                cols: 3,
            })
            .row(Row::Choices {
                key: K_KIND.to_owned(),
                items: kinds,
                cols: 3,
            })
            .row(Row::Note("三条模式都不算阴影；背景与环境光是视口级的。".to_owned()))];
        if self.kind != Kind::Cpu {
            out.push(Section::new("").row(Row::Note(self.gpu.label())));
        }
        out
    }

    /// 把面板动作落地：只认 `vp.mode` / `vp.kind` 两组单选（`index` 直接下标 `ALL`）。
    ///
    /// 切后端走 `set_kind`（它负责释放上一档的 GPU 链路），案例不碰这一层。
    pub fn apply(&mut self, acts: &[Action]) {
        for act in acts {
            let Action::Pick { key, index } = act else {
                continue;
            };
            match key.as_str() {
                K_MODE => {
                    if let Some(mode) = Mode::ALL.get(*index) {
                        self.mode = *mode;
                    }
                }
                K_KIND => {
                    // 下标按**面板那份列表**取（`usable_all()`），不是按全表 `ALL`：
                    // 列表筛过两档，还按全表取就会「点 CPU 选中 Vulkan」。
                    if let Some(kind) = Kind::usable_all().get(*index) {
                        self.set_kind(*kind);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 开箱观感：暗灰底、环境光在半亮以下、天光关。
    ///
    /// 背景是 0x26/0x29/0x2C 这类「几乎同值」的中性暗灰——不是逐通道相等，
    /// 而是三通道差不超过 8 个色阶：再差一点就从「视口底色」变成「带偏色的背景」。
    #[test]
    fn default_look_is_dark_gray_and_unlit_by_skylight() {
        let c = BG_VIEWPORT;
        let (hi, lo) = (
            c.r.max(c.g).max(c.b),
            c.r.min(c.g).min(c.b),
        );
        assert!(hi - lo <= 8, "默认背景必须是中性灰，不许带天空偏色: {c:?}");
        assert!(c.r > 0 && c.r < 0x50, "暗灰不该是纯黑或中灰: {c:?}");
        // `black_box` 只为一件事：让这条断言在运行期求值。直接写 `assert!(AMBIENT_FLAT > …)`
        // 是编译期恒真式（clippy `assertions_on_constants`），既拦不住任何人，又白占一行告警。
        let amb = std::hint::black_box(AMBIENT_FLAT);
        assert!(amb > 0.0 && amb <= 0.5, "环境光要在半亮以下: {amb}");

        // 开箱：CPU 链 + 光照模式 + 天光关（`skylight` 由案例传进 `Plan`，默认 false）。
        let v = BuiltinViewport::new(Kind::Cpu, (16, 16));
        assert_eq!(v.kind(), Kind::Cpu);
        assert_eq!(v.mode(), Mode::Lit);
        assert_eq!(v.bg(), BG_VIEWPORT, "开箱背景必须就是本渲染器的默认底色");
    }

    #[test]
    fn mode_cycle_goes_through_all_three_and_back() {
        let mut v = BuiltinViewport::new(Kind::Cpu, (16, 16));
        assert_eq!(v.mode(), Mode::Lit);
        assert_eq!(v.cycle_mode(), Mode::Tex);
        assert_eq!(v.cycle_mode(), Mode::Wire);
        assert_eq!(v.cycle_mode(), Mode::Lit);
    }

    #[test]
    fn switching_to_cpu_releases_the_gpu_chain() {
        let mut v = BuiltinViewport::new(Kind::Vulkan, (16, 16));
        v.set_kind(Kind::Cpu);
        assert_eq!(v.kind(), Kind::Cpu);
        assert!(!v.gpu_painted(), "切回 CPU 后不该还报 GPU 出图");
    }

    #[test]
    fn resize_rebuilds_the_soft_target() {
        let mut v = BuiltinViewport::new(Kind::Cpu, (32, 16));
        v.resize((64, 32));
        assert_eq!((v.target().width(), v.target().height()), (64, 32));
    }

    /// 规范 §29.3 / §19 的 `lamp_table_is_whole_and_caps_are_loud`：
    /// 主光 = **强度最大那盏，相等取先出现**；超上限的盏数必须**报出来**（不静默少灯）。
    #[test]
    fn lamp_table_is_whole_and_caps_are_loud() {
        use geom23_core::math::Vec3;
        use geom23_render::light::{Distant, Dome};

        let cam = Camera::from_eye_target(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y, 1.0);
        let sky = SkyGradient {
            zenith: [0.2, 0.3, 0.5],
            horizon: [0.6, 0.6, 0.6],
            tint: 0.0,
        };
        let plan_with = |lights: &'static [Light]| Plan {
            cam: &cam,
            render: (16, 16),
            viewport: (16, 16),
            view: None,
            items: &[],
            sky,
            sky_tint: None,
            skylight: false,
            lights,
            cull: None,
            handles: None,
            handles_on_top: false,
        };

        // 三条灯：弱的太阳在前、强的太阳在后、一盏 Dome。三条都装得下（上限 8）——
        // 灯表整表进 GPU 之后，「少灯」不再是常态，只有真超 8 才报。
        static LAMPS: [Light; 3] = [
            Light::Distant(Distant::new(Vec3::Y, Color::rgb(255, 0, 0), 0.2)),
            Light::Distant(Distant::new(Vec3::X, Color::rgb(0, 0, 255), 1.0)),
            Light::Dome(Dome::new(Color::WHITE, 0.3)),
        ];
        let env = plan_with(&LAMPS).env();
        let sun = env.sun.expect("灯表里有太阳，env 必须给出一盏");
        assert!(
            (sun.intensity() - 1.0).abs() < 1e-6,
            "主光必须是强度最大的那盏（1.0），不是先出现的那盏（0.2）：{}",
            sun.intensity()
        );
        assert_eq!(sun.color(), Color::rgb(0, 0, 255), "挑的是第二盏（蓝）");
        assert!(env.dome.is_some(), "Dome 同样要挑出来（环境照明唯一来源）");
        assert_eq!(
            env.lights_dropped, 0,
            "3 盏灯在 8 槽上限内：一盏都不许少，也不许假报少灯"
        );

        // 相等取先出现：两盏同强度的太阳，先出现的那盏（红）赢——不依赖迭代序的稳定性。
        static TIE: [Light; 2] = [
            Light::Distant(Distant::new(Vec3::Y, Color::rgb(255, 0, 0), 0.5)),
            Light::Distant(Distant::new(
                Vec3::new(0.0, -1.0, 0.0),
                Color::rgb(0, 0, 255),
                0.5,
            )),
        ];
        let tie = plan_with(&TIE).env();
        assert_eq!(
            tie.sun.map(|l| l.color()),
            Some(Color::rgb(255, 0, 0)),
            "强度相等必须取先出现的那盏"
        );
        // 两盏太阳都在 8 槽里：**两盏都真正进 GPU**（§29.3 的落点），不是只交主光。
        assert_eq!(tie.lights_dropped, 0, "两盏太阳都装得下");
        assert!(tie.dome.is_none(), "没有 Dome 就不许凭空造一盏");

        // 超上限才报数：9 盏平行光 → 一槽装不下，报 1（且报的是 `dropped`，不是「总数减主光」）。
        static NINE: [Light; 9] = [
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 1.0)),
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 0.9)),
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 0.8)),
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 0.7)),
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 0.6)),
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 0.5)),
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 0.4)),
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 0.3)),
            Light::Distant(Distant::new(Vec3::Y, Color::WHITE, 0.2)),
        ];
        let nine = plan_with(&NINE).env();
        assert_eq!(
            nine.lights_dropped, 1,
            "9 盏 / 上限 {}：多的这一盏必须报出来",
            GPU_LIGHT_CAP
        );
    }
}
