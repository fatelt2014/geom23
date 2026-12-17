// USD 符合性待核：未过契约 §21 三闸
//! 是什么：本案例的**第二档画面来源**——货架 `RaytraceV2`（GPU 路径追踪），整帧接管后交回一块 BGRA。
//!
//! 参数和返回：`Tracer::new()` 造一台；`shoot(&Showcase, &Camera, (w, h)) -> Option<Shot>` 追一帧；
//!   `fault()` 报上一次「GPU 没起来、回落 CPU」的真实原因。
//!
//! 一般用法：
//! ```ignore
//! if let Some(shot) = self.tracer.shoot(&self.scene, &cam, self.viewport) {
//!     frame.present_bgra(&shot.bgra, shot.w as u32, shot.h as u32);
//! }
//! ```
//!
//! 用在案例：`00_model/library/example/shell.rs`（键 `1` = GPU 光栅化、键 `2` = 本文件这条路）。
//!
//! 公式：无——本文件不积分任何东西，积分器在货架 `raytrace_v2`。
//!
//! 符号：`L` **指向光源**（`Sun::dir` 就是这个方向，本文件原样交出、不改符号，`11` §二）。
//!
//! 核心思想：案例只摊字段、不写像素。渲染器声明它吃什么，案例就给什么；给不了的（网格体）
//! 不假装给了，而是在壳的读数里说清楚。
//!
//! # 管什么
//!
//! 把 `Showcase` 摊成 `pass::Input`（承接面 + 解析球 + 灯 + 天 + 相机 + 后期全关），
//! 驱动 `RaytraceV2`（Vulkan 计算；起不来就回落它的 CPU 档），交出一块 BGRA 加上
//! 「这张图是谁算的」。
//!
//! # 不管什么
//!
//! - 不画像素、不 `present`、不开窗：上屏归壳（`Frame` 只有壳拿得到）。
//! - 不读时钟做动画；不认场景里的名字（只按材质预设取球，`00_必读/06` 条 19）。
//! - 不做后期：`Chain::OFF`，AA / 曝光由需要的人自己接。
//!
//! # 朝哪依赖
//!
//! `geom23_pipeline::raytrace_v2::plugin::RaytraceV2`、`geom23_render::{GpuApi, GpuViewport, Sky, post}`
//! 与 `geom23_engine::renderer::pass::{Input, Kind, Occluder}`；场景侧只读
//! `crate::model::{Showcase, Preset}` 与本目录的 `showcase::{BALL_RADIUS, PLANE_HALF}`。
//!
//! # 为什么球走 `occluders`、`bodies` 是空的
//!
//! `RaytraceV2` 的几何交接只有两样：承接面（`ground`，一块平面）与解析球（`occluders`）。
//! 它**不读** `Input.bodies`（三角网格）——这是渲染器自己声明的输入契约（`raytrace_v2/plugin.rs`
//! 文件头：「只读 `Input.occluders` 的通用材质字段」）。
//!
//! 本案例的 13 颗材质球正好是球，全进 `occluders`；立方体 / 圆柱 / 圆锥三件是网格，
//! 这一档**画不出来**。所以 `bodies: &[]` 不是漏填，是「没有东西可填」——壳的读数里也照这个口径写。

use std::time::Instant;

use geom23_core::math::{Rgba, Vec3};
use geom23_engine::renderer::pass::{Input, Kind, Occluder};
use geom23_pipeline::raytrace_v2::plugin::RaytraceV2;
use geom23_render::post::Chain;
use geom23_render::{Camera, GpuApi, GpuViewport};

use super::showcase::{Showcase, BALL_RADIUS, PLANE_HALF};
use crate::model::Preset;

/// 迭代目标轮数：静态场景至少追这么多轮，之后按帧往上累（`set_target_rounds` 不重置累积）。
pub const ROUNDS: f32 = 8.0;

/// 场景版本号：本案例的场景真值不随时间变（没有动画、没有拖拽写入），所以恒 `1`。
///
/// 这个数只用来让渲染器「废掉旧累积」；相机不进 stamp（`pass::Input::stamp` 的约定）。
const STAMP: u64 = 1;

/// 一帧追完的图（BGRA，与 `Frame::present_bgra` 同格式）。
pub struct Shot {
    /// 像素：`w × h` 的 BGRA。
    pub bgra: Vec<u32>,
    pub w: usize,
    pub h: usize,
    /// 这张图是 GPU 算的（`true`）还是回落 CPU 算的（`false`）。
    ///
    /// 壳按它决定卡上写「GPU 读回」还是「未出图」——真回落才报故障。
    pub gpu: bool,
}

/// 光线追踪-V2 这一档的全部状态：一台插件 + 一台 Vulkan 计算视口。
pub struct Tracer {
    /// 货架那一台（`RaytraceV2` 自己管累积、贴图块与积分轮数）。
    plugin: RaytraceV2,
    /// Vulkan 计算视口：**尺寸一变就整台换**（它攥着自己的设备与登记）。
    gpu: Option<GpuViewport>,
    /// `gpu` 是按哪一档尺寸建的。
    size: (u32, u32),
    /// 上一次 GPU 起不来的原因（同一句只报一次，别每帧刷屏）。
    fault: Option<String>,
    /// 上一帧追图耗时（ms）：壳拿去填卡上的「场景」那一段。
    pub ms: f32,
}

impl Tracer {
    pub fn new() -> Self {
        Self {
            plugin: RaytraceV2::new(),
            gpu: None,
            size: (0, 0),
            fault: None,
            ms: 0.0,
        }
    }

    /// 上一次真回落的原因（`None` = GPU 出过图，或还没跑过）。
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// 追一帧：摊 `Input` → Vulkan 追 → 失败就回落 CPU 档（宁可慢，不留黑屏）。
    ///
    /// `size` 是客户区像素：追图分辨率就等于它（本案例不做超采样）。
    pub fn shoot(&mut self, scene: &Showcase, cam: &Camera, size: (u32, u32)) -> Option<Shot> {
        let (w, h) = (size.0 as usize, size.1 as usize);
        if w == 0 || h == 0 {
            return None;
        }
        // 承接面：场景里那块石膏地台（它的网格就是 `ground`，不是「地面」这个语义）。
        let ground = scene.ground()?;
        let ground_material = ground.material()?;
        // USD `UsdPreviewSurface` 常量折叠（`geom23_usd::fold_surface`）：金属度 / 粗糙度从材质真值读。
        let surface = ground_material
            .folded()
            .expect("地台石膏是常量 UsdPreviewSurface");
        // 灯：整表走 `Lighting::fold`（全库唯一折算点）；主光方向就是太阳的 `L`。
        let lights = scene.folded_lights();
        let dir = scene.sun().map_or(Vec3::new(0.0, 0.0, 1.0), |sun| sun.dir);
        // 解析球：13 颗材质球全进，按 `Preset::ALL` 的序（场景侧按预设问球，不问名字）。
        let occ = occluders(scene);

        // 尺寸变了就换一台视口：`GpuViewport` 没有 resize，重建一次比带着上一档的表面跑便宜。
        if self.size != size {
            self.gpu = None;
            self.size = size;
        }
        if self.gpu.is_none() {
            let mut gpu = GpuViewport::new(size.0.max(1), size.1.max(1));
            gpu.set_preferred(GpuApi::Vulkan);
            self.gpu = Some(gpu);
        }

        self.plugin.set_target_rounds(ROUNDS);
        let vp = *cam.view_projection();
        let input = Input {
            view_projection: &vp,
            camera: cam,
            lights: &lights,
            sky: scene.sky_linear(),
            dir,
            ground: ground.mesh().view(),
            ground_diffuse_color: ground_material.diffuse_color(),
            ground_metallic: surface.metallic,
            ground_roughness: surface.roughness,
            // 网格体：V2 不读（见文件头）。填空切片是如实的「没有」，不是漏填。
            bodies: &[],
            occluders: &occ,
            // 场景里没有任何贴图：材质全是数值 PBR（`Occluder::tex = -1`）。
            textures: &[],
            stamp: STAMP,
            ground_half: PLANE_HALF,
            // 地台的网格就是 z = 0 的 XY 平面（`Generator::plane` 放上去，没有抬升）。
            plane_z: 0.0,
            pixels: (size.0, size.1),
            kind: Kind::Vulkan,
            post: &Chain::OFF,
        };

        let t0 = Instant::now();
        let gpu = self.gpu.as_mut()?;
        let out = match self.plugin.render_gpu(&input, gpu) {
            Ok((bgra, ow, oh)) => {
                self.fault = None;
                (bgra, ow, oh, true)
            }
            Err(why) => {
                // GPU 起不来如实记错，图回落 CPU：卡上会写「未出图」，不假装 GPU 出过图。
                if self.fault.as_deref() != Some(why.as_str()) {
                    println!("光线追踪 V2 · {why}");
                }
                self.fault = Some(why);
                let (bgra, ow, oh) = self.plugin.render_bgra(&input);
                (bgra, ow, oh, false)
            }
        };
        self.ms = t0.elapsed().as_secs_f32() * 1000.0;

        let (bgra, ow, oh, gpu_painted) = out;
        if ow == 0 || oh == 0 || bgra.len() != ow * oh {
            return None;
        }
        Some(Shot {
            bgra,
            w: ow,
            h: oh,
            gpu: gpu_painted,
        })
    }

    /// 这一档交给渲染器的图元数（球 + 承接面）：卡上「渲染总面数」那一格的口径。
    ///
    /// 光追档不三角化——「按球解析求交」说的是**渲染面数**这一列，不是场景没面。
    pub fn primitives(&self) -> u64 {
        Preset::ALL.len() as u64 + 1
    }
}

impl Default for Tracer {
    fn default() -> Self {
        Self::new()
    }
}

/// 13 颗材质球 → 通用 [`Occluder`]（中心取世界矩阵的平移、半径取网格半径 × 世界缩放）。
///
/// 摆放与材质都**从舞台派生**（`Model::{position, scale, material}`），本文件不另存一份中心或半径。
/// 材质参数只从 USD `UsdPreviewSurface` 折出来（`Material::folded()`）再加渲染器私有的
/// `refraction`：本文件不另判材质种类、不另乘系数，也不硬编码透射率。
fn occluders(scene: &Showcase) -> Vec<Occluder> {
    let mut out = Vec::with_capacity(Preset::ALL.len());
    for &preset in Preset::ALL {
        let Some(ball) = scene.ball(preset) else {
            continue;
        };
        let Some(material) = ball.material() else {
            continue;
        };
        let scale = ball.scale();
        let surface = material
            .folded()
            .expect("材质库全是常量 UsdPreviewSurface");
        // 基色是 sRGB 的 `Color`，`Occluder::diffuse_color` 要线性 `f32`：sRGB → 线性只在
        // `Rgba::from_srgb8` 一处（全库唯一的解码点，本文件不自己写 gamma）。
        let base = Rgba::from_srgb8(material.diffuse_color());
        let scale = scale.x.max(scale.y).max(scale.z);
        out.push(Occluder {
            center: ball.position(),
            radius: BALL_RADIUS * scale,
            diffuse_color: [base.r, base.g, base.b],
            metallic: surface.metallic,
            roughness: surface.roughness,
            // 折射率来自 USD `inputs:ior`；权重是渲染器私有 `refraction`（玻璃预设填 0.9，
            // 其余材质 0；**不是** USD `inputs:opacity`）。
            ior: surface.ior,
            specular_color: surface.specular_color.0,
            use_specular_workflow: surface.use_specular_workflow,
            refraction: material.refraction(),
            // -1 = 纯数值材质（场景里没有贴图表）。
            tex: -1,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 13 颗球一颗不少，而且半径就是材质球的半径（`Transform` 没有缩放）。
    #[test]
    fn every_material_ball_becomes_one_occluder() {
        let scene = Showcase::new();
        let occ = occluders(&scene);
        assert_eq!(occ.len(), Preset::ALL.len());
        for o in &occ {
            assert!((o.radius - BALL_RADIUS).abs() < 1.0e-6);
            assert_eq!(o.tex, -1);
        }
    }

    /// 只有玻璃带透射参数：`ior` 来自 USD `inputs:ior`，`refraction` 是材质私有参数；
    /// 别的球 `refraction = 0`（材质不自报种类，参数直接读）。
    #[test]
    fn only_the_transmissive_preset_carries_refraction_parameters() {
        let scene = Showcase::new();
        let occ = occluders(&scene);
        let glass = Preset::ALL
            .iter()
            .position(|p| p.material().refraction() > 0.0)
            .expect("材质库里必须有一项是透射族");
        assert!(occ[glass].refraction > 0.0);
        assert_eq!(occ[glass].ior, crate::model::GLASS_IOR);
        for (i, o) in occ.iter().enumerate() {
            if i != glass {
                assert_eq!(o.refraction, 0.0, "第 {i} 项不该带透射");
            }
        }
    }

    /// 图元数口径：13 颗球 + 1 块承接面。
    #[test]
    fn primitives_counts_balls_plus_ground() {
        let t = Tracer::new();
        assert_eq!(t.primitives(), Preset::ALL.len() as u64 + 1);
        assert!(t.fault().is_none());
    }
}
