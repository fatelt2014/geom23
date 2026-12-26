// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：上屏者：把窗口句柄变成真正上屏的一帧。
//! 参数和返回：GpuPresenter::for_window 建链；清一帧、提交、呈现、resize。
//! 一般用法：每帧末尾调一次呈现，窗口尺寸变化时先 resize。
//! 用在案例：3D 案例 的每帧上屏

use std::ffi::c_void;
use std::ptr;

use crate::native::NativeHandle;

use crate::GpuError;
use crate::adapter::DeviceKind;
use crate::command::{CommandBuffer, CommandPool};
use crate::device::Device;
use crate::ffi::vulkan::{
  VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, VK_ACCESS_MEMORY_READ_BIT, VK_ACCESS_TRANSFER_READ_BIT,
  VK_ACCESS_TRANSFER_WRITE_BIT, VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
  VK_IMAGE_LAYOUT_UNDEFINED, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
  VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
};
use crate::instance::Instance;
use crate::surface::Surface;
use crate::swapchain::{Swapchain, SwapchainInfo};
use crate::sync::{FrameSync, MAX_FRAMES_IN_FLIGHT};

/// 窗口上屏者（一条完整的 GPU 呈现链）。
///
/// 生命周期：`for_window` 建、`destroy` 收；中间可反复 `clear_frame` / `resize`。
/// **不要 `Drop`**：销毁顺序（缓冲先于池、池先于交换链、交换链先于 surface、surface 先于设备、
/// 设备先于实例）只有 [`GpuPresenter::destroy`] 一处说了算。
pub struct GpuPresenter {
  instance: Instance,
  device: Device,
  surface: Surface,
  /// `Option` 只是为了让 `resize` 能把旧链按值交给 `Swapchain::destroy`（它按值收）；
  /// 除了 `resize` 的两个瞬间，这里恒为 `Some`。
  swapchain: Option<Swapchain>,
  pool: CommandPool,
  /// 每帧槽一条主命令缓冲；槽数 = [`MAX_FRAMES_IN_FLIGHT`]，与 [`Self::frames`] 同下标。
  cmds: Vec<CommandBuffer>,
  /// 每帧槽一套 acquire/render 信号量与完成围栏；槽数 = [`MAX_FRAMES_IN_FLIGHT`]。
  frames: Vec<FrameSync>,
  /// 帧槽轮转计数（单调递增）；当前槽 = 它对 [`MAX_FRAMES_IN_FLIGHT`] 取模。
  ///
  /// 只在一次提交成功后递增：acquire 失败或录制中途出错时不前进，重试仍用同一槽，
  /// 而该槽围栏在 acquire 成功前不会被 reset，故不会留下「已复位未提交」的围栏。
  frameCursor: u64,
  /// 管线缓存：**一份**，`resize` 拆掉 pass 之后重建管线时继续用它。
  ///
  /// 为什么值得单独持有：拖动窗口边缘会连续 `resize`，每次都要重编两条管线；
  /// 有这份缓存时第二次建同样的状态组合直接命中驱动侧产物。寿命必须长于所有管线。
  cache: crate::pipeline::PipelineCache,
  /// 建链时的请求尺寸（物理像素）；`resize` 后同步更新。
  requested: (u32, u32),
  /// M4 的三角形一组对象（首次 `draw_triangle` 时建；`resize` 后作废重建）。
  triangle: Option<crate::triangle::TrianglePass>,
  /// M5 的场景几何 pass（首次 `draw_scene` 时建；`resize` 后作废重建）。
  scene: Option<crate::scene::ScenePass>,
  /// 每个帧槽里现存几何的版本号（`draw_scene_keyed` 传进来的那个）。
  ///
  /// 为什么按槽记：几何 arena 已按槽复制，槽 s 的缓冲里是哪一份几何只能由该槽自己的
  /// 键表达；两帧在飞时不能共用一个链路键，否则槽 1 会误判「几何没变」而跳过上传，
  /// 实际它的 arena 还是旧版本。
  /// 稳态（相机移动、几何不动）下两槽键相同，各自跳过，上传字节仍为 0。
  meshKeys: Vec<Option<u64>>,
  /// 最近一次成功上传到**任意槽**的几何键；增量区间（`ranges`）的合法基址。
  ///
  /// 临时：无规范依据，本处自定 —— render 侧不回传区间的父版本键，presenter 用
  /// 「最近成功上传键」近似父版本；判据保守，不匹配就整份上传，不会错写。
  /// 为什么需要它：render 侧的脏块区间是相对「上一帧几何」算的，按槽后落后的槽可能
  /// 隔了多个版本，不能把最新区间套到旧 arena 上；只有本槽键等于该值时才允许增量写，
  /// 否则整份上传（见 `draw_scene_inner_keyed`）。
  lastUploadedKey: Option<u64>,
  /// 回读目标缓冲（首次 `draw_scene_capture` 时按当前尺寸建；`resize` 后作废重建）。
  capture: Option<crate::buffer::Buffer>,
  /// 已经 `acquire` 但**还没 `present`** 的那张交换链图像。
  ///
  /// 为什么要记：`acquire` 与 `present` 必须成对。acquire 之后的任何一条 `?` 提前返回
  /// （取图像失败、`begin`/`record`/`submit` 失败、回读失败）都会把这张图像永久攥在手里，
  /// 攒够「图像数」次就把整条交换链锁死——用户看到的是「窗口卡住、进程不退出」。
  /// 有了这个记号，下一帧开头发现它还在，就直接重建交换链（把被攥住的图像整条丢掉），
  /// 而不是继续在同一张死链上 acquire。
  pendingImage: Option<u32>,
  /// 本帧提交 / 上传计数（`drain_frame_counters` 取出后清零）。
  counters: FrameCounters,
  /// 本帧要铺的天空渐变（`set_sky` 给；`None` = 只清一色，与天光关时的 CPU 档同一支）。
  sky: Option<crate::scene::SkyPush>,
  /// 本帧的灯表（`set_lights` 给；`None` = 本帧一盏直接光都没有，只剩环境项）。
  ///
  /// 为什么挂在 GpuPresenter 上（与 `sky` 同一个理由）：六条 `draw_scene*` 入口都要同一份
  /// 灯表，逐条加参数等于让它们各自漏一次；而 UBO 的写入需要 `&mut`，只能在这里落。
  lights: Option<crate::scene::LightTable>,
  /// 每个帧槽最近一次真正写进灯 UBO 的灯表内容；与本帧 [`Self::lights`] 相同就跳过
  /// clone / `LightTable::bytes` 分配与 UBO 写入（静态场景每帧灯表不变）。
  ///
  /// 初值是一张**空表**而不是 `None`：首帧 `lights=None`（没有直接光）时
  /// `None != Some(空表)`，仍会强制上传一次盏数为 0 的 UBO——着色器按盏数提前退出，
  /// 不能依赖未初始化的 UBO 内存。resize 重建场景 pass / 灯缓冲后也要重置回空表。
  lightWritten: Vec<Option<crate::scene::LightTable>>,
  /// 无窗口离屏出图时自有的隐藏宿主窗口；有窗口上屏时为 `None`（HWND 归调用方）。
  hidden: Option<crate::native::HiddenWindow>,
}

// SAFETY: 底层 Vulkan 句柄只在创建它的帧循环线程串行访问；实现 `Send` 只为满足引擎把执行体
// 放进 `Arc<Mutex<..>>` 阶段闭包的类型约束，不提供跨线程并发调用。
unsafe impl Send for GpuPresenter {}

impl GpuPresenter {
  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（Option<crate::scene::SkyPush>，sky：可选值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`presenter::setSky(self, sky)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn setSky(&mut self, sky: Option<crate::scene::SkyPush>) {
    self.sky = sky;
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&Option<crate::scene::SkyPush>，借用结果）
  // - 常见使用方法：`presenter::sky(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn sky(&self) -> &Option<crate::scene::SkyPush> {
    &self.sky
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（Option<crate::scene::LightTable>，lights：可选值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`presenter::setLights(self, lights)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn setLights(&mut self, lights: Option<crate::scene::LightTable>) {
    self.lights = lights;
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&Option<crate::scene::LightTable>，借用结果）
  // - 常见使用方法：`presenter::lights(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn lights(&self) -> &Option<crate::scene::LightTable> {
    &self.lights
  }

  pub fn setTextures(&mut self, sources: &[crate::scene::TextureSource<'_>]) -> Result<(), GpuError> {
    // 首帧可能还没建场景 pass（`draw_scene*` 里才懒建）：这里补建一次，
    // 否则「先 set_textures 再 draw」的顺序会把整张表丢掉、贴图静默变白。
    let tScene = std::time::Instant::now();
    if std::env::var_os("GEOM23_VK_LOG").is_some() { eprintln!("[presenter] 开始建 ScenePass"); }
    if self.scene.is_none() {
      let pass = crate::scene::ScenePass::build(&self.device, self.swapchainRef(), &self.cache)?;
      if std::env::var_os("GEOM23_VK_LOG").is_some() { eprintln!("[presenter] ScenePass 建成"); }
      self.scene = Some(pass);
      if std::env::var_os("GEOM23_GPU_PROF").is_some() {
        eprintln!("[vk-init] 场景管线 {:.0} ms", tScene.elapsed().as_secs_f64() * 1e3);
      }
    }
    let tTex = std::time::Instant::now();
    let out = match self.scene.as_mut() {
      Some(pass) => pass.setTextures(&self.device, sources),
      None => Ok(()),
    };
    if std::env::var_os("GEOM23_GPU_PROF").is_some() {
      eprintln!("[vk-init] 贴图上传 {:.0} ms", tTex.elapsed().as_secs_f64() * 1e3);
    }
    out
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&Device，借用结果）
  // - 常见使用方法：`presenter::device(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn device(&self) -> &Device {
    &self.device
  }

  // - 作用：是什么
  // - 参数：（isize，hwnd：整数）；（u32，wPx：整数）；（u32，hPx：整数）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`presenter::forWindow(hwnd, wPx, hPx)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn forWindow(hwnd: isize, wPx: u32, hPx: u32) -> Result<Self, GpuError> {
    Self::build(hwnd, wPx, hPx, &[])
  }

  // - 作用：是什么
  // - 参数：（isize，hwnd：整数）；（u32，wPx：整数）；（u32，hPx：整数）；（&[u8]，initial：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`presenter::forWindowWithCache(hwnd, wPx, hPx, initial)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn forWindowWithCache(hwnd: isize, wPx: u32, hPx: u32, initial: &[u8]) -> Result<Self, GpuError> {
    Self::build(hwnd, wPx, hPx, initial)
  }

  // - 作用：是什么
  // - 参数：（u32，wPx：整数）；（u32，hPx：整数）；（&[u8]，initial：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`presenter::forOffscreenWithCache(wPx, hPx, initial)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn forOffscreenWithCache(wPx: u32, hPx: u32, initial: &[u8]) -> Result<Self, GpuError> {
    let win = crate::native::HiddenWindow::new(wPx, hPx)
      .ok_or_else(|| GpuError::Unsupported("无法创建 Vulkan 离屏隐藏宿主窗口"))?;
    let mut presenter = Self::build(win.handle(), wPx, hPx, initial)?;
    presenter.hidden = Some(win);
    Ok(presenter)
  }

  // - 作用：是什么
  // - 参数：（u32，wPx：整数）；（u32，hPx：整数）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`presenter::forOffscreen(wPx, hPx)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn forOffscreen(wPx: u32, hPx: u32) -> Result<Self, GpuError> {
    Self::forOffscreenWithCache(wPx, hPx, &[])
  }

  /// 内部装配：实例 → 设备 → 表面 → 交换链 → 命令池 → 围栏/信号量 → 管线缓存。
  fn build(hwnd: isize, wPx: u32, hPx: u32, initialCache: &[u8]) -> Result<Self, GpuError> {
    let tP = std::time::Instant::now();
    let prof = std::env::var_os("GEOM23_GPU_PROF").is_some();
    let mark = |what: &str| {
      if prof {
        eprintln!("[vk-init] {what} {:.0} ms", tP.elapsed().as_secs_f64() * 1e3);
      }
    };
    let instance = Instance::new("geom23-gpu")?;
    mark("实例");
    let adapters = match instance.enumerateAdapters() {
      Ok(adapters) => adapters,
      Err(err) => {
        instance.destroy();
        return Err(err);
      }
    };
    // 台账 #13：跳过 CPU 软件实现（deviceType == CPU），只在真 GPU 设备里挑。
    let Some(adapter) = pickAdapter(&adapters) else {
      instance.destroy();
      return Err(GpuError::Unsupported("只有 CPU 软件 Vulkan 设备，跳过 Vulkan 链"));
    };
    let device = match adapter.createDevice() {
      Ok(device) => {
        mark("设备");
        device
      }
      Err(err) => {
        instance.destroy();
        return Err(err);
      }
    };
    // `hinstance` 给空：`vkCreateWin32SurfaceKHR` 只用 `hwnd` 定位窗口，
    // 模块句柄是历史字段（真机实测空值可建链）。
    let handle = NativeHandle::Win32 {
      hwnd: hwnd as *mut c_void,
      hinstance: ptr::null_mut(),
    };
    let surface = match Surface::fromHandle(&instance, handle) {
      Ok(surface) => {
        mark("表面");
        surface
      }
      Err(err) => {
        device.destroy();
        instance.destroy();
        return Err(err);
      }
    };
    let swapchain = match Swapchain::create(&device, &surface, adapter, (wPx, hPx)) {
      Ok(swapchain) => {
        mark("交换链");
        swapchain
      }
      Err(err) => {
        surface.destroy();
        device.destroy();
        instance.destroy();
        return Err(err);
      }
    };
    let pool = match CommandPool::create(&device) {
      Ok(pool) => pool,
      Err(err) => {
        swapchain.destroy();
        surface.destroy();
        device.destroy();
        instance.destroy();
        return Err(err);
      }
    };
    // 帧槽数只认 `MAX_FRAMES_IN_FLIGHT`（见 sync.rs），命令缓冲与同步三件套各建这么多。
    let frameCount = MAX_FRAMES_IN_FLIGHT as usize;
    let mut cmds: Vec<CommandBuffer> = Vec::with_capacity(frameCount);
    for _ in 0..frameCount {
      match pool.allocate(&device) {
        Ok(cmd) => cmds.push(cmd),
        Err(err) => {
          for cmd in cmds {
            cmd.free();
          }
          pool.destroy();
          swapchain.destroy();
          surface.destroy();
          device.destroy();
          instance.destroy();
          return Err(err);
        }
      }
    }
    // 每个槽的围栏都以「已信号」创建：首帧（或 resize 重建后）帧首等待立即返回，
    // 不会等到一个没人提交的围栏。
    let mut frames: Vec<FrameSync> = Vec::with_capacity(frameCount);
    for _ in 0..frameCount {
      match FrameSync::create(&device, true) {
        Ok(frame) => frames.push(frame),
        Err(err) => {
          for frame in frames {
            frame.destroy();
          }
          for cmd in cmds {
            cmd.free();
          }
          pool.destroy();
          swapchain.destroy();
          surface.destroy();
          device.destroy();
          instance.destroy();
          return Err(err);
        }
      }
    }
    // 管线缓存：一份，`resize` 重建管线时继续用（拖动缩放会连续重建交换链）。
    // 台账 #11：落盘读回的字节作为 initial data 并进，二次启动命中历史 PSO。
    let cache = match crate::pipeline::PipelineCache::withInitial(&device, initialCache) {
      Ok(cache) => cache,
      Err(err) => {
        for frame in frames {
          frame.destroy();
        }
        for cmd in cmds {
          cmd.free();
        }
        pool.destroy();
        swapchain.destroy();
        surface.destroy();
        device.destroy();
        instance.destroy();
        return Err(err);
      }
    };
    let requested = swapchain.info().extent;
    mark("帧槽/管线缓存");
    Ok(Self {
      instance,
      device,
      surface,
      swapchain: Some(swapchain),
      pool,
      cmds,
      frames,
      frameCursor: 0,
      cache,
      requested,
      triangle: None,
      scene: None,
      meshKeys: (0..frameCount).map(|_| None).collect(),
      lastUploadedKey: None,
      capture: None,
      pendingImage: None,
      counters: FrameCounters::default(),
      sky: None,
      lights: None,
      // 空表占位：保证首帧即使 `set_lights(None)` 也会写一次盏数 0（见字段注释）。
      lightWritten: (0..frameCount)
        .map(|_| Some(crate::scene::LightTable::default()))
        .collect(),
      hidden: None,
    })
  }

  /// 选本帧槽并等**本槽**上一次提交完成，返回当前槽下标。
  ///
  /// 为什么只等本槽：几何 arena、灯 UBO、深度图、间接缓冲都已按帧槽复制，本槽围栏
  /// 置位只保证本槽的资源可写；另一槽可能仍在 GPU 上跑，等它会把两帧重新串行化。
  /// 槽数只认 [`MAX_FRAMES_IN_FLIGHT`]。
  // 临时：无规范依据，本处自定 —— 帧槽轮转与「等本槽」是 Vulkan 多帧在飞的通用做法，
  // 00_doc 未规定；按槽复制共享资源后，帧并发度才真正到 MAX_FRAMES_IN_FLIGHT。
  fn beginFrame(&self) -> Result<usize, GpuError> {
    let slots = MAX_FRAMES_IN_FLIGHT as u64;
    let slot = (self.frameCursor % slots) as usize;
    if self.frameCursor > 0 {
      self.frames[slot].fence.wait()?;
    }
    Ok(slot)
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，rgba：定长数组）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::clearFrame(self, rgba)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn clearFrame(&mut self, rgba: [f32; 4]) -> Result<(), GpuError> {
    let slot = self.beginFrame()?;
    // 字段级拆分借用：`swapchain` 要 `&mut`，同一次调用里还要读 `device`/本槽信号量/缓冲。
    let Self {
      device,
      swapchain,
      cmds,
      frames,
      frameCursor,
      ..
    } = self;
    let swapchain = swapchain.as_mut().expect("presenter: 交换链只在 resize 内部短暂缺席");
    let frame = &frames[slot];
    let cmd = &mut cmds[slot];
    // acquire 成功后才 reset：失败（OUT_OF_DATE/最小化/超时）时围栏仍保持已信号，
    // 下一帧帧首等待立即返回，不会白等 5 秒。
    let index = swapchain.acquireNextImage(device, &frame.acquire)?;
    frame.fence.reset()?;
    let image = swapchain
      .images()
      .get(index as usize)
      .copied()
      .ok_or(GpuError::Unsupported("acquire 返回的图像下标超出交换链图像表"))?;

    cmd.begin()?;
    // 上一帧呈现后布局是 PRESENT_SRC，对命令缓冲不可见 → 一律 FROM UNDEFINED（内容本就要被清掉）。
    cmd.barrierImage(
      image,
      VK_IMAGE_LAYOUT_UNDEFINED,
      VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
      VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,
      VK_PIPELINE_STAGE_TRANSFER_BIT,
      0,
      VK_ACCESS_TRANSFER_WRITE_BIT,
    );
    cmd.clearColorImage(image, rgba);
    cmd.barrierImage(
      image,
      VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
      VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
      VK_PIPELINE_STAGE_TRANSFER_BIT,
      VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT,
      VK_ACCESS_TRANSFER_WRITE_BIT,
      VK_ACCESS_MEMORY_READ_BIT,
    );
    cmd.end()?;

    let cmds = [cmd.handle()];
    device.submit(
      &cmds,
      Some(&frame.acquire),
      VK_PIPELINE_STAGE_TRANSFER_BIT,
      Some(&frame.render),
      Some(&frame.fence),
    )?;
    *frameCursor += 1;
    swapchain.present(device, &frame.render, index)?;
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::drawTriangle(self, clear)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drawTriangle(&mut self, clear: [f32; 4]) -> Result<(), GpuError> {
    if self.triangle.is_none() {
      let pass = crate::triangle::TrianglePass::build(&self.device, self.swapchainRef(), &self.cache)?;
      self.triangle = Some(pass);
    }
    let slot = self.beginFrame()?;
    let Self {
      device,
      swapchain,
      cmds,
      frames,
      frameCursor,
      triangle,
      ..
    } = self;
    let pass = triangle.as_ref().expect("上一行刚保证非空");
    let swapchain = swapchain.as_mut().expect("presenter: 交换链只在 resize 内部短暂缺席");
    let frame = &frames[slot];
    let cmd = &mut cmds[slot];

    // acquire 成功后才 reset（同 clear_frame）：失败时围栏保持已信号，下一帧不等 5 秒。
    let index = swapchain.acquireNextImage(device, &frame.acquire)?;
    frame.fence.reset()?;
    cmd.begin()?;
    pass.record(cmd, index, clear);
    cmd.end()?;

    let cmds = [cmd.handle()];
    // 图像到手之后就进 COLOR_ATTACHMENT_OUTPUT 写颜色，所以等待阶段挂在它上面。
    device.submit(
      &cmds,
      Some(&frame.acquire),
      VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
      Some(&frame.render),
      Some(&frame.fence),
    )?;
    *frameCursor += 1;
    swapchain.present(device, &frame.render, index)?;
    Ok(())
  }

  // - 作用：三角形那一组对象的状
  // - 参数：（&self，self：借用）
  // - 返回：（Option<i32>，可选值结果）
  // - 常见使用方法：`presenter::triangleFormat(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn triangleFormat(&self) -> Option<i32> {
    self.triangle.as_ref().map(|pass| pass.format())
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）；（&crate::scene::SceneMesh<'_>，mesh：借用）；（&[crate::scene::SceneInstance]，instances：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::drawScene(self, clear, mesh, instances)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drawScene( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], ) -> Result<(), GpuError> {
    self.drawSceneInner(clear, mesh, instances, &[], None)
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）；（&crate::scene::SceneMesh<'_>，mesh：借用）；（&[crate::scene::SceneInstance]，instances：借用）；（u64，key：整数）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::drawSceneKeyed(self, clear, mesh, instances, key)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drawSceneKeyed( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], key: u64, ) -> Result<(), GpuError> {
    self.drawSceneInnerKeyed(clear, mesh, instances, &[], None, Some(key), false, None)
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）；（&crate::scene::SceneMesh<'_>，mesh：借用）；（&[crate::scene::SceneInstance]，instances：借用）；（u64，key：整数）；（&[crate::scene::DirtyRange]，ranges：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::drawScenePartial(self, clear, mesh, instances, key, ranges)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drawScenePartial( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], key: u64, ranges: &[crate::scene::DirtyRange], ) -> Result<(), GpuError> {
    self.drawSceneInnerKeyed(clear, mesh, instances, &[], None, Some(key), false, Some(ranges))
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）；（&crate::scene::SceneMesh<'_>，mesh：借用）；（&[crate::scene::SceneInstance]，instances：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::drawSceneIndirect(self, clear, mesh, instances)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drawSceneIndirect( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], ) -> Result<(), GpuError> {
    self.drawSceneInnerKeyed(clear, mesh, instances, &[], None, None, true, None)
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）；（&crate::scene::SceneMesh<'_>，mesh：借用）；（&[crate::scene::SceneInstance]，instances：借用）；（&[crate::scene::SceneInstance]，overlays：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::drawSceneOverlaid(self, clear, mesh, instances, overlays)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drawSceneOverlaid( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], overlays: &[crate::scene::SceneInstance], ) -> Result<(), GpuError> {
    self.drawSceneInner(clear, mesh, instances, overlays, None)
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）；（&crate::scene::SceneMesh<'_>，mesh：借用）；（&[crate::scene::SceneInstance]，instances：借用）；（&mut Vec<u8>，out：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::drawSceneCapture(self, clear, mesh, instances, out)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drawSceneCapture( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], out: &mut Vec<u8>, ) -> Result<(), GpuError> {
    out.clear();
    self.drawSceneInner(clear, mesh, instances, &[], Some(out))
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）；（&crate::scene::SceneMesh<'_>，mesh：借用）；（&[crate::scene::SceneInstance]，instances：借用）；（u64，key：整数）；（&mut Vec<u8>，out：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::drawSceneCaptureKeyed(self, clear, mesh, instances, key, out)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drawSceneCaptureKeyed( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], key: u64, out: &mut Vec<u8>, ) -> Result<(), GpuError> {
    out.clear();
    self.drawSceneInnerKeyed(clear, mesh, instances, &[], Some(out), Some(key), false, None)
  }

  fn drawSceneInner(
    &mut self,
    clear: [f32; 4],
    mesh: &crate::scene::SceneMesh<'_>,
    instances: &[crate::scene::SceneInstance],
    overlays: &[crate::scene::SceneInstance],
    capture: Option<&mut Vec<u8>>,
  ) -> Result<(), GpuError> {
    self.drawSceneInnerKeyed(clear, mesh, instances, overlays, capture, None, false, None)
  }

  /// `key = None` = 「调用方没给版本号」，一律重灌（老行为）；`Some(k)` 与上次相同时跳过上传。
  fn drawSceneInnerKeyed(
    &mut self,
    clear: [f32; 4],
    mesh: &crate::scene::SceneMesh<'_>,
    instances: &[crate::scene::SceneInstance],
    overlays: &[crate::scene::SceneInstance],
    mut capture: Option<&mut Vec<u8>>,
    key: Option<u64>,
    indirect: bool,
    ranges: Option<&[crate::scene::DirtyRange]>,
  ) -> Result<(), GpuError> {
    // 每帧计数从空表起：取数方 `drain_frame_counters` 读后清零，累计值归 render 侧。
    self.counters = FrameCounters::default();
    // **上一帧留下的「acquire 了没 present」= 交换链里少一张图**：整条重建，
    // 否则攒够图像数就会在 `acquire` 上睡死（见 `pending_image` 的注释）。
    if self.pendingImage.take().is_some() {
      let (w, h) = self.swapchainRef().info().extent;
      trace("recover: 上一帧 acquire 未配对，重建交换链");
      self.resize(w.max(1), h.max(1))?;
    }
    // 帧首等的是**本槽**围栏：本槽的 arena/灯 UBO/深度/命令缓冲上一帧已用完。
    // 另一槽可能仍在 GPU 上跑，不能为它阻塞（否则两帧又被串行）。
    let slot = self.beginFrame()?;
    if self.scene.is_none() {
      trace("build ScenePass");
      let pass = crate::scene::ScenePass::build(&self.device, self.swapchainRef(), &self.cache)?;
      trace("ScenePass ok");
      self.scene = Some(pass);
    }
    // 字段级借用：先拿 `&mut` 的场景 pass 灌网格（`&self.device` 是另一个字段，互不冲突）。
    // 空实例表 = 本帧没有几何（换场景/首帧）：不灌网格，只清屏——否则会拿上一帧的
    // 旧网格继续画，画面卡在旧场景上。
    //
    // 本槽键相同 = 本槽 arena 里已经是这一份几何，整段跳过（连 `interleaved()` 新 Vec 都不建）。
    // 两槽各自记键：几何变化后的下一帧，另一槽键不同会在它自己的帧里补灌，不影响本槽。
    let slotKey = self.meshKeys[slot];
    let unchanged = matches!((key, slotKey), (Some(k), Some(old)) if k == old);
    // 增量区间只在「本槽 arena 正是区间的增量基址」时可写。按槽后本槽可能落后多个版本
    // （连续改几何时另一槽隔帧才轮到），此时区间相对的是上一帧而非本槽旧数据，硬套会错位；
    // 判据是本槽键 == 最近一次成功上传的键（区间的父版本），不满足就整份上传。
    // 临时：无规范依据，本处自定 —— render 侧脏块区间按「相邻帧」生成，而槽位轮转使
    // 本槽未必是相邻帧的几何；用父版本键做保守判据，落后即整份上传，宁可多传不可错写。
    let rangesBaseOk =
      ranges.is_some() && key.is_some() && self.lastUploadedKey.is_some() && self.lastUploadedKey == slotKey;
    if !instances.is_empty() && !unchanged {
      if let Some(pass) = self.scene.as_mut() {
        // 台账 #19：调用方给了脏块区间、本槽确在增量基址上且 arena 装得下时，只写变更块；
        // 否则（首帧 / 块长度变化 / 本槽落后 / 区间为空）回退整份上传。
        let mut uploadedBytes = 0u64;
        let mut partialDone = false;
        if let Some(ranges) = ranges {
          if rangesBaseOk && !ranges.is_empty() && pass.uploadRanges(slot, &self.device, mesh, ranges)? {
            partialDone = true;
            uploadedBytes = ranges.iter().map(|r| r.bytes()).sum::<u64>();
          }
        }
        if !partialDone {
          trace("upload");
          pass.upload(slot, &self.device, mesh)?;
          trace("upload ok");
          // 上传字节：交错顶点 24 字节/顶点 + u32 索引 4 字节/下标（与 scene::arena_plan 同口径）。
          let vertexBytes = mesh.positions.len() as u64 * crate::scene::VERTEX_STRIDE as u64;
          let indexBytes = mesh.indices.len() as u64 * 4;
          uploadedBytes = vertexBytes + indexBytes;
        }
        // 只有真灌成功才记版本号：失败要留给下一帧重试。
        self.meshKeys[slot] = key;
        self.lastUploadedKey = key;
        self.counters.uploads += 1;
        self.counters.uploadedBytes += uploadedBytes;
      }
    }
    // 灯表：**每帧整表写进本槽 UBO**（与天空同一个位置，都在本槽 fence.wait 之后）。
    // 没设过 `set_lights` 就写一张空表——不是「沿用上一帧的灯」：换场景时若沿用，
    // 上一场景的灯会照在新几何上，这条漏掉过一次（空表 = 盏数 0，着色器累加为 0）。
    //
    // 静态场景灯表逐帧不变：按帧槽比对内容，相同就跳过 clone / `bytes()` 分配与
    // `vkCmdUpdateBuffer` 一类的写入。首帧与 resize 重建后由空表占位强制写一次。
    if let Some(pass) = self.scene.as_mut() {
      let lightsChanged = self.lightWritten[slot].as_ref() != self.lights.as_ref();
      if lightsChanged {
        let table = self.lights.clone().unwrap_or_default();
        if let Err(err) = pass.setLights(slot, &table) {
          trace("set_lights 失败");
          return Err(err);
        }
        self.lightWritten[slot] = self.lights.clone();
      }
    }
    let extent = self.swapchainRef().info().extent;

    // 需要回读时先把目标缓冲备好（尺寸随交换链）。
    if capture.is_some() {
      let need = extent.0 as u64 * extent.1 as u64 * 4;
      let tooSmall = self.capture.as_ref().map(|buffer| buffer.size() < need).unwrap_or(true);
      if tooSmall {
        if let Some(old) = self.capture.take() {
          old.destroy();
        }
        self.capture = Some(crate::buffer::Buffer::create(
          &self.device,
          crate::buffer::BufferDesc::new(
            need,
            crate::buffer::BufferUsage::TRANSFER_DST,
            crate::buffer::MemoryUsage::GpuToCpu,
          )
          .withLabel("presenter.capture"),
        )?);
      }
    }

    let index = {
      let swapchain = self
        .swapchain
        .as_mut()
        .expect("presenter: 交换链只在 resize 内部短暂缺席");
      swapchain.acquireNextImage(&self.device, &self.frames[slot].acquire)?
    };
    // 从这一刻起这张图像归我们，任何提前返回都必须在下一帧开头被 `pending_image` 兜住。
    self.pendingImage = Some(index);
    // acquire 成功后才 reset：OUT_OF_DATE/最小化/超时等失败路径不会留下「已复位未提交」
    // 的围栏，下一帧帧首等待立即返回，不再白等 5 秒。
    self.frames[slot].fence.reset()?;
    let image = self
      .swapchainRef()
      .images()
      .get(index as usize)
      .copied()
      .ok_or(GpuError::Unsupported("acquire 返回的图像下标超出交换链图像表"))?;

    let cmd = &mut self.cmds[slot];
    cmd.begin()?;
    trace("begin ok");
    // 间接路径（L0）：先把命令流灌进 INDIRECT 缓冲（需要 `&mut` pass），再录一次派发。
    if indirect && !instances.is_empty() {
      if let Some(pass) = self.scene.as_mut() {
        pass.uploadIndirect(slot, &self.device, instances)?;
      }
    }
    let pass = self.scene.as_ref().expect("上面刚保证非空");
    // 台账 #3：按真有下标条数记 draw call（index_count 为 0 的实例不产生提交）。
    // L1 按有效实例数逐条 `draw_indexed`；L0 整批一条 `draw_indexed_indirect`，只记一次派发。
    let overlayDraws = overlays.iter().filter(|i| i.index_count > 0).count() as u32;
    if instances.is_empty() {
      pass.recordClear(slot, cmd, index, clear, self.sky.as_ref());
      self.counters.drawCalls = overlayDraws;
    } else if indirect {
      pass.recordIndirect(slot, cmd, index, clear, overlays, self.sky.as_ref());
      self.counters.drawCalls = crate::scene::IndirectCommands::drawCount(instances) + overlayDraws;
    } else {
      pass.record(slot, cmd, index, clear, instances, overlays, self.sky.as_ref());
      let directDraws = instances.iter().filter(|i| i.index_count > 0).count() as u32;
      self.counters.drawCalls = directDraws + overlayDraws;
    }
    trace("record ok");
    // 渲染通道退出布局是 TRANSFER_SRC_OPTIMAL（见 `ScenePass::build`），
    // 有回读就先拷、再转到上屏布局；没有回读就直接转。
    if let Some(out) = capture.as_deref_mut() {
      let buffer = self.capture.as_ref().expect("上面刚保证非空");
      cmd.copyImageToBuffer(image, pass.finalLayout(), buffer.handle(), extent);
      cmd.barrierImage(
        image,
        pass.finalLayout(),
        VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
        VK_PIPELINE_STAGE_TRANSFER_BIT,
        VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT,
        VK_ACCESS_TRANSFER_READ_BIT,
        VK_ACCESS_MEMORY_READ_BIT,
      );
      out.reserve((extent.0 * extent.1 * 4) as usize);
    } else {
      cmd.barrierImage(
        image,
        pass.finalLayout(),
        VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
        VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
        VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT,
        VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
        VK_ACCESS_MEMORY_READ_BIT,
      );
    }
    cmd.end()?;
    trace("end ok");

    let cmds = [cmd.handle()];
    self.device.submit(
      &cmds,
      Some(&self.frames[slot].acquire),
      VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
      Some(&self.frames[slot].render),
      Some(&self.frames[slot].fence),
    )?;
    // 提交成功才推进槽位：失败时不前进，重试复用同一槽（其围栏在 acquire 成功后才 reset）。
    self.frameCursor += 1;
    trace("submit ok");

    if let Some(out) = capture {
      // 拷贝结果要等这一帧提交完成才可读；先把本槽围栏等掉再读，读到的一定是本帧像素。
      self.frames[slot].fence.wait()?;
      trace("fence ok");
      let buffer = self.capture.as_ref().expect("上面刚保证非空");
      let need = (extent.0 as usize) * (extent.1 as usize) * 4;
      // 读回会写满整段：直接复用调用方 `Vec` 的容量与长度，省掉每帧一次
      // 1.9MB 清零 + 新分配/释放（raster 的 captureBytes 本就跨帧保留容量；
      // 旧写法 `vec![0;need]` 后 `*out = pixels` 会把上一帧的缓冲每帧释放掉）。
      out.reserve(need);
      // SAFETY: 上面 `reserve` 保证容量 ≥ need，且 `buffer.read` 成功会写满 `[0, need)`。
      unsafe { out.set_len(need) };
      if let Err(err) = buffer.read(0, out.as_mut_slice()) {
        // 读失败时收回长度，避免把未初始化字节暴露给后续 R/B 交换与打包步骤。
        out.clear();
        trace("read 失败");
        return Err(err);
      }
      trace("read ok");
    }
    let render = &self.frames[slot].render;
    let swapchain = self
      .swapchain
      .as_mut()
      .expect("presenter: 交换链只在 resize 内部短暂缺席");
    swapchain.present(&self.device, render, index)?;
    // 成对：这张图已经还给交换链，下一帧不必重建。
    self.pendingImage = None;
    trace("present ok");
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`presenter::backendName(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn backendName(&self) -> &'static str {
    "vulkan"
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）
  // - 返回：（FrameCounters，值结果）
  // - 常见使用方法：`presenter::drainFrameCounters(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn drainFrameCounters(&mut self) -> FrameCounters {
    let taken = self.counters;
    self.counters = FrameCounters::default();
    taken
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Vec<u8>，序列结果）
  // - 常见使用方法：`presenter::cacheDump(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn cacheDump(&self) -> Vec<u8> {
    self.cache.dump()
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（u32，wPx：整数）；（u32，hPx：整数）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`presenter::resize(self, wPx, hPx)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn resize(&mut self, wPx: u32, hPx: u32) -> Result<(), GpuError> {
    if wPx == 0 || hPx == 0 {
      return Err(GpuError::Unsupported("交换链尺寸为 0（窗口最小化？本结构不硬建）"));
    }
    // 隐藏宿主窗口跟着换客户区尺寸，交换链新尺寸才与 surface 能力一致。
    if let Some(win) = &self.hidden {
      win.setSize(wPx, hPx);
    }
    self.device.waitIdle()?;
    // 失败收口：acquire 成功后 reset、但录制/提交中途出错时，该槽围栏可能已复位却没有提交置位；
    // wait_idle 只等 GPU 空闲，不会替这种围栏发信号。先建新槽再拆旧槽，resize 后每槽围栏都已信号。
    let mut rebuiltFrames: Vec<FrameSync> = Vec::with_capacity(MAX_FRAMES_IN_FLIGHT as usize);
    for _ in 0..MAX_FRAMES_IN_FLIGHT {
      rebuiltFrames.push(FrameSync::create(&self.device, true)?);
    }
    for frame in self.frames.drain(..) {
      frame.destroy();
    }
    self.frames = rebuiltFrames;
    // 图像视图/帧缓冲绑的是旧交换链的图像：先拆干净再换链。
    if let Some(pass) = self.triangle.take() {
      pass.destroy(&self.device);
    }
    if let Some(pass) = self.scene.take() {
      pass.destroy(&self.device);
    }
    // 场景 pass 连同它各槽的顶点/索引缓冲一起没了：各槽版本号必须跟着作废，
    // 否则下一帧会以为「该槽缓冲里还是这一份几何」，实际缓冲已经不存在。
    self.meshKeys = vec![None; MAX_FRAMES_IN_FLIGHT as usize];
    self.lastUploadedKey = None;
    // 场景 pass 与各槽灯 UBO 已随 `scene.take()` 销毁重建，灯表版本必须一起作废：
    // 重置成空表占位，使下一帧无论有无灯都重新写本槽 UBO。
    self.lightWritten = (0..MAX_FRAMES_IN_FLIGHT)
      .map(|_| Some(crate::scene::LightTable::default()))
      .collect();
    // 回读缓冲按旧尺寸建的，尺寸变了就作废（下一帧按新尺寸重建）。
    if let Some(buffer) = self.capture.take() {
      buffer.destroy();
    }
    let adapters = self.instance.enumerateAdapters()?;
    // 台账 #13：resize 重选设备同样跳过 CPU 软件实现。
    let adapter = pickAdapter(&adapters).ok_or(GpuError::Unsupported("只有 CPU 软件 Vulkan 设备"))?;
    let rebuilt = Swapchain::create(&self.device, &self.surface, adapter, (wPx, hPx))?;
    if let Some(old) = self.swapchain.replace(rebuilt) {
      old.destroy();
    }
    self.requested = (wPx, hPx);
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`presenter::forgetMeshVersion(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn forgetMeshVersion(&mut self) {
    self.meshKeys = vec![None; MAX_FRAMES_IN_FLIGHT as usize];
    self.lastUploadedKey = None;
  }

  // - 作用：当前交换链的静态读数
  // - 参数：（&self，self：借用）
  // - 返回：（SwapchainInfo，值结果）
  // - 常见使用方法：`presenter::swapchainInfo(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn swapchainInfo(&self) -> SwapchainInfo {
    *self.swapchainRef().info()
  }

  // - 作用：格式短名
  // - 参数：（&self，self：借用）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`presenter::formatName(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn formatName(&self) -> &'static str {
    self.swapchainRef().formatName()
  }

  // - 作用：建链时请求的尺寸
  // - 参数：（&self，self：借用）
  // - 返回：（(u32, u32)，值结果）
  // - 常见使用方法：`presenter::requestedExtent(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn requestedExtent(&self) -> (u32, u32) {
    self.requested
  }

  // - 作用：是什么
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`presenter::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self) {
    if let Err(err) = self.device.waitIdle() {
      // 收口阶段失败没有后续动作可做；如实写一行，别把错误吞掉。
      eprintln!("presenter: 收口时 wait_idle 失败 · {err}");
    }
    if let Some(pass) = self.triangle {
      pass.destroy(&self.device);
    }
    if let Some(pass) = self.scene {
      pass.destroy(&self.device);
    }
    if let Some(buffer) = self.capture {
      buffer.destroy();
    }
    // 缓存要在所有管线之后销毁：`triangle` / `scene` 上面已经拆完。
    self.cache.destroy();
    // 逆创建顺序：每槽围栏→渲染信号量→获取信号量，再释放命令缓冲，最后拆命令池。
    for frame in self.frames.into_iter() {
      frame.destroy();
    }
    for cmd in self.cmds.into_iter() {
      cmd.free();
    }
    self.pool.destroy();
    if let Some(swapchain) = self.swapchain {
      swapchain.destroy();
    }
    self.surface.destroy();
    self.device.destroy();
    self.instance.destroy();
  }

  fn swapchainRef(&self) -> &Swapchain {
    self
      .swapchain
      .as_ref()
      .expect("presenter: 交换链只在 resize 内部短暂缺席")
  }
}

/// 场景帧的分段诊断：设了 `GEOM23_TRACE_PRESENT` 才打，不设就一行都不输出。
///
/// 为什么留在代码里：Vulkan 的崩溃点只有段级粒度（`presenter: record ok` 之后没了
/// 就说明问题在提交/驱动），手写 SPIR-V 与自建写目标都可能让驱动直接崩进程，
/// 没有这行就没法在「地址访问违规」里定位到底哪一句。
fn trace(step: &str) {
  if std::env::var_os("GEOM23_TRACE_PRESENT").is_some() {
    eprintln!("presenter: {step}");
  }
}

/// 一帧的提交 / 上传计数（供 render 侧填 `RenderStats`）。
///
/// 字段口径与 `RenderStats` 对齐：`draw_calls` 是本帧 `draw_indexed` 次数；
/// `uploads` 是真灌进缓冲的次数；`uploaded_bytes` 是这些上传的字节合计。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameCounters {
  /// 本帧 draw call 次数。
  pub drawCalls: u32,
  /// 本帧缓冲上传次数。
  pub uploads: u32,
  /// 本帧上传字节合计。
  pub uploadedBytes: u64,
}

/// 台账 #13：设备类别是不是「真 GPU」。CPU 软件实现（lavapipe / SwiftShader）不算。
fn gpuKind(kind: DeviceKind) -> bool {
  kind != DeviceKind::Cpu
}

/// 是什么：从枚举结果里挑第一块真 GPU 设备。
/// 参数：`adapters` 物理设备表。
/// 返回：第一块非 CPU 设备；全是 CPU（或空表）给 `None`，由调用方回落到 GLES。
/// 用在哪：`for_window` 首建、`resize` 重选设备。
fn pickAdapter(adapters: &[crate::adapter::Adapter]) -> Option<&crate::adapter::Adapter> {
  adapters.iter().find(|adapter| gpuKind(adapter.kind()))
}

#[cfg(test)]
#[path = "../tests_src/presenter__tests.rs"]
mod tests;
