// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GPU 视口渲染器。
//! 参数和返回：GpuViewport 的创建、逐帧渲染与 resize。
//! 一般用法：需要真实显卡与交换链，初始化失败要能回落软件档。
//! 用在案例：3D 案例 的 GPU 档

use crate::light::Light;
use crate::pipeline::{RenderFrame, RenderOutcome, RendererId, SurfaceParams, TargetRef, ViewportRenderer};
use crate::pipeline_cache::PipelineCacheFile;
use crate::stats::RenderStats;
use geom23_core::math::color::Color;
use geom23_core::math::mat::Mat4;
use geom23_core::math::vec::Vec3;
use geom23_core::view::Driver;
use geom23_gpu::gles;
use geom23_gpu::presenter::{FrameCounters, Presenter};
use geom23_gpu::scene::{PushConstants, SceneInstance, SceneMesh};

/// 稳定短名。案例侧 `select(RendererId::from_static(GPU_VIEWPORT_ID))` 用同一个字面量。
pub const GPU_VIEWPORT_ID: &str = "geom23.gpu";

/// 上屏底色默认值（RGBA，0–1）：与 CPU 档 `SoftViewport` 的 `DEFAULT_CLEAR`（`0x101418`）同色。
/// 案例要自己的主题色就走 [`GpuViewport::set_clear`]，不许在 SDK 里写死别家的主题。
const GPU_BG: [f32; 4] = [
    0x10 as f32 / 255.0,
    0x14 as f32 / 255.0,
    0x18 as f32 / 255.0,
    1.0,
];

/// 基色表的兜底色（与 CPU 档 `DEFAULT_BASE` 一致）。
const GPU_BASE: Color = Color::from_hex(0xB0B8C4);
/// 环境光兜底（与 CPU 档 `DEFAULT_AMBIENT` 一致）。

/// Vulkan 裁剪空间的 `+Y` 朝下，而 core 的投影按数学习惯 `+Y` 朝上：
/// 这一下在 CPU 侧折进 MVP，着色器里就只剩一句 `mvp * pos`（数学不出 SDK 的门）。
fn flip_y() -> Mat4 {
    // 唯一转换点：Vulkan 裁剪空间 Y 翻转，全仓仅此一处
    // 方向与符号约定：只折进 Vulkan 的 MVP；着色器里不再翻，视口高度也不取负（`gpu::triangle::viewport_of`）。
    // 折完之后世界 CCW 的正面在 NDC 里呈逆时针，故管线要 `BACK + COUNTER_CLOCKWISE`（`gpu::scene`）。
    Mat4::from_cols(
        [1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    )
}

/// 本机 Vulkan 运行时能不能用（进程内只探一次）。
///
/// 是什么：真建一次 `Instance` 来判断，不看文件在不在。
/// 参数：无。
/// 返回：能建出实例给 `true`。
/// 用在哪：三档可用性的 `vulkan` 位。
pub fn vulkan_ready() -> bool {
    static READY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *READY.get_or_init(|| geom23_gpu::instance::Instance::new("geom23").is_ok())
}

/// 本机 GLES 运行时能不能用（进程内只探一次）。
///
/// 是什么：按 `GEOM23_ANGLE_DIR` → 程序目录 → 浏览器目录 → 已装 Chromium 应用的顺序，
/// 找一份**同位数**的 ANGLE（`libEGL` + `libGLESv2`）并真加载一次。
/// 参数：无。
/// 返回：能加载给 `true`；只有 32 位 ANGLE 而本进程是 64 位时给 `false`（位数不符加载必失败）。
/// 用在哪：三档可用性的 `gles` 位。
pub fn gles_ready() -> bool {
    gles::ready()
}

/// GPU 后端档位（SDK 原始枚举，不带展示文案）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuApi {
    /// Vulkan。
    Vulkan,
    /// OpenGL ES（本机靠 ANGLE 提供 EGL + GLES2）。
    Gles,
}

/// 首档决策：本帧该选哪个视口、钉哪条 GPU 链。
///
/// 是什么：把「用户点名哪一档」与「本机哪档真能用」合成一个结论，策略只写在这一处，
/// 案例不再各自抄一遍默认规则。
/// 字段：`viewport` = 视口短名（`GPU_VIEWPORT_ID` 或 `SOFT_VIEWPORT_ID`）；
///   `api` = 该钉的 GPU 链，选 CPU 档时为 `None`。
/// 用在哪：案例装配 `Renderers` 时，`let t = default_tier(env)` → `set_backend(t.api)` → `select(t.viewport)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TierChoice {
    /// 视口短名。
    pub viewport: &'static str,
    /// 要钉的 GPU 链；CPU 档为 `None`。
    pub api: Option<GpuApi>,
}

/// 按点名 + 本机可用性决定首帧档位（`GEOM23_DRIVER` 的解析结果由调用方传进来）。
///
/// 参数：`requested` = 用户点名的档（`"cpu"` / `"vulkan"` / `"vk"` / `"gles"`，大小写与空白不敏感）；
///   `None` 表示没点名。
/// 返回：**没点名一律 CPU**（案例开窗就先看到完整场景）；点名 `vulkan` / `gles`
///   按点名的链钉死（失败也**不会**静默换成另一条 GPU 链或 CPU）。
///   为什么默认不再是 GPU：CPU 软光栅是完整性基准，GPU 档要由用户显式点名启用。
/// 用在哪：3D 案例 / 3D 案例 的装配阶段；探针不走这里（它按 `--stage` 单独建）。
pub fn default_tier(requested: Option<&str>) -> TierChoice {
    let pick = |api: GpuApi| TierChoice {
        viewport: GPU_VIEWPORT_ID,
        api: Some(api),
    };
    match requested.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("gles") => pick(GpuApi::Gles),
        Some("vulkan") | Some("vk") => pick(GpuApi::Vulkan),
        // `cpu` 与「没点名」同一档：场景由软光栅画全。
        _ => TierChoice {
            viewport: crate::soft::SOFT_VIEWPORT_ID,
            api: None,
        },
    }
}

/// 已建起的一条上屏链路。
enum Backend {
    Vulkan(Presenter),
    Gles(gles::GlesPresenter),
}

impl Backend {
    fn name(&self) -> &'static str {
        match self {
            Self::Vulkan(p) => p.backend_name(),
            Self::Gles(p) => p.backend_name(),
        }
    }

    fn requested_extent(&self) -> (u32, u32) {
        match self {
            Self::Vulkan(p) => p.requested_extent(),
            Self::Gles(p) => p.requested_extent(),
        }
    }

    fn resize(&mut self, w_px: u32, h_px: u32) -> bool {
        match self {
            Self::Vulkan(p) => p.resize(w_px, h_px).is_ok(),
            Self::Gles(p) => p.resize(w_px, h_px).is_ok(),
        }
    }

    /// 本帧交给 GPU 画一遍；返回 `(实际提交的三角形数, 本帧提交/上传计数)`。
    ///
    /// `cache` 是跨帧的几何摊平缓存（`GpuViewport::shape`）：几何没变就复用，
    /// 只重算每帧都会变的推送常量（相机 / 眼睛 / 材质 / 灯）。
    /// 三个后端入口（Vulkan/GLES 提交、离屏读回）都经 [`ensure_shape`] 取几何，
    /// 键只算一次、摊平只做一次。
    fn draw(
        &mut self,
        frame: &RenderFrame<'_>,
        look: &Look,
        clear: &[f32; 4],
        cache: &mut Option<(u64, Shape)>,
        // 台账 #19：逐块版本账，几何变化时决定整份/增量上传。
        ledger: &mut ChunkUploadLedger,
        // GLES 档的离屏读回落点（Vulkan 档不写它）：出参而不是字段，是为了在
        // 「`match self` 已把 `self` 借给 `p`」的臂里还能往外送像素。
        out_frame: &mut Option<(u32, u32, Vec<u8>)>,
    ) -> Result<(usize, FrameCounters), String> {
        // `GEOM23_GPU_PROF=1`：把这一帧切成「装配（CPU 摊平 + 上传）」与「提交（含 vk 侧等待）」两段。
        // 只为定位「场景那几毫秒到底在哪」，默认不打印（打印本身会把数字抬高）。
        let prof = std::env::var_os("GEOM23_GPU_PROF").is_some();
        let t0 = std::time::Instant::now();
        match self {
            Self::Vulkan(p) => {
                let (key, shape, reused) = ensure_shape(frame, cache);
                let t_build = t0.elapsed().as_secs_f32() * 1e3;
                let instances = shape.instances(frame, look, true);
                // 天空：本帧几何用的同一个 VP（Vulkan 档折了 Y 翻转），逆矩阵交给全屏着色器
                // 逐像素反解视线——两处的 NDC 必须同源，否则地平线和地面错开一条缝。
                let vp = flip_y() * *frame.camera.view_projection();
                p.set_sky(look.sky.map(|src| src.to_push(vp)));
                // 灯表：**整表进 GPU**（规范 §29.3，`LIGHT_CAP` 个槽位 + 超限盏数如实上报）。
                // 与天空同位置设置：都在 `draw_scene*` 之前，一帧一份。
                p.set_lights(Some(look.light_table()));
                let t_inst = t0.elapsed().as_secs_f32() * 1e3 - t_build;
                // 台账 #19：缓存命中（几何没变）时 presenter 自身的 mesh_key 会跳过上传；
                // 只有真重建了 Shape 才问分块账——布局不变且仅个别块变 → 增量区间写，
                // 首帧/块长变化 → 整份（draw_scene_keyed）。
                let decision = if reused {
                    ChunkUploadDecision::Unchanged
                } else {
                    ledger.observe(&shape.chunks)
                };
                let out = match decision {
                    ChunkUploadDecision::Partial(ranges) => p.draw_scene_partial(
                        *clear,
                        &shape.mesh(),
                        &instances,
                        key,
                        &ranges,
                    ),
                    _ => p.draw_scene_keyed(*clear, &shape.mesh(), &instances, key),
                };
                if prof {
                    eprintln!(
                        "[gpu] 装配 {:.2}（摊平 {} · 实例 {:.2}）· 提交 {:.2} ms · 顶点 {} 索引 {} 实例 {} · key {:x}",
                        t_build + t_inst,
                        if reused { "复用" } else { "重建" },
                        t_inst,
                        t0.elapsed().as_secs_f32() * 1e3 - t_build - t_inst,
                        shape.positions.len(),
                        shape.indices.len(),
                        instances.len(),
                        key
                    );
                }
                // 台账 #3：本帧 draw call / 上传次数 / 上传字节从 Vulkan 侧计数取出。
                let counters = p.drain_frame_counters();
                match out {
                    Ok(()) => Ok((shape.triangles(&instances), counters)),
                    Err(err) => Err(format!("vulkan 场景提交失败：{err}")),
                }
            }
            Self::Gles(p) => {
                // GLES 的 NDC 与 core 的投影同为 `+Y` 朝上，不需要 Y 翻转。
                let (_key, shape, _reused) = ensure_shape(frame, cache);
                let instances = shape.instances(frame, look, false);
                let mesh = shape.mesh();
                // 天空与 B 链同一份数据，只是不折 Y（本档 NDC 与 core 同向）。
                p.set_sky(look.sky.map(|src| src.to_push(*frame.camera.view_projection())));
                // 灯表：与 B 链同一份（§29.3），GLES 侧走 `glUniform4fv(u_lights, 32, …)`。
                p.set_lights(Some(look.light_table()));
                // **离屏读回**：GLES 档画的是自己的离屏帧缓冲，窗口收不到像素，
                // 所以这一帧必须读回来交给上层贴软目标（见 `gles_frame` 的注释）。
                let mut rgba = Vec::new();
                match p.draw_scene_capture(*clear, &mesh, &instances, &mut rgba) {
                    Ok(()) => {
                        let (w, h) = p.requested_extent();
                        *out_frame = Some((w, h, rgba));
                        // GLES 客户端数组不建 VBO/IBO，没有缓冲上传；draw call 数 = 实例数。
                        let counters = FrameCounters {
                            draw_calls: instances.len() as u32,
                            uploads: 0,
                            uploaded_bytes: 0,
                        };
                        Ok((shape.triangles(&instances), counters))
                    }
                    // 场景程序不可用（驱动/着色器）：如实报错，不再退冒烟三角形冒充成功。
                    Err(err) => Err(format!("gles 场景提交失败：{err}")),
                }
            }
        }
    }

    /// 同 [`Self::draw`]，但把这一帧的像素读回（RGBA8，首行在顶）；返回 `(宽, 高, 像素)`。
    ///
    /// 几何同样走 `cache`（与提交路径同一个键），读回不再每帧重新摊平。
    fn draw_capture(
        &mut self,
        frame: &RenderFrame<'_>,
        look: &Look,
        clear: &[f32; 4],
        cache: &mut Option<(u64, Shape)>,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        match self {
            Self::Vulkan(p) => {
                let (_key, shape, _reused) = ensure_shape(frame, cache);
                let instances = shape.instances(frame, look, true);
                let mesh = shape.mesh();
                let vp = flip_y() * *frame.camera.view_projection();
                p.set_sky(look.sky.map(|src| src.to_push(vp)));
                p.set_lights(Some(look.light_table()));
                let mut bgra = Vec::new();
                p.draw_scene_capture(*clear, &mesh, &instances, &mut bgra)
                    .map_err(|err| format!("vulkan 读回：{err}"))?;
                // 交换链是 `B8G8R8A8`：读回来逐像素换到 RGBA，跟 GLES/CPU 的通道序对齐。
                for px in bgra.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                let (w, h) = p.requested_extent();
                Ok((w, h, bgra))
            }
            Self::Gles(p) => {
                let (_key, shape, _reused) = ensure_shape(frame, cache);
                let instances = shape.instances(frame, look, false);
                let mesh = shape.mesh();
                p.set_sky(look.sky.map(|src| src.to_push(*frame.camera.view_projection())));
                // 灯表：与 B 链同一份（§29.3），GLES 侧走 `glUniform4fv(u_lights, 32, …)`。
                p.set_lights(Some(look.light_table()));
                let mut rgba = Vec::new();
                p.draw_scene_capture(*clear, &mesh, &instances, &mut rgba)
                    .map_err(|err| format!("gles 读回：{err}"))?;
                let (w, h) = p.requested_extent();
                Ok((w, h, rgba))
            }
        }
    }

    fn destroy(self) {
        match self {
            Self::Vulkan(p) => p.destroy(),
            Self::Gles(mut p) => p.destroy(),
        }
    }
}

/// 一帧的着色参数（CPU/GPU 两档共用同一份，差异只允许来自实现而不是参数）。
struct Look {
    /// 清屏色（RGBA 0–1）：与 CPU 档 `set_clear` 同一个钩子，两档的底必须是同一个色。
    clear: [f32; 4],
    /// 环境项的**天顶**色与**地平**色（线性，已折暖调）。
    ///
    /// `directional = false` 时这两位不参与（只用 `DomeLight` 的均匀辐照度，与 CPU 的
    /// `set_sky_tint(None)` 同一分支）。天光关 ≠ 没灯：这两位只管**环境项**。
    zenith: [f32; 3],
    horizon: [f32; 3],
    directional: bool,
    /// 背景要不要画渐变天空（`None` = 只清一色，与天光关时的 CPU 档同一支）。
    ///
    /// 与 `directional` 是两件事：环境项要不要方向色、背景要不要渐变，两者分开管。
    /// 两者由同一个 `Plan::env()` 生产，这里只做搬运。
    sky: Option<SkyPushSrc>,
    base: Color,
    bases: Vec<Color>,
    /// 按实例序号取材质（金属度/粗糙度），与 ases 同步换序；短表落回缺省材质。
    shadings: Vec<SurfaceParams>,
    lights: Vec<Light>,
    /// 顶点着色器的浮动位移：全局时间 `t`（秒）。
    ///
    /// 每实例的 `[振幅 米, 相位 弧度, 角速度 rad/s]` 在 `anim` 里，**由上游给全**。
    /// 渲染器不派生任何动画参数（`04_架构与依赖规则.md` §12.8 纪律 1）：相位按序号算、
    /// 角速度按序号抖，这类事一旦写在这里，同一条动画就会在 CPU 与 GPU 两档出现两套语义。
    /// 为什么要走推送常量而不是模型矩阵：GPU 档一帧只写这一个分量，CPU 侧不再逐实例算
    /// `Mat4`（248 块实测 0.05 ms，50 万块则是几十毫秒）。
    anim_t: f32,
    /// 每实例的 `[振幅, 相位, 角速度]`，按**提交顺序**排；短表落回「不动」（三项全零）。
    anim: Vec<[f32; 3]>,
}

/// 天空渐变的**原料**（还没乘相机）：两端色 + 暖调权重。
///
/// 为什么要分一层：相机（逆 VP）每帧都变、两色除非案例改天光否则不变，
/// 把「世界方向的色」和「哪个像素对应哪个方向」拆开，本帧的逆矩阵只在绘制时算一次。
#[derive(Clone, Copy, Debug, PartialEq)]
struct SkyPushSrc {
    zenith: [f32; 3],
    horizon: [f32; 3],
    /// 暖调权重（`SkyGradient::tint`）：CPU `color()` 里那个 `(1+0.35τ, 1+0.08τ, 1−0.20τ)`。
    tint: f32,
}

impl SkyPushSrc {
    /// 配上本帧的逆视图投影，变成能直接推给 `sky.frag` 的那 96 字节。
    ///
    /// `vp` 必须是**本帧几何用的那一个**（含 `flip`），否则天空和几何各按一套 NDC 反解，
    /// 地平线会与地面错开一条缝。
    fn to_push(self, vp: Mat4) -> geom23_gpu::scene::SkyPush {
        let inv = vp.inverse().unwrap_or(Mat4::IDENTITY);
        geom23_gpu::scene::SkyPush {
            inv_vp: inv.cols.concat().try_into().expect("4 列 × 4 = 16 个 f32"),
            zenith: [self.zenith[0], self.zenith[1], self.zenith[2], self.tint],
            horizon: [self.horizon[0], self.horizon[1], self.horizon[2], 0.0],
        }
    }
}

impl Look {
    fn base_for(&self, index: usize) -> Color {
        self.bases.get(index).copied().unwrap_or(self.base)
    }

    /// 与 `base_for` 同一套下标：短表落回缺省材质（完全粗糙的电介质）。
    fn shading_for(&self, index: usize) -> SurfaceParams {
        self.shadings.get(index).copied().unwrap_or_default()
    }

    /// 第一条平行光的 `(指向光源方向, 强度, 颜色)`；空表或非平行光 = 只有环境光。
    ///
    /// GPU 档的推送常量只有一个方向光通道（`light.xyz` + `light.w` 系数），点光 / 聚光 / 面光
    /// 的逐点衰减塞不进去，所以这一档只吃太阳；别的灯由 CPU 档算。空表时返回零强度，
    /// **不是**退回某个默认太阳——那会让「删掉太阳」在 GPU 档看不见效果。
    fn first_sun(&self) -> (Vec3, f32, Color) {
        match self.lights.first() {
            Some(Light::Distant(s)) => (s.dir.normalized_or_zero(), s.intensity, s.color),
            _ => (Vec3::ZERO, 0.0, Color::BLACK),
        }
    }

    /// 环境项标量：来自灯表里的 `DomeLight`（§10.4），亮度取 Rec.709 加权后夹到 `0..=1`。
    fn environment(&self) -> f32 {
        let e = self
            .lights
            .iter()
            .find_map(|l| match l {
                Light::Dome(d) => Some(d.irradiance()),
                _ => None,
            })
            .unwrap_or([0.0; 3]);
        (0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2]).clamp(0.0, 1.0)
    }

    /// 环境项的两路权重（`Dome` 的 `inputs:diffuse` / `inputs:specular`，缺省 1.0）。
    /// 灯表里没有 Dome 时退回 (1, 1)（与旧画面一致）。
    fn dome_weights(&self) -> (f32, f32) {
        self.lights
            .iter()
            .find_map(|l| match l {
                Light::Dome(d) => Some((d.diffuse.clamp(0.0, 1.0), d.specular.clamp(0.0, 1.0))),
                _ => None,
            })
            .unwrap_or((1.0, 1.0))
    }

    /// 本帧的 GPU 灯表（`Dome` 折进环境项、其余逐盏进槽位；超 `LIGHT_CAP` 记入 `dropped`）。
    ///
    /// 这是**唯一**生产点：`Plan::env()` 的「灯表少 N 盏」读数也调同一个函数（`render::light`），
    /// 两处不会各数一遍（规范 §29.3）。
    fn light_table(&self) -> geom23_gpu::scene::LightTable {
        crate::light::gpu_light_table(&self.lights)
    }
}

/// 本帧几何的**正确性键**：键相同才允许复用摊平 `Shape` 与跳过 GPU 上传。
///
/// 每个源网格（chunk）按 [`MeshView::rev`] 分两种模式：
/// - `rev > 0`：显式 generation。提供方按 `soft::MeshView` 契约保证「这一版里三组数组
///   没被原地改过」，每次改动换一个新值；这里只折长度与 `rev`，不扫字节。
/// - `rev == 0`（默认，未知/可变）：折位置/法线/索引的**全量标量内容**（复用
///   [`chunk_content_hash`]）。原地改同一个 `Vec` 的数值、指针与长度都不变，也必然改键。
///
/// 相机、材质、灯光、基色不进键——它们只进推送常量与基色表，这正是能缓存的原因。
/// 采样摘要（若有）只能用于日志/统计，**不能**决定是否上传：每块抽 32 个点会漏掉
/// 未采样位置的原地修改（台账：GPU 几何缓存指纹采样缺陷）。
///
/// 成本：`rev == 0` 时随几何字节数线性走（实测见汇报）；稳态只转相机且 `rev` 不变时
/// 键相同，`Shape` 复用、presenter 跳过上传，上传字节为 0。
/// 临时：FNV 风格内容摘要（逐字口径见 [`chunk_content_hash`]），仓内无对应规范条款；
/// 只用于变更检测，不做密码学用途。
fn geometry_key(frame: &RenderFrame<'_>) -> u64 {
    /// FNV 的 64 位质数。
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    /// 块模式标记：0 = 全量内容哈希，1 = 显式 generation；防止两种分支的折叠流互相混淆。
    const MODE_CONTENT: u64 = 0;
    const MODE_REV: u64 = 1;

    #[inline]
    fn fold(h: u64, v: u64) -> u64 {
        (h ^ v).wrapping_mul(PRIME)
    }

    let mut h = 0xcbf2_9ce4_8422_2325u64;
    h = fold(h, frame.scene.len() as u64);
    for item in frame.scene {
        let m = &item.mesh;
        if m.rev != 0 {
            // 显式 generation：长度单独入键（块增删/LOD 换档），rev 是内容版本。
            h = fold(h, MODE_REV);
            h = fold(h, m.positions.len() as u64);
            h = fold(h, m.normals.len() as u64);
            h = fold(h, m.indices.len() as u64);
            h = fold(h, m.rev);
        } else {
            // 可变/未知：长度与全量标量内容都在 chunk_content_hash 内，不再抽样。
            h = fold(h, MODE_CONTENT);
            h = fold(
                h,
                chunk_content_hash(m.positions, m.normals, m.indices),
            );
        }
    }
    h
}

/// 按 [`geometry_key`] 取摊平几何：键不变复用缓存，变了才重建；返回 `(键, 形状, 是否命中)`。
///
/// Vulkan/GLES 提交与离屏读回三条路共用这一份，键只算一次、摊平只做一次（规则 9）。
fn ensure_shape<'a>(
    frame: &RenderFrame<'_>,
    cache: &'a mut Option<(u64, Shape)>,
) -> (u64, &'a Shape, bool) {
    let key = geometry_key(frame);
    let reused = matches!(cache, Some((k, _)) if *k == key);
    if !reused {
        *cache = Some((key, Shape::build(frame)));
    }
    let shape = &cache.as_ref().expect("上面刚保证非空").1;
    (key, shape, reused)
}

/// 一个源块（场景 item）在摊平网格里的区间与内容指纹（台账 #19）。
///
/// `vertex_start` / `index_start` 是该块在**紧密摊平数组**里的起点（顶点数 /
/// 索引数）；字节偏移分别是 `vertex_start * 24` 与 `index_start * 4`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkSpan {
    pub vertex_start: u32,
    pub vertex_count: u32,
    pub index_start: u32,
    pub index_count: u32,
    /// 该块位置/法线/索引三组数组长度 + 全量标量内容的 FNV 风格摘要。
    pub hash: u64,
}

/// 分块版本账对一帧几何的上传决策。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChunkUploadDecision {
    /// 首帧，或块数/某块顶点·索引数/顺序变了（后续块偏移整体平移）：整份重灌。
    Full { vertex_bytes: u64, index_bytes: u64 },
    /// 布局不变、仅若干块内容变化：只写这些块的顶点/索引区间。
    Partial(Vec<geom23_gpu::scene::DirtyRange>),
    /// 所有块版本都没变：跳过上传（稳态相机移动走这里，上传字节为 0）。
    Unchanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ChunkVersion {
    hash: u64,
    vertices: u32,
    indices: u32,
}

/// 逐块内容版本账（台账 #19）。
///
/// 稳态（相机/材质变化、几何不动）每帧给 [`ChunkUploadDecision::Unchanged`]；
/// 只有某块内容真变时给只覆盖该块的 [`geom23_gpu::scene::DirtyRange`]；
/// 块增删或某块长度变化时回退 [`ChunkUploadDecision::Full`]——长度一变，
/// 其后所有块的偏移都平移，逐块写旧区间会错位。
///
/// 纯 CPU 账本：它决定「写哪些字节」，真正的区间写由
/// `Presenter::draw_scene_partial` → `ScenePass::upload_ranges` 执行。
#[derive(Clone, Debug, Default)]
pub struct ChunkUploadLedger {
    prev: Option<Vec<ChunkVersion>>,
}

impl ChunkUploadLedger {
    pub fn new() -> Self {
        Self { prev: None }
    }

    /// 作废上一帧版本（强制下一帧 Full）；几何失效/换后端时调用。
    pub fn reset(&mut self) {
        self.prev = None;
    }

    /// 对照上一帧的块版本给出本帧决策，并把当前版本记为新基线。
    pub fn observe(&mut self, chunks: &[ChunkSpan]) -> ChunkUploadDecision {
        let current: Vec<ChunkVersion> = chunks
            .iter()
            .map(|c| ChunkVersion {
                hash: c.hash,
                vertices: c.vertex_count,
                indices: c.index_count,
            })
            .collect();
        let total_vertex_bytes: u64 = chunks
            .iter()
            .map(|c| c.vertex_count as u64 * 24)
            .sum();
        let total_index_bytes: u64 = chunks
            .iter()
            .map(|c| c.index_count as u64 * 4)
            .sum();

        let Some(prev) = &self.prev else {
            self.prev = Some(current);
            return ChunkUploadDecision::Full {
                vertex_bytes: total_vertex_bytes,
                index_bytes: total_index_bytes,
            };
        };

        let layout_same = prev.len() == current.len()
            && prev
                .iter()
                .zip(current.iter())
                .all(|(a, b)| a.vertices == b.vertices && a.indices == b.indices);

        if !layout_same {
            self.prev = Some(current);
            return ChunkUploadDecision::Full {
                vertex_bytes: total_vertex_bytes,
                index_bytes: total_index_bytes,
            };
        }

        let mut dirty = Vec::new();
        for (chunk, old) in chunks.iter().zip(prev.iter()) {
            if chunk.hash != old.hash {
                dirty.push(geom23_gpu::scene::DirtyRange {
                    vertex_offset: chunk.vertex_start as u64 * 24,
                    vertex_bytes: chunk.vertex_count as u64 * 24,
                    index_offset: chunk.index_start as u64 * 4,
                    index_bytes: chunk.index_count as u64 * 4,
                });
            }
        }
        self.prev = Some(current);

        if dirty.is_empty() {
            ChunkUploadDecision::Unchanged
        } else {
            ChunkUploadDecision::Partial(dirty)
        }
    }
}

/// 单块全量内容指纹：三组数组长度 + 每个 f32 位模式 / u32 的 FNV 风格逐字折叠。
///
/// 每个标量都进哈希（不是抽样），原地改任意一个数值都会改变结果；f32 用 `to_bits`
/// 保留 NaN 位模式。长度先折，避免「前缀相同、长度不同」撞键。
///
/// 两处共用这一份实现（规则 9：键算法只此一份）：[`geometry_key`] 对 `rev == 0`
/// （未知/可变）的块把它折进全局正确性键；[`Shape::build`] 把它记进
/// [`ChunkSpan::hash`] 供增量上传账本判脏。`rev > 0` 的块走 generation，不扫内容。
/// 长度另由 [`ChunkSpan`] 的顶点/索引计数字段携带，供布局是否平移的判定。
///
/// 临时：FNV-1a 是逐字节定义，这里按 32 位标量折（每字一次乘），无仓内规范依据；
/// 只用于变更检测，不做密码学用途。
pub fn chunk_content_hash(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    indices: &[u32],
) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let fold = |h: u64, v: u64| (h ^ v).wrapping_mul(PRIME);
    h = fold(h, positions.len() as u64);
    h = fold(h, normals.len() as u64);
    h = fold(h, indices.len() as u64);
    for p in positions {
        for &f in p {
            h = fold(h, f.to_bits() as u64);
        }
    }
    for n in normals {
        for &f in n {
            h = fold(h, f.to_bits() as u64);
        }
    }
    for &i in indices {
        h = fold(h, i as u64);
    }
    h
}

/// 摊平好的几何：所有实例拼成一份共享网格 + 每个实例在里面的区间。
///
/// `Shape` 只含几何（不随相机/材质变），所以能按 [`geometry_key`] 跨帧缓存；
/// 每帧都变的推送常量由 [`Shape::instances`] 按相机与 `Look` 现算，Vulkan/GLES/
/// 离屏读回三条路共用同一份缓存。
struct Shape {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
    /// 每个实例 `(first_index, index_count)`；顶点区间恒从 0 起（`vertex_offset = 0`）。
    ranges: Vec<(u32, u32)>,
    /// 每个源块的区间 + 内容指纹（台账 #19 分块增量上传），与 `ranges` 同序。
    chunks: Vec<ChunkSpan>,
}

impl Shape {
    /// 把本帧场景的几何摊平。**不含相机**——所以几何不变时这份结果可以一直用。
    ///
    /// 两处刻意的写法（早期案例 那种每帧真换几何的案例吃不到缓存，全靠这两条）：
    /// ① 容量一次算足，`extend_from_slice` 批量拷，不靠 `push` 逐个长；
    /// ② 法线长度与位置**相等**时整段批量拷，只有不等长（短表）才走逐点补齐那条路。
    fn build(frame: &RenderFrame<'_>) -> Self {
        let verts: usize = frame.scene.iter().map(|i| i.mesh.positions.len()).sum();
        let indices: usize = frame.scene.iter().map(|i| i.mesh.indices.len()).sum();
        let mut shape = Self {
            positions: Vec::with_capacity(verts),
            normals: Vec::with_capacity(verts),
            indices: Vec::with_capacity(indices),
            ranges: Vec::with_capacity(frame.scene.len()),
            chunks: Vec::with_capacity(frame.scene.len()),
        };
        for item in frame.scene.iter() {
            let first_vertex = shape.positions.len() as u32;
            let first_index = shape.indices.len() as u32;
            shape.positions.extend_from_slice(item.mesh.positions);
            if item.mesh.normals.len() == item.mesh.positions.len() {
                shape.normals.extend_from_slice(item.mesh.normals);
            } else {
                // 法线比位置短时补 `+Y`：宁可有方向错的明暗，也不要 NaN 让整帧消失。
                for slot in 0..item.mesh.positions.len() {
                    shape
                        .normals
                        .push(item.mesh.normals.get(slot).copied().unwrap_or([0.0, 0.0, 1.0]));
                }
            }
            shape
                .indices
                .extend(item.mesh.indices.iter().map(|v| v + first_vertex));
            shape
                .ranges
                .push((first_index, item.mesh.indices.len() as u32));
            // 台账 #19：记录本块在摊平数组里的区间与内容指纹。
            shape.chunks.push(ChunkSpan {
                vertex_start: first_vertex,
                vertex_count: item.mesh.positions.len() as u32,
                index_start: first_index,
                index_count: item.mesh.indices.len() as u32,
                hash: chunk_content_hash(
                    item.mesh.positions,
                    item.mesh.normals,
                    item.mesh.indices,
                ),
            });
        }
        shape
    }

    /// 每帧都会变的那一份：推送常量（`mvp` / 眼睛 / 材质 / 灯）按本帧相机与 `Look` 重算。
    ///
    /// 为什么这段不缓存：相机一转 `mvp` 就变，而它本来就只是一次矩阵乘 + 几十字节拷贝，
    /// 12 个实例实测 0.02 ms 量级——真正贵的是几何摊平，不是这里。
    fn instances(&self, frame: &RenderFrame<'_>, look: &Look, flip: bool) -> Vec<SceneInstance> {
        let mut out = Vec::with_capacity(self.ranges.len());
        let vp = *frame.camera.view_projection();
        let (dir, _diffuse, color) = look.first_sun();
        // USD规范要求：环境照明来自灯表里的 `DomeLight`（规范 §10.4），不再有 `Look.ambient` 标量。
        let env = look.environment();
        let (dome_diff, _dome_spec) = look.dome_weights();
        let eye = frame.camera.eye();
        for (index, item) in frame.scene.iter().enumerate() {
            let Some(&(first_index, count)) = self.ranges.get(index) else {
                break;
            };
            if count == 0 {
                continue;
            }
            let base = look.base_for(index);
            let shading = look.shading_for(index).clamped();
            // deepseek发现问题-20161215：问题 2，`base` / 灯色原来是 `u8/255` 直接当线性塞进
            // 推送常量，着色器在线性式子里乘它、再把结果当 sRGB 写进附件；解决方案：这里与 CPU
            // 同一条路（`Rgba::from_srgb8`）折成线性，着色器出口再统一编码回 sRGB。
            let base_lin = geom23_core::math::color::Rgba::from_srgb8(base);
            let light_lin = geom23_core::math::color::Rgba::from_srgb8(color);
            let mvp = if flip { flip_y() * vp } else { vp } * item.model;
            // deepseek发现问题-20161215：问题 3，旧版把眼睛换到**模型空间**（`inverse(model)` 变换）
            // 传进去，着色器却用世界空间灯向——N/L/V 三个方向不在同一空间，模型带旋转时整片偏暗；
            // 解决方案：眼位直接传世界坐标，顶点与法线在工作着色器里换到世界空间。
            // 模型矩阵三行（平移塞进第 4 分量）、逆转置法线矩阵三行——非等比缩放时
            // `from_mat4(model)` 会把法线拉歪，必须用 `normal_matrix`。
            let m = &item.model.cols;
            let model_rows = [
                [m[0][0], m[1][0], m[2][0], m[3][0]],
                [m[0][1], m[1][1], m[2][1], m[3][1]],
                [m[0][2], m[1][2], m[2][2], m[3][2]],
            ];
            let nm = geom23_core::math::Mat3::normal_matrix(&item.model);
            let nc = &nm.cols;
            // `nmat` 的第四个分量本来就空着：借它运**天顶色**（三分正好三行），
            // 这样地平色 + 天顶色只占末尾一个 `vec4`，推送常量停在 256 字节。
            let nmat_rows = [
                [nc[0][0], nc[1][0], nc[2][0], look.zenith[0]],
                [nc[0][1], nc[1][1], nc[2][1], look.zenith[1]],
                [nc[0][2], nc[1][2], nc[2][2], look.zenith[2]],
            ];
            out.push(SceneInstance {
                push: PushConstants {
                    mvp: mvp.cols.concat().try_into().expect("4 列 × 4 = 16 个 f32"),
                    // 方向与符号约定：`light` 的前三分量是**指向光源**的单位向量（与 CPU 档同一个 `Light::incident`），
                    // 着色器里直接 `max(0, n·l)`，不取负；第四分量是强度系数。
                    // `x` = ior（`brdf::f0_of` 的来源；`diffuse` 是太阳强度，仍在 `light.w`），
                    // `yzw` = 指向光源的单位向量。
                    light: [shading.ior, dir.x, dir.y, dir.z],
                    base: [
                        base_lin.r,
                        base_lin.g,
                        base_lin.b,
                        shading.metallic,
                    ],
                    params: [
                        env,
                        dome_diff,
                        light_lin.r,
                        light_lin.b,
                    ],
                    extra: [shading.roughness, eye.x, eye.y, eye.z],
                    // 浮动位移：时间来自 `anim_t`，每实例的振幅 / 相位 / 角速度来自上游的
                    // `anim` 表。这里**只查表**，不派生——缺项就是不动（三项全零）。
                    anim: {
                        let p = look.anim.get(index).copied().unwrap_or([0.0; 3]);
                        [look.anim_t, p[0], p[1], p[2]]
                    },
                    model: model_rows,
                    nmat: nmat_rows,
                    // 地平色 + 「方向色」/「双面」两位（`PushConstants::sky_flag` 是唯一编码点）。
                    // 天顶色在 `nmat` 三行的 `.w` 里。
                    sky: [
                        look.horizon[0],
                        look.horizon[1],
                        look.horizon[2],
                        PushConstants::sky_flag_with_spec(
                            look.directional,
                            shading.double_sided,
                            shading.use_specular_workflow,
                        ),
                    ],
                },
                first_index,
                index_count: count,
                vertex_offset: 0,
                two_sided: shading.double_sided,
                // 镜面工作流色：GLES 档把它填进 `u_spec.rgb`（`F0 = 0.08·s`，逐通道）。
                // 越界/非有限值回落到缺省 0.5（`SurfaceParams::DEFAULT_SPECULAR_COLOR`）。
                specular_color: {
                    let s = shading.specular_color;
                    if s.iter().all(|c| c.is_finite()) {
                        [s[0].clamp(0.0, 1.0), s[1].clamp(0.0, 1.0), s[2].clamp(0.0, 1.0)]
                    } else {
                        SurfaceParams::DEFAULT_SPECULAR_COLOR
                    }
                },
            });
        }
        out
    }

    fn mesh(&self) -> SceneMesh<'_> {
        SceneMesh {
            positions: &self.positions,
            normals: &self.normals,
            indices: &self.indices,
        }
    }

    fn triangles(&self, instances: &[SceneInstance]) -> usize {
        instances.iter().map(|i| i.index_count as usize / 3).sum()
    }
}

/// 一条图像内核（两档各用各的产物：Vulkan 吃 SPIR-V 字表，GLES 吃 GLSL ES 3.00 源码）。
///
/// 为什么要两条产物：Vulkan 只收 SPIR-V（本机没有 glslc，SPIR-V 由 `spirv.py` 生成），
/// GLES 只收源码（ANGLE 自己在驱动侧编）。两档的**算法**必须由调用方保证同式。
pub struct ImageKernel<'a> {
    /// 缓存键：同名同尺寸的作业会被复用，不每帧重建管线。
    pub name: &'a str,
    /// Vulkan 用：已 4 字节对齐的 SPIR-V 字表。
    pub spv: Option<&'a [u32]>,
    /// GLES 用：`#version 300 es` 的片元着色器源码。
    pub gles: Option<&'a str>,
    /// 输出每像素几个 f32（Vulkan 侧据此定输出缓冲；GLES 侧恒按 3 收，`.a` 丢掉）。
    pub channels: u32,
}

/// Vulkan 侧的计算缓存：一个无窗口设备 + 一台按内核名缓存的作业。
///
/// 为什么用独立设备：上屏链路的设备归 `Presenter` 私有，算一张图不值得改动它的所有权；
/// 计算与呈现共用一张显卡，两块设备互不干扰（`Headless` 只挑带 COMPUTE 的队列）。
struct ComputeCache {
    headless: geom23_gpu::headless::Headless,
    job: Option<(String, geom23_gpu::compute::ComputeJob, (u32, u32, u32))>,
}

/// GPU 视口：持有窗口句柄与上屏链路，`render` 一次就交一帧给 GPU。
pub struct GpuViewport {
    /// 客户区物理像素（`on_resize` / `set_native` 更新）。
    size: (u32, u32),
    /// 原生窗口三元组 `(hwnd, 宽, 高)`；变了就重建链路（交换链绑在窗口上）。
    native: Option<(isize, u32, u32)>,
    /// 用户选的档；Vulkan 档在建链失败时会落 GLES，GLES 档失败就停（不回落 CPU）。
    pref: GpuApi,
    /// 上屏链路：首次 `render` 才建。
    active: Option<Backend>,
    /// 最近一帧是否真上了屏。`false` 时 `backend_name()` 不给名，面板就不会拿旧后端冒充本帧。
    presented: bool,
    /// 最近一次建链失败的原因（诊断用，成功时清空）。
    last_error: Option<String>,
    /// 本帧着色参数（与 CPU 档同源：`set_lights` / `set_bases` / `set_shadings` 都写它）。
    look: Look,
    /// Vulkan 档的计算缓存（首次 `compute_image` 才建）。
    compute: Option<ComputeCache>,
    /// 摊平好的几何 + 它的版本号：几何没变就复用，不再每帧把几十万顶点重新拷进新 `Vec`。
    ///
    /// 为什么要有：早期案例（13.9 万顶点 / 82.4 万索引）每帧重摊平实测 **3.3 ms**，
    /// 而相机转动只影响推送常量里的 `mvp`——几何一个字节都没变。
    shape: Option<(u64, Shape)>,
    /// 最近一帧是**离屏**出的图（GLES）：`presented` 仍为真（后端确实画了、名字照报），
    /// 但像素不在窗口上，而在 `RenderFrame::target` 那块软目标里——上层必须自己贴屏。
    offscreen: bool,
    /// 最近一帧是否**真把像素写进了** `RenderFrame::target`（GLES 读回成功）。
    ///
    /// 为什么不能让上层看 `offscreen` 就贴：读回可能失败（没 ES 3.0 子集），那张软目标是旧图，
    /// 贴上屏等于把上一帧冒充本帧。只有真写进去了才报「像素在 CPU 手上」。
    soft_ready: bool,
    /// 台账 #3 数据侧：本帧 draw call / 上传字节 / GPU 时间等统计（面板读数取这里）。
    stats: RenderStats,
    /// 帧号（喂给 `RenderStats::begin_frame`）。
    tick: u64,
    /// 台账 #11：PSO 落盘缓存（读回复用 + 释放写回）。
    pso: PipelineCacheFile,
    /// 台账 #19：逐块内容版本账（决定整份重灌 / 只传脏块 / 跳过）。
    chunk_ledger: ChunkUploadLedger,
}

impl GpuViewport {
    /// 是什么：建一个 GPU 视口（还没有窗口，首帧 `set_native` 之后才建链）。
    /// 参数：`width` / `height` 客户区物理像素。
    /// 返回：视口本身，默认 Vulkan 档。
    /// 用在哪：案例装配点 `Renderers::register`。
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            size: (width, height),
            native: None,
            pref: GpuApi::Vulkan,
            active: None,
            presented: false,
            last_error: None,
            look: Look {
                clear: GPU_BG,
                zenith: [0.0; 3],
                horizon: [0.0; 3],
                directional: false,
                sky: None,
                base: GPU_BASE,
                bases: Vec::new(),
                shadings: Vec::new(),
                lights: Vec::new(),
                anim_t: 0.0,
                anim: Vec::new(),
            },
            compute: None,
            shape: None,
            offscreen: false,
            soft_ready: false,
            stats: RenderStats::new(),
            tick: 0,
            pso: PipelineCacheFile::open(),
            chunk_ledger: ChunkUploadLedger::new(),
        }
    }

    /// 是什么：把「时间 + 每实例的浮动参数」交给顶点着色器做位移（`y += amp·sin(t·rate + phase)`）。
    /// 参数：`t` 秒（可无限增长，`sin` 自己会绕圈）；`table` 每实例 `[振幅 米, 相位 弧度,
    ///   角速度 rad/s]`，**按提交顺序**；短表落回「不动」（三项全零），空表 = 整场不动。
    /// 用在哪：动态案例的动画循环——每帧调一次，CPU 侧不再逐实例算模型矩阵。
    /// 注意：参数一律由上游给全（`geom23-anim` 的通道数据，或案例自己的通道组）。本函数**不**
    ///   按序号派生相位、**不**按黄金角错开——那会让同一条动画在 CPU 与 GPU 两档出现两套语义
    ///   （`04_架构与依赖规则.md` §12.8 纪律 1）。
    /// 注意：位移发生在顶点着色器里，所以 CPU 档（软光栅）看不到它——那一路仍要用模型矩阵，
    ///   两档的取舍见案例 `demo_geometry_pipeline` 的「浮动计算：GPU / CPU」开关。
    pub fn set_shader_anim(&mut self, t: f32, table: &[[f32; 3]]) {
        self.look.anim_t = t;
        self.look.anim.clear();
        self.look.anim.extend_from_slice(table);
    }

    /// 是什么：最近一帧是否走的「离屏 + 读回」（即像素不在窗口上）。
    pub fn offscreen(&self) -> bool {
        self.offscreen
    }

    /// 是什么：最近一帧的像素是否已经写进 `RenderFrame::target`（GLES 读回成功）。
    /// 用在哪：上层判「本帧要不要自己贴屏」——GLES 档唯一的上屏出路。
    pub fn soft_ready(&self) -> bool {
        self.soft_ready
    }

    /// 是什么：本帧渲染统计（draw call / 上传字节 / GPU 时间等，台账 #3 数据侧）。
    /// 参数：无。
    /// 返回：`RenderStats` 只读视图；面板/探针从这里读数。
    /// 用在哪：`PerfPanel` 的 GPU 三指标行；`gpu_probe` 的提交/上传计数。
    pub fn stats(&self) -> &RenderStats {
        &self.stats
    }

    /// 是什么：强制作废摊平缓存与分块上传账本，下一帧无条件整份重灌 GPU 缓冲。
    /// 参数：无。
    /// 用在哪：换后端、GPU 缓冲被外部重置，或需要绕过增量账本强制全量上传时。
    ///   普通原地改数值不用调：`geometry_key` 对 `rev == 0` 的块做全量内容哈希，
    ///   内容一变键就变；`rev > 0` 的块按 generation 判变（见 `geometry_key`）。
    pub fn invalidate_geometry(&mut self) {
        self.shape = None;
        // 块布局/内容基线作废：下一帧按 Full 重灌，避免旧区间写进已失效的偏移。
        self.chunk_ledger.reset();
        if let Some(Backend::Vulkan(p)) = self.active.as_mut() {
            p.forget_mesh_version();
        }
    }

    /// 是什么：三档可用性（`[vulkan, gles, cpu]`）。
    /// 参数：无。
    /// 返回：`vulkan` / `gles` 各按本机运行库真探测；`cpu` 恒真。
    /// 用在哪：`PerfPanel::set_renderer` 的 `available` 参数。
    pub fn available() -> [bool; 3] {
        [vulkan_ready(), gles_ready(), true]
    }

    /// 是什么：选择优先后端。
    /// 参数：`api` 目标档。
    /// 返回：无；档位变了就收掉当前链路，下一帧按新档重建。
    /// 用在哪：案例面板切换 `vulkan` / `gles`。
    pub fn set_preferred(&mut self, api: GpuApi) {
        if self.pref == api {
            return;
        }
        self.release();
        self.pref = api;
    }

    /// 是什么：当前优先后端。
    /// 参数：无。
    /// 返回：用户选的档。
    /// 用在哪：案例回读面板状态。
    pub fn preferred(&self) -> GpuApi {
        self.pref
    }

    /// 是什么：已登记的窗口。
    /// 参数：无。
    /// 返回：`(hwnd, 宽, 高)`；未登记为 `None`。
    /// 用在哪：探针打印「窗口真的递到了 GPU 视口」。
    pub fn native(&self) -> Option<(isize, u32, u32)> {
        self.native
    }

    /// 是什么：本帧实际出图的后端短名。
    /// 参数：无。
    /// 返回：最近一帧真上屏时给 `"vulkan"` / `"gles"`；没出图给 `None`（不拿上一帧的名字冒充）。
    /// 用在哪：面板第 2 行的 `api` 段。
    pub fn backend_name(&self) -> Option<&'static str> {
        if !self.presented {
            return None;
        }
        self.active.as_ref().map(Backend::name)
    }

    /// 是什么：收掉上屏链路（交换链与设备资源一起还给驱动），窗口登记保留。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：案例切回 CPU 档、或换 GPU 档时，CPU 帧里不再压着 GPU 资源。
    pub fn release(&mut self) {
        if let Some(backend) = self.active.take() {
            if std::env::var("GEOM23_GPU_DEBUG").is_ok() {
                eprintln!("gpu: release swapchain ({:?})", backend.requested_extent());
            }
            // 台账 #11：销毁前把 PSO 缓存导出写回文件，供二次启动复用。
            if let Backend::Vulkan(p) = &backend {
                self.pso.save(&p.cache_dump());
            }
            backend.destroy();
        }
        self.presented = false;
        // 链路连同 GPU 缓冲一起没了：摊平缓存留着也没用（下一帧本来也不会重灌）。
        self.shape = None;
        self.chunk_ledger.reset();
        self.offscreen = false;
        self.soft_ready = false;
    }

    /// 按优先档建链：Vulkan 失败落 GLES；GLES 失败就停在失败态。
    fn build(&mut self, hwnd: isize, w_px: u32, h_px: u32) -> Option<Backend> {
        let order: [GpuApi; 2] = match self.pref {
            GpuApi::Vulkan => [GpuApi::Vulkan, GpuApi::Gles],
            // 用户明确点了 GLES 就不许偷偷用 Vulkan 冒充。
            GpuApi::Gles => [GpuApi::Gles, GpuApi::Gles],
        };
        let mut first_error = None;
        for api in order {
            let built = match api {
                GpuApi::Vulkan => match Presenter::for_window_with_cache(
                    hwnd,
                    w_px,
                    h_px,
                    &self.pso.load(),
                ) {
                    Ok(p) => Some(Backend::Vulkan(p)),
                    Err(err) => {
                        first_error.get_or_insert_with(|| format!("vulkan: {err}"));
                        None
                    }
                },
                GpuApi::Gles => match gles::GlesPresenter::for_offscreen(w_px, h_px) {
                    Ok(p) => Some(Backend::Gles(p)),
                    Err(err) => {
                        first_error.get_or_insert_with(|| format!("gles: {err}"));
                        None
                    }
                },
            };
            if built.is_some() {
                self.last_error = None;
                return built;
            }
        }
        self.last_error = first_error;
        None
    }

    /// 是什么：最近一次建链失败的原因。
    /// 参数：无。
    /// 返回：`Some("gles: ...")` 这类原始错误文本；链路建起来后为 `None`。
    /// 用在哪：案例在「GPU 档不出图」时打印一次，定位是运行库、窗口还是后端拒绝。
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// 是什么：改上屏底色（与 CPU 档 `SoftViewport::set_clear` 同义）。
    /// 参数：`color` 底色；带 alpha 的 `Color` 只取 rgb，alpha 一律按 1（交换链不带混合）。
    /// 返回：无。
    /// 用在哪：案例装配点（主题色由案例定，SDK 只给默认值 `0x101418`）。
    pub fn set_clear(&mut self, color: Color) {
        self.look.clear = [
            color.r as f32 / 255.0,
            color.g as f32 / 255.0,
            color.b as f32 / 255.0,
            1.0,
        ];
    }

    /// 是什么：把本档的上屏链路建起来（首次用到就建；建不起来记 `last_error`）。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：`compute_image` / `compute_tier` 的调用方——图像内核要在这个后端上跑，
    ///   而「窗口登记了、链路还没建」的第一帧不许被当成「本档没有计算能力」。
    pub fn ensure_active(&mut self) {
        if self.active.is_some() {
            return;
        }
        if let Some((hwnd, w_px, h_px)) = self.native {
            self.active = self.build(hwnd, w_px, h_px);
        } else if self.pref == GpuApi::Gles {
            // 无窗口计算（光追 GPU 档）：GLES 的计算必须在活动上下文里跑，
            // 没有登记窗口就自己建一张离屏表面（与 `build` 的 GLES 分支同一入口）。
            let (w, h) = self.size;
            match gles::GlesPresenter::for_offscreen(w.max(1), h.max(1)) {
                Ok(p) => {
                    self.active = Some(Backend::Gles(p));
                    self.last_error = None;
                }
                Err(err) => self.last_error = Some(format!("gles: {err}")),
            }
        }
    }

    /// 取（或首次建）GLES 档的图像内核，返回可派发的目标。
    ///
    /// 为什么单独抽出来：`compute_image` 与 `compute_image_prefix` 的 GLES 半边只差
    /// 「整表上传」还是「前缀上传」，取内核 / 报错口径必须一致。
    fn gles_image_kernel<'a>(
        &'a mut self,
        kernel: &ImageKernel<'_>,
        size: (u32, u32),
    ) -> Result<&'a mut geom23_gpu::gles::image::Es3ImageKernel, String> {
        if self.active.is_none() {
            self.ensure_active();
        }
        let source = kernel.gles.ok_or_else(|| "GLES 档缺内核源码".to_string())?;
        let es_kernel = geom23_gpu::gles::image::ImageKernelEs3 {
            name: kernel.name,
            fragment: source,
        };
        match self.active.as_mut() {
            Some(Backend::Gles(presenter)) => presenter
                .image_kernel(size.0, size.1, &es_kernel)
                .map_err(|err| format!("GLES 图像内核不可用：{err}")),
            _ => Err(format!(
                "GLES 上屏链路还没建（{}）",
                self.last_error.as_deref().unwrap_or("先画一帧再算，或换档")
            )),
        }
    }

    /// 把 RGBA32F 输出按调用方要的通道数收成 `.rgb`（GLES 输出恒 4 通道）。
    fn trim_channels(rgba: Vec<f32>, channels: u32) -> Vec<f32> {
        let take = channels.clamp(1, 4) as usize;
        if take == 4 {
            return rgba;
        }
        let mut out = Vec::with_capacity(rgba.len() / 4 * take);
        for px in rgba.chunks_exact(4) {
            out.extend_from_slice(&px[..take]);
        }
        out
    }

    /// 是什么：在本档上跑一次**图像内核**（参数表进、逐像素多通道出）。
    /// 参数：`kernel` 两档产物；`params` f32 参数表；`size` 输出像素 `(宽, 高)`。
    /// 返回：`宽 × 高 × channels` 个 f32（行优先，第 0 行在最上）；本档不可用或派发失败给 `Err(原因)`。
    /// 用在哪：`gfx` 的光追档（Vulkan 走无窗口计算设备，GLES 走 ES 3.0 片元内核）。
    pub fn compute_image(
        &mut self,
        kernel: ImageKernel<'_>,
        params: &[f32],
        size: (u32, u32),
    ) -> Result<Vec<f32>, String> {
        let (w, h) = (size.0.max(1), size.1.max(1));
        // 链路没建就先建：否则首帧会误报「本档没有图像内核」。
        // **只对 GLES 建**：GLES 的计算要在活动上下文里跑；Vulkan 走无窗口 `Headless`，
        // 建交换链既没必要，还会把窗口占住（挡住软目标贴图）。
        if self.pref == GpuApi::Gles {
            self.ensure_active();
        }
        match self.pref {
            GpuApi::Vulkan => self.compute_image_vulkan(&kernel, params, (w, h)),
            GpuApi::Gles => {
                let target = self.gles_image_kernel(&kernel, (w, h))?;
                let rgba = target
                    .run(params)
                    .map_err(|err| format!("GLES 派发：{err}"))?;
                Ok(Self::trim_channels(rgba, kernel.channels))
            }
        }
    }

    /// Vulkan 半边：无窗口设备 + 按内核名缓存的作业。
    fn compute_image_vulkan(
        &mut self,
        kernel: &ImageKernel<'_>,
        params: &[f32],
        size: (u32, u32),
    ) -> Result<Vec<f32>, String> {
        let words = kernel.spv.ok_or_else(|| "Vulkan 档缺 SPIR-V".to_string())?;
        let pixels = (size.0 as u64) * (size.1 as u64);
        if pixels == 0 {
            return Err("输出尺寸为 0".to_string());
        }
        let channels = kernel.channels.max(1) as u64;
        let groups = geom23_gpu::compute::groups_for(pixels as usize, 64);
        if self.compute.is_none() {
            let headless = geom23_gpu::headless::Headless::open("geom23.compute")
                .map_err(|err| format!("无窗口计算设备建不起来：{err}"))?;
            self.compute = Some(ComputeCache {
                headless,
                job: None,
            });
        }
        let cache = self.compute.as_mut().expect("刚建好");
        let key = (kernel.name.to_string(), size.0, size.1, channels as u32);
        let stale = cache
            .job
            .as_ref()
            .is_some_and(|(name, _, extent)| *name != key.0 || *extent != (key.1, key.2, key.3));
        if stale {
            if let Some((_, job, _)) = cache.job.take() {
                job.destroy();
            }
        }
        if cache.job.is_none() {
            let bytes_in = (params.len() * core::mem::size_of::<f32>()) as u64;
            let bytes_out = pixels * channels * core::mem::size_of::<f32>() as u64;
            let job = geom23_gpu::compute::ComputeJob::new(
                cache.headless.device(),
                words,
                bytes_in,
                bytes_out,
                "main",
            )
            .map_err(|err| format!("计算作业建不起来：{err}"))?;
            cache.job = Some((key.0.clone(), job, (key.1, key.2, key.3)));
        }
        let (_, job, _) = cache.job.as_mut().expect("刚建好");
        job.run(cache.headless.device(), params, groups)
            .map_err(|err| format!("Vulkan 派发：{err}"))
    }

    /// 与 [`Self::compute_image`] 相同，但**只把参数表的前缀写进输入缓冲**。
    ///
    /// 为什么需要：光追的参数表里 9.4 MB 是**不常变**的贴图资产，每帧真正变的只有
    /// 头槽 / 图元 / 结点（前缀几百 KB）。整表上传每帧白搬 9.6 MB 主机内存 + 显存。
    /// 作业的输入缓冲仍按 `full_len` 分配（贴图区留在里面，不动）。
    ///
    /// `prefix` = 这一帧要写进去的那一段（≤ `full_len`）；`full_len` = 参数表总长（f32 个数）。
    /// Vulkan 档只写输入缓冲前缀；GLES 档用 2D 参数表纹理 + `texSubImage2D` 做同样的事
    /// （首次按整表建纹理，之后每帧只覆盖前缀占的那几行）。
    pub fn compute_image_prefix(
        &mut self,
        kernel: &ImageKernel<'_>,
        prefix: &[f32],
        full_len: usize,
        size: (u32, u32),
    ) -> Result<Vec<f32>, String> {
        match self.pref {
            GpuApi::Gles => {
                let (w, h) = (size.0.max(1), size.1.max(1));
                let target = self.gles_image_kernel(kernel, (w, h))?;
                let rgba = target
                    .run_prefix(prefix, full_len)
                    .map_err(|err| format!("GLES 派发：{err}"))?;
                Ok(Self::trim_channels(rgba, kernel.channels))
            }
            _ => self.compute_image_vulkan_prefix(kernel, prefix, full_len, size),
        }
    }

    /// Vulkan 半边 + 前缀写入：作业按 `full_len` 建，输入只写 `prefix`。
    fn compute_image_vulkan_prefix(
        &mut self,
        kernel: &ImageKernel<'_>,
        prefix: &[f32],
        full_len: usize,
        size: (u32, u32),
    ) -> Result<Vec<f32>, String> {
        let words = kernel.spv.ok_or_else(|| "Vulkan 档缺 SPIR-V".to_string())?;
        let pixels = (size.0 as u64) * (size.1 as u64);
        if pixels == 0 {
            return Err("输出尺寸为 0".to_string());
        }
        let channels = kernel.channels.max(1) as u64;
        let groups = geom23_gpu::compute::groups_for(pixels as usize, 64);
        if self.compute.is_none() {
            let headless = geom23_gpu::headless::Headless::open("geom23.compute")
                .map_err(|err| format!("无窗口计算设备建不起来：{err}"))?;
            self.compute = Some(ComputeCache {
                headless,
                job: None,
            });
        }
        let cache = self.compute.as_mut().expect("刚建好");
        let key = (kernel.name.to_string(), size.0, size.1, channels as u32);
        let stale = cache
            .job
            .as_ref()
            .is_some_and(|(name, _, extent)| *name != key.0 || *extent != (key.1, key.2, key.3));
        if stale {
            if let Some((_, job, _)) = cache.job.take() {
                job.destroy();
            }
        }
        if cache.job.is_none() {
            let bytes_in = (full_len * core::mem::size_of::<f32>()) as u64;
            let bytes_out = pixels * channels * core::mem::size_of::<f32>() as u64;
            let job = geom23_gpu::compute::ComputeJob::new(
                cache.headless.device(),
                words,
                bytes_in,
                bytes_out,
                "main",
            )
            .map_err(|err| format!("计算作业建不起来：{err}"))?;
            cache.job = Some((key.0.clone(), job, (key.1, key.2, key.3)));
        }
        let (_, job, _) = cache.job.as_mut().expect("刚建好");
        job.run_prefix(cache.headless.device(), prefix, groups)
            .map_err(|err| format!("Vulkan 派发：{err}"))
    }

    /// 是什么：本档能不能跑图像内核（面板门禁读它，不要在案例里重抄一遍判断）。
    /// 参数：无。
    /// 返回：`Some(名字)` = 可跑，这个名字就是执行者；`None` = 本档没有计算能力。
    /// 用在哪：`gfx` 光追档的三选一（GPU-Vulkan / GPU-GLES / CPU）。
    pub fn compute_tier(&self) -> Option<&'static str> {
        match self.pref {
            GpuApi::Vulkan => Some("vulkan-compute"),
            GpuApi::Gles => match self.active.as_ref() {
                Some(Backend::Gles(presenter))
                    if presenter.compute_path() != gles::ComputePath::Unavailable =>
                {
                    Some("gles-es30-fragment")
                }
                _ => None,
            },
        }
    }

    /// 是什么：画一帧并把它读回来（RGBA8，首行在顶、逐行紧排）——GPU 档的取证口。
    /// 参数：`frame` 与 `render` 同一份；读回会同步等 GPU（帧率按 GPU 周期钉死）。
    /// 返回：`(宽, 高, 像素)`；没有窗口、链路失败或本机没有读回能力时给 `None`。
    /// 用在哪：`gpu_probe --stage gpu-scene` 的「GPU 画面 vs CPU 参考」差异面板；
    ///   案例的「CPU/GPU 结果差异」读数。
    pub fn capture(&mut self, frame: RenderFrame<'_>) -> Option<(u32, u32, Vec<u8>)> {
        let (hwnd, w_px, h_px) = self.native?;
        if self.active.is_none() {
            self.active = self.build(hwnd, w_px, h_px);
        }
        let Some(backend) = self.active.as_mut() else {
            return None;
        };
        if backend.requested_extent() != (w_px, h_px) && !backend.resize(w_px, h_px) {
            self.last_error = Some("读回前 resize 失败".to_string());
            return None;
        }
        // 读回失败的原因必须落到 `last_error`：不然探针只能报「没读到」，等于没证据。
        let captured = match backend.draw_capture(
            &frame,
            &self.look,
            &self.look.clear,
            &mut self.shape,
        ) {
            Ok(triple) => {
                self.last_error = None;
                Some(triple)
            }
            Err(why) => {
                self.last_error = Some(why);
                None
            }
        };
        self.presented = captured.is_some();
        captured
    }
}

impl ViewportRenderer for GpuViewport {
    fn id(&self) -> RendererId {
        RendererId::from_static(GPU_VIEWPORT_ID)
    }

    fn display_name(&self) -> &'static str {
        "Geom23 GPU"
    }

    fn driver(&self) -> Driver {
        Driver::Gpu
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
    }

    fn set_native(&mut self, hwnd: isize, w_px: u32, h_px: u32) {
        let target = (hwnd, w_px, h_px);
        if self.native == Some(target) {
            return;
        }
        // 交换链绑在旧窗口/旧尺寸上，换目标就整条重建（不搬旧帧）。
        self.release();
        self.native = Some(target);
        self.size = (w_px, h_px);
    }

    /// 交还交换链：案例切回 CPU 档时调，窗口立刻回到平台层的 GDI 上屏。
    fn release_target(&mut self) {
        self.release();
    }

    fn render(&mut self, frame: RenderFrame<'_>) -> RenderOutcome {
        // 每帧开头清「上一帧状态」：所有早退分支都不能留下旧的 `soft_ready` / `offscreen` /
        // `presented`，否则上层会把上一帧的离屏像素当成这一帧的结果。
        self.presented = false;
        self.offscreen = false;
        self.soft_ready = false;
        let Some((hwnd, w_px, h_px)) = self.native else {
            // 还没有窗口：本帧不出图，但执行者仍是 GPU（如实上报 0 像素）。
            return RenderOutcome::ok(Driver::Gpu);
        };
        if self.active.is_none() {
            self.active = self.build(hwnd, w_px, h_px);
        }
        if let Some(backend) = self.active.as_mut() {
            if backend.requested_extent() != (w_px, h_px) && !backend.resize(w_px, h_px) {
                self.last_error = Some("上屏链路 resize 失败".to_string());
                return RenderOutcome::ok(Driver::Gpu);
            }
        }
        // 字段级拆分借用：`active` 可变，`look` / `shape` / `soft_ready` 各是另一个字段。
        let GpuViewport {
            active,
            look,
            shape,
            soft_ready,
            chunk_ledger,
            ..
        } = self;
        let Some(backend) = active.as_mut() else {
            return RenderOutcome::ok(Driver::Gpu);
        };
        *soft_ready = false;
        let mut out_frame: Option<(u32, u32, Vec<u8>)> = None;
        // 台账 #3：开帧清本帧计数，把 GPU 侧取出的 draw/上传填进 `RenderStats`。
        self.stats.begin_frame(self.tick);
        let (triangles, counters) =
            match backend.draw(&frame, look, &look.clear, shape, chunk_ledger, &mut out_frame) {
                Ok(done) => done,
                Err(why) => {
                    // 失败不设 `presented`：上层据此回落 CPU 并显示原因（不再假成功）。
                    self.last_error = Some(why);
                    return RenderOutcome::ok(Driver::Gpu);
                }
            };
        let mut first_draw = true;
        for _ in 0..counters.draw_calls {
            let tris = if first_draw { triangles as u64 } else { 0 };
            self.stats.record_draw(0, tris);
            first_draw = false;
        }
        if counters.draw_calls == 0 && triangles > 0 {
            self.stats.record_draw(0, triangles as u64);
        }
        if counters.uploads > 0 {
            self.stats.record_upload(counters.uploaded_bytes);
        }
        // GPU 时间戳查询通路尚未接通（见 `gpu/src/query.rs`）：`gpu_frame_ms` 保持 0，
        // 等时间戳查询回读之后再调 `resolve_gpu_time`。
        self.stats.end_frame();
        self.tick += 1;
        self.offscreen = out_frame.is_some();
        // GLES 档（离屏出图）：像素没有窗口可去，**写进调用方给的那块软目标**。
        // 这是 `RenderFrame::target` 的本义——「这一帧像素落到哪儿」，GLES 只是能落的地方少。
        if let Some((w, h, rgba)) = out_frame {
            let TargetRef::Soft(target) = frame.target;
            if w > 0 && h > 0 && rgba.len() >= (w as usize) * (h as usize) * 4 {
                target.resize(w, h);
                let px = target.pixels_mut();
                for (dst, src) in px.iter_mut().zip(rgba.chunks_exact(4)) {
                    *dst = (src[3] as u32) << 24
                        | (src[0] as u32) << 16
                        | (src[1] as u32) << 8
                        | (src[2] as u32);
                }
                self.soft_ready = true;
            }
        }
        self.presented = true;
        let mut outcome = RenderOutcome::ok(Driver::Gpu);
        outcome.triangles = triangles;
        outcome.pixels = w_px as usize * h_px as usize;
        outcome
    }
    fn backend_name(&self) -> Option<&'static str> {
        GpuViewport::backend_name(self)
    }

    /// GLES 档把离屏读回写进了 `RenderFrame::target`：本帧像素在 CPU 手上，得由案例贴屏。
    fn wrote_soft(&self) -> bool {
        GpuViewport::soft_ready(self)
    }

    /// 交出 GPU 本体：光追档要在这条链路上跑图像内核（`compute_image`）并读 `compute_tier`。
    fn gpu_mut(&mut self) -> Option<&mut GpuViewport> {
        Some(self)
    }

    fn set_backend(&mut self, api: GpuApi) {
        self.set_preferred(api);
    }

    fn gpu_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// 喂灯：整表替换（与 CPU 档同一条契约入口，GPU 侧只吃第一条——多灯并行留给后续内核）。
    fn set_lights(&mut self, lights: &[Light]) {
        self.look.lights = lights.to_vec();
    }

    /// 喂基色：整表替换，短表落回默认基色。
    fn set_bases(&mut self, bases: &[Color]) {
        self.look.bases = bases.to_vec();
    }

    /// 材质表：GPU 档必须真的用它（ase.a 放金属度、xtra.x 放粗糙度）。
    fn set_shadings(&mut self, shadings: &[SurfaceParams]) {
        self.look.shadings = shadings.to_vec();
    }

}

impl GpuViewport {
    /// 是什么：本帧环境项的**两端色**（天顶 / 地平）与「要不要方向色」。
    /// 参数：`zenith` / `horizon` 线性 RGB（与 CPU `set_sky_tint` 同一对值）；
    ///   `directional = false` 时忽略两端色，只用 `DomeLight` 的均匀辐照度。
    /// 用在哪：内置视口渲染器的 GPU 分支（`SkyView::zenith/horizon/directional`）。
    /// 为什么只留一个入口：CPU 档的环境项与这里必须**同式同值**，
    ///   GPU 侧不许自己从地平色反推天顶，也不许在缺项时悄悄退回标量。
    pub fn set_sky_env(&mut self, zenith: [f32; 3], horizon: [f32; 3], directional: bool) {
        self.look.zenith = zenith;
        self.look.horizon = horizon;
        self.look.directional = directional;
    }

    /// 是什么：本帧背景要不要画**渐变天空**。
    /// 参数：`gradient` = `(天顶色, 地平色, 暖调权重)`；`None` = 只清一色（天光关时那支）。
    /// 用在哪：内置视口渲染器的 GPU 分支（`SkyView` 的 `gradient` 字段）。
    /// 为什么与 `set_sky_env` 分开：环境项要不要方向色（`directional`）和背景要不要渐变
    /// 是两件事，一个开关管两件事迟早出现「只改对一半」。
    pub fn set_sky_gradient(&mut self, gradient: Option<([f32; 3], [f32; 3], f32)>) {
        self.look.sky = gradient.map(|(zenith, horizon, tint)| SkyPushSrc {
            zenith,
            horizon,
            tint,
        });
    }
}

impl Drop for GpuViewport {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::{Mat4, Perspective, Viewport};

    /// 没窗口的 GPU 视口：执行者仍是 `Gpu`，但零像素、零三角形、不降级——一帧软光栅都不跑。
    #[test]
    fn no_window_draws_nothing() {
        let mut vp = GpuViewport::new(8, 8);
        let persp = Perspective::new(0.9, 1.0, 0.1, 100.0);
        let cam = rendered_camera(&persp);
        let mut decl = crate::soft::SoftTarget::new(1, 1);
        let frame = RenderFrame {
            target: crate::pipeline::TargetRef::Soft(&mut decl),
            camera: &cam,
            viewport: Viewport::full(8, 8),
            scale: 1.0,
            scene: &[],
            batch: None,
        };
        let outcome = vp.render(frame);
        assert_eq!(outcome.driver, Driver::Gpu);
        assert_eq!(outcome.pixels, 0);
        assert_eq!(outcome.triangles, 0);
        assert!(outcome.fallback.is_none());
        assert!(vp.backend_name().is_none(), "没出图就不该报后端名");
        assert_eq!(vp.native(), None);
    }

    /// 登记窗口之后 `native()` 如实回报三元组；`release()` 只收链路，不动窗口登记。
    #[test]
    fn native_is_kept_across_release() {
        let mut vp = GpuViewport::new(4, 4);
        vp.set_native(0x1234, 64, 32);
        assert_eq!(vp.native(), Some((0x1234, 64, 32)));
        vp.release();
        assert_eq!(vp.native(), Some((0x1234, 64, 32)));
        assert!(vp.backend_name().is_none());
    }

    /// 换档会收掉链路：优先档跟着变，旧后端名不再被报告。
    #[test]
    fn switching_preference_reports_the_new_tier() {
        let mut vp = GpuViewport::new(4, 4);
        assert_eq!(vp.preferred(), GpuApi::Vulkan);
        vp.set_preferred(GpuApi::Gles);
        assert_eq!(vp.preferred(), GpuApi::Gles);
        assert!(vp.backend_name().is_none());
    }

    /// cpu 档恒可用；vulkan / gles 两位必须与真探测同源，不许写死。
    #[test]
    fn availability_matches_real_probes() {
        let [vulkan, gles, cpu] = GpuViewport::available();
        assert!(cpu);
        assert_eq!(vulkan, vulkan_ready());
        assert_eq!(gles, gles_ready());
    }

    fn rendered_camera(persp: &Perspective) -> crate::Camera {
        crate::Camera::new(persp, Mat4::IDENTITY)
    }

    fn span(start_v: u32, vc: u32, start_i: u32, ic: u32, hash: u64) -> ChunkSpan {
        ChunkSpan {
            vertex_start: start_v,
            vertex_count: vc,
            index_start: start_i,
            index_count: ic,
            hash,
        }
    }

    /// 首帧（无基线）必须整份 Full，字节按 24 B/顶点、4 B/索引累计。
    #[test]
    fn ledger_first_frame_is_full() {
        let mut ledger = ChunkUploadLedger::new();
        let chunks = vec![span(0, 3, 0, 3, 11), span(3, 3, 3, 3, 22)];
        match ledger.observe(&chunks) {
            ChunkUploadDecision::Full {
                vertex_bytes,
                index_bytes,
            } => {
                assert_eq!(vertex_bytes, 6 * 24);
                assert_eq!(index_bytes, 6 * 4);
            }
            other => panic!("首帧应为 Full，实际 {other:?}"),
        }
    }

    /// 稳态：块内容与长度都没变 → Unchanged（上传 0 字节）。
    #[test]
    fn ledger_steady_state_is_unchanged() {
        let mut ledger = ChunkUploadLedger::new();
        let chunks = vec![span(0, 3, 0, 3, 11), span(3, 3, 3, 3, 22)];
        assert!(matches!(
            ledger.observe(&chunks),
            ChunkUploadDecision::Full { .. }
        ));
        assert_eq!(ledger.observe(&chunks), ChunkUploadDecision::Unchanged);
        assert_eq!(ledger.observe(&chunks), ChunkUploadDecision::Unchanged);
    }

    /// 单块内容变、长度不变：只给该块的区间，偏移/字节数正确，其余块跳过。
    #[test]
    fn ledger_single_dirty_chunk_is_partial_with_offsets() {
        let mut ledger = ChunkUploadLedger::new();
        let before = vec![span(0, 3, 0, 3, 11), span(3, 3, 3, 3, 22)];
        ledger.observe(&before);
        // 第 2 块（起点顶点 3 / 索引 3）内容变化，长度不变。
        let after = vec![span(0, 3, 0, 3, 11), span(3, 3, 3, 3, 99)];
        match ledger.observe(&after) {
            ChunkUploadDecision::Partial(ranges) => {
                assert_eq!(ranges.len(), 1);
                let r = &ranges[0];
                assert_eq!(r.vertex_offset, 3 * 24);
                assert_eq!(r.vertex_bytes, 3 * 24);
                assert_eq!(r.index_offset, 3 * 4);
                assert_eq!(r.index_bytes, 3 * 4);
                assert_eq!(r.bytes(), 3 * 24 + 3 * 4);
            }
            other => panic!("单块变更应为 Partial，实际 {other:?}"),
        }
        // 变更被记为新基线：再观察同一份不再报脏。
        assert_eq!(ledger.observe(&after), ChunkUploadDecision::Unchanged);
    }

    /// 某块长度变化（后续块偏移平移）→ 回退 Full，不允许只写旧区间。
    #[test]
    fn ledger_length_change_falls_back_to_full() {
        let mut ledger = ChunkUploadLedger::new();
        let before = vec![span(0, 3, 0, 3, 11), span(3, 3, 3, 3, 22)];
        ledger.observe(&before);
        let after = vec![
            span(0, 4, 0, 4, 11),
            span(4, 3, 4, 3, 22),
        ];
        assert!(matches!(
            ledger.observe(&after),
            ChunkUploadDecision::Full { .. }
        ));
    }

    /// 块数变化同样回退 Full；reset 后强制 Full。
    #[test]
    fn ledger_count_change_and_reset_are_full() {
        let mut ledger = ChunkUploadLedger::new();
        ledger.observe(&[span(0, 3, 0, 3, 11)]);
        assert!(matches!(
            ledger.observe(&[span(0, 3, 0, 3, 11), span(3, 3, 3, 3, 22)]),
            ChunkUploadDecision::Full { .. }
        ));
        ledger.reset();
        assert!(matches!(
            ledger.observe(&[span(0, 3, 0, 3, 11)]),
            ChunkUploadDecision::Full { .. }
        ));
    }

    /// 内容指纹：同内容稳定、改一个坐标即变；长度不同也变。
    #[test]
    fn chunk_hash_tracks_content_and_length() {
        let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let n = [[0.0, 0.0, 1.0], [0.0, 0.0, 1.0]];
        let i = [0u32, 1, 2];
        let h1 = chunk_content_hash(&p, &n, &i);
        assert_eq!(h1, chunk_content_hash(&p, &n, &i));
        let mut p2 = p;
        p2[1][0] = 2.0;
        assert_ne!(h1, chunk_content_hash(&p2, &n, &i));
        let i2 = [0u32, 1, 3];
        assert_ne!(h1, chunk_content_hash(&p, &n, &i2));
    }

    /// 用给定三组数组构造一帧并算几何键（`rev` 由 `MeshView::new` 给 0 = 可变）。
    fn geometry_key_of(
        positions: &[[f32; 3]],
        normals: &[[f32; 3]],
        indices: &[u32],
    ) -> u64 {
        let persp = Perspective::new(0.9, 1.0, 0.1, 100.0);
        let cam = rendered_camera(&persp);
        let mut target = crate::soft::SoftTarget::new(1, 1);
        let mesh = crate::soft::MeshView::new(positions, normals, indices);
        let item = crate::pipeline::SceneItem {
            mesh,
            model: Mat4::IDENTITY,
            selected: false,
            surface: SurfaceParams::default(),
        };
        let scene = [item];
        let frame = RenderFrame {
            target: TargetRef::Soft(&mut target),
            camera: &cam,
            viewport: Viewport::full(8, 8),
            scale: 1.0,
            scene: &scene,
            batch: None,
        };
        geometry_key(&frame)
    }

    /// 台账：指针与长度不变、只改一个抽样点之外的数值，几何键必须变。
    ///
    /// 旧实现每块只均匀抽 32 个顶点/索引（首、尾必取），`n=128` 时步长 4，
    /// 顶点 2 与索引槽 2 都不在样本里，原地改它们键不变，缓存继续复用旧 Shape。
    #[test]
    fn geometry_key_detects_in_place_edit_off_sample() {
        let n = 128usize;
        let mut positions = vec![[0.0f32; 3]; n];
        let normals = vec![[0.0f32, 0.0, 1.0]; n];
        let mut indices = vec![0u32; n * 3];

        let before = geometry_key_of(&positions, &normals, &indices);
        assert_eq!(
            geometry_key_of(&positions, &normals, &indices),
            before,
            "未改动时键必须稳定（稳态相机移动走跳过上传）"
        );

        positions[2][0] = 42.0;
        assert_ne!(
            before,
            geometry_key_of(&positions, &normals, &indices),
            "未被抽样的顶点被原地改写，键必须变化"
        );

        // 还原位置，再改索引缓冲里同样未抽样的槽位。
        positions[2][0] = 0.0;
        indices[2] = 999;
        assert_ne!(
            before,
            geometry_key_of(&positions, &normals, &indices),
            "未被抽样的索引被原地改写，键必须变化"
        );

        // 逐位还原后键回到原值；且测试自证触发条件：指针与长度都没变。
        indices[2] = 0;
        assert_eq!(
            geometry_key_of(&positions, &normals, &indices),
            before
        );
        assert_eq!(positions.len(), n);
        assert_eq!(indices.len(), n * 3);
    }
}
