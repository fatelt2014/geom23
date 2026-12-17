// USD 符合性待核：未过契约 §21 三闸
//! gpu_probe —— GPU 通路读数工具（实例 → 设备 → surface → 交换链，逐段打印）。
//!
//! 是什么：开一个真窗口、拿真 `NativeHandle`、按 `--stage` 一路往深走，每一步把
//! adapter 五项、caps、交换链张数/格式/尺寸打出来。**不做任何降级**——失败就报码报原因。
//! 用在哪：`cargo run -p gpu_probe`；P1～P3 每期验收、换机器/换驱动/报 GPU 问题时的第一件事。
//! 单位：`--size` 是 **pt**；Vulkan 的 `currentExtent` 是 **px**，两个数都打出来（见 README 的坑）。

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;

use geom23_core::error::Result;
use geom23_engine::app::{App, Frame};
use geom23_engine::config::EngineConfig;
use geom23_gpu::instance::Instance;
use geom23_gpu::surface::Surface;

/// 停在哪一步。`Clear` 是 M3 的目标：真清屏 + 真呈现（不建 render pass）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Instance,
    Device,
    Surface,
    Swapchain,
    Clear,
    /// M4：清屏 + 一个三角形，证明图形管线真上屏。
    Triangle,
    /// M5：清屏 + 真网格（球体）+ 推送常量，读回像素按三条判据验收。
    Scene,
    /// M2：缓冲冒烟——建缓冲、写入斜坡、读回逐位比对（证明 CPU↔显存通路真通）。
    Buffer,
    /// M2：计算冒烟——派发一次内核，结果与 CPU 逐位比对（证明 compute 通路真通）。
    Compute,
    /// GLES 档：EGL 窗口表面 + GLES 三角形 + `eglSwapBuffers`。
    Gles,
    /// GLES · ES 3.0 计算通路：内核写成片元着色器，读回与 CPU 逐位比对。
    GlesCompute,
    /// 硬件光追门禁：问驱动要扩展名，报「硬件具备 / 本仓库已实现」两件事。
    Rt,
    /// SDK 视口 · Vulkan 档：走 `GpuViewport` 真画场景，读回与 CPU 参考逐像素比对。
    GpuScene,
    /// SDK 视口 · GLES 档：同一条渲染契约、同一个场景，换 GLES 后端。
    GlesScene,
    /// 生成器自检：`spirv.py` 出的内核（算术 + 控制流）在 GPU 上与 CPU 逐位比对。
    Builder,
    /// 动画 S1 求值 · GPU 通道：`anim_eval.spv` 对 12 条通道数组求值，与 `geom23-anim` 的 CPU 结果比。
    Anim,
    /// 深度轴最小判据：两颗球（近红远蓝、远球投影更大），正确时只能看见近处的红。
    Depth,
}

impl Stage {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "instance" => Some(Self::Instance),
            "device" => Some(Self::Device),
            "surface" => Some(Self::Surface),
            "swapchain" => Some(Self::Swapchain),
            "clear" => Some(Self::Clear),
            "triangle" => Some(Self::Triangle),
            "scene" => Some(Self::Scene),
            "buffer" => Some(Self::Buffer),
            "compute" => Some(Self::Compute),
            "gles" => Some(Self::Gles),
            "gles-compute" => Some(Self::GlesCompute),
            "rt" => Some(Self::Rt),
            "gpu-scene" => Some(Self::GpuScene),
            "gles-scene" => Some(Self::GlesScene),
            "builder" => Some(Self::Builder),
            "anim" => Some(Self::Anim),
            "depth" => Some(Self::Depth),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Instance => "instance",
            Self::Device => "device",
            Self::Surface => "surface",
            Self::Swapchain => "swapchain",
            Self::Clear => "clear",
            Self::Triangle => "triangle",
            Self::Scene => "scene",
            Self::Buffer => "buffer",
            Self::Compute => "compute",
            Self::Gles => "gles",
            Self::GlesCompute => "gles-compute",
            Self::Rt => "rt",
            Self::GpuScene => "gpu-scene",
            Self::GlesScene => "gles-scene",
            Self::Builder => "builder",
            Self::Anim => "anim",
            Self::Depth => "depth",
        }
    }
}

/// 命令行选项（无第三方 CLI 库，手写解析）。
struct Opts {
    /// 跑到这一步为止；默认 [`Stage::Clear`]（一路跑到最远能到的一步）。
    stage: Stage,
    /// 窗口尺寸，**pt**（`EngineConfig` 与 `Frame::size()` 的口径）。
    width: u32,
    height: u32,
    title: String,
    /// 帧数上限：`None` = 用各阶段默认（clear 3 帧 / 其余 2 帧）；
    /// 给了就照给的跑（截窗取证时用大值把窗口留住）。
    frames: Option<u32>,
}

const DEFAULT_TITLE: &str = "geom23 — gpu_probe";
const DEFAULT_WIDTH: u32 = 1280;
const DEFAULT_HEIGHT: u32 = 800;

fn usage() -> &'static str {
    "gpu_probe —— geom23 GPU 通路读数工具

用法：
  cargo run -p gpu_probe [-- --stage <instance|device|surface|swapchain|clear|triangle|scene|buffer|compute|gles|gles-compute|rt|gpu-scene|gles-scene|builder>] [--size <宽>x<高>] [--title <文本>] [--frames <N>]

参数：
  --stage   跑到哪一步为止（默认 clear = 一路跑到最远）
  --size    窗口尺寸，单位 pt（默认 1280x800）
  --title   窗口标题（默认 \"geom23 — gpu_probe\"）
  --frames  帧数上限（默认 clear 3 帧、其余 2 帧；截窗取证时给个大值把窗口留住）

单位坑：--size 是 pt；Vulkan 的 currentExtent 是 px。112.5% 缩放下 2560x1600 pt → 2880x1879 px，
        探针把两个数都打出来，别拿 pt 去比 currentExtent。"
}

fn parse_args(args: &[String]) -> std::result::Result<Opts, String> {
    let mut opts = Opts {
        stage: Stage::Clear,
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        title: DEFAULT_TITLE.to_string(),
        frames: None,
    };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--help" | "-h" => return Err(usage().to_string()),
            "--stage" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--stage 后面要跟 instance|device|surface|swapchain|clear".to_string())?;
                opts.stage = Stage::parse(value).ok_or_else(|| {
                    format!("--stage={value} 不认识（可用 instance|device|surface|swapchain|clear）")
                })?;
                index += 2;
            }
            "--size" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--size 后面要跟 <宽>x<高>（pt）".to_string())?;
                let (w, h) = value
                    .split_once('x')
                    .or_else(|| value.split_once('X'))
                    .ok_or_else(|| format!("--size={value} 要写成 1280x800"))?;
                opts.width = w
                    .trim()
                    .parse()
                    .map_err(|_| format!("--size 宽度不是整数：{w}"))?;
                opts.height = h
                    .trim()
                    .parse()
                    .map_err(|_| format!("--size 高度不是整数：{h}"))?;
                index += 2;
            }
            "--title" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--title 后面要跟文本".to_string())?;
                opts.title = value.clone();
                index += 2;
            }
            "--frames" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--frames 后面要跟正整数".to_string())?;
                let frames: u32 = value
                    .trim()
                    .parse()
                    .map_err(|_| format!("--frames 不是整数：{value}"))?;
                if frames == 0 {
                    return Err("--frames 要给 >=1 的数（0 = 不限帧会一直开着窗口）".to_string());
                }
                opts.frames = Some(frames);
                index += 2;
            }
            other => return Err(format!("不认识的参数：{other}")),
        }
    }
    Ok(opts)
}

struct Probe {
    stage: Stage,
    done: bool,
    /// `--stage clear` 的持久化链路（`Presenter` 自己持有 instance/device/surface/swapchain/同步对象）。
    presenter: Option<geom23_gpu::presenter::Presenter>,
    /// `--stage gles` 的持久化链路（EGL 表面 + GLES 2.0 上下文）。
    gles: Option<geom23_gpu::gles::GlesPresenter>,
    /// 已经出过几帧（clear 分支用）。
    frame_no: u32,
    /// 本轮要出几帧（= `EngineConfig::max_frames`；收工时靠它判断最后一帧）。
    frames: u32,
    /// GPU 失败标记（`Rc` 共享：`run` 会吃掉 `Probe`，main 只能从这里读结果）。
    failed: Rc<Cell<bool>>,
}

impl App for Probe {
    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        if matches!(
            self.stage,
            Stage::GpuScene | Stage::GlesScene
        ) {
            return self.viewport_frame(frame);
        }
        if matches!(self.stage, Stage::Clear | Stage::Triangle | Stage::Scene | Stage::Buffer | Stage::Compute | Stage::Anim | Stage::Depth) {
            return self.gpu_frame(frame);
        }
        if matches!(self.stage, Stage::Gles | Stage::GlesCompute) {
            return self.gles_frame(frame);
        }
        frame.fill(geom23_core::math::color::Color::from_hex(0x101820));
        if self.done {
            return Ok(());
        }
        self.done = true;

        let (w_px, h_px) = frame.size_px();
        let (w_pt, h_pt) = frame.size();
        println!(
            "window: {w_pt:.0}x{h_pt:.0} pt = {w_px}x{h_px} px · handle = {:?}",
            frame.native_handle()
        );

        let instance = match Instance::new("gpu_probe") {
            Ok(instance) => instance,
            Err(err) => {
                println!("instance: 失败 · {err}");
                return Ok(());
            }
        };
        println!("instance: ok");
        if self.stage == Stage::Instance {
            instance.destroy();
            println!("probe: 停到 {}", self.stage.name());
            return Ok(());
        }

        let adapters = match instance.enumerate_adapters() {
            Ok(adapters) => adapters,
            Err(err) => {
                println!("adapters: 失败 · {err}");
                instance.destroy();
                return Ok(());
            }
        };
        println!("adapters: {}", adapters.len());
        for (index, adapter) in adapters.iter().enumerate() {
            let (major, minor, patch) = adapter.api_version();
            println!(
                "  #{index} {} | {} | Vulkan {major}.{minor}.{patch} | vendor 0x{:04X} device 0x{:04X} driver 0x{:08X}",
                adapter.name(),
                adapter.kind().label(),
                adapter.vendor_id(),
                adapter.device_id(),
                adapter.info().driver_version,
            );
        }
        let Some(adapter) = adapters.first() else {
            println!("adapters: 0（驱动在，但一块设备都不报）");
            instance.destroy();
            return Ok(());
        };

        let device = match adapter.create_device() {
            Ok(device) => device,
            Err(err) => {
                println!("device: 失败 · {err}");
                instance.destroy();
                return Ok(());
            }
        };
        println!(
            "device: ok · graphics family {} · queue family {}",
            device.graphics_family(),
            device.queue().family()
        );
        if self.stage == Stage::Device {
            device.destroy();
            instance.destroy();
            println!("probe: 停到 {}", self.stage.name());
            return Ok(());
        }

        // `--stage rt`：硬件光追门禁。**只报事实**：驱动有没有这三条扩展、设备有没有开、
        // 本仓库能不能真跑（`Caps::supports_ray_query`）。硬件具备 ≠ 已实现，两个数分开打。
        if self.stage == Stage::Rt {
            let wanted = [
                "VK_KHR_acceleration_structure",
                "VK_KHR_ray_query",
                "VK_KHR_deferred_host_operations",
                "VK_KHR_buffer_device_address",
                "VK_EXT_descriptor_indexing",
            ];
            let list = adapter.extensions().unwrap_or_default();
            println!("rt: 设备扩展共 {} 条（问驱动要的原文）", list.len());
            for name in wanted {
                println!(
                    "rt: {name:<38} 驱动支持 {}",
                    if list.iter().any(|item| item == name) { "是" } else { "否" }
                );
            }
            println!(
                "rt: 设备已开启光追三件套：{}",
                if device.ray_tracing() { "是" } else { "否（驱动不支持，已跳过请求）" }
            );
            let mut caps = geom23_gpu::caps::Caps::fallback();
            caps.set_ray_query_hardware(device.ray_tracing());
            println!(
                "rt: 硬件具备 {} · 本仓库实现（accel.rs / ray-query SPIR-V）{}",
                caps.has_ray_query_hardware(),
                caps.supports_ray_query()
            );
            device.destroy();
            instance.destroy();
            println!("rt: 收工");
            return Ok(());
        }

        // `--stage builder`：生成器自检。两条内核（算术 / 控制流）各跑一遍，逐位与 CPU 比。
        if self.stage == Stage::Builder {
            match builder_smoke(&device) {
                Ok(()) => println!("builder: 收工"),
                Err(err) => println!("builder: 失败 · {err}"),
            }
            device.destroy();
            instance.destroy();
            return Ok(());
        }

        let Some((surface, current_extent)) = self.surface_and_caps(&instance, adapter, frame, w_px, h_px) else {
            device.destroy();
            instance.destroy();
            return Ok(());
        };
        if self.stage == Stage::Surface {
            surface.destroy();
            device.destroy();
            instance.destroy();
            println!("probe: 停到 {}", self.stage.name());
            return Ok(());
        }

        // M2：交换链。
        match geom23_gpu::swapchain::Swapchain::create(&device, &surface, adapter, (w_px, h_px)) {
            Ok(swapchain) => {
                let info = swapchain.info();
                println!(
                    "swapchain: ok · images={} · format={} · extent={}x{} · present={}",
                    info.image_count,
                    swapchain.format_name(),
                    info.extent.0,
                    info.extent.1,
                    info.present_mode
                );
                println!(
                    "swapchain: images 表长 {} · 与 currentExtent 一致：{}",
                    swapchain.images().len(),
                    match current_extent {
                        Some((w, h)) => (w, h) == info.extent,
                        None => true,
                    }
                );
                swapchain.destroy();
            }
            Err(err) => println!("swapchain: 失败 · {err}"),
        }
        surface.destroy();
        device.destroy();
        instance.destroy();
        println!("probe: 停到 {}", self.stage.name());
        Ok(())
    }
}

impl Probe {
    /// 建 surface 并打印能力表；失败打印原因并返回 `None`（销毁顺序由调用方收）。
    fn surface_and_caps(
        &self,
        instance: &Instance,
        adapter: &geom23_gpu::adapter::Adapter,
        frame: &Frame<'_>,
        w_px: u32,
        h_px: u32,
    ) -> Option<(Surface, Option<(u32, u32)>)> {
        let surface = match Surface::from_handle(instance, frame.native_handle()) {
            Ok(surface) => surface,
            Err(err) => {
                println!("surface: 失败 · {err}");
                return None;
            }
        };
        println!("surface: ok (handle {:?})", surface.handle());
        let mut current_extent = None;
        match surface.capabilities(adapter) {
            Ok(caps) => {
                println!(
                    "caps: currentExtent={:?} minImageCount={} maxImageCount={} maxImageArrayLayers={} extentRange={:?}..{:?}",
                    caps.current_extent,
                    caps.min_image_count,
                    caps.max_image_count,
                    caps.max_image_array_layers,
                    caps.min_image_extent,
                    caps.max_image_extent
                );
                current_extent = caps.current_extent;
                match caps.current_extent {
                    Some((w, h)) if (w, h) == (w_px, h_px) => {
                        println!("caps: 与客户区逐像素相等（{w}x{h}）")
                    }
                    Some((w, h)) => println!(
                        "caps: 与客户区不一致 · currentExtent {w}x{h} vs 客户区 {w_px}x{h_px}"
                    ),
                    None => println!("caps: currentExtent 由实现定（0xFFFFFFFF），用客户区尺寸"),
                }
            }
            Err(err) => println!("caps: 失败 · {err}"),
        }
        Some((surface, current_extent))
    }
}

/// 清屏跑几帧（>=2 才能看出没卡死在等围栏上）。
const CLEAR_FRAMES: u32 = 3;

/// 清色 `#1a1a20`。`VkClearColorValue` 的通道语义是 **RGBA**（驱动按格式自己映射到
/// `B8G8R8A8` 的字节序），所以这里按 R=0x1a G=0x1a B=0x20 A=0xff 传，不是按字节序反着写。
const CLEAR_RGBA: [f32; 4] = [
    0x1a as f32 / 255.0,
    0x1a as f32 / 255.0,
    0x20 as f32 / 255.0,
    1.0,
];

/// 从平台句柄里取 Win32 的 `hwnd`（`Presenter::for_window` 只收 `isize`）。
fn hwnd_of(handle: geom23_platform::window::NativeHandle) -> Option<isize> {
    match handle {
        geom23_platform::window::NativeHandle::Win32 { hwnd, .. } => Some(hwnd as isize),
        _ => None,
    }
}

impl Probe {
    /// `--stage clear`：建链路 → 清屏 + 呈现 [`CLEAR_FRAMES`] 帧 → 收口。
    ///
    /// 这条路**不调** `present_bgra`、也不 `frame.fill`（GDI 那边不画一像素），
    /// 引擎侧已置 `cpu_present = false`，平台层的 `BitBlt` 也关掉，
    /// 所以窗口里看到的底色只可能来自 `vkCmdClearColorImage` + `vkQueuePresentKHR`。
    /// `--stage gpu-scene|gles-scene`：走 SDK 的渲染契约本身（`GpuViewport`），不碰 Presenter。
    ///
    /// 与 `--stage scene` 的区别：那条只证明 `Presenter` 能画；这条证明**案例拿到的那个视口**
    /// 能画——同一份 `RenderFrame`、同一份灯光/基色/环境光，两档各出一张图再与 CPU 参考比。
    fn viewport_frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        if self.done {
            return Ok(());
        }
        self.done = true;
        let (w_px, h_px) = frame.size_px();
        let Some(hwnd) = hwnd_of(frame.native_handle()) else {
            println!("{}: 失败 · 不是 Win32 窗口", self.stage.name());
            self.failed.set(true);
            return Ok(());
        };
        let pref = if matches!(self.stage, Stage::GlesScene) {
            geom23_render::GpuApi::Gles
        } else {
            geom23_render::GpuApi::Vulkan
        };
        println!(
            "{}: 视口档 = {:?} · 客户区 {w_px}x{h_px} px",
            self.stage.name(),
            pref
        );
        let outcome = viewport_scene_smoke(hwnd, w_px, h_px, pref);
        match outcome {
            Ok(()) => println!("{}: 收工", self.stage.name()),
            Err(text) => {
                println!("{}: 失败 · {text}", self.stage.name());
                self.failed.set(true);
            }
        }
        Ok(())
    }

    fn gpu_frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        debug_assert!(
            matches!(
                self.stage,
                Stage::Clear | Stage::Triangle | Stage::Scene | Stage::Buffer | Stage::Compute
                    | Stage::Depth
            ),
            "gpu_frame 只服务 --stage clear|triangle|scene|buffer|compute|depth"        );
        self.frame_no += 1;
        if self.presenter.is_none() {
            let (w_px, h_px) = frame.size_px();
            let handle = frame.native_handle();
            let Some(hwnd) = hwnd_of(handle) else {
                self.fail("clear: 建链路失败", geom23_gpu::GpuError::Unsupported("不是 Win32 窗口，GPU 上屏无对象"));
                return Ok(());
            };
            println!("clear: 建链路 · hwnd={hwnd} · 客户区 {w_px}x{h_px} px");
            match geom23_gpu::presenter::Presenter::for_window(hwnd, w_px, h_px) {
                Ok(presenter) => {
                    let info = presenter.swapchain_info();
                    println!(
                        "clear: presenter ok · backend={} · images={} · format={} · extent={}x{}",
                        presenter.backend_name(),
                        info.image_count,
                        presenter.format_name(),
                        info.extent.0,
                        info.extent.1,
                    );
                    self.presenter = Some(presenter);
                }
                Err(err) => {
                    self.fail("clear: 建链路失败", err);
                    return Ok(());
                }
            }
        }
        let Some(presenter) = self.presenter.as_mut() else {
            return Ok(());
        };

        // `--stage scene`：画真网格 → 读回 → 三条判据（几何上屏 / 推送常量生效 / 兰伯特方向）。
        if self.stage == Stage::Scene {
            let info = presenter.swapchain_info();
            println!(
                "scene: 后端 {} · 交换链 {}x{} · 格式 {}",
                presenter.backend_name(),
                info.extent.0,
                info.extent.1,
                presenter.format_name(),
            );
            let result = scene_smoke(presenter);
            let presenter = self.presenter.take().expect("presenter 已建好");
            presenter.destroy();
            return match result {
                Ok(()) => {
                    println!("scene: 收工 · teardown 按逆序完成");
                    Ok(())
                }
                Err(err) => {
                    self.fail("scene: 验收失败", err);
                    Ok(())
                }
            };
        }

        // `--stage buffer` / `--stage compute`：不清屏、不呈现，只跑一次冒烟。
        if matches!(
            self.stage,
            Stage::Buffer | Stage::Compute | Stage::Anim | Stage::Depth
        ) {
            let info = presenter.swapchain_info();
            println!(
                "{}: 后端 {} · 设备队列族 {} · compute={} · 交换链 {}x{}",
                self.stage.name(),
                presenter.backend_name(),
                presenter.device().graphics_family(),
                if presenter.device().supports_compute() { "可用" } else { "不可用（无 COMPUTE_BIT）" },
                info.extent.0,
                info.extent.1,
            );
            let result = match self.stage {
                Stage::Compute => compute_smoke(presenter),
                Stage::Anim => anim_smoke(presenter),
                Stage::Depth => depth_axis(presenter),
                _ => buffer_roundtrip(presenter),
            };
            let presenter = self.presenter.take().expect("presenter 已建好");
            presenter.destroy();
            match result {
                Ok(()) => println!("{}: 收工 · teardown 按逆序完成", self.stage.name()),
                Err(err) => self.fail(&format!("{}: 冒烟失败", self.stage.name()), err),
            }
            return Ok(());
        }

        let drawn = match self.stage {
            Stage::Triangle => presenter.draw_triangle(CLEAR_RGBA),
            _ => presenter.clear_frame(CLEAR_RGBA),
        };
        match drawn {
            Ok(()) => {
                if self.frame_no == 1 {
                    let info = presenter.swapchain_info();
                    if self.stage == Stage::Triangle {
                        println!(
                            "triangle: ok · images={} · format={} · extent={}x{} · 已提交一个三角形",
                            info.image_count,
                            presenter.format_name(),
                            info.extent.0,
                            info.extent.1,
                        );
                        println!(
                            "triangle: 第 1 帧经 vkQueuePresentKHR 上屏（后端 {} · 管线格式 {:?}）",
                            presenter.backend_name(),
                            presenter.triangle_format()
                        );
                    } else {
                        println!(
                            "swapchain: ok · images={} · format={} · extent={}x{} · cleared #1a1a20 · presented",
                            info.image_count,
                            presenter.format_name(),
                            info.extent.0,
                            info.extent.1,
                        );
                        println!(
                            "clear: 第 1 帧经 vkQueuePresentKHR 上屏（质心色 #1a1a20，后端 {}）",
                            presenter.backend_name()
                        );
                    }
                }
            }
            Err(err) => {
                self.fail(&format!("clear: 第 {} 帧失败", self.frame_no), err);
                return Ok(());
            }
        }
        if self.frame_no >= self.frames {
            let presenter = self.presenter.take().expect("presenter 已建好");
            presenter.destroy();
            println!(
                "{}: 收工 · {} 帧全部由 vkQueuePresentKHR 上屏 · teardown 按逆序完成",
                self.stage.name(),
                self.frames
            );
        }
        Ok(())
    }

    /// `--stage gles`：EGL 建表面 → 清底色 + 橙色三角形 → `eglSwapBuffers`，跑满帧数后按逆序收工。
    ///
    /// 这条路同样不调 `present_bgra`、不 `frame.fill`：窗口里的像素只可能来自 GLES。
    fn gles_frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        self.frame_no += 1;
        let (w_px, h_px) = frame.size_px();
        if self.gles.is_none() {
            let Some(hwnd) = hwnd_of(frame.native_handle()) else {
                self.fail_text("gles: 建表面失败", "不是 Win32 窗口，EGL 无原生窗口可绑");
                return Ok(());
            };
            println!("gles: 建表面 · hwnd={hwnd} · 客户区 {w_px}x{h_px} px");
            match geom23_gpu::gles::GlesPresenter::for_window(hwnd, w_px, h_px) {
                Ok(presenter) => {
                    let (dir, source) = presenter.runtime();
                    let (es_major, es_minor) = presenter.es_version();
                    println!(
                        "gles: presenter ok · backend={} · extent={}x{} · 运行库 {}（{:?}）",
                        presenter.backend_name(),
                        w_px,
                        h_px,
                        dir.display(),
                        source
                    );
                    if let Some(reason) = presenter.es3_error() {
                        println!("gles: ES 3.0 上下文没建成 · {reason} · 退到 ES {es_major}.{es_minor}");
                    }
                    println!(
                        "gles: ES {es_major}.{es_minor} · 扩展 {} 条 · 计算通路 {} · float_color={}",
                        presenter.extensions().len(),
                        presenter.compute_path().label(),
                        presenter.has_extension("EXT_color_buffer_float")
                    );
                    self.gles = Some(presenter);
                }
                Err(err) => {
                    self.fail_text("gles: 建表面失败", &err.to_string());
                    return Ok(());
                }
            }
        }
        let Some(presenter) = self.gles.as_mut() else {
            return Ok(());
        };
        if presenter.requested_extent() != (w_px, h_px) && presenter.resize(w_px, h_px).is_err() {
            self.fail_text("gles: 改尺寸失败", &format!("{w_px}x{h_px}"));
            return Ok(());
        }
        if self.stage == Stage::GlesCompute {
            // 计算档不需要上屏，但 EGL 上下文必须有表面；表面就是刚建的这块窗口。
            let outcome = if self.frame_no == 1 {
                gles_compute_smoke(presenter)
            } else {
                Ok(())
            };
            if let Err(text) = outcome {
                self.fail_text("gles-compute: 失败", &text);
                return Ok(());
            }
            if self.frame_no >= self.frames {
                if let Some(mut presenter) = self.gles.take() {
                    presenter.destroy();
                }
                println!("gles-compute: 收工 · teardown 按逆序完成");
            }
            return Ok(());
        }
        match presenter.draw_triangle(CLEAR_RGBA) {
            Ok(()) => {
                if self.frame_no == 1 {
                    println!(
                        "gles: 第 1 帧经 eglSwapBuffers 上屏（清 #1a1a20 + 橙色三角形，后端 {}）",
                        presenter.backend_name()
                    );
                    let (vendor, renderer, version) = presenter.implementation();
                    println!("gles: 实现 vendor={vendor} renderer={renderer} version={version}");
                    let err = presenter.gl_error();
                    if err != 0 {
                        println!("gles: glGetError=0x{err:X}（本帧有 GL 调用被拒绝）");
                    }
                    for (stage, code) in presenter.error_stages() {
                        println!("gles: 出错调用 {stage} -> 0x{code:X}");
                    }
                    println!("gles: a_pos 槽位 = {}", presenter.attribute_index());
                }
            }
            Err(err) => {
                self.fail_text(&format!("gles: 第 {} 帧失败", self.frame_no), &err.to_string());
                return Ok(());
            }
        }
        if self.frame_no >= self.frames {
            if let Some(mut presenter) = self.gles.take() {
                presenter.destroy();
            }
            println!(
                "gles: 收工 · {} 帧全部由 eglSwapBuffers 上屏 · teardown 按逆序完成",
                self.frames
            );
        }
        Ok(())
    }

    /// 报一次 GPU 失败：**打印 `VkResult` 名 + 置失败标记**，然后到此为止。
    /// 不走任何 CPU 兜底——「GPU 跑不通就停」是本轮硬口径，回落到软光栅会把失败藏起来。
    fn fail(&mut self, what: &str, err: geom23_gpu::GpuError) {
        self.failed.set(true);
        self.done = true;
        match err.code() {
            Some(code) => println!(
                "{what} · {err} · VkResult={}({code})",
                geom23_gpu::ffi::vulkan::vk_result_name(code)
            ),
            None => println!("{what} · {err}"),
        }
    }

    /// 报一次非 Vulkan 的 GPU 失败（GLES / EGL 的错误只有文本），口径与 [`Self::fail`] 一致：置标记、不回落。
    fn fail_text(&mut self, what: &str, text: &str) {
        self.failed.set(true);
        self.done = true;
        println!("{what} · {text}");
    }
}

/// `--stage gles-compute` 的实测：ES 3.0 上把内核写成片元着色器，跑一次并逐位比对。
///
/// 测的是「没有 compute shader 的档能不能真跑内核」：`R32F` 纹理上行 → 全屏三角形 →
/// `glReadPixels` 读回。判据与 Vulkan 的 `--stage compute` 同一条：**不一致必须是 0**。
fn gles_compute_smoke(
    presenter: &mut geom23_gpu::gles::GlesPresenter,
) -> std::result::Result<(), String> {
    const WIDTH: u32 = 16;
    const HEIGHT: u32 = 16;
    const COUNT: usize = (WIDTH * HEIGHT) as usize;

    let (major, minor) = presenter.es_version();
    println!(
        "gles-compute: ES {major}.{minor} · 通路 {} · EXT_color_buffer_float={}",
        presenter.compute_path().label(),
        presenter.has_extension("EXT_color_buffer_float")
    );

    // 输入取一半刻度的斜坡：`v * 2.0 + 1.0` 在 fp32 里乘 2 是精确的，
    // 所以这里能要求**逐位**相等；换成 0.1 这类系数就只能比 ε 了。
    let input: Vec<f32> = (0..COUNT).map(|i| i as f32 * 0.5 - 3.0).collect();
    let expected: Vec<f32> = input.iter().map(|v| v * 2.0 + 1.0).collect();

    let compute = presenter
        .compute(WIDTH, HEIGHT)
        .map_err(|err| format!("建计算目标失败 · {err}"))?;
    let extent = compute.extent();
    println!(
        "gles-compute: 计算目标就绪 · {}x{} texel · 内核 gradient（dst = src * 2.0 + 1.0）",
        extent.0, extent.1
    );

    let output = compute
        .run(&input, 2.0, 1.0)
        .map_err(|err| format!("派发/读回失败 · {err}"))?;

    let mut diff = 0usize;
    let mut first: Option<(usize, f32, f32)> = None;
    for (index, (got, want)) in output.iter().zip(expected.iter()).enumerate() {
        if got.to_bits() != want.to_bits() {
            diff += 1;
            if first.is_none() {
                first = Some((index, *got, *want));
            }
        }
    }
    if diff == 0 {
        println!("gles-compute: 读回 {COUNT} 个 f32 · 与 CPU 逐位一致 · 不一致 0");
    } else {
        let (index, got, want) = first.expect("diff > 0 必有首个差异");
        println!(
            "gles-compute: 读回 {COUNT} 个 f32 · 不一致 {diff} 个 · 首个 #{index} got={got} want={want}"
        );
        return Err(format!("逐位比对失败：{diff}/{COUNT} 不一致"));
    }
    Ok(())
}

/// `--stage scene`：GPU 画一个真球体 → 读回像素 → 用「两档环境光」的正确性判据验收。
///
/// 三条判据（全过才算通）：
/// 1. **有几何**：非底色像素占比 > 2%（管线/取数/索引/剔除任何一环坏了都会掉到 0）。
/// 2. **推送常量真进了着色器**：环境光 0.0 与 0.6 两帧的平均亮度必须差 > 8/255。
///    推送常量没生效时两帧像素**逐位相同**——这条专抓「`vkCmdPushConstants` 没调/段大小写错」。
/// 3. **着色符合兰伯特**：朝光面的亮度 > 背光面（球体左上亮、右下暗），
///    用「等分四象限的平均亮度」比大小，不依赖具体像素位置。
fn scene_smoke(
    presenter: &mut geom23_gpu::presenter::Presenter,
) -> core::result::Result<(), geom23_gpu::GpuError> {
    use geom23_core::math::{Mat4, Perspective, Vec3};
    use geom23_gpu::scene::{PushConstants, SceneInstance, SceneMesh};

    let info = presenter.swapchain_info();
    let aspect = info.extent.0 as f32 / info.extent.1 as f32;

    // 单位球：`segments` 条经线 × `rings` 条纬线，法线就是位置（单位球）。
    let (positions, normals, indices) = uv_sphere(32, 16);
    let mesh = SceneMesh {
        positions: &positions,
        normals: &normals,
        indices: &indices,
    };
    mesh.validate()
        .map_err(|why| geom23_gpu::GpuError::Unsupported(why))?;

    // 相机：站在 +Z 上看原点，投影用 core 的 0..1 深度（Vulkan 口径）。
    let perspective = Perspective::new(core::f32::consts::FRAC_PI_3, aspect, 0.1, 100.0);
    let view = Mat4::look_at_rh(
        Vec3::new(0.0, 0.0, 3.2),
        Vec3::ZERO,
        Vec3::new(0.0, 1.0, 0.0),
    );
    // Vulkan 的 NDC 是 +Y 朝下，而 core 的投影按数学习惯 +Y 朝上：在 CPU 侧把 Y 取反，
    // 着色器里就只剩一句 `mvp * pos`（数学不出 SDK 的门）。
    let flip_y = Mat4::from_cols(
        [1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    );
    let mvp = flip_y * perspective.to_mat4() * view;
    let light = Vec3::new(-0.4, 0.6, 0.7).normalized();

    let instance = |ambient: f32| SceneInstance {
        push: PushConstants {
            mvp: mvp.cols.concat().try_into().expect("4 列 × 4 = 16 个 f32"),
            light: [light.x, light.y, light.z, 0.85],
            base: [0.85, 0.42, 0.20, 1.0],
            params: [ambient, 1.0, 1.0, 1.0],
            // `x` 粗糙度 = 1 → 高光增益 0：与旧版「只有漫反射」的画面逐位一致。
            // deepseek发现问题-20161215：问题 2 的对照门槛——`extra` 的 `x` 是粗糙度、眼睛在
            // `yzw`，旧版把眼睛留在原点（等于把相机放在球心），`n·v` 恒为负、整段直接光被
            // 跳过，于是「朝光面 vs 背光面」判据永远红；解决方案：眼睛按真实相机位 (0,0,3.2) 填。
            extra: [1.0, 0.0, 0.0, 3.2],
            // 顶点着色器浮动位移：全零 = 不位移，探针只验常量推送是否生效。
            anim: [0.0; 4],
            // deepseek发现问题-20161215：问题 3，这里模型矩阵是单位阵（球就在世界原点），
            // 所以世界空间坐标与原来的模型空间坐标逐位相同——本档画面不该因这次改动变化。
            model: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ],
            nmat: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ],
            // 天空两色：`a = 0` = 方向环境项关，探针只验常量推送是否生效，不掺天空进来。
            sky: [0.0; 4],
        },
        first_index: 0,
        index_count: indices.len() as u32,
        vertex_offset: 0,
        // 探针只验常量推送：单面（USD `doubleSided` 缺省 false，§27.3 / §29.2）。
        two_sided: false,
        specular_color: [0.5; 3],
    };

    let clear = [0x1a as f32 / 255.0, 0x1a as f32 / 255.0, 0x20 as f32 / 255.0, 1.0];
    let mut dark = Vec::new();
    let mut lit = Vec::new();
    let dark_instance = [instance(0.0)];
    let lit_instance = [instance(0.6)];
    presenter.draw_scene_capture(clear, &mesh, &dark_instance, &mut dark)?;
    presenter.draw_scene_capture(clear, &mesh, &lit_instance, &mut lit)?;

    let (width, height) = (info.extent.0 as usize, info.extent.1 as usize);
    if dark.len() != width * height * 4 {
        return Err(geom23_gpu::GpuError::Unsupported("读回字节数与交换链尺寸不符"));
    }
    let background = bgra_of(clear);
    let stats_dark = pixel_stats(&dark, width, height, background);
    let stats_lit = pixel_stats(&lit, width, height, background);
    println!(
        "scene: 网格 {} 顶点 / {} 下标 · 实例 1 · 交换链 {width}x{height}",
        positions.len(),
        indices.len()
    );
    println!(
        "scene: 环境光 0.0 → 覆盖 {:.2}% · 平均亮度 {:.1}/255 · 左上 {:.1} / 右下 {:.1}",
        stats_dark.coverage * 100.0,
        stats_dark.mean,
        stats_dark.top_left,
        stats_dark.bottom_right
    );
    println!(
        "scene: 环境光 0.6 → 覆盖 {:.2}% · 平均亮度 {:.1}/255 · 左上 {:.1} / 右下 {:.1}",
        stats_lit.coverage * 100.0,
        stats_lit.mean,
        stats_lit.top_left,
        stats_lit.bottom_right
    );

    if stats_lit.coverage < 0.02 {
        return Err(geom23_gpu::GpuError::Unsupported(
            "覆盖不足 2%：几何没上屏（看顶点取数/索引/剔除方向）",
        ));
    }
    if stats_lit.mean - stats_dark.mean < 8.0 {
        return Err(geom23_gpu::GpuError::Unsupported(
            "两档环境光的平均亮度差不足 8/255：推送常量没进着色器",
        ));
    }
    if stats_lit.top_left <= stats_lit.bottom_right {
        return Err(geom23_gpu::GpuError::Unsupported(
            "朝光面不比背光面亮：光照方向或法线取数方向反了",
        ));
    }
    println!("scene: 三条判据全过 · 几何上屏 / 推送常量生效 / 兰伯特方向正确");
    Ok(())
}

/// `--stage depth`：深度轴最小判据——两颗球，近红远蓝，远球投影更大。
///
/// 判据二值可读：**画面里必须看得见红**（近球把远球挡住）。整片蓝 = 深度测试没参与，
/// 变成「谁后提交谁盖谁」。提交顺序故意「先近后远」：没有深度测试时远球必盖近球。
fn depth_axis(
    presenter: &mut geom23_gpu::presenter::Presenter,
) -> core::result::Result<(), geom23_gpu::GpuError> {
    use geom23_core::math::{Mat4, Perspective, Quat, Vec3};
    use geom23_gpu::scene::{PushConstants, SceneInstance, SceneMesh};

    let info = presenter.swapchain_info();
    let aspect = info.extent.0 as f32 / info.extent.1 as f32;

    let (positions, normals, indices) = uv_sphere(48, 24);
    let mesh = SceneMesh {
        positions: &positions,
        normals: &normals,
        indices: &indices,
    };
    mesh.validate()
        .map_err(|why| geom23_gpu::GpuError::Unsupported(why))?;

    // 相机在 +Z、距离 6；投影用 core 的 0..1 深度口径（Vulkan），Y 在 CPU 侧翻。
    let perspective = Perspective::new(core::f32::consts::FRAC_PI_3, aspect, 0.1, 100.0);
    let view = Mat4::look_at_rh(
        Vec3::new(0.0, 0.0, 6.0),
        Vec3::ZERO,
        Vec3::new(0.0, 1.0, 0.0),
    );
    let flip_y = Mat4::from_cols(
        [1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    );
    let vp = flip_y * perspective.to_mat4() * view;
    let light = Vec3::new(0.0, 0.0, 1.0);

    // 近球：半径 1、距相机 6（半角 ≈ 9.5°）。远球：半径 4、距相机 12（半角 ≈ 18.4°），
    // 投影完全包住近球。提交顺序「先近后远」——没有深度测试时后画的远球会把近球整片盖掉。
    let mut instances = Vec::new();
    for (center, radius, rgba) in [
        (Vec3::new(0.0, 0.0, 0.0), 1.0f32, [0.90f32, 0.10, 0.10, 1.0]),
        (Vec3::new(0.0, 0.0, -6.0), 4.0f32, [0.10f32, 0.20, 0.90, 1.0]),
    ] {
        let model = Mat4::from_trs(center, Quat::IDENTITY, Vec3::splat(radius));
        let mvp = vp * model;
        // deepseek发现问题-20161215：问题 3，模型矩阵只有等比缩放 + 平移，法线矩阵等于
        // `scale(1/r)` 的三行；按 `transpose(inverse(3×3))` 直接算出来，别图省事填单位阵
        //（那样法线长度差 r 倍，虽然归一化后看不出来，但这一档就是用来对矩阵的）。
        let nm = geom23_core::math::Mat3::normal_matrix(&model);
        let mc = &model.cols;
        let nc = &nm.cols;
        let model_rows = [
            [mc[0][0], mc[1][0], mc[2][0], mc[3][0]],
            [mc[0][1], mc[1][1], mc[2][1], mc[3][1]],
            [mc[0][2], mc[1][2], mc[2][2], mc[3][2]],
        ];
        let nmat_rows = [
            [nc[0][0], nc[1][0], nc[2][0], 0.0],
            [nc[0][1], nc[1][1], nc[2][1], 0.0],
            [nc[0][2], nc[1][2], nc[2][2], 0.0],
        ];
        instances.push(SceneInstance {
            push: PushConstants {
                mvp: mvp.cols.concat().try_into().expect("4 列 × 4 = 16 个 f32"),
                light: [light.x, light.y, light.z, 0.7],
                base: rgba,
                params: [0.7, 1.0, 1.0, 1.0],
                extra: [1.0, 0.0, 0.0, 0.0],
                anim: [0.0; 4],
                model: model_rows,
                nmat: nmat_rows,
                // `a = 0`：不开方向环境项（探针只比材质球）。
                sky: [0.0; 4],
            },
            first_index: 0,
            index_count: indices.len() as u32,
            vertex_offset: 0,
            // 材质球探针：单面（USD `doubleSided` 缺省 false，§27.3）。
            two_sided: false,
            specular_color: [0.5; 3],
        });
    }

    let clear = [0x1a as f32 / 255.0, 0x1a as f32 / 255.0, 0x20 as f32 / 255.0, 1.0];
    let mut pixels = Vec::new();
    presenter.draw_scene_capture(clear, &mesh, &instances, &mut pixels)?;

    let (width, height) = (info.extent.0 as usize, info.extent.1 as usize);
    if pixels.len() != width * height * 4 {
        return Err(geom23_gpu::GpuError::Unsupported("读回字节数与交换链尺寸不符"));
    }

    let mut red = 0usize;
    let mut blue = 0usize;
    for px in pixels.chunks_exact(4) {
        // 交换链是 B8G8R8A8：0 = B、1 = G、2 = R。
        let b = i32::from(px[0]);
        let r = i32::from(px[2]);
        if r > 40 && r - b > 25 {
            red += 1;
        } else if b > 40 && b - r > 25 {
            blue += 1;
        }
    }
    let center = ((height / 2) * width + width / 2) * 4;
    let c = &pixels[center..center + 4];
    println!(
        "depth: 交换链 {width}x{height} · 中心像素 BGR=({},{},{}) · 红 {red} px · 蓝 {blue} px",
        c[0], c[1], c[2]
    );
    if red == 0 {
        return Err(geom23_gpu::GpuError::Unsupported(
            "看不见近处的红球：深度测试没参与（远盖近）",
        ));
    }
    println!("depth: 判据通过 · 近球遮住远球（红 {red} px · 蓝环 {blue} px）");
    Ok(())
}

/// `--stage gpu-scene|gles-scene`：走渲染契约本身（`GpuViewport`），与 CPU 参考逐像素对齐。
///
/// 判据同时看三件事：
/// 1. `RenderOutcome::triangles` = 场景真实提交的面数（`indices/3`），不是写死的 1；
/// 2. 画面覆盖 > 2%（几何真上屏）；
/// 3. 与 `SoftViewport` 同参数渲染的结果**平均绝对差 < 12/255**——这条把「GPU 画了，
///    但画的是别的东西」也一起兜住：两档的公式是同一式，差得远就说明有一边没按公式走。
fn viewport_scene_smoke(
    hwnd: isize,
    w_px: u32,
    h_px: u32,
    pref: geom23_render::GpuApi,
) -> core::result::Result<(), String> {
    use geom23_core::math::{color::Color, Mat4, Perspective, Quat, Vec3, Viewport};
    use geom23_render::light::{Distant, Light};
    use geom23_render::pipeline::{RenderFrame, SceneItem, TargetRef, ViewportRenderer};
    use geom23_render::soft::{MeshView, SoftTarget, SoftViewport};
    use geom23_render::{Camera, GpuViewport};

    let (positions, normals, indices) = uv_sphere(32, 16);
    let mesh = MeshView::new(&positions, &normals, &indices);
    let aspect = w_px as f32 / h_px.max(1) as f32;
    let perspective = Perspective::new(core::f32::consts::FRAC_PI_3, aspect, 0.1, 100.0);
    let camera = Camera::from_look_at(
        Vec3::new(0.0, 0.0, 3.2),
        Vec3::ZERO,
        Vec3::new(0.0, 1.0, 0.0),
        &perspective,
    );
    let base = Color::from_hex(0xD96B33);
    let light = Light::Distant(Distant::new(
        Vec3::new(-0.4, 0.6, 0.7).normalized(),
        Color::WHITE,
        0.85,
    ));
    let scene = [
        SceneItem {
            mesh,
            model: Mat4::IDENTITY,
            selected: false,
            surface: Default::default(),
        },
        // deepseek发现问题-20161215：问题 3 的回归用例——「旋转 30° + 非等比缩放 (0.7, 0.35, 0.9)」。
        // 旧版三个方向不在同一空间：法线留在模型空间、灯向是世界空间，这一颗会整片偏暗；
        // 法线矩阵也用了 `from_mat4`（不是逆转置），椭球上的明暗分界会明显歪。现在 CPU 与
        // GPU 都走世界空间 + 逆转置，逐像素差应当仍在这一档的 12/255 门槛内。
        SceneItem {
            mesh,
            model: Mat4::from_trs(
                Vec3::new(1.05, 0.15, 0.10),
                Quat::from_axis_angle(Vec3::new(0.3, 1.0, 0.2).normalized(), 0.5236),
                Vec3::new(0.70, 0.35, 0.90),
            ),
            selected: false,
            surface: Default::default(),
        },
        // 再一颗「绕 Y 转 60°、只压扁 Y」：纯非等比 + 大旋转，法线矩阵错一点就看得见。
        SceneItem {
            mesh,
            model: Mat4::from_trs(
                Vec3::new(-1.10, -0.20, -0.20),
                Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), 1.0472),
                Vec3::new(0.60, 0.28, 0.60),
            ),
            selected: false,
            surface: Default::default(),
        },
    ];
    let viewport = Viewport::full(w_px, h_px);
    let mut gpu = GpuViewport::new(w_px, h_px);
    gpu.set_preferred(pref);
    gpu.set_native(hwnd, w_px, h_px);
    gpu.set_lights(&[light]);
    // 三个实例各一份基色（问题 3 的两颗变换过的球也要有基色，否则 `base_for` 会兜到底色）。
    let bases = [base, Color::from_hex(0x4FA3D9), Color::from_hex(0xD9C24F)];
    gpu.set_bases(&bases);

    // 两档环境光各出一帧：`RenderOutcome` 走 `render`（真上屏），像素走 `capture`。
    let mut frames = Vec::new();
    for ambient in [0.0f32, 0.6] {
        // USD规范要求：环境照明由灯表里的 `DomeLight` 提供（§10.4），不再有标量 `set_ambient`。
        let dome = Light::Dome(geom23_render::light::Dome::new(Color::WHITE, ambient));
        gpu.set_lights(&[light, dome]);
        let mut dummy = SoftTarget::new(1, 1);
        let outcome = gpu.render(RenderFrame {
            target: TargetRef::Soft(&mut dummy),
            camera: &camera,
            viewport,
            scale: 1.0,
            scene: &scene,
            batch: None,
        });
        let mut dummy = SoftTarget::new(1, 1);
        let captured = gpu.capture(RenderFrame {
            target: TargetRef::Soft(&mut dummy),
            camera: &camera,
            viewport,
            scale: 1.0,
            scene: &scene,
            batch: None,
        });
        let (cw, ch, rgba) = match captured {
            Some(triple) => triple,
            None => {
                return Err(format!(
                    "GPU 视口读回失败（环境光 {ambient:.1} · 后端 {:?} · 错误 {:?}）",
                    gpu.backend_name(),
                    gpu.last_error()
                ));
            }
        };
        frames.push((ambient, outcome, cw, ch, rgba));
    }

    let backend = gpu.backend_name().unwrap_or("?").to_string();
    println!(
        "viewport: 后端 {backend} · 网格 {} 顶点 / {} 下标 · 相机 60° eye(0,0,3.2)",
        positions.len(),
        indices.len()
    );
    let expected_faces = indices.len() / 3 * scene.len();
    for (ambient, outcome, cw, ch, rgba) in &frames {
        // `pixel_stats` 吃 BGRA：把 RGBA 的 R/B 换回来（画面统计口径与 `--stage scene` 一致）。
        let mut bgra = rgba.clone();
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let stats = pixel_stats(&bgra, *cw as usize, *ch as usize, bgra_of([0.0627, 0.0784, 0.0941, 1.0]));
        println!(
            "viewport: 环境光 {ambient:.1} → 提交三角形 {} · 覆盖 {:.2}% · 平均亮度 {:.1} · 左上 {:.1} / 右下 {:.1}",
            outcome.triangles,
            stats.coverage * 100.0,
            stats.mean,
            stats.top_left,
            stats.bottom_right
        );
        if outcome.triangles != expected_faces {
            return Err(format!(
                "提交三角形 {} ≠ 场景面数 {expected_faces}（`RenderOutcome::triangles` 口径错）",
                outcome.triangles
            ));
        }
        if stats.coverage < 0.02 {
            return Err(format!("环境光 {ambient:.1} 覆盖不足 2%：几何没上屏"));
        }
    }
    // CPU 参考：同一份场景、同一组参数，走 `SoftViewport`。
    let mut cpu = SoftViewport::new(w_px, h_px);
    cpu.set_lights(vec![
        light,
        Light::Dome(geom23_render::light::Dome::new(Color::WHITE, 0.0)),
    ]);
    cpu.set_bases(bases.to_vec());
    let mut dummy = SoftTarget::new(1, 1);
    let cpu_outcome = cpu.render(RenderFrame {
        target: TargetRef::Soft(&mut dummy),
        camera: &camera,
        viewport,
        scale: 1.0,
        scene: &scene,
        batch: None,
    });
    let (cw, ch, pixels) = cpu.surface().ok_or_else(|| "CPU 参考没有像素".to_string())?;
    let (gw, gh, rgba) = (&frames[0].2, &frames[0].3, &frames[0].4);
    if (*gw, *gh) != (cw, ch) {
        return Err(format!("尺寸不一致：GPU {gw}x{gh} vs CPU {cw}x{ch}"));
    }

    let mut sum_abs = 0.0f64;
    let mut over16 = 0usize;
    let mut compared = 0usize;
    for index in 0..(cw as usize * ch as usize) {
        let packed = pixels[index];
        let cpu_rgb = [
            ((packed >> 16) & 0xFF) as i32,
            ((packed >> 8) & 0xFF) as i32,
            (packed & 0xFF) as i32,
        ];
        let at = index * 4;
        let gpu_rgb = [rgba[at] as i32, rgba[at + 1] as i32, rgba[at + 2] as i32];
        let d = (0..3)
            .map(|c| (gpu_rgb[c] - cpu_rgb[c]).abs())
            .max()
            .unwrap_or(0);
        sum_abs += d as f64;
        if d > 16 {
            over16 += 1;
        }
        compared += 1;
    }
    let mean_abs = sum_abs / compared.max(1) as f64;
    println!(
        "viewport: CPU 参考 提交三角形 {} · 与 GPU 逐像素差 平均 {:.2}/255 · 超 16 的像素 {:.2}%",
        cpu_outcome.triangles,
        mean_abs,
        over16 as f64 * 100.0 / compared.max(1) as f64
    );
    if mean_abs > 12.0 {
        return Err(format!(
            "与 CPU 参考平均差 {mean_abs:.2}/255 > 12：两档公式或参数没对齐"
        ));
    }
    println!("viewport: 判据全过 · 面数一致 / 几何上屏 / 与 CPU 参考同式");
    Ok(())
}

/// 单位球（UV 球）：位置与法线同一组数，`indices` 每 3 个一组。
fn uv_sphere(segments: u32, rings: u32) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>) {
    let mut positions = Vec::new();
    for ring in 0..=rings {
        let v = ring as f32 / rings as f32;
        let phi = v * core::f32::consts::PI;
        let (sin_phi, cos_phi) = phi.sin_cos();
        for segment in 0..=segments {
            let u = segment as f32 / segments as f32;
            let theta = u * core::f32::consts::TAU;
            let (sin_theta, cos_theta) = theta.sin_cos();
            positions.push([
                sin_phi * cos_theta,
                cos_phi,
                sin_phi * sin_theta,
            ]);
        }
    }
    let normals = positions.clone();
    let stride = segments + 1;
    let mut indices = Vec::new();
    for ring in 0..rings {
        for segment in 0..segments {
            let a = ring * stride + segment;
            let b = a + stride;
            // 逆时针（从球外看）：与 `front_face = CLOCKWISE`（Y 取反后）配合剔背面。
            indices.extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    (positions, normals, indices)
}

/// 读回缓冲里的清色字节（`B8G8R8A8` 在内存里的顺序是 B、G、R、A）。
fn bgra_of(clear: [f32; 4]) -> [u8; 4] {
    let to_byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [to_byte(clear[2]), to_byte(clear[1]), to_byte(clear[0]), to_byte(clear[3])]
}

/// 一帧的粗统计：覆盖率、非底色像素的平均亮度、左上/右下两象限的平均亮度。
struct PixelStats {
    coverage: f32,
    mean: f32,
    top_left: f32,
    bottom_right: f32,
}

fn pixel_stats(pixels: &[u8], width: usize, height: usize, background: [u8; 4]) -> PixelStats {
    let mut covered = 0usize;
    let mut sum = 0.0f64;
    let (mut tl_sum, mut tl_count) = (0.0f64, 0usize);
    let (mut br_sum, mut br_count) = (0.0f64, 0usize);
    for y in 0..height {
        for x in 0..width {
            let at = (y * width + x) * 4;
            let texel = [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]];
            if texel == background {
                continue;
            }
            // 亮度按 BT.601 权重，B/G/R 的字节顺序反着取回 R/G/B。
            let luma = 0.299 * texel[2] as f64 + 0.587 * texel[1] as f64 + 0.114 * texel[0] as f64;
            covered += 1;
            sum += luma;
            if x < width / 2 && y < height / 2 {
                tl_sum += luma;
                tl_count += 1;
            } else if x >= width / 2 && y >= height / 2 {
                br_sum += luma;
                br_count += 1;
            }
        }
    }
    let mean = if covered == 0 { 0.0 } else { sum / covered as f64 };
    let top_left = if tl_count == 0 { 0.0 } else { tl_sum / tl_count as f64 };
    let bottom_right = if br_count == 0 { 0.0 } else { br_sum / br_count as f64 };
    PixelStats {
        coverage: covered as f32 / (width * height) as f32,
        mean: mean as f32,
        top_left: top_left as f32,
        bottom_right: bottom_right as f32,
    }
}

/// `--stage buffer` 的实测：建缓冲 → 写入斜坡 → 立即读回 → 逐位比对。
fn buffer_roundtrip(
    presenter: &geom23_gpu::presenter::Presenter,
) -> core::result::Result<(), geom23_gpu::GpuError> {
    use geom23_gpu::buffer::{Buffer, BufferDesc, BufferUsage, MemoryUsage};

    const COUNT: usize = 256;
    let desc = BufferDesc::new(
        (COUNT * core::mem::size_of::<f32>()) as u64,
        BufferUsage::STORAGE
            .union(BufferUsage::TRANSFER_SRC)
            .union(BufferUsage::TRANSFER_DST),
        MemoryUsage::CpuToGpu,
    )
    .with_label("probe-buffer");

    let mut buffer = Buffer::create(presenter.device(), desc)?;
    println!(
        "buffer: 建好 · 逻辑 {} B · 分配 {} B · 持久映射 {}",
        buffer.size(),
        buffer.allocation_size(),
        if buffer.is_mapped() { "是" } else { "否" },
    );

    let source: Vec<f32> = (0..COUNT).map(|i| i as f32 * 0.5 - 7.25).collect();
    buffer.write(0, &source)?;

    let mut readback = vec![0.0f32; COUNT];
    buffer.read(0, &mut readback)?;

    let diff = source
        .iter()
        .zip(&readback)
        .filter(|(written, read)| written.to_bits() != read.to_bits())
        .count();
    buffer.destroy();
    if diff != 0 {
        return Err(geom23_gpu::GpuError::Unsupported(
            "缓冲读回与写入不一致（CPU↔显存通路没通）",
        ));
    }
    println!("buffer: 读回 {COUNT} 个 f32 · 逐位相等 · 差异 0（含 flush / invalidate 路径）");
    Ok(())
}

/// `--stage compute` 的实测：派发一次内核，读回结果与 CPU 逐位比对。
///
/// 链路是完整的 compute 六件：`ShaderModule` → `DescriptorSetLayout` → `DescriptorPool/Set`
/// （两个 SSBO）→ `PipelineLayout` → `ComputePipeline` → `begin / barrier / bind / dispatch /
/// barrier / end` → `submit` → `fence.wait` → `read`。
///
/// 内核与 CPU 都算 `y = x * 2 + 1`：这个式子在 `|x| < 2^23` 内**逐位可复现**，
/// 所以判据用「不相等个数 = 0」，不用容差——容差会把「算错了」和「精度差」混成一件事。
/// 生成器自检：把 `spirv.py` 出的两条内核各跑一遍，与 CPU 逐位比对。
///
/// 判据两条（都要求「不相等个数 = 0」）：
/// 1. `selfcheck`：`out[i] = in[i] * 2 + 1`，`in` 是 256 个斜坡值；
/// 2. `loopcheck`：`out[0] = Σ_{i<8} 0.5i (+1 当 in[0] > 0)`、`out[1] = sqrt(16)`。
///
/// 1 错 = 类型/常量/索引写错；2 错 = 控制流（`if_` / `loop`）或扩展集写错。分开跑是因为
/// 控制流写错在 AMD 上是**崩进程**，混在一条内核里就没法判断是哪一半先坏。
fn builder_smoke(device: &geom23_gpu::device::Device) -> core::result::Result<(), geom23_gpu::GpuError> {
    use geom23_gpu::compute::{groups_for, ComputeJob};
    use geom23_gpu::shader::{COMPUTE_LOOPCHECK_SPV, COMPUTE_SELFCHECK_SPV};

    const COUNT: usize = 256;
    const GROUP: u32 = 64;

    let words: Vec<u32> = COMPUTE_SELFCHECK_SPV
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().expect("4 字节")))
        .collect();
    println!("builder: selfcheck.spv {} 字", words.len());
    let input: Vec<f32> = (0..COUNT).map(|i| i as f32 * 0.25 - 31.0).collect();
    let mut job = ComputeJob::new(
        device,
        &words,
        (COUNT * 4) as u64,
        (COUNT * 4) as u64,
        "main",
    )?;
    let out = job.run(device, &input, groups_for(COUNT, GROUP))?;
    job.destroy();
    let bad = input
        .iter()
        .zip(&out)
        .filter(|(x, y)| (**x * 2.0 + 1.0).to_bits() != y.to_bits())
        .count();
    // 尾巴上那几位：上面 `zip` 只比到 `input` 长度，输出长度也要对得上。
    if bad != 0 || out.len() != COUNT {
        return Err(geom23_gpu::GpuError::Unsupported(
            "生成器内核 selfcheck 与 CPU 不一致（类型/常量/SSBO 索引写错）",
        ));
    }
    println!("builder: selfcheck 读回 {COUNT} 个 f32 · 与 CPU 逐位一致 · 不一致 0");

    let words2: Vec<u32> = COMPUTE_LOOPCHECK_SPV
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().expect("4 字节")))
        .collect();
    println!("builder: loopcheck.spv {} 字", words2.len());
    let mut job2 = ComputeJob::new(device, &words2, 8, 8, "main")?;
    let probe_in = [3.0f32, 0.0];
    let out2 = job2.run(device, &probe_in, (1, 1, 1))?;
    job2.destroy();
    // 循环 8 次：0.5 * (0+1+…+7) = 14.0；in[0] > 0 → +1 = 15.0；sqrt(16) = 4.0。
    let want = [15.0f32, 4.0];
    let mismatch = out2
        .iter()
        .take(2)
        .zip(&want)
        .filter(|(got, expect)| (**got - **expect).abs() > 1.0e-6)
        .count();
    if mismatch != 0 {
        return Err(geom23_gpu::GpuError::Unsupported(
            "生成器内核 loopcheck 与 CPU 不一致（循环/条件/扩展集写错）",
        ));
    }
    println!(
        "builder: loopcheck 读回 [{:.1}, {:.1}] · 期望 [{:.1}, {:.1}] · 循环 + 条件 + sqrt 全对",
        out2[0], out2[1], want[0], want[1]
    );

    // 第二个输入（in[0] <= 0）不该 +1：这条证明条件块真在生效，而不是恒走 yes 分支。
    let mut job3 = ComputeJob::new(device, &words2, 8, 8, "main")?;
    let out3 = job3.run(device, &[-1.0f32, 0.0], (1, 1, 1))?;
    job3.destroy();
    if (out3[0] - 14.0).abs() > 1.0e-6 {
        return Err(geom23_gpu::GpuError::Unsupported(
            "条件块恒为真（in[0] < 0 时不该加 1）",
        ));
    }
    println!("builder: loopcheck 反例 [{:.1}] · 期望 [14.0] · 条件块确实分叉", out3[0]);
    Ok(())
}

fn compute_smoke(
    presenter: &geom23_gpu::presenter::Presenter,
) -> core::result::Result<(), geom23_gpu::GpuError> {
    use geom23_gpu::buffer::{Buffer, BufferDesc, BufferUsage, MemoryUsage};
    use geom23_gpu::command::CommandPool;
    use geom23_gpu::descriptor::{BindingDesc, DescriptorKind, DescriptorPool, DescriptorSetLayout};
    use geom23_gpu::ffi::vulkan::{
        VK_ACCESS_HOST_READ_BIT, VK_ACCESS_HOST_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT,
        VK_ACCESS_SHADER_WRITE_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
        VK_PIPELINE_STAGE_HOST_BIT, VK_WHOLE_SIZE,
    };
    use geom23_gpu::pipeline::{ComputePipeline, PipelineLayout};
    use geom23_gpu::shader::{ShaderModule, COMPUTE_GRADIENT_SPV};
    use geom23_gpu::sync::Fence;

    const COUNT: usize = 256;
    const GROUP: u32 = 64;
    const BYTES: u64 = (COUNT * core::mem::size_of::<f32>()) as u64;

    let device = presenter.device();
    if !device.supports_compute() {
        return Err(geom23_gpu::GpuError::Unsupported(
            "这个设备的图形队列族没有 COMPUTE_BIT，compute 这一档必须落 CPU",
        ));
    }

    let mut src = Buffer::create(
        device,
        BufferDesc::new(BYTES, BufferUsage::STORAGE, MemoryUsage::CpuToGpu).with_label("compute-src"),
    )?;
    let dst = Buffer::create(
        device,
        BufferDesc::new(BYTES, BufferUsage::STORAGE, MemoryUsage::CpuToGpu).with_label("compute-dst"),
    )?;

    let input: Vec<f32> = (0..COUNT).map(|i| (i as f32) * 0.25 - 31.0).collect();
    src.write(0, &input)?;
    println!("compute: 输入 {COUNT} 个 f32 已写入 src");

    let layout = DescriptorSetLayout::create(
        device,
        &[
            BindingDesc::one(0, DescriptorKind::StorageBuffer),
            BindingDesc::one(1, DescriptorKind::StorageBuffer),
        ],
    )?;
    println!("compute: 描述符布局就绪");
    let pool = DescriptorPool::create(device, 1, &[(DescriptorKind::StorageBuffer, 2)])?;
    let set = pool.allocate(&layout)?;
    set.write_whole_buffer(0, src.handle());
    set.write_whole_buffer(1, dst.handle());
    println!("compute: 描述符集就绪（binding 0/1 已绑 src/dst）");

    let pipeline_layout = PipelineLayout::create(device, &[&layout])?;
    println!("compute: 管线布局就绪");
    let words: Vec<u32> = COMPUTE_GRADIENT_SPV
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().expect("4 字节")))
        .collect();
    let module = ShaderModule::create(device, &words)?;
    println!("compute: 着色器模块就绪（{} 字）", words.len());
    let pipeline = ComputePipeline::create(device, &pipeline_layout, &module, "main")?;
    println!("compute: 计算管线就绪");
    module.destroy();
    println!(
        "compute: 管线就绪 · SPIR-V {} 字 · 工作组 {GROUP} · 派发 {}",
        words.len(),
        COUNT as u32 / GROUP
    );

    let command_pool = CommandPool::create(device)?;
    let cmd = command_pool.allocate(device)?;
    cmd.begin()?;
    // 上传 → 计算：主机写在提交前完成，这里是「谁写的（HOST_WRITE）→ 谁读的（SHADER_READ）」。
    cmd.barrier_buffer(
        src.handle(),
        0,
        VK_WHOLE_SIZE,
        VK_PIPELINE_STAGE_HOST_BIT,
        VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
        VK_ACCESS_HOST_WRITE_BIT,
        VK_ACCESS_SHADER_READ_BIT,
    );
    cmd.bind_compute_pipeline(pipeline.handle());
    cmd.bind_descriptor_set(pipeline_layout.handle(), set.handle());
    cmd.dispatch((COUNT as u32 / GROUP, 1, 1));
    // 计算 → 回读：不插这条屏障，主机可能读到计算前的值（独显上才复现）。
    cmd.barrier_buffer(
        dst.handle(),
        0,
        VK_WHOLE_SIZE,
        VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
        VK_PIPELINE_STAGE_HOST_BIT,
        VK_ACCESS_SHADER_WRITE_BIT,
        VK_ACCESS_HOST_READ_BIT,
    );
    cmd.end()?;

    let fence = Fence::create(device, false)?;
    device.submit(&[cmd.handle()], None, 0, None, Some(&fence))?;
    fence.wait()?;

    let mut output = vec![0.0f32; COUNT];
    dst.read(0, &mut output)?;

    let mismatches = input
        .iter()
        .zip(&output)
        .filter(|(x, y)| (**x * 2.0 + 1.0).to_bits() != y.to_bits())
        .count();

    // 收尾一律逆序：命令缓冲 → 池 → 栅栏 → 管线 → 布局 → 描述符 → 缓冲。
    cmd.free();
    command_pool.destroy();
    fence.destroy();
    pipeline.destroy();
    pipeline_layout.destroy();
    pool.destroy();
    layout.destroy();
    src.destroy();
    dst.destroy();

    if mismatches != 0 {
        return Err(geom23_gpu::GpuError::Unsupported(
            "GPU 计算结果与 CPU 不一致（compute 通路没通）",
        ));
    }
    println!("compute: 读回 {COUNT} 个 f32 · 与 CPU 逐位一致 · 不一致 0");
    Ok(())
}

/// `--stage anim`：动画 S1 的 GPU 求值通道 vs `geom23-anim` 的 CPU 求值。
///
/// 验收口径（`02` §12.8 纪律 2）：同一份通道数据集、同一个 `t`，两条路误差 < 1e-5。
/// 三组规模（跨 64 的边界）各跑一次，最小值/最大值/误差同时打印，便于看尾块保护有没有生效。
fn anim_smoke(
    presenter: &geom23_gpu::presenter::Presenter,
) -> core::result::Result<(), geom23_gpu::GpuError> {
    use geom23_anim::AnimBank;
    use geom23_anim::channel::Wave;
    use geom23_gpu::anim_eval::AnimEvalJob;

    let device = presenter.device();
    if !device.supports_compute() {
        return Err(geom23_gpu::GpuError::Unsupported(
            "这个设备的图形队列族没有 COMPUTE_BIT，anim 这一档必须落 CPU",
        ));
    }

    /// 误差上限：`02` §12.8 纪律 2 定的跨后端互换阈值。
    const TOLERANCE: f32 = 1e-5;

    let mut worst = 0.0f32;
    for nodes in [64usize, 65, 1000] {
        // 每条轴用不同相位/角速度，避免「全零通也能对上」的假绿。
        let mut parts = Vec::with_capacity(nodes);
        for i in 0..nodes {
            let k = i as f32 * 0.017;
            parts.push((k * 0.5 - 1.0, 0.2 + k.sin().abs(), 0.3 + (k * 0.7).fract(), k * 1.3));
        }
        let wave = Wave::from_parts(&parts);
        // y 轴留常量、z 轴也用同一组：三轴都能求，其中一支是「幅度 0」的静态路径。
        let mut bank = AnimBank::new(nodes);
        bank.set_translation_waves(
            &Wave::from_parts(&parts),
            &Wave::from_parts(
                &parts.iter().map(|(o, _, _, _)| (*o * 0.25, 0.0, 0.0, 0.0)).collect::<Vec<_>>(),
            ),
            &wave,
        );
        let t = 1.75f32;
        let pack = match bank.pack_eval(t) {
            Some(pack) => pack,
            None => {
                return Err(geom23_gpu::GpuError::Unsupported(
                    "全正弦通道竟然打包失败（pack_eval 契约被破坏）",
                ));
            }
        };

        // CPU 参考：同一个 `sample`，只换求值位置。
        bank.sample(t);
        let cpu: [Vec<f32>; 3] = [
            bank.buffer().pos_x.clone(),
            bank.buffer().pos_y.clone(),
            bank.buffer().pos_z.clone(),
        ];

        let mut job = AnimEvalJob::new(device, nodes)?;
        let pos = job.run(device, pack.data())?;
        job.destroy();

        let mut step = 0.0f32;
        for axis in 0..3 {
            let got = geom23_gpu::anim_eval::unpack_axis(&pos, nodes, axis)
                .expect("输出长度由 run 保证");
            for (i, g) in got.iter().enumerate() {
                let d = (g - cpu[axis][i]).abs();
                if d > step {
                    step = d;
                }
            }
        }
        println!(
            "anim: {nodes} 节点 · 输出 {} 个 f32 · 与 CPU 求值最大误差 {step:.3e}",
            pos.len()
        );
        if step > worst {
            worst = step;
        }
        if step > TOLERANCE {
            return Err(geom23_gpu::GpuError::Unsupported(
                "GPU 动画求值与 CPU 求值超差（anim 通路没通）",
            ));
        }
        // 顺手确认静态轴没有被 GPU 算歪：y 轴幅度为 0，结果必须等于偏置。
        let off = &pack.data()
            [geom23_anim::eval::channel_offset(nodes, 1, 0)..][..nodes];
        let y = geom23_gpu::anim_eval::unpack_axis(&pos, nodes, 1).expect("y 轴");
        let y_bad = y
            .iter()
            .zip(off)
            .filter(|(g, o)| (**g - **o).abs() > TOLERANCE)
            .count();
        if y_bad != 0 {
            return Err(geom23_gpu::GpuError::Unsupported(
                "静态轴（幅度 0）在 GPU 上没落成常量",
            ));
        }
    }
    println!("anim: 全部规模最大误差 {worst:.3e}（阈值 {TOLERANCE:.0e}）· GPU 求值通道可用");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(opts) => opts,
        Err(text) => {
            // `--help` 与参数错误走同一条出口：参数错误时退出码 2。
            let is_help = args.iter().any(|a| a == "--help" || a == "-h");
            eprintln!("{text}");
            return if is_help { ExitCode::SUCCESS } else { ExitCode::from(2) };
        }
    };

    // clear 阶段要多出几帧（每帧一次 acquire→clear→submit→present）；其余阶段一帧就够。
    // `--frames` 给了就以它为准（截窗取证时给个大值，窗口才留得住）。
    let default_frames = if matches!(opts.stage, Stage::Clear | Stage::Triangle | Stage::Gles) {
        CLEAR_FRAMES
    } else if opts.stage == Stage::Buffer {
        1
    } else {
        2
    };
    let frames = opts.frames.unwrap_or(default_frames);
    let config = EngineConfig::new(&opts.title, opts.width, opts.height).with_max_frames(frames);
    // 画面由 GPU 自己上屏：平台层的 BitBlt 必须关，否则 GPU 的帧被 GDI 盖掉。
    let config = if matches!(opts.stage, Stage::Clear | Stage::Triangle | Stage::Gles) {
        println!(
            "{}: 平台侧 cpu_present=false（BitBlt 关：这一路的像素只可能来自 GPU 交换链，vulkan / gles 都一样）",
            opts.stage.name()
        );
        config.without_cpu_present()
    } else {
        config
    };
    let failed = Rc::new(Cell::new(false));
    let failed_in_probe = Rc::clone(&failed);
    let probe = Probe {
        stage: opts.stage,
        done: false,
        presenter: None,
        gles: None,
        frame_no: 0,
        frames,
        failed: failed_in_probe,
    };
    let outcome = geom23_engine::runner::run(config, probe);
    if let Err(err) = outcome {
        eprintln!("gpu_probe: {err}");
        return ExitCode::FAILURE;
    }
    if failed.get() {
        // GPU 失败态：非零退出、不回落 CPU（本进程一帧软光栅都没跑）。
        eprintln!("gpu_probe: GPU 上屏失败，按失败退出（不回落 CPU）");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}











