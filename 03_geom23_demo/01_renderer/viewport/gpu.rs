// USD 符合性待核：未过契约 §21 三闸
//! 是什么：内置视口渲染器的 **GPU 光栅通道**——把同一份场景交给 `GpuViewport`，由 Vulkan / GLES
//!   后端上交换链出图（与 CPU 软光栅并列的第二、第三台「光栅化」执行者）。
//! 参数和返回：`Gpu::new(api)`；`draw(frame, items, cam, size, view)` 返回「本帧是否真由 GPU 出图」；
//!   `set_api(GpuApi)` 换后端（换后端会拆掉旧交换链，下一帧重建）。`label()` 给读数一行。
//! 一般用法：`if !gpu.draw(...) { 回落 CPU 软光栅 }`。
//! 用在案例：`geom23-demo-min`（数字键 `1/2/3` 与 `GEOM23_MIN_KIND=cpu|vulkan|gles`）。
//! 公式：**本文件不写公式**——着色在 `01_geom23_sdk/render/src/gpu/viewport.rs`（与 CPU 同一份 `pbr`）。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（着色一致；天空与环境见 §10）。
//!
//! ## 为什么 GPU 档不吃抗锯齿
//!
//! GPU 的像素在交换链上（`ViewportRenderer::surface()` 返回 `None`），案例拿不到 CPU 侧的
//! 颜色缓冲，抗锯齿就无从下手。所以 GPU 档：**画面由 GPU 自己呈现**（`set_cpu_present(false)`），
//! HUD 与面板用 `set_present_regions` 由 GDI 补贴。这条与「抗锯齿与设备无关」不冲突——
//! 抗锯齿仍只作用于 CPU 侧那块缓冲，GPU 档的抗锯齿要等交换链侧的 MSAA/FXAA，已入问题清单。
//!
//! ## 为什么这里不认场景类型
//!
//! 本文件收的是 `&[SceneItem]`（SDK 的中立视图：网格 + 模型阵 + 材质）与一组标量，
//! **不认识任何案例的 `Scene`**。渲染器是货架件，不能反过来依赖某个案例的场景结构。

use std::time::Instant;

use geom23_core::math::{Color, Rgba, Viewport};
use geom23_core::view::Driver;
use geom23_engine::app::Frame;
use geom23_engine::renderer::{RenderFrame, SceneItem, TargetRef};
use geom23_platform::window::NativeHandle;
use geom23_render::gpu::{GpuApi, GpuViewport};
use geom23_render::light::Light;
use geom23_render::pipeline::{SurfaceParams, ViewportRenderer};
use super::GPU_LIGHT_CAP;use geom23_render::soft::SoftTarget;
use geom23_render::Camera;

/// 本帧的「天光视图」：天光开就按场景天空 + 太阳画，关就只给暗灰底 + 单标量环境光。
///
/// 字段都由调用方从**同一份**场景 / 参数算好再传：GPU 档不自己读环境变量，
/// 否则 CPU 与 GPU 两条链的默认画面会各有一套来源。
#[derive(Clone, Copy)]
pub struct SkyView {
    /// 天光系统是否开着（只决定清屏色用天空地平色还是暗灰底）。
    pub skylight: bool,
    /// 天光关时的清屏色（暗灰）。
    pub bg: Color,
    /// 天空地平色（线性，`SkyGradient::horizon`）：天光开时当清屏色用。
    pub horizon: [f32; 3],
    /// 天空**天顶**色（线性）：环境项的另一端。
    pub zenith: [f32; 3],
    /// 环境项要不要带方向色（`false` = 只用 `DomeLight` 的均匀辐照度，与 CPU `set_sky_tint(None)` 同一分支）。
    ///
    /// 为什么要显式给一个开关而不是看 `skylight`：天光关 ≠ 不带方向色（
    /// 两件事分开），但两条链必须**按同一个开关**走，否则又是一处「换个后端变个脸」。
    pub directional: bool,
    /// 背景渐变：`(天顶色, 地平色, 暖调权重)`，均未折暖调（着色器自己乘 `warm(tint)`）。
    /// `None` = 不铺渐变，只清一色（天光关时那支，与 CPU 档 `begin_frame(bg)` 同义）。
    pub gradient: Option<([f32; 3], [f32; 3], f32)>,
    /// 本帧要提交给 GPU 的平行光（由调用方按灯表选）；`None` = 本帧不提交灯
    /// （不是「亮度 0 的灯」）。`skylight` 只管天空清屏色，不再决定灯开关。
    pub sun: Option<Light>,
    /// 本帧要提交给 GPU 的 `DomeLight`（USD 环境照明唯一来源，§10.4）。
    pub dome: Option<Light>,
    /// 灯表里 GPU 提交不了的盏数（§29.3 `max_lights`）：大于 0 时读数行必须报出来，
    /// 不许静默少灯。GPU 侧只把它搬进读数，不据此改动画（改的是「报」不是「算」）。
    pub lights_dropped: u32,
}

/// GPU 通道：一台视口 + 一块「目标声明」（GPU 只读它的尺寸口径，不往上画）。
pub struct Gpu {
    vp: GpuViewport,
    api: GpuApi,
    /// 传给 `RenderFrame::target` 的声明块：GPU 档不写它，只用来占位。
    decl: SoftTarget,
    /// 本帧读数。
    pub ms: f32,
    /// 上一次 `render` 是否真的由 GPU 出图。
    pub painted: bool,
    /// 上一次的后端名（`vulkan` / `gles` / `None` = 没建起来）。
    pub backend: Option<&'static str>,
    /// 最近一次失败原因（读数里报，不 print 刷屏）。
    pub error: Option<String>,
    /// 上一帧灯表里 GPU **提交不了**的盏数（§29.3，读数行用；`0` = 整表都进去了）。
    pub lights_dropped: u32,
    /// 顶点着色器的浮动位移 `(t 秒, 每实例 [振幅 米, 相位 弧度, 角速度 rad/s])`：
    /// 每帧原样递给 `GpuViewport`，本层不派生任何参数。
    anim: (f32, Vec<[f32; 3]>),
}

impl Gpu {
    /// 建一台 GPU 视口。
    pub fn new(api: GpuApi) -> Self {
        let mut vp = GpuViewport::new(1, 1);
        // `GpuViewport::new` 的默认优选链是 Vulkan；构造时就要把请求的档下发给它，
        // 否则 `BuiltinViewport::new(Kind::Gles, ..)` 的首帧会先建 Vulkan 链。
        vp.set_preferred(api);
        Self {
            vp,
            api,
            decl: SoftTarget::new(1, 1),
            ms: 0.0,
            painted: false,
            backend: None,
            error: None,
            lights_dropped: 0,
            anim: (0.0, Vec::new()),
        }
    }

    /// 顶点着色器浮动位移：`t` 秒、每实例 `[振幅, 相位, 角速度]`（空表 = 不动）。
    /// 下一帧 `draw` 生效。参数由上游给全，本层只转发。
    pub fn set_shader_anim(&mut self, t: f32, table: &[[f32; 3]]) {
        self.anim.0 = t;
        self.anim.1.clear();
        self.anim.1.extend_from_slice(table);
    }

    /// 宣布「几何换了」：作废摊平缓存，下一帧重灌 GPU 缓冲（换网格 / 改顶点数之后必须调）。
    pub fn invalidate_geometry(&mut self) {
        self.vp.invalidate_geometry();
    }

    /// 换后端：`GpuViewport::set_preferred` 会拆掉旧交换链，下一帧按新后端重建。
    pub fn set_api(&mut self, api: GpuApi) {
        if api == self.api {
            return;
        }
        self.api = api;
        self.painted = false;
        self.backend = None;
        self.error = None;
        self.vp.set_preferred(api);
        // 交还交换链：换后端时旧链还压在窗口上，不收掉会盖住随后的 CPU 帧。
        self.vp.release_target();
    }

    /// 交还交换链（切回 CPU 时调）：不收掉的话窗口上还压着 GPU 最后一帧，CPU 的图贴不上。
    pub fn release(&mut self) {
        self.vp.release_target();
        self.painted = false;
        self.backend = None;
        self.error = None;
    }

    /// 读数一行：`GPU GLES · 0.8 ms`，没出图就报原因。
    ///
    /// 括号里补一层**实际后端名**：`1/2/3` 选的是「链」（Vulkan / GLES），而 GLES 在本机是
    /// ANGLE 提供的 EGL，ANGLE 自己可能又跑在 Vulkan 上——两者不是同一件事，两个都要报，
    /// 否则读数看着像没切成功。
    pub fn label(&self) -> String {
        let req = self.chain();
        let tail = if self.lights_dropped > 0 {
            // §29.3：GPU 灯表有上限，少了灯就要在读数里说，不许看起来与 CPU 一样亮。
            format!(" · 灯表少 {} 盏（上限 {}）", self.lights_dropped, GPU_LIGHT_CAP)
        } else {
            String::new()
        };
        let head = match (self.painted, self.backend) {
            (true, Some(name)) if name.eq_ignore_ascii_case(req) => {
                format!("GPU {req} · {:.1} ms", self.ms)
            }
            (true, Some(name)) => format!("GPU {req}（后端 {name}）· {:.1} ms", self.ms),
            (_, Some(name)) => format!("GPU {req}（后端 {name}）· 未出图（回落 CPU）"),
            _ => match &self.error {
                Some(why) => format!("GPU {req} 不可用（{why}）· 回落 CPU"),
                None => format!("GPU {req} 未初始化 · 回落 CPU"),
            },
        };
        format!("{head}{tail}")
    }

    /// 当前请求的执行链名（`Vulkan` / `GLES`），与 `backend` 的「实际后端」区分开。
    pub fn chain(&self) -> &'static str {
        match self.api {
            GpuApi::Vulkan => "Vulkan",
            GpuApi::Gles => "GLES",
        }
    }

    /// 画一帧：返回 `true` = 本帧由 GPU 出图（调用方就**不要**再 `present_bgra`）。
    ///
    /// `view` 是本帧的「天光视图」：天光关着时 GPU 侧也只画暗灰底 + 单标量环境光、不给太阳灯——
    /// 与 CPU 档同一份口径，否则同一个开关在两条链上会有两种画面。
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        frame: &mut Frame<'_>,
        items: &[SceneItem<'_>],
        bases: &[Color],
        shadings: &[SurfaceParams],
        cam: &Camera,
        size: (u32, u32),
        view: SkyView,
    ) -> bool {
        let t0 = Instant::now();
        self.painted = false;
        // 浮动位移：CPU 只把这几个数转手，`sin` 与逐顶点加法在顶点着色器里（见 `scene.vert.spv`）。
        self.vp.set_shader_anim(self.anim.0, &self.anim.1);
        let NativeHandle::Win32 { hwnd, .. } = frame.native_handle() else {
            self.error = Some("没有 Win32 窗口句柄".into());
            return false;
        };
        let (w, h) = (size.0.max(1), size.1.max(1));
        // 交换链要绑窗口与尺寸；`set_native` 内部对同一目标幂等，只有变化才重建。
        self.vp.set_native(hwnd as isize, w, h);
        // 天空：GPU 档只有清屏色（没有全屏天空 pass，`07` 号清单已知项），取地平色兜底。
        // 编码走 `Rgba::to_srgb8`——与 `sky::fill_soft_rows` 同一条 sRGB 曲线，
        // 否则 CPU 档的天空会比 GPU 档亮一档（线性值直接 ×255 就是「暗一档」的由来）。
        // 天光关着时不用地平色，直接铺 `view.bg`（暗灰纯色，与 CPU 档的清屏色同一份）。
        let q = |v: f32| Rgba::new(v, v, v, 1.0).to_srgb8().r;
        self.vp.set_clear(if view.skylight {
            Color::rgb(
                q(view.horizon[0]),
                q(view.horizon[1]),
                q(view.horizon[2]),
            )
        } else {
            view.bg
        });
        // 灯表完全由调用方决定：`skylight` 只管天空画不画，不等于「没有灯」——
        // 关天光时调用方传了太阳就照常上 GPU，不再在这里静默清空（与 CPU 路径一致）。
        // USD规范要求：环境照明来自灯表里的 `DomeLight`（§10.4），与太阳一起进灯表。
        let mut lights: Vec<Light> = Vec::with_capacity(2);
        if let Some(light) = view.sun {
            lights.push(light);
        }
        if let Some(dome) = view.dome {
            lights.push(dome);
        }
        self.vp.set_lights(&lights);
        // §29.3：超上限的盏数照实记下，读数行报出来（**不静默少灯**）。
        self.lights_dropped = view.lights_dropped;
        self.vp.set_bases(bases);
        // 材质与实例平行：由调用方（内置视口渲染器）按实例顺序给。
        self.vp.set_shadings(shadings);
        // 环境项的两端色：**只从这里进 GPU**。天顶与地平一起给，
        // GPU 侧按法线插值；`directional = false` 时内核退回纯标量。
        self.vp
            .set_sky_env(view.zenith, view.horizon, view.directional);
        // 背景渐变：与上面那对**不是一个东西**（那对已折暖调、给环境项用），
        // 这里给的是原始两色 + 权重，着色器按 `SkyGradient::color` 的同一式子算出来。
        self.vp.set_sky_gradient(view.gradient);

        let request = RenderFrame {
            target: TargetRef::Soft(&mut self.decl),
            camera: cam,
            viewport: Viewport::new(w, h),
            scale: 1.0,
            scene: items,
            batch: None,
        };
        let outcome = self.vp.render(request);
        self.ms = t0.elapsed().as_secs_f32() * 1e3;
        self.backend = self.vp.backend_name();
        if outcome.driver == Driver::Gpu && self.backend.is_some() {
            if self.vp.offscreen() {
                // GLES 档：画在**离屏**帧缓冲里，窗口一个像素都没收到。
                // SDK 已经把读回的像素写进本次 `RenderFrame::target`（`decl`），由上层搬走贴屏；
                // 所以呈现权必须留在平台层——以前这里照样 `set_cpu_present(false)` 并报「GPU 出图」，
                // 结果窗口停在切换前那一帧，观感就是「切到 GLES 卡死」。
                frame.set_cpu_present(true);
                frame.note_execution(Driver::Gpu, self.backend);
                self.painted = false;
                self.error = None;
                return false;
            }
            // 一个窗口只允许一个呈现者：GPU 已上交换链，平台就不要再整块贴后缓冲。
            frame.set_cpu_present(false);
            frame.note_execution(Driver::Gpu, self.backend);
            self.painted = true;
            self.error = None;
        } else {
            self.error = self.vp.last_error().map(|s| s.to_string());
            // 没出图：把呈现权交回平台，否则这一帧连 CPU 的图都贴不上（黑屏）。
            frame.set_cpu_present(true);
            self.painted = false;
        }
        self.painted
    }

    /// 是什么：本帧像素是否**已经由 GPU 侧写进声明用的软目标**（GLES 档离屏读回）。
    /// 参数：无。
    /// 返回：`true` = `decl` 里是本帧的整幅图，上层该把它搬走并自己贴屏。
    pub fn soft_ready(&self) -> bool {
        self.vp.soft_ready()
    }

    /// 是什么：把 `decl` 里那帧像素搬进 `dst`（尺寸必须一致，不再悄悄改软目标尺寸）。
    /// 参数：`dst` 上层自己的软目标（抗锯齿的输入）。
    /// 返回：`true` = 真搬了；`false` = 本帧没有可搬的像素或尺寸对不上（走 CPU 回落）。
    pub fn copy_soft_into(&mut self, dst: &mut SoftTarget) -> bool {
        if !self.vp.soft_ready() {
            return false;
        }
        let (w, h) = (self.decl.width(), self.decl.height());
        if w == 0 || h == 0 {
            return false;
        }
        // 不能 resize `dst`：它是按 `plan.render`（含 SSAA / ViewRect 裁块）建的，
        // 而 GLES 的 `decl` 是窗口尺寸；改掉尺寸会破坏调用方的抗锯齿与裁块口径。
        if (dst.width(), dst.height()) != (w, h) {
            return false;
        }
        dst.pixels_mut().copy_from_slice(self.decl.pixels());
        true
    }
}
