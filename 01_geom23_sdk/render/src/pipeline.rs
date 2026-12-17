// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染器插件契约：登记、模式表与扩展点名。
//! 参数和返回：渲染器描述与注册入口，供插件体系挂接。
//! 一般用法：新增渲染后端时实现这个契约即可被选中。
//! 用在案例：3D 案例 的渲染器切换

use geom23_core::math::Viewport;
use geom23_core::math::color::Color;
use geom23_core::math::mat::Mat4;
use geom23_core::view::{Driver, Fallback, Path};

use crate::camera::Camera;
use crate::light::Light;
use crate::soft::{MeshView, SoftRenderer, SoftTarget};

/// 渲染器稳定短名（进配置、日志、测试断言都用它）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RendererId(&'static str);

impl RendererId {
    pub const fn from_static(name: &'static str) -> Self {
        Self(name)
    }

    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

impl core::fmt::Display for RendererId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.0)
    }
}

// 显示模式（线框 / 纹理 / 光照）**不在 SDK**：它是渲染器自己的语义，由具体实现（案例里的
// 内置视口渲染器 / 各后端）自己声明、自己轮转、自己分派。见 `00_doc/00_必读/03_geom23 USD 规范.md` §二 条 4。

/// 渲染目标引用。
///
/// 用 `enum` 不用 `dyn`：目标类型是封闭集合（今天只有软光栅，将来加 `Gpu(..)`），
/// 枚举能让 `match` 编译期穷尽，也让「这帧到底画在哪儿」在类型里可见。
///
/// **实现方可以忽略它**：今天只有 `Soft` 一个变体，而两个 SDK 视口都不读它——
/// `SoftViewport` 画在自己持有的目标上（`surface()` 才是像素的唯一出处），
/// `GpuViewport` 画在交换链上。保留它的唯一理由是把「目标」这个位置留给未来的
/// `Gpu(..)`（离屏 / 多目标），所以调用方随便递一块 1×1 的声明即可，
/// **不要**以为递进去的那块会被写入。
pub enum TargetRef<'a> {
    Soft(&'a mut SoftTarget),
}

/// 表面参数：`UsdPreviewSurface` 的渲染器可见子集——`metallic`（`inputs:metallic`，0 = 电介质、1 = 纯金属）
/// 与 `roughness`（`inputs:roughness`，0 = 镜面、1 = 全漫反射）。
///
/// USD规范要求：材质真值是 `UsdPreviewSurface`（规范 §8）；`diffuseColor` 由 [`SceneItem::base`] /
/// `texture` 给出，本结构只承载这两个标量输入，不再自造一套表面语义。
/// 这两个值**必须真的参与着色**（三档同一公式，见 [`crate::soft::SoftRenderer::draw_mesh_surface`]）：
/// 阴影贴图档曾经把材质丢掉，只按 `base × (环境项 + 漫反射)` 画，金属球看起来跟塑料球一样。
/// `roughness = 1` 时高光项恒为 0，因此「没材质的旧调用点」仍与旧的漫反射公式逐位一致。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceParams {
    /// 金属度（0–1）。
    pub metallic: f32,
    /// 粗糙度（0–1）。
    pub roughness: f32,
    /// 双面：USD `doubleSided`（规范 §8 材质 / §27.3 面朝向）。
    ///
    /// `true` = 不剔背面，并在着色里按 `n·(eye − p) < 0` 翻法线；`false` = 剔背面（缺省）。
    /// 为什么它是**材质字段**而不是「整帧一个剔除档」：§27.3 把剔除定义在材质上（`doubleSided`
    /// 默认 false ⇒ `Cull::Back`），整帧一个档会把「这件双面、那件单面」压成同一种；§29.2 明令
    /// 整帧档只准当排障覆盖。
    pub double_sided: bool,
    /// USD `inputs:ior`（金属工作流 F0 = ((n−1)/(n+1))² 的来源；默认 1.5）。
    pub ior: f32,
    /// USD `inputs:specularColor`（线性；镜面工作流 F0 = 0.08·specularColor，默认 0.5 灰）。
    pub specular_color: [f32; 3],
    /// USD `inputs:useSpecularWorkflow`（false = 金属工作流）。
    pub use_specular_workflow: bool,
}

impl SurfaceParams {
    /// 双面的缺省值（§8：`doubleSided` 缺省 false ⇒ 剔背面）。
    pub const DEFAULT_DOUBLE_SIDED: bool = false;
    /// USD `inputs:ior` 缺省 1.5（对应 F0 = 0.04）。
    pub const DEFAULT_IOR: f32 = 1.5;
    /// USD `inputs:specularColor` 缺省 0.5 灰。
    pub const DEFAULT_SPECULAR_COLOR: [f32; 3] = [0.5, 0.5, 0.5];
}

impl Default for SurfaceParams {
    /// 缺省 = 完全粗糙的电介质、单面：与「只算漫反射」的老画面完全等价。
    fn default() -> Self {
        Self {
            metallic: 0.0,
            roughness: 1.0,
            double_sided: Self::DEFAULT_DOUBLE_SIDED,
            ior: Self::DEFAULT_IOR,
            specular_color: Self::DEFAULT_SPECULAR_COLOR,
            use_specular_workflow: false,
        }
    }
}

impl SurfaceParams {
    /// 显式给一组材质（双面取缺省）。
    pub const fn new(metallic: f32, roughness: f32) -> Self {
        Self {
            metallic,
            roughness,
            double_sided: Self::DEFAULT_DOUBLE_SIDED,
            ior: Self::DEFAULT_IOR,
            specular_color: Self::DEFAULT_SPECULAR_COLOR,
            use_specular_workflow: false,
        }
    }

    /// 链式带上镜面工作流两项（`brdf::f0_of` 的全部输入）。
    pub const fn with_specular(mut self, ior: f32, specular_color: [f32; 3], use_specular_workflow: bool) -> Self {
        self.ior = ior;
        self.specular_color = specular_color;
        self.use_specular_workflow = use_specular_workflow;
        self
    }

    /// 带上双面开关（链式写法，`new(..).with_double_sided(true)`）。
    pub const fn with_double_sided(mut self, on: bool) -> Self {
        self.double_sided = on;
        self
    }

    /// 双面开关（USD `doubleSided`）。
    pub const fn double_sided(&self) -> bool {
        self.double_sided
    }

    /// 只改这一项（setter 三条：守量程、忽略非法值、不动别的字段——布尔无前两条）。
    pub fn set_double_sided(&mut self, on: bool) {
        self.double_sided = on;
    }

    /// 夹到 0–1（外部数据可能有 NaN / 越界）。布尔不带量程，原样保留。
    pub fn clamped(self) -> Self {
        let fix = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        Self {
            metallic: fix(self.metallic),
            roughness: fix(self.roughness),
            double_sided: self.double_sided,
            ior: if self.ior.is_finite() { self.ior.max(1.0) } else { Self::DEFAULT_IOR },
            specular_color: [
                fix(self.specular_color[0]),
                fix(self.specular_color[1]),
                fix(self.specular_color[2]),
            ],
            use_specular_workflow: self.use_specular_workflow,
        }
    }

    /// 镜面增益 `(1 − roughness)²`：0 = 无高光，1 = 全镜面。三档共用这一条。
    pub fn spec_gain(&self) -> f32 {
        let k = 1.0 - self.clamped().roughness;
        k * k
    }
}

/// 一条待画实例：网格视图 + 模型矩阵 + 材质 + 是否选中。
///
/// **中立结构**：只认 [`MeshView`] 与 `Mat4`，不认任何业务层的 `Mesh` / `Scene` / `Instance`
/// 类型——`render` 不依赖 `3d`（依赖方向 `3d → render`）。业务层自己把「网格 + 变换」
/// 摊成这个切片传进来，SDK 不替它做场景管理。
///
/// 为什么场景必须进 `RenderFrame` 而不是让渲染器自己存：用户已裁定「**场景归业务层、
/// 渲染器不持场景**」——渲染器只持绘制资源（目标、缓冲、管线）。让实现方自己存一份场景，
/// 等于每个渲染器都复制一遍业务层的场景图，换渲染器就要重灌一次数据。
#[derive(Clone, Copy, Debug)]
pub struct SceneItem<'a> {
    /// 网格视图（顶点/法线/下标，`soft::MeshView`）。
    pub mesh: MeshView<'a>,
    /// 对象到世界。
    pub model: Mat4,
    /// 本帧是否高亮（选中态由业务层算，渲染器只决定怎么表现）。
    pub selected: bool,
    /// 表面反射参数（金属度/粗糙度）。三档都必须用它，不许丢。
    pub surface: SurfaceParams,
}

/// 一帧的渲染输入。字段都是**只读**或独占借用，渲染器不许把它存起来。
pub struct RenderFrame<'a> {
    pub target: TargetRef<'a>,
    pub camera: &'a Camera,
    pub viewport: Viewport,
    pub scale: f32,
    /// 本帧要画的实例。**空切片 = 本帧无内容，不是错误**（换场景/首帧都会走到）。
    pub scene: &'a [SceneItem<'a>],
    /// 间接绘制批次（[`crate::indirect::Batch`]）：`Some` 时 **CPU 光栅按命令流执行**，
    /// 逐条读 `commands` 的索引范围与 `first_instance`；`None` 时按 `scene` 顺序逐条提交。
    ///
    /// 为什么做成可选而不是替换 `scene`：`scene` 仍是「本帧有哪些实例」的真相（剔除统计、
    /// 选中高亮、GPU 档都要它），批次只是**提交方式**。GPU 档当前忽略此字段（它走
    /// `set_bases` + 逐实例 `push_constants`），等索引合并进单缓冲后再改。
    pub batch: Option<&'a crate::indirect::Batch<'a>>,
}

impl RenderFrame<'_> {
    /// 视口宽高比（`width / height`，高度为 0 时给 1.0）。
    ///
    /// 为什么给这个方法：相机投影要长宽比，而 `viewport` 的两个尺寸是公开字段，
    /// 调用方只能自己现除——每个渲染器各除一次，除零兜底也各写一次。收在这里一次算完。
    pub fn aspect(&self) -> f32 {
        if self.viewport.height == 0 {
            1.0
        } else {
            self.viewport.width as f32 / self.viewport.height as f32
        }
    }
}

/// 一帧的渲染结果。
///
/// 失败不返回 `Result`：`fallback` 有值就表示「这帧换了条通路」，是本帧的**原始量**
/// （[`Fallback`] 只给类别，文案归展示层）。`driver` 一律是**实际执行者**，
/// 不许写「本该由谁执行」——那会让面板说谎。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderOutcome {
    pub driver: Driver,
    /// **本帧实际提交的三角形数**（顶点数 `/ 3` 的绘制实参之和），不是场景三角数。
    ///
    /// 两个口径必须分清：CPU 软光栅真的逐个三角形光栅化，所以它等于场景被画了几万个面；
    /// GPU 档同理——`index_count / 3` 的实参之和，场景有几面就提交几面（旧版写死 `1` 已废）。
    /// 想报场景三角数请读场景自己的统计（`3d::stats::SceneStats`）；两个数在**有线框/剔除**
    /// 的档位会不同。面板上 GPU 档应显示「提交 N」而不是「N 面」，否则跨档对读会被误读。
    pub triangles: usize,
    pub pixels: usize,
    pub culled: usize,
    /// 降级类别；正常一帧为 `None`。
    // SDK已补: fallback 收成 Option<Fallback>（ToGles / ToCpu 两类），文案归 common —— 以后新增降级类别只加变体
    pub fallback: Option<Fallback>,
}

impl RenderOutcome {
    /// 正常画完：由 `driver` 执行、没有降级。
    pub const fn ok(driver: Driver) -> Self {
        Self {
            driver,
            triangles: 0,
            pixels: 0,
            culled: 0,
            fallback: None,
        }
    }

    /// 降级画完：整条落回 CPU 软光栅，`driver` 因此是 [`Driver::Cpu`]。
    ///
    /// 只是「GPU 内部改走 GLES」不是这条：那条仍由 [`Driver::Gpu`] 执行，
    /// 用 [`Self::ok`] 再把 `fallback` 字段填成 `Some(Fallback::ToGles)`。
    pub const fn degraded() -> Self {
        Self {
            driver: Driver::Cpu,
            triangles: 0,
            pixels: 0,
            culled: 0,
            fallback: Some(Fallback::ToCpu),
        }
    }

    // SDK已补: fallback 改 Fallback::{ToGles,ToCpu}，判据只认 Gpu + ToCpu —— 以后 Gpu + ToGles 是合法降级，勿再判成矛盾
    /// 自洽检查：声明「由 GPU 执行」却又声明「落回了 CPU」才是自相矛盾。
    ///
    /// `Gpu + ToGles` **合法**（v3：同层内切 GLES，只要求给用户一句提示），
    /// `Cpu + ToCpu` 也合法（落回软光栅）；只有 `Gpu + ToCpu` 两半打架——降 CPU 后
    /// `driver` 必须跟着写成 `Cpu`。
    pub fn contradicts_itself(&self) -> bool {
        self.driver == Driver::Gpu && self.fallback == Some(Fallback::ToCpu)
    }
}

/// 视口渲染器插件契约（CPU 可实现子集）。
pub trait ViewportRenderer {
    /// 稳定短名。
    fn id(&self) -> RendererId;
    /// 面板上的字。
    fn display_name(&self) -> &'static str;
    /// 本实现**实际**由谁执行绘制。
    fn driver(&self) -> Driver;
    /// 支持哪种渲染路径。今天只认 3D 视口。
    fn supports(&self, path: Path) -> bool {
        path == Path::Viewport3d
    }
    /// 目标尺寸变了。用二元组而不是 `Extent2D`：后者在 `platform` 层，`render` 不跨层引
    /// （口径与 `engine::Frame::size_px()` 一致）。
    fn on_resize(&mut self, width: u32, height: u32);
    /// 画一帧。失败填 `fallback`，不返回 `Result`。
    fn render(&mut self, frame: RenderFrame<'_>) -> RenderOutcome;

    /// 是什么：本帧的像素是否**已经落在 CPU 侧的软目标里**（即上屏必须由调用方贴后缓冲）。
    /// 参数：无。
    /// 返回：`true` = `surface()` / `soft_mut()` 那块目标里是本帧新像素。
    ///
    /// 与 [`Self::driver`] / [`Self::surface`] 的分工：
    /// - `driver` 答「谁算的」——GLES 档读回时仍是 `Gpu`（真的是 GPU 算的）；
    /// - `surface` 答「像素在哪」——GLES 档读回后**有**像素可交（不再恒 `None`）；
    /// - 本方法答「这帧要不要 CPU 贴一次」——GPU 直上交换链是 `false`，
    ///   GPU 画完读回到离屏、再把像素搬进软目标的那条路是 `true`。
    ///
    /// **为什么必须有它**：案例原先靠 `outcome.driver == Cpu` 决定贴不贴，
    /// 于是 GLES 档（`Gpu` 驱动、像素却在 CPU 手里）既没上交换链、也没人贴后缓冲，
    /// 窗口就停在切换前那一帧——用户看到的「切渲染器卡死」。判据要问「像素在哪」，不是「谁算的」。
    ///
    /// 默认 `false`：只有真把像素写进软目标的实现方（`SoftViewport` / 内置视口读回）覆写。
    fn wrote_soft(&self) -> bool {
        false
    }

    /// 把本帧像素交出来：`(宽, 高, 像素)`，像素是 `0xAARRGGBB`（与 `platform::Canvas::present_bgra`
    /// 同序）。
    ///
    /// **CPU 软光栅**：返回实现方自持的那块目标（`render()` 之后读到的就是刚画完的同一块）；
    /// **GPU**：返回 `None`——像素在 swapchain 上，由交换链自己上屏，别拷回来。
    ///
    /// 默认实现返回 `None`：这样 GPU 实现方不必写空方法，而 CPU 实现方要显式承认
    /// 「我的像素在这儿」，避免调用方只能靠类型猜。
    ///
    /// 为什么是 `&self` 而不是 `&mut self`：取像素是只读动作，出图之后立刻可读；
    /// 也不许返回 `&mut Frame`——`engine` 在 `render` 上游，渲染器回头拿 `Frame` 等于反向依赖。
    fn surface(&self) -> Option<(u32, u32, &[u32])> {
        None
    }

    /// 交出底层软光栅器，供上层在**同一块目标**上继续画（地面网格、描边壳、包围盒、gizmo）。
    ///
    /// **默认 `None`**：GPU 实现方的像素在交换链上，没有可交出的 CPU 光栅；只有
    /// [`crate::soft::SoftViewport`] 这类 CPU 实现才覆写成 `Some`。
    ///
    /// 为什么不让渲染器自己画网格/描边：这些绘件在 `3D`（`02`），而本层只依赖 `core`/`gpu`，
    /// 反向 `use 3d` 会破依赖方向；把绘制抄一份进 SDK 就是第二套实现。所以这里只交句柄。
    // SDK已补: 交出 &mut SoftRenderer，案例可在同一目标上继续画取景 —— 以后案例按「begin → grid → render → outline/bounds/gizmo → surface()」顺序画
    fn soft_mut(&mut self) -> Option<&mut SoftRenderer> {
        None
    }

    /// 交出 GPU 视口本体（`&mut GpuViewport`）：上层要在**这一档上**跑图像内核（光追档算一张图）、
    /// 读执行者名字（`compute_tier`）时用它。
    ///
    /// **默认 `None`**：CPU 实现没有 GPU 后端可交。与 [`Self::soft_mut`] 同一条契约：
    /// 只交本实现的句柄，不许案例自己再持一份 `GpuViewport`——两份句柄就是两份交换链。
    fn gpu_mut(&mut self) -> Option<&mut crate::gpu::GpuViewport> {
        None
    }

    /// 交出**叠加层**：一块与出图区域同尺寸、初始透明的软光栅，供上层画网格 / 描边 / gizmo，
    /// 由本实现负责在 present 之前把它混到最终画面上。
    ///
    /// 与 [`Self::soft_mut`] 的区别是**谁负责合成**：
    /// - `soft_mut` 返回的就是主目标本身，画上去即最终像素（CPU 档走这条）；
    /// - `overlay_mut` 返回的是一块**独立的层**：主画面（GPU 画的三维）已经在交换链上，
    ///   实现方还要在 present 前把它混上去。
    ///
    /// **默认 `None`**：没有合成管线的实现先如实回报「这档没有叠加层」，
    /// **不要**返回一块画了却没人合成的层——那会让案例以为标记已经画上了。
    // SDK已补: 加 trait 默认 overlay_mut()；CPU 档直接给主目标（同 soft_mut），GPU 档等采样纹理 + 混合管线就绪再给
    fn overlay_mut(&mut self) -> Option<&mut SoftRenderer> {
        None
    }

    /// 交付原生窗口句柄 `(hwnd, 宽, 高)`：GPU 视口用它建交换链，CPU 视口忽略。
    ///
    /// 默认空实现：`SoftViewport` 的像素在自己的目标上，不碰窗口；GPU 实现覆写它。
    fn set_native(&mut self, _hwnd: isize, _w_px: u32, _h_px: u32) {}

    /// 交还本实现占用的上屏链路（交换链 / EGL surface），窗口交回平台层。
    ///
    /// 为什么案例需要这一句：切走 GPU 档之后，交换链本身仍在窗口上被 DWM 合成，
    /// 平台层随后的 GDI `BitBlt` 会**整块不可见**（画面停在 GPU 最后一帧），
    /// 表现为「切回 CPU 像卡住」。所以离开 GPU 档时必须显式收掉链路，下一帧 GDI 才能重新上屏。
    ///
    /// **默认空实现**：CPU 实现没有链路可交还；GPU 视口覆写成 `release`。
    // SDK已补: pipeline.rs 加 trait 默认 release_target() —— 案例切离 GPU 档后调 renderers.all_mut() 里的 GPU 项，勿绕过契约拿具体类型
    fn release_target(&mut self) {}

    /// 是哪一档 GPU 后端真正出的图：`Some("vulkan")` / `Some("gles")`；CPU 档或本帧没出图给 `None`。
    ///
    /// 默认 `None`：只有 GPU 视口知道自己的链路建在哪一档上，案例不要自己猜。
    fn backend_name(&self) -> Option<&'static str> {
        None
    }

    /// 选择优先后端（`vulkan` / `gles`）。
    ///
    /// 默认空实现：CPU 视口没有可选的 GPU 档；GPU 视口覆写它，换档时收掉旧链路、下一帧按新档重建。
    fn set_backend(&mut self, _api: crate::gpu::GpuApi) {}

    /// GPU 档建链失败的原因（原始错误文本）；CPU 档或已建起来给 `None`。
    ///
    /// 默认 `None`：只有 GPU 视口有链路可建，案例只在诊断时打印它，不拿它拼面板文案。
    fn gpu_error(&self) -> Option<&str> {
        None
    }

    /// 开一帧：清屏并把本帧统计归零。
    ///
    /// **默认空实现**：GPU 实现方自己走 acquire/clear，不需要这一句；只有 CPU 软光栅实现
    /// （[`crate::soft::SoftViewport`]）覆写成「清屏 + 记 `begun`」。
    ///
    /// 案例的调用形状是经 registry：`renderers.active_mut().map(|r| r.begin())`——
    /// 拿不到具体类型，所以入口必须挂在 trait 上，不能只是固有方法。
    // SDK已补: trait 加 begin 默认空实现，SoftViewport 覆写成清屏 —— 以后案例按 renderers.active_mut().map(|r| r.begin()) 调用，勿直调 render 让它自己清屏
    fn begin(&mut self) {}

    /// 换本帧的灯表（USD 六种灯，`Dome` 就是环境照明，§10.4）。
    ///
    /// **默认空实现**：GPU 实现方自己管光照资源，不认这张表；只有 [`crate::soft::SoftViewport`]
    /// 这类 CPU 实现才覆写。灯不变就别调——每调一次整表替换一次。
    ///
    /// 为什么不要 `Vec` 形参：案例每帧手里只有切片，收 `Vec` 等于逼它每帧再分配一次。
    // SDK已补: pipeline.rs:367 加 trait 默认 set_lights(&[Light]) —— 以后案例经 renderers.active_mut().map(|r| r.set_lights(&lights)) 换灯，别再自持第二份 SoftRenderer
    fn set_lights(&mut self, _lights: &[Light]) {}

    /// 换按实例序号对齐的基色表；短表的下标落回实现方默认基色。
    ///
    /// **默认空实现**，理由同 [`Self::set_lights`]。
    // SDK已补: pipeline.rs:373 加 trait 默认 set_bases(&[Color]) —— 以后案例经 renderers.active_mut().map(|r| r.set_bases(&bases)) 换球色，色不变就别调
    fn set_bases(&mut self, _bases: &[Color]) {}

    /// 换按实例序号对齐的材质表（金属度/粗糙度）；短表的下标落回缺省材质（完全粗糙的电介质）。
    ///
    /// **默认空实现**，理由同 [`Self::set_bases`]。**不许在实现里把材质丢掉后假装算过**：
    /// 阴影贴图档曾经只按基色算漫反射，金属球看起来毫无金属感，就是这个位置少了东西。
    ///
    /// 为什么与基色分两张表：`SceneItem` 是中立结构（`render` 不依赖业务层的材质类型），
    /// 而渲染器产出的批次（地面/阴影层）不带业务材质，两张平行表的默认值天然覆盖它。
    fn set_shadings(&mut self, _shadings: &[SurfaceParams]) {}

    /// 是什么：开一帧并把**天空铺满**（光栅档的「天空 = 背景」）。
    /// 参数：`camera` 本帧相机；`sky` 场景天空（`Scene::sky`，与光追档读同一份）。
    /// 返回：无。
    /// **默认实现 = 只 `begin()`**：没有全屏天空通路的实现方（GPU）不能假装画了渐变。
    /// 案例只经 `renderers.active_mut()` 拿到 `&mut dyn ViewportRenderer`，所以入口必须挂在 trait 上。
    fn begin_sky(&mut self, _camera: &crate::camera::Camera, _sky: crate::scene::Sky) {
        self.begin();
    }

    /// 是什么：设场景天空（只影响环境光方向色，不铺背景）。
    /// 参数：`sky` 天空两色，`None` 退回单标量环境光。
    /// 返回：无。默认空实现——不认天空的实现方老实忽略。
    fn set_sky(&mut self, _sky: Option<crate::scene::Sky>) {}

    /// 是什么：改清屏色（没有清屏概念的后端空实现）。
    /// 参数：`color` 底色。
    /// 返回：无。
    fn set_clear(&mut self, _color: Color) {}
}

/// 扩展点名：注册表挂在 `engine::plugin::Registry` 的这个扩展点上。
///
/// 与注册表校验对齐：同名渲染器不许注册两次、注册后再 `freeze` 不许新增。
pub const POINT_VIEWPORT_RENDERERS: &str = "render.viewport_renderers";

/// 渲染器登记表 + 当前选择。
///
/// 只保管插件与下标，不保管渲染状态本身——状态在实现方手里，这样 UI 线程与渲染线程的
/// 寿命不用绑在一起。
pub struct Renderers {
    items: Vec<Box<dyn ViewportRenderer>>,
    active: usize,
}

impl Default for Renderers {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderers {
    /// 空表。
    ///
    /// 空表是有意的：**默认渲染器由装配点注册**（案例 / `runner`），SDK 不替谁决定用哪个实现。
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            active: 0,
        }
    }

    /// 注册一个渲染器。重名按「配置错误」处理：后注册的直接返回 `false`，原实现保留。
    pub fn register(&mut self, renderer: Box<dyn ViewportRenderer>) -> bool {
        if self.items.iter().any(|r| r.id() == renderer.id()) {
            return false;
        }
        self.items.push(renderer);
        true
    }

    /// 全部已注册项。
    pub fn all(&self) -> &[Box<dyn ViewportRenderer>] {
        &self.items
    }

    /// 全部已注册项，可变——装配阶段给某个视口配后端（例如把 GPU 视口钉在 `gles` 档）用。
    pub fn all_mut<'a>(
        &'a mut self,
    ) -> impl Iterator<Item = &'a mut (dyn ViewportRenderer + 'a)> + 'a {
        self.items
            .iter_mut()
            .map(|item| item.as_mut() as &mut (dyn ViewportRenderer + 'a))
    }

    /// 当前选中项（空表时 `None`）。
    pub fn active(&self) -> Option<&dyn ViewportRenderer> {
        self.items.get(self.active).map(|r| r.as_ref())
    }

    /// 当前选中项的短名（空表时 `None`）。
    pub fn active_id(&self) -> Option<RendererId> {
        self.active().map(|r| r.id())
    }

    /// 当前选中项，**可变**——画一帧要 `&mut`（`render` / `on_resize` 都改实现方状态）。
    ///
    /// 返回 `Option` 而不是直接给 `&mut dyn`：空表是**合法状态**（[`Self::new`] 就是空表，
    /// 装配点还没注册时面板也要画得出来），单测
    /// `empty_registry_reports_no_active_renderer` 钉的就是这条。一个「空表即 panic」的
    /// 接口会和它自相矛盾，调用方也没法先判空再画。要「必须有渲染器」的装配点写
    /// `renderers.active_mut().expect("先 register 再画")` 即可，语义仍然当场可见。
    pub fn active_mut(&mut self) -> Option<&mut (dyn ViewportRenderer + '_)> {
        let index = self.active;
        match self.items.get_mut(index) {
            // `&mut **` 重借用：把 `&mut Box<dyn ..>` 的借用期原样传出去
            // （走 `Box::as_mut` 会让 trait 对象的默认 `'static` 与闭包入参 lifetimes 打架）。
            Some(item) => Some(&mut **item),
            None => None,
        }
    }

    // SDK已补: 新增 active_soft()，交出选中实现的软光栅 —— 以后案例经 Renderers 取同一块目标，不必自己留第二份句柄
    /// 当前选中项的软光栅器（空表或 GPU 实现返 `None`）。
    ///
    /// 转发到 [`ViewportRenderer::soft_mut`]：案例要先画 `3D` 的取景绘件、再让渲染器画实例，
    /// 两次画必须落在同一块目标上；否则案例得自己再持一份 `SoftRenderer`，而两份句柄就是
    /// 两份状态（清屏/深度/统计会各写各的）。
    pub fn active_soft(&mut self) -> Option<&mut SoftRenderer> {
        self.active_mut().and_then(|r| r.soft_mut())
    }

    /// 表里**任意一项**的软光栅（不看选中）——GPU 档算好的整幅图要贴进软目标。
    ///
    /// 与 [`Self::active_soft`] 分开：GPU 档选中的是 GPU 视口（它没有软光栅），
    /// 而呈现那一侧仍需要软目标（UI、取景绘件、贴图都画在它上面）。
    pub fn any_soft(&mut self) -> Option<&mut SoftRenderer> {
        self.items
            .iter_mut()
            .find_map(|item| item.as_mut().soft_mut())
    }

    /// 当前选中项的 GPU 视口（空表或 CPU 实现返 `None`）。
    ///
    /// 转发到 [`ViewportRenderer::gpu_mut`]：光追档要在「正在上屏的那一档」上跑图像内核，
    /// 算出来的图必须与出图用的是同一条链路（同一份 Vulkan 设备 / 同一个 GL 上下文）。
    pub fn active_gpu(&mut self) -> Option<&mut crate::gpu::GpuViewport> {
        self.active_mut().and_then(|r| r.gpu_mut())
    }

    /// 把窗口句柄与客户区尺寸交给表里**每一个**视口。
    ///
    /// 给全部项而不是只给选中项：切换档位时不至于手里是个「还没有窗口」的 GPU 视口。
    pub fn set_native(&mut self, hwnd: isize, w_px: u32, h_px: u32) {
        for item in &mut self.items {
            item.set_native(hwnd, w_px, h_px);
        }
    }

    /// 选中一项。找不到 id 返回 `Err(原因)` 且**不切换**（配置错误必须当场可见）。
    pub fn select(&mut self, id: RendererId) -> Result<(), &'static str> {
        let Some(index) = self.items.iter().position(|r| r.id() == id) else {
            return Err("未注册的渲染器短名（先 register 再 select）");
        };
        self.active = index;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use geom23_core::math::Perspective;
    use geom23_core::math::color::Color;

    use crate::soft::SoftRenderer;

    fn persp() -> Perspective {
        Perspective::new(core::f32::consts::FRAC_PI_3, 2.0, 0.1, 1000.0)
    }

    /// 假渲染器：不碰光栅，只回答契约问题（测选择器用）。
    struct Fake {
        id: RendererId,
        driver: Driver,
    }

    impl ViewportRenderer for Fake {
        fn id(&self) -> RendererId {
            self.id
        }
        fn display_name(&self) -> &'static str {
            "fake"
        }
        fn driver(&self) -> Driver {
            self.driver
        }
        fn on_resize(&mut self, _w: u32, _h: u32) {}
        fn render(&mut self, _frame: RenderFrame<'_>) -> RenderOutcome {
            RenderOutcome::ok(self.driver)
        }
    }

    /// `10_参数读写规范` §五：新参数要有「往返」与「越界」两条测试。
    /// `double_sided` 是布尔，没有量程，所以「越界」这条测的是**别的字段被夹时它不被顺手改掉**。
    #[test]
    fn double_sided_round_trips_and_survives_clamping() {
        // 往返：写进去，读出来是同一个值；`new` 的缺省是 `DEFAULT_DOUBLE_SIDED`（§8 false）。
        assert_eq!(SurfaceParams::DEFAULT_DOUBLE_SIDED, false, "§8：doubleSided 缺省 false");
        assert_eq!(SurfaceParams::new(0.5, 0.5).double_sided(), false);
        let mut s = SurfaceParams::new(0.5, 0.5);
        s.set_double_sided(true);
        assert!(s.double_sided(), "set 之后必须读回 true");
        s.set_double_sided(false);
        assert!(!s.double_sided(), "set 之后必须读回 false");
        // 链式写法与 setter 同一结果。
        assert!(SurfaceParams::default().with_double_sided(true).double_sided());

        // `clamped()` 只夹金属度 / 粗糙度，布尔原样保留（双面不是量，没有量程）。
        let wild = SurfaceParams {
            metallic: f32::NAN,
            roughness: 7.0,
            double_sided: true,
            ..SurfaceParams::default()
        }
        .clamped();
        assert_eq!(wild.metallic, 0.0, "NaN 要夹成 0");
        assert_eq!(wild.roughness, 1.0, "越界要夹到 1");
        assert!(wild.double_sided, "夹量程不许顺手把双面关掉");
    }

    #[test]
    fn select_unknown_id_does_not_switch() {
        let mut r = Renderers::new();
        assert!(r.register(Box::new(Fake {
            id: RendererId::from_static("geom23"),
            driver: Driver::Cpu
        })));
        r.select(RendererId::from_static("geom23")).expect("已注册");
        assert_eq!(r.active_id(), Some(RendererId::from_static("geom23")));

        let err = r
            .select(RendererId::from_static("no-such-renderer"))
            .expect_err("未注册必须报错");
        assert!(err.contains("未注册"));
        // 不切换。
        assert_eq!(r.active_id(), Some(RendererId::from_static("geom23")));
    }

    #[test]
    fn duplicate_registration_is_refused() {
        let mut r = Renderers::new();
        assert!(r.register(Box::new(Fake {
            id: RendererId::from_static("geom23"),
            driver: Driver::Cpu
        })));
        assert!(
            !r.register(Box::new(Fake {
                id: RendererId::from_static("geom23"),
                driver: Driver::Cpu
            })),
            "同名渲染器不许注册两次（61 §20 的注册表校验）"
        );
        assert_eq!(r.all().len(), 1);
    }

    #[test]
    fn empty_registry_reports_no_active_renderer() {
        let r = Renderers::new();
        assert!(r.active().is_none());
        assert!(r.active_id().is_none());
    }

    #[test]
    fn outcome_driver_and_fallback_do_not_contradict() {
        let ok = RenderOutcome::ok(Driver::Cpu);
        assert!(!ok.contradicts_itself());
        assert_eq!(ok.driver, Driver::Cpu);

        let deg = RenderOutcome::degraded();
        assert!(!deg.contradicts_itself(), "降级结果的执行者就该是 CPU");
        assert_eq!(deg.driver, Driver::Cpu);
        assert_eq!(deg.fallback, Some(Fallback::ToCpu));

        // v3：GPU 内部改走 GLES 是合法状态，只要求给用户一句提示——不许判成 bug。
        let gles = RenderOutcome {
            driver: Driver::Gpu,
            fallback: Some(Fallback::ToGles),
            ..ok
        };
        assert!(
            !gles.contradicts_itself(),
            "Gpu + ToGles 是 v3 明确允许的同层内切换（必须有可见提示，但不是矛盾）"
        );

        // 「声称 GPU 执行 + 又落回 CPU」是自相矛盾，护栏要能认出来。
        let bad = RenderOutcome {
            driver: Driver::Gpu,
            fallback: Some(Fallback::ToCpu),
            ..ok
        };
        assert!(bad.contradicts_itself());
    }

    // ---- 缺口 1/2/3/4 的回归测试：场景进框架、像素出得去、长宽比不问调用方 ----

    /// 真软光栅替身：`render()` 画进自己持的目标，`surface()` 交出的就是同一块。
    ///
    /// 这正是「CPU 渲染器的自然形状」——案例之前用 `Rc<RefCell<>>` 留第二份句柄才拿到像素，
    /// 那是接口缺口逼出来的绕道，不是渲染器该有的样子。
    struct SoftFake {
        soft: SoftRenderer,
    }

    impl SoftFake {
        fn new(width: u32, height: u32) -> Self {
            Self {
                soft: SoftRenderer::new(width, height),
            }
        }
    }

    impl ViewportRenderer for SoftFake {
        fn id(&self) -> RendererId {
            RendererId::from_static("soft-fake")
        }
        fn display_name(&self) -> &'static str {
            "soft-fake"
        }
        fn driver(&self) -> Driver {
            Driver::Cpu
        }
        fn on_resize(&mut self, width: u32, height: u32) {
            self.soft.resize(width, height);
        }
        fn render(&mut self, frame: RenderFrame<'_>) -> RenderOutcome {
            // 每帧清成固定色，证明「画完像素就在自己手里」；长宽比只从 `frame` 拿。
            self.soft.begin_frame(Color::rgb(1, 2, 3));
            let aspect = frame.aspect();
            let stats = self.soft.stats();
            RenderOutcome {
                driver: Driver::Cpu,
                triangles: frame.scene.len(),
                pixels: stats.pixels as usize,
                culled: stats.culled as usize,
                fallback: if aspect.is_finite() && aspect > 0.0 {
                    None
                } else {
                    // 测试替身：用 `ToCpu` 表达「这条通路自认没走出去」；原文已在 `Fallback` 收走。
                    Some(Fallback::ToCpu)
                },
            }
        }
        fn surface(&self) -> Option<(u32, u32, &[u32])> {
            let target = self.soft.target();
            Some((target.width(), target.height(), target.pixels()))
        }
    }

    fn test_frame<'a>(
        target: &'a mut SoftTarget,
        camera: &'a Camera,
        scene: &'a [SceneItem<'a>],
    ) -> RenderFrame<'a> {
        RenderFrame {
            target: TargetRef::Soft(target),
            camera,
            viewport: Viewport::new(64, 32),
            scale: 1.0,
            scene,
            batch: None,
        }
    }

    #[test]
    fn frame_scene_empty_is_valid() {
        let mut target = SoftTarget::new(64, 32);
        let camera = Camera::new(&persp(), Mat4::IDENTITY);
        let scene: [SceneItem<'_>; 0] = [];
        let frame = test_frame(&mut target, &camera, &scene);
        // 空场景不是错误：首帧、换场景、只清屏都会走到这条路。
        assert!(frame.scene.is_empty());
        assert_eq!(frame.scene.len(), 0);
    }

    #[test]
    fn frame_aspect_matches_viewport() {
        let mut target = SoftTarget::new(64, 32);
        let camera = Camera::new(&persp(), Mat4::IDENTITY);
        let scene: [SceneItem<'_>; 0] = [];
        let frame = test_frame(&mut target, &camera, &scene);
        assert_eq!(frame.aspect(), 2.0, "64×32 的长宽比就是 2");

        let mut zero = target;
        let frame0 = RenderFrame {
            target: TargetRef::Soft(&mut zero),
            camera: &camera,
            viewport: Viewport::new(64, 0),
            scale: 1.0,
            scene: &scene,
            batch: None,
        };
        assert_eq!(frame0.aspect(), 1.0, "高度为 0 时给 1.0，不许出 NaN/inf");
    }

    #[test]
    fn surface_after_render_returns_pixels() {
        let mut r = SoftFake::new(8, 4);
        let mut target = SoftTarget::new(8, 4);
        let camera = Camera::new(&persp(), Mat4::IDENTITY);
        let scene: [SceneItem<'_>; 0] = [];
        let frame = RenderFrame {
            target: TargetRef::Soft(&mut target),
            camera: &camera,
            viewport: Viewport::new(8, 4),
            scale: 1.0,
            scene: &scene,
            batch: None,
        };
        let outcome = r.render(frame);
        assert!(outcome.fallback.is_none());

        let (w, h, pixels) = r.surface().expect("CPU 渲染器必须交出像素");
        assert_eq!((w, h), (8, 4));
        assert_eq!(pixels.len(), (w * h) as usize, "像素数必须等于宽×高");
        assert_eq!(
            pixels[0], 0xFF01_0203,
            "读到的就是刚画完的那一块（0xAARRGGBB）"
        );
    }

    #[test]
    fn active_mut_can_draw() {
        let mut rs = Renderers::new();
        assert!(rs.active_mut().is_none(), "空表没有可画项，不许 panic");
        assert!(rs.register(Box::new(SoftFake::new(16, 16))));
        rs.select(RendererId::from_static("soft-fake"))
            .expect("已注册");

        let mut target = SoftTarget::new(16, 16);
        let camera = Camera::new(&persp(), Mat4::IDENTITY);
        let scene: [SceneItem<'_>; 0] = [];
        let frame = RenderFrame {
            target: TargetRef::Soft(&mut target),
            camera: &camera,
            viewport: Viewport::new(16, 16),
            scale: 1.0,
            scene: &scene,
            batch: None,
        };
        let active = rs
            .active_mut()
            .expect("注册并 select 之后必须能取到可变引用");
        let outcome = active.render(frame);
        assert_eq!(outcome.driver, Driver::Cpu);
        // 画完立刻能取像素——这条就是「注册表不能只给 &dyn」的证明。
        let (w, h, pixels) = active.surface().expect("CPU 渲染器必须交出像素");
        assert_eq!((w, h), (16, 16));
        assert_eq!(pixels[0], 0xFF01_0203);
    }

    #[test]
    fn render_without_scene_is_not_degraded() {
        let mut r = SoftFake::new(4, 4);
        let mut target = SoftTarget::new(4, 4);
        let camera = Camera::new(&persp(), Mat4::IDENTITY);
        let scene: [SceneItem<'_>; 0] = [];
        let frame = RenderFrame {
            target: TargetRef::Soft(&mut target),
            camera: &camera,
            viewport: Viewport::new(4, 4),
            scale: 1.0,
            scene: &scene,
            batch: None,
        };
        let outcome = r.render(frame);
        // 场景字段已经在框架里：空场景也不是「没场景可画」，正常路径不许再降级。
        assert!(
            outcome.fallback.is_none(),
            "空场景不等于缺场景，不许返回 fallback"
        );
        assert_eq!(outcome.driver, Driver::Cpu);
        assert!(!outcome.contradicts_itself());
    }
}
