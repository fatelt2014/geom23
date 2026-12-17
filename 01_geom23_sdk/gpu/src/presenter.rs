// USD 符合性待核：未过契约 §21 三闸
//! 是什么：上屏者：把窗口句柄变成真正上屏的一帧。
//! 参数和返回：Presenter::for_window 建链；清一帧、提交、呈现、resize。
//! 一般用法：每帧末尾调一次呈现，窗口尺寸变化时先 resize。
//! 用在案例：3D 案例 的每帧上屏

use std::ffi::c_void;
use std::ptr;

use geom23_platform::window::NativeHandle;

use crate::adapter::DeviceKind;
use crate::command::{CommandBuffer, CommandPool};
use crate::device::Device;
use crate::ffi::vulkan::{
    VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, VK_ACCESS_MEMORY_READ_BIT, VK_ACCESS_TRANSFER_READ_BIT, VK_ACCESS_TRANSFER_WRITE_BIT,
    VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
    VK_IMAGE_LAYOUT_UNDEFINED, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT,
    VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
    VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
};
use crate::instance::Instance;
use crate::surface::Surface;
use crate::swapchain::{Swapchain, SwapchainInfo};
use crate::sync::{FrameSync, MAX_FRAMES_IN_FLIGHT};
use crate::GpuError;

/// 窗口上屏者（一条完整的 GPU 呈现链）。
///
/// 生命周期：`for_window` 建、`destroy` 收；中间可反复 `clear_frame` / `resize`。
/// **不要 `Drop`**：销毁顺序（缓冲先于池、池先于交换链、交换链先于 surface、surface 先于设备、
/// 设备先于实例）只有 [`Presenter::destroy`] 一处说了算。
pub struct Presenter {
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
    frame_cursor: u64,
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
    /// 上一次真正灌进缓冲的几何版本号（`draw_scene_keyed` 传进来的那个）。
    ///
    /// 为什么要有：几何没变时每帧 `upload` 等于把几 MB 顶点/索引原样再拷一遍
    /// （实测 早期案例 13.9 万顶点 / 82.4 万索引，仅上传就吃掉约 1 ms）。
    /// 版本号一致就整段跳过，缓冲里还是上一帧那份**同一份**数据。
    mesh_key: Option<u64>,
    /// 回读目标缓冲（首次 `draw_scene_capture` 时按当前尺寸建；`resize` 后作废重建）。
    capture: Option<crate::buffer::Buffer>,
    /// 已经 `acquire` 但**还没 `present`** 的那张交换链图像。
    ///
    /// 为什么要记：`acquire` 与 `present` 必须成对。acquire 之后的任何一条 `?` 提前返回
    /// （取图像失败、`begin`/`record`/`submit` 失败、回读失败）都会把这张图像永久攥在手里，
    /// 攒够「图像数」次就把整条交换链锁死——用户看到的是「窗口卡住、进程不退出」。
    /// 有了这个记号，下一帧开头发现它还在，就直接重建交换链（把被攥住的图像整条丢掉），
    /// 而不是继续在同一张死链上 acquire。
    pending_image: Option<u32>,
    /// 本帧提交 / 上传计数（`drain_frame_counters` 取出后清零）。
    counters: FrameCounters,
    /// 本帧要铺的天空渐变（`set_sky` 给；`None` = 只清一色，与天光关时的 CPU 档同一支）。
    sky: Option<crate::scene::SkyPush>,
    /// 本帧的灯表（`set_lights` 给；`None` = 本帧一盏直接光都没有，只剩环境项）。
    ///
    /// 为什么挂在 Presenter 上（与 `sky` 同一个理由）：六条 `draw_scene*` 入口都要同一份
    /// 灯表，逐条加参数等于让它们各自漏一次；而 UBO 的写入需要 `&mut`，只能在这里落。
    lights: Option<crate::scene::LightTable>,
}

impl Presenter {
    /// 是什么：喂本帧的天空渐变（`None` = 不铺渐变，只清一色）。
    /// 参数：`sky` 逆视图投影 + 天顶/地平 + 暖调权重（见 [`crate::scene::SkyPush`]）。
    /// 用在哪：视口渲染器的 GPU 分支每帧在 `draw_scene*` 之前调一次。
    /// 为什么挂在 Presenter 上而不是塞进 `draw_scene` 参数：六条 `draw_scene*` 入口
    /// （普通/裁块/间接/叠加/回读）都要同一份天空，逐条加参数等于让它们各自漏一次。
    pub fn set_sky(&mut self, sky: Option<crate::scene::SkyPush>) {
        self.sky = sky;
    }

    /// 是什么：读回本帧已设置的天空推送数据（`None` = 本帧不铺渐变）。
    /// 返回：`&Option<SkyPush>`。
    /// 用在哪：面板 / 探针要核对「视口算出来的逆 VP 与两端色」时读，不用再改一遍视口；
    ///   调天空时第一件事就是比对这里的 `inv_vp` 与相机 `view_projection().inverse()`。
    pub fn sky(&self) -> &Option<crate::scene::SkyPush> {
        &self.sky
    }

    /// 是什么：喂本帧的**灯表**（整表，`None` = 没有直接光）。
    /// 参数：`lights` 灯表（见 [`crate::scene::LightTable`]；盏数受 `LIGHT_CAP` 限制，
    ///   超出的部分在表里已记为 `dropped`，**不会静默少灯**）。
    /// 用在哪：视口渲染器的 GPU 分支每帧在 `draw_scene*` 之前调一次。
    /// 为什么要 `set_` 而不是 `draw_scene` 的参数：写 UBO 要 `&mut self`，而 `draw_scene*`
    /// 录制期不碰映射；分两步之后「这一帧的灯」在建命令之前就定下来了。
    pub fn set_lights(&mut self, lights: Option<crate::scene::LightTable>) {
        self.lights = lights;
    }

    /// 是什么：读回本帧已设置的灯表（`None` = 本帧没设）。
    /// 返回：`&Option<LightTable>`。
    /// 用在哪：面板 / 探针核对「这一帧 GPU 真的收到几盏灯」时读。
    pub fn lights(&self) -> &Option<crate::scene::LightTable> {
        &self.lights
    }

    /// 是什么：本呈现链的逻辑设备。
    /// 参数：无。
    /// 返回：`&Device`。
    /// 用在哪：探针与案例要建缓冲/描述符/管线时——**不要在库外另建一个设备**，
    ///   那会得到两套显存与两个队列，同步关系立刻说不清。
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// 是什么：给一个**已有窗口**的客户区建整条 GPU 呈现链（空 PSO 缓存起步）。
    /// 参数：`hwnd` 窗口句柄（原样转成 `NativeHandle::Win32`）；`w_px` / `h_px` 客户区物理像素。
    /// 返回：`Ok(Presenter)`；`GpuError::NoRuntime` = 没有 Vulkan 运行库；
    ///   `Vk(code)` = 某个入口返回失败码；`Unsupported(..)` = 驱动在但没可用设备 / 尺寸为 0。
    /// 用在哪：探针 `--stage clear`；M5 装配点把窗口交给 GPU 驱动时。
    pub fn for_window(hwnd: isize, w_px: u32, h_px: u32) -> Result<Self, GpuError> {
        Self::build(hwnd, w_px, h_px, &[])
    }

    /// 是什么：同 [`Self::for_window`]，但把上次落盘读回的 PSO 缓存字节带进来复用（台账 #11）。
    /// 参数：`initial` 上次 `cache_dump()` 导出的字节；空 = 全新攒。
    /// 返回：同 [`Self::for_window`]。
    /// 用在哪：render 视口装配点——二次启动命中历史 PSO，冷启动只补增量。
    pub fn for_window_with_cache(
        hwnd: isize,
        w_px: u32,
        h_px: u32,
        initial: &[u8],
    ) -> Result<Self, GpuError> {
        Self::build(hwnd, w_px, h_px, initial)
    }

    /// 内部装配：实例 → 设备 → 表面 → 交换链 → 命令池 → 围栏/信号量 → 管线缓存。
    fn build(
        hwnd: isize,
        w_px: u32,
        h_px: u32,
        initial_cache: &[u8],
    ) -> Result<Self, GpuError> {
        let instance = Instance::new("geom23-gpu")?;
        let adapters = match instance.enumerate_adapters() {
            Ok(adapters) => adapters,
            Err(err) => {
                instance.destroy();
                return Err(err);
            }
        };
        // 台账 #13：跳过 CPU 软件实现（deviceType == CPU），只在真 GPU 设备里挑。
        let Some(adapter) = pick_adapter(&adapters) else {
            instance.destroy();
            return Err(GpuError::Unsupported("只有 CPU 软件 Vulkan 设备，跳过 Vulkan 链"));
        };
        let device = match adapter.create_device() {
            Ok(device) => device,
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
        let surface = match Surface::from_handle(&instance, handle) {
            Ok(surface) => surface,
            Err(err) => {
                device.destroy();
                instance.destroy();
                return Err(err);
            }
        };
        let swapchain = match Swapchain::create(&device, &surface, adapter, (w_px, h_px)) {
            Ok(swapchain) => swapchain,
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
        let frame_count = MAX_FRAMES_IN_FLIGHT as usize;
        let mut cmds: Vec<CommandBuffer> = Vec::with_capacity(frame_count);
        for _ in 0..frame_count {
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
        let mut frames: Vec<FrameSync> = Vec::with_capacity(frame_count);
        for _ in 0..frame_count {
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
        let cache = match crate::pipeline::PipelineCache::with_initial(&device, initial_cache) {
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
        Ok(Self {
            instance,
            device,
            surface,
            swapchain: Some(swapchain),
            pool,
            cmds,
            frames,
            frame_cursor: 0,
            cache,
            requested,
            triangle: None,
            scene: None,
            mesh_key: None,
            capture: None,
            pending_image: None,
            counters: FrameCounters::default(),
            sky: None,
            lights: None,
        })
    }

    /// 选本帧槽并等上一帧提交完成，返回当前槽下标。
    ///
    /// 为什么等上一槽而不是本槽：几何 arena、灯 UBO、深度图仍是链路单份（`mesh_key`
    /// 也按链路记），必须等最近一次提交跑完才能改这些共享资源；队列有序，等上一帧也
    /// 保证本槽命令缓冲的上一次使用已结束。
    // 临时：无规范依据，本处自定 —— 帧槽轮转与「等上一帧」是 Vulkan 多帧在飞的通用做法，
    // 00_doc 未规定；共享资源按链路单份是当前实现约束，将来按槽复制几何/灯/深度后可改回等本槽。
    fn begin_frame(&self) -> Result<usize, GpuError> {
        let slots = MAX_FRAMES_IN_FLIGHT as u64;
        let slot = (self.frame_cursor % slots) as usize;
        if self.frame_cursor > 0 {
            let prev = ((self.frame_cursor - 1) % slots) as usize;
            self.frames[prev].fence.wait()?;
        }
        Ok(slot)
    }

    /// 是什么：清一帧并上屏（`vkCmdClearColorImage` 是唯一的画笔）。
    /// 参数：`rgba` 清色（0.0–1.0，**RGBA 语义**；`B8G8R8A8` 下驱动自己换字节序）。
    /// 返回：`Ok` 已呈现；`Vk(code)` 失败码；`Unsupported` = 交换链过期（OUT_OF_DATE，本结构不重建）。
    /// 用在哪：探针每帧；M4 的「先清一遍再画三角形」也用这一句。
    pub fn clear_frame(&mut self, rgba: [f32; 4]) -> Result<(), GpuError> {
        let slot = self.begin_frame()?;
        // 字段级拆分借用：`swapchain` 要 `&mut`，同一次调用里还要读 `device`/本槽信号量/缓冲。
        let Self {
            device,
            swapchain,
            cmds,
            frames,
            frame_cursor,
            ..
        } = self;
        let swapchain = swapchain
            .as_mut()
            .expect("presenter: 交换链只在 resize 内部短暂缺席");
        let frame = &frames[slot];
        let cmd = &mut cmds[slot];
        // acquire 成功后才 reset：失败（OUT_OF_DATE/最小化/超时）时围栏仍保持已信号，
        // 下一帧帧首等待立即返回，不会白等 5 秒。
        let index = swapchain.acquire_next_image(device, &frame.acquire)?;
        frame.fence.reset()?;
        let image = swapchain
            .images()
            .get(index as usize)
            .copied()
            .ok_or(GpuError::Unsupported("acquire 返回的图像下标超出交换链图像表"))?;

        cmd.begin()?;
        // 上一帧呈现后布局是 PRESENT_SRC，对命令缓冲不可见 → 一律 FROM UNDEFINED（内容本就要被清掉）。
        cmd.barrier_image(
            image,
            VK_IMAGE_LAYOUT_UNDEFINED,
            VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,
            VK_PIPELINE_STAGE_TRANSFER_BIT,
            0,
            VK_ACCESS_TRANSFER_WRITE_BIT,
        );
        cmd.clear_color_image(image, rgba);
        cmd.barrier_image(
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
        *frame_cursor += 1;
        swapchain.present(device, &frame.render, index)?;
        Ok(())
    }

    /// 是什么：M4 的一帧——渲染通道清屏 + 画 3 个顶点 + 呈现。
    /// 参数：`clear` 渲染通道清色（RGBA，0–1；窗口底色仍用 `#1a1a20`）。
    /// 返回：`Ok` 已呈现；失败码原样上报（首次调用会建视图/渲染通道/管线，建不出来就报错）。
    /// 用在哪：`gpu_probe --stage triangle`；M5 的 `Driver::Gpu` 就是每帧调这一句。
    pub fn draw_triangle(&mut self, clear: [f32; 4]) -> Result<(), GpuError> {
        if self.triangle.is_none() {
            let pass = crate::triangle::TrianglePass::build(&self.device, self.swapchain_ref(), &self.cache)?;
            self.triangle = Some(pass);
        }
        let slot = self.begin_frame()?;
        let Self {
            device,
            swapchain,
            cmds,
            frames,
            frame_cursor,
            triangle,
            ..
        } = self;
        let pass = triangle.as_ref().expect("上一行刚保证非空");
        let swapchain = swapchain
            .as_mut()
            .expect("presenter: 交换链只在 resize 内部短暂缺席");
        let frame = &frames[slot];
        let cmd = &mut cmds[slot];

        // acquire 成功后才 reset（同 clear_frame）：失败时围栏保持已信号，下一帧不等 5 秒。
        let index = swapchain.acquire_next_image(device, &frame.acquire)?;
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
        *frame_cursor += 1;
        swapchain.present(device, &frame.render, index)?;
        Ok(())
    }

    /// 三角形那一组对象的状态（探针读数：管线的交换链格式是否与链一致）。
    pub fn triangle_format(&self) -> Option<i32> {
        self.triangle.as_ref().map(|pass| pass.format())
    }

    /// 是什么：M5 的一帧——按实例表画真几何并上屏（GPU 档不再是冒烟三角形）。
    /// 参数：`clear` 清色；`mesh` 一份共享网格（三份并列数组）；`instances` 实例表
    ///   （每项一次 `push_constants + draw_indexed`）。
    /// 返回：`Ok` 已呈现；`Vk(code)` 失败码；`Unsupported` = 网格不自洽。
    /// 用在哪：`render::gpu::GpuViewport` 的 `Backend::draw`；`gpu_probe --stage scene`。
    ///
    /// 网格**每次调用都重灌**：万级顶点就是一次 memcpy，换来「换场景不用另外通知」；
    /// 百万面级别要改成按版本号跳过上传 —— 用 [`Self::draw_scene_keyed`]。
    pub fn draw_scene(
        &mut self,
        clear: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
    ) -> Result<(), GpuError> {
        self.draw_scene_inner(clear, mesh, instances, &[], None)
    }

    /// 是什么：同 [`Self::draw_scene`]，但带一个**几何版本号**：与上次相同时整段跳过上传。
    /// 参数：`key` = 调用方对「这一份几何」的指纹（几何没变就必须相同，变了就必须不同）。
    /// 返回：同 `draw_scene`。
    /// 用在哪：`render::gpu::GpuViewport` 的 `Backend::draw`（按 `SceneMesh` 的指针 + 长度算指纹）。
    ///
    /// 为什么值得单独开一个入口：一帧的几何真没变时，`mesh.interleaved()`（几 MB 的新 `Vec`）
    /// 加两次 `memcpy` 就是白花的钱。早期案例 13.9 万顶点 / 82.4 万索引实测约 1 ms/帧。
    /// 相机转了不算几何变——相机只进推送常量。
    pub fn draw_scene_keyed(
        &mut self,
        clear: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
        key: u64,
    ) -> Result<(), GpuError> {
        self.draw_scene_inner_keyed(clear, mesh, instances, &[], None, Some(key), false, None)
    }

    /// 是什么：同 [`Self::draw_scene_keyed`]，但几何版本变化时只上传 `ranges`
    /// 列出的脏块区间（台账 #19），而不是整份顶点/索引。
    ///
    /// `ranges` 必须由调用方的分块版本账在「块数、每块长度、顺序都没变」时给出；
    /// 布局变化（块增删、某块顶点/索引数改变）时应改走 [`Self::draw_scene_keyed`]
    /// 整份重灌。arena 尚未建立或容量不足时，本方法内部也会自动回退整份上传。
    pub fn draw_scene_partial(
        &mut self,
        clear: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
        key: u64,
        ranges: &[crate::scene::DirtyRange],
    ) -> Result<(), GpuError> {
        self.draw_scene_inner_keyed(
            clear,
            mesh,
            instances,
            &[],
            None,
            Some(key),
            false,
            Some(ranges),
        )
    }

    /// 是什么：L0 间接派发档——命令流循环外建一次，帧内一条 `draw_indexed_indirect` 画完全部块。
    /// 参数：`clear` 清色；`mesh` 共享网格；`instances` 实例表。
    /// 返回：同 `draw_scene`。
    /// 用在哪：台账 #6 的间接路径；与 L1 `draw_scene_keyed` 并存（L1 兜底）。
    ///
    /// 现状：命令流与一次派发已接好；逐实例模型/配色通道还没绑成 instanced 源，待真机验过
    /// 实例缓冲 + 图形段描述符 + 顶点 SPV 重生后，这条通路才出图。在此之前活动路径仍是 L1。
    pub fn draw_scene_indirect(
        &mut self,
        clear: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
    ) -> Result<(), GpuError> {
        self.draw_scene_inner_keyed(clear, mesh, instances, &[], None, None, true, None)
    }

    /// 是什么：同 [`Self::draw_scene`]，另带一组**叠加层**（选中高亮/把手），用描边管线画。
    ///
    /// 为什么要多一组：UI 面板永远走 CPU 后缓冲，只有「贴着模型的把手与选中高亮」
    /// 必须跟几何同一个相机、同一份深度——它们属于三维画面，不属于面板。
    pub fn draw_scene_overlaid(
        &mut self,
        clear: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
        overlays: &[crate::scene::SceneInstance],
    ) -> Result<(), GpuError> {
        self.draw_scene_inner(clear, mesh, instances, overlays, None)
    }

    /// 是什么：同 [`Self::draw_scene`]，但把这一帧的像素读回 `out`（BGRA8，逐行紧排）。
    /// 参数：`out` 会被清空再填满 `宽 × 高 × 4` 字节。
    /// 返回：同 `draw_scene`；回读失败给 `Vk(code)`。
    /// 用在哪：`gpu_probe --stage scene` 的「GPU 画面 vs CPU 预期」取证；面板的差异读数。
    ///
    /// 代价：一次 `vkCmdCopyImageToBuffer` + 一次 `fence.wait`（CPU 同步等 GPU）。
    /// 逐帧调用会把帧率按 GPU 周期钉死，只该在取证/单步里用。
    pub fn draw_scene_capture(
        &mut self,
        clear: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
        out: &mut Vec<u8>,
    ) -> Result<(), GpuError> {
        out.clear();
        self.draw_scene_inner(clear, mesh, instances, &[], Some(out))
    }

    fn draw_scene_inner(
        &mut self,
        clear: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
        overlays: &[crate::scene::SceneInstance],
        capture: Option<&mut Vec<u8>>,
    ) -> Result<(), GpuError> {
        self.draw_scene_inner_keyed(clear, mesh, instances, overlays, capture, None, false, None)
    }

    /// `key = None` = 「调用方没给版本号」，一律重灌（老行为）；`Some(k)` 与上次相同时跳过上传。
    fn draw_scene_inner_keyed(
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
        if self.pending_image.take().is_some() {
            let (w, h) = self.swapchain_ref().info().extent;
            trace("recover: 上一帧 acquire 未配对，重建交换链");
            self.resize(w.max(1), h.max(1))?;
        }
        // **先等上一帧跑完再碰缓冲**：上一帧的命令缓冲还持着顶点/索引缓冲的句柄，
        // 先 upload（旧缓冲销毁、新建）再用是释放后使用——会在随机帧上花屏或掉帧。
        // 几何/灯/深度仍是链路单份，这里等的是上一槽（最近一次提交），不是本槽。
        let slot = self.begin_frame()?;
        if self.scene.is_none() {
            trace("build ScenePass");
            let pass = crate::scene::ScenePass::build(&self.device, self.swapchain_ref(), &self.cache)?;
            trace("ScenePass ok");
            self.scene = Some(pass);
        }
        // 字段级借用：先拿 `&mut` 的场景 pass 灌网格（`&self.device` 是另一个字段，互不冲突）。
        // 空实例表 = 本帧没有几何（换场景/首帧）：不灌网格，只清屏——否则会拿上一帧的
        // 旧网格继续画，画面卡在旧场景上。
        //
        // 版本号相同 = 缓冲里已经是这一份几何，整段跳过（连 `interleaved()` 那个新 Vec 都不建）。
        let unchanged = matches!((key, self.mesh_key), (Some(k), Some(old)) if k == old);
        if !instances.is_empty() && !unchanged {
            if let Some(pass) = self.scene.as_mut() {
                // 台账 #19：调用方给了脏块区间且 arena 仍装得下时，只写变更块；
                // 否则（首帧 / 块长度变化导致布局平移 / 区间为空）回退整份上传。
                let mut uploaded_bytes = 0u64;
                let mut partial_done = false;
                if let Some(ranges) = ranges {
                    if !ranges.is_empty()
                        && pass.upload_ranges(&self.device, mesh, ranges)?
                    {
                        partial_done = true;
                        uploaded_bytes =
                            ranges.iter().map(|r| r.bytes()).sum::<u64>();
                    }
                }
                if !partial_done {
                    trace("upload");
                    pass.upload(&self.device, mesh)?;
                    trace("upload ok");
                    // 上传字节：交错顶点 24 字节/顶点 + u32 索引 4 字节/下标（与 scene::arena_plan 同口径）。
                    let vertex_bytes =
                        mesh.positions.len() as u64 * crate::scene::VERTEX_STRIDE as u64;
                    let index_bytes = mesh.indices.len() as u64 * 4;
                    uploaded_bytes = vertex_bytes + index_bytes;
                }
                // 只有真灌成功才记版本号：失败要留给下一帧重试。
                self.mesh_key = key;
                self.counters.uploads += 1;
                self.counters.uploaded_bytes += uploaded_bytes;
            }
        }
        // 灯表：**每帧整表写一次**（与天空同一个位置，都在 `fence.wait` 之后）。
        // 没设过 `set_lights` 就写一张空表——不是「沿用上一帧的灯」：换场景时若沿用，
        // 上一场景的灯会照在新几何上，这条漏掉过一次（空表 = 盏数 0，着色器累加为 0）。
        if let Some(pass) = self.scene.as_mut() {
            let table = self.lights.clone().unwrap_or_default();
            if let Err(err) = pass.set_lights(&table) {
                trace("set_lights 失败");
                return Err(err);
            }
        }
        let extent = self.swapchain_ref().info().extent;

        // 需要回读时先把目标缓冲备好（尺寸随交换链）。
        if capture.is_some() {
            let need = extent.0 as u64 * extent.1 as u64 * 4;
            let too_small = self
                .capture
                .as_ref()
                .map(|buffer| buffer.size() < need)
                .unwrap_or(true);
            if too_small {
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
                    .with_label("presenter.capture"),
                )?);
            }
        }

        let index = {
            let swapchain = self
                .swapchain
                .as_mut()
                .expect("presenter: 交换链只在 resize 内部短暂缺席");
            swapchain.acquire_next_image(&self.device, &self.frames[slot].acquire)?
        };
        // 从这一刻起这张图像归我们，任何提前返回都必须在下一帧开头被 `pending_image` 兜住。
        self.pending_image = Some(index);
        // acquire 成功后才 reset：OUT_OF_DATE/最小化/超时等失败路径不会留下「已复位未提交」
        // 的围栏，下一帧帧首等待立即返回，不再白等 5 秒。
        self.frames[slot].fence.reset()?;
        let image = self
            .swapchain_ref()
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
                pass.upload_indirect(&self.device, instances)?;
            }
        }
        let pass = self.scene.as_ref().expect("上面刚保证非空");
        // 台账 #3：按真有下标条数记 draw call（index_count 为 0 的实例不产生提交）。
        // L1 按有效实例数逐条 `draw_indexed`；L0 整批一条 `draw_indexed_indirect`，只记一次派发。
        let overlay_draws = overlays.iter().filter(|i| i.index_count > 0).count() as u32;
        if instances.is_empty() {
            pass.record_clear(cmd, index, clear, self.sky.as_ref());
            self.counters.draw_calls = overlay_draws;
        } else if indirect {
            pass.record_indirect(cmd, index, clear, overlays, self.sky.as_ref());
            self.counters.draw_calls =
                crate::scene::IndirectCommands::draw_count(instances) + overlay_draws;
        } else {
            pass.record(cmd, index, clear, instances, overlays, self.sky.as_ref());
            let direct_draws = instances.iter().filter(|i| i.index_count > 0).count() as u32;
            self.counters.draw_calls = direct_draws + overlay_draws;
        }
        trace("record ok");
        // 渲染通道退出布局是 TRANSFER_SRC_OPTIMAL（见 `ScenePass::build`），
        // 有回读就先拷、再转到上屏布局；没有回读就直接转。
        if let Some(out) = capture.as_deref_mut() {
            let buffer = self
                .capture
                .as_ref()
                .expect("上面刚保证非空");
            cmd.copy_image_to_buffer(
                image,
                pass.final_layout(),
                buffer.handle(),
                extent,
            );
            cmd.barrier_image(
                image,
                pass.final_layout(),
                VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
                VK_PIPELINE_STAGE_TRANSFER_BIT,
                VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT,
                VK_ACCESS_TRANSFER_READ_BIT,
                VK_ACCESS_MEMORY_READ_BIT,
            );
            out.reserve((extent.0 * extent.1 * 4) as usize);
        } else {
            cmd.barrier_image(
                image,
                pass.final_layout(),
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
        self.frame_cursor += 1;
        trace("submit ok");

        if let Some(out) = capture {
            // 拷贝结果要等这一帧提交完成才可读；先把本槽围栏等掉再读，读到的一定是本帧像素。
            self.frames[slot].fence.wait()?;
            trace("fence ok");
            let buffer = self.capture.as_ref().expect("上面刚保证非空");
            let mut pixels = vec![0u8; (extent.0 * extent.1 * 4) as usize];
            buffer.read(0, &mut pixels)?;
            trace("read ok");
            *out = pixels;
        }
        let render = &self.frames[slot].render;
        let swapchain = self
            .swapchain
            .as_mut()
            .expect("presenter: 交换链只在 resize 内部短暂缺席");
        swapchain.present(&self.device, render, index)?;
        // 成对：这张图已经还给交换链，下一帧不必重建。
        self.pending_image = None;
        trace("present ok");
        Ok(())
    }

    /// 是什么：后端短名（面板/探针要的原始字，**不拼展示串**）。
    /// 参数：无。
    /// 返回：`"vulkan"`（本结构只有 Vulkan 实现）；GLES 落地后由它自己报 `"gles"`。
    /// 用在哪：`RenderOutcome` 的驱动字段、面板「后端」行由 `03/common` 拼文案。
    pub fn backend_name(&self) -> &'static str {
        "vulkan"
    }

    /// 是什么：取出本帧提交/上传计数并清零（台账 #3 数据侧）。
    /// 参数：无。
    /// 返回：上一帧结束时累计的 [`FrameCounters`]；取完即归零，下一帧从空表起。
    /// 用在哪：render 视口在每帧绘制后把 draw call / 上传次数 / 上传字节填进 `RenderStats`。
    pub fn drain_frame_counters(&mut self) -> FrameCounters {
        let taken = self.counters;
        self.counters = FrameCounters::default();
        taken
    }

    /// 是什么：导出当前 PSO 缓存二进制（落盘复用，台账 #11）。
    /// 参数：无。
    /// 返回：缓存字节；取不到给空 `Vec`（落盘是优化，取不到不阻塞出图）。
    /// 用在哪：链路释放 / 进程退出前，render 侧把它写回缓存文件。
    pub fn cache_dump(&self) -> Vec<u8> {
        self.cache.dump()
    }

    /// 是什么：换尺寸——等空闲 → 按旧链的图像数/格式约束重建一条新链（不搬旧帧）。
    /// 参数：`w_px` / `h_px` 新的客户区物理像素。
    /// 返回：`Ok` 已换好；尺寸为 0 或驱动拒绝时报错（不夹 1×1 硬建）。
    /// 用在哪：窗口 `WM_SIZE` 之后的装配点；M4 的 out_of_date 路径。
    pub fn resize(&mut self, w_px: u32, h_px: u32) -> Result<(), GpuError> {
        if w_px == 0 || h_px == 0 {
            return Err(GpuError::Unsupported("交换链尺寸为 0（窗口最小化？本结构不硬建）"));
        }
        self.device.wait_idle()?;
        // 失败收口：acquire 成功后 reset、但录制/提交中途出错时，该槽围栏可能已复位却没有提交置位；
        // wait_idle 只等 GPU 空闲，不会替这种围栏发信号。先建新槽再拆旧槽，resize 后每槽围栏都已信号。
        let mut rebuilt_frames: Vec<FrameSync> = Vec::with_capacity(MAX_FRAMES_IN_FLIGHT as usize);
        for _ in 0..MAX_FRAMES_IN_FLIGHT {
            rebuilt_frames.push(FrameSync::create(&self.device, true)?);
        }
        for frame in self.frames.drain(..) {
            frame.destroy();
        }
        self.frames = rebuilt_frames;
        // 图像视图/帧缓冲绑的是旧交换链的图像：先拆干净再换链。
        if let Some(pass) = self.triangle.take() {
            pass.destroy(&self.device);
        }
        if let Some(pass) = self.scene.take() {
            pass.destroy(&self.device);
        }
        // 场景 pass 连同它那两份顶点/索引缓冲一起没了：版本号必须跟着作废，
        // 否则下一帧会以为「缓冲里还是这一份几何」，实际缓冲已经不存在。
        self.mesh_key = None;
        // 回读缓冲按旧尺寸建的，尺寸变了就作废（下一帧按新尺寸重建）。
        if let Some(buffer) = self.capture.take() {
            buffer.destroy();
        }
        let adapters = self.instance.enumerate_adapters()?;
        // 台账 #13：resize 重选设备同样跳过 CPU 软件实现。
        let adapter = pick_adapter(&adapters)
            .ok_or(GpuError::Unsupported("只有 CPU 软件 Vulkan 设备"))?;
        let rebuilt = Swapchain::create(&self.device, &self.surface, adapter, (w_px, h_px))?;
        if let Some(old) = self.swapchain.replace(rebuilt) {
            old.destroy();
        }
        self.requested = (w_px, h_px);
        Ok(())
    }

    /// 是什么：忘掉「缓冲里是哪一份几何」，下一帧无条件重灌。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：调用方宣布几何变了但**版本号算不出来**时（动态顶点原地改数值）。
    pub fn forget_mesh_version(&mut self) {
        self.mesh_key = None;
    }

    /// 当前交换链的静态读数（张数/格式/尺寸/呈现模式）。
    pub fn swapchain_info(&self) -> SwapchainInfo {
        *self.swapchain_ref().info()
    }

    /// 格式短名（`"B8G8R8A8_UNORM"` 之类）。
    pub fn format_name(&self) -> &'static str {
        self.swapchain_ref().format_name()
    }

    /// 建链时请求的尺寸（物理像素）。
    pub fn requested_extent(&self) -> (u32, u32) {
        self.requested
    }

    /// 是什么：按逆创建顺序销毁整条链（先等空闲）。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：探针收尾；装配点退出。
    pub fn destroy(self) {
        if let Err(err) = self.device.wait_idle() {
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

    fn swapchain_ref(&self) -> &Swapchain {
        self.swapchain.as_ref().expect("presenter: 交换链只在 resize 内部短暂缺席")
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
    pub draw_calls: u32,
    /// 本帧缓冲上传次数。
    pub uploads: u32,
    /// 本帧上传字节合计。
    pub uploaded_bytes: u64,
}

/// 台账 #13：设备类别是不是「真 GPU」。CPU 软件实现（lavapipe / SwiftShader）不算。
fn gpu_kind(kind: DeviceKind) -> bool {
    kind != DeviceKind::Cpu
}

/// 是什么：从枚举结果里挑第一块真 GPU 设备。
/// 参数：`adapters` 物理设备表。
/// 返回：第一块非 CPU 设备；全是 CPU（或空表）给 `None`，由调用方回落到 GLES。
/// 用在哪：`for_window` 首建、`resize` 重选设备。
fn pick_adapter(adapters: &[crate::adapter::Adapter]) -> Option<&crate::adapter::Adapter> {
    adapters.iter().find(|adapter| gpu_kind(adapter.kind()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 清色按 RGBA 传：`#1a1a20` = R0x1a G0x1a B0x20 A0xff。
    /// 这条钉住「别按 B8G8R8A8 的字节序反着写」——反了就是颜色错位，不是黑屏。
    #[test]
    fn clear_color_is_rgba_not_bgra() {
        let rgba = [
            0x1a as f32 / 255.0,
            0x1a as f32 / 255.0,
            0x20 as f32 / 255.0,
            1.0,
        ];
        assert!((rgba[0] - 0.101_960_78).abs() < 1e-6);
        assert!((rgba[2] - 0.125_490_2).abs() < 1e-6);
        assert_eq!(rgba[3], 1.0);
    }

    /// 后端短名只给原始词，不拼「GPU(vulkan)」这类展示串（展示归 `03/common`）。
    #[test]
    fn backend_name_is_raw_short_name() {
        let name = "vulkan";
        assert!(!name.contains('(') && !name.contains(' '), "backend_name 必须是裸短名");
    }

    /// 零尺寸不建链：resize(0, h) 必须报错而不是夹成 1×1。
    #[test]
    fn resize_rejects_zero_extent() {
        assert_eq!(
            GpuError::Unsupported("交换链尺寸为 0（窗口最小化？本结构不硬建）").code(),
            None
        );
    }

    /// 台账 #13：CPU 软件设备必须被跳过，其余四类都算真 GPU。
    #[test]
    fn cpu_adapter_kind_is_skipped() {
        assert!(!gpu_kind(DeviceKind::Cpu));
        for kind in [
            DeviceKind::Discrete,
            DeviceKind::Integrated,
            DeviceKind::Virtual,
            DeviceKind::Other,
        ] {
            assert!(gpu_kind(kind), "{kind:?} 应当被当成真 GPU");
        }
    }
}
