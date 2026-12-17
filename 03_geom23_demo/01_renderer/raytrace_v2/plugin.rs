// USD 符合性待核：未过契约 §21 三闸
//! 光线追踪渲染器 V2 Vulcan —— `Renderer` 契约实现。
//! 命名：`RaytraceV2` / `ROWS` / `GROUPS` 为自写（面板行按表格 P0–P2 分节，
//!   V2 以本目录表格为准，不改 V1）。契约方法名 `id/label/classes/subs/params/frame/image/stats`。
//! 公式：全部走 `geom23_3d::render::raytrace::integrator`（其公式出处见该文件头）；`encode` 线性→sRGB 走 `Rgba::to_srgb8` → 依据 `10` §一。
//! 场景交接：只读 `Input.occluders` 的通用材质字段（center/radius/diffuse_color/metallic/roughness/ior/refraction/tex），
//!   `tex >= 0` 时按 `Input.textures`（场景的贴图表）取第 i 套，`-1` 走纯数值 PBR；
//!   渲染器不识别任何案例私有标记，也不自己造场景物体、不持资产。
//!
//! 与 V1 的区别：V2 用完整路径追踪核心（`integrator.rs`），CPU 档逐帧渐进累积，
//! 支持多弹射 / MIS / RR / firefly / 纹理法线 AO / 多光源 / HDRI / DOF / 7 种调试视图。
//! 灯光认 SDK 的 `Light` / `Sky`（`03` §〇之二），面板只交 `params()/groups()`。

use std::sync::Arc;

use geom23_core::math::{Rgba, Vec3};
use geom23_engine::renderer::pass::{
    Class, Input, Kind, Out, Param, Renderer, Sub, Target,
};
use geom23_render::material::texture::TextureSet;
use geom23_render::{GpuViewport, ImageKernel};

use geom23_3d::render::raytrace::accum::V2Accum;
use geom23_3d::render::raytrace::denoise::{Denoiser, NoDenoise};
use geom23_3d::render::raytrace::geometry::{Sphere, Triangle};
use geom23_3d::render::raytrace::gpu_v2 as gpu;
use geom23_3d::render::raytrace::gpu_v2;
use geom23_3d::render::raytrace::gpu_v2::{GpuInput, GpuSphere, GpuTable, GpuTri, KERNEL_NAME};
use geom23_3d::render::raytrace::integrator::{ShadeV2, TraceParams};
use geom23_3d::render::raytrace::light::{Emitter, Environment, Lamp};
use geom23_3d::render::raytrace::material::{Material, Surface, TexturedMaterial};
use geom23_3d::render::raytrace::scene::{Primitive, SceneV2};

const CLS: &str = "raytrace_v2";
const CPU_BUDGET_MS: f32 = 12.0;

/// 大类：完整路径追踪一条产线（小族 = 调试视图）。
const FAMILIES: [ShadeV2; 7] = ShadeV2::ALL;


use crate::raytrace_v2::bind::{ID, LABEL};
use crate::raytrace_v2::params::{GROUPS, ROWS};

/// GPU 累积状态：每帧派发一轮（种子 = 已完成轮数），读数 `sum/rounds`。
///
/// 为什么外层累积而不是内核里循环：与 CPU 档同一口径——换种子逐帧平均，
/// 内核一次派发就是整幅，外层累积才能让噪点随帧收敛。
struct GpuAcc {
    w: usize,
    h: usize,
    sig: u64,
    /// 这一轮累积是哪个 GPU 档算的（`Kind::Vulkan` / `Kind::Gles`，用于 stats 文案）。
    kind: Kind,
    target_rounds: u32,
    /// 逐像素辐射和（线性 HDR）。
    sum: Vec<[f32; 3]>,
    rounds: u32,
}

/// V2 渲染器：只持自己的参数与缓存；**贴图随模型来**（`Input.textures` + `Occluder.tex`），
/// 渲染器不攒资产、也不认识「木/石/铁锈」这种案例词汇。
pub struct RaytraceV2 {
    family: ShadeV2,
    ui: Vec<f32>,
    acc: Option<V2Accum>,
    /// 最近一次装进 GPU 贴图块的那张表（只用来判断「场景换图了没有」，`Arc` 比较不拷像素）。
    tex_packed: Vec<Arc<TextureSet>>,
    /// GPU 参数表（贴图块构造时装一次，每帧只改表头/球/灯）。
    gpu_table: GpuTable,
    /// GPU 累积（`None` = 当前走 CPU 档或尚未派发）。
    gpu_acc: Option<GpuAcc>,
    /// Vulkan SPIR-V 字表（`shaders/gen_v2.py` 产物，构造时解一次）。
    spv: Vec<u32>,
    /// 整幅结果图（交给案例 `image()` 贴屏）。
    img: Vec<u32>,
    img_size: (usize, usize),
    /// 可插拔降噪器（默认直通 `NoDenoise`；`set_denoiser` 换算法不改渲染核心）。
    denoiser: Box<dyn Denoiser>,
    /// GPU 档解析出线性 HDR 后交给降噪器的复用缓冲（只在挂了非直通降噪器时使用）。
    lin_buf: Vec<[f32; 3]>,
    /// 统计。
    rays: u64,
    err: Option<String>,
}

impl Default for RaytraceV2 {
    fn default() -> Self {
        Self::new()
    }
}

impl RaytraceV2 {
    /// 一台干净的 V2：参数默认值 + 空缓存。贴图不用提前喂——每帧从
    /// [`Input::textures`]（场景的表）与 [`crate::...::Occluder::tex`]（材质的下标）取。
    pub fn new() -> Self {
        let ui = ROWS.iter().map(|r| r.2).collect();
        Self {
            family: ShadeV2::Beauty,
            ui,
            acc: None,
            tex_packed: Vec::new(),
            gpu_table: GpuTable::new(&[]),
            gpu_acc: None,
            spv: gpu::spv_words(),
            img: Vec::new(),
            img_size: (0, 0),
            denoiser: Box::new(NoDenoise),
            lin_buf: Vec::new(),
            rays: 0,
            err: None,
        }
    }

    /// 场景这张贴图表跟上次装进 GPU 的是不是同一套（比 `Arc` 地址，不碰像素）。
    fn textures_changed(&self, textures: &[Arc<TextureSet>]) -> bool {
        textures.len() != self.tex_packed.len()
            || textures
                .iter()
                .zip(self.tex_packed.iter())
                .any(|(a, b)| !Arc::ptr_eq(a, b))
    }

    /// 把场景的表装进 GPU 贴图块（只在场景换图时调一次）。
    ///
    /// GPU 侧固定 4 个槽位（`gpu_v2::TEX_SETS`）：超过 4 套时第 4 套之后共用最后一个槽，
    /// CPU 档不受这个限制。旧累积按旧贴图算过，换图即作废。
    fn repack(&mut self, textures: &[Arc<TextureSet>]) {
        self.gpu_table.pack_textures(textures);
        self.tex_packed = textures.to_vec();
        self.gpu_acc = None;
        self.acc = None;
    }

    /// 当前 GPU 贴图块里装的是哪几套（案例侧对账 / 单测用）。
    pub fn packed_textures(&self) -> &[Arc<TextureSet>] {
        &self.tex_packed
    }

    /// 当前迭代次数（目标）：案例面板那一条「目标轮数」滑条推过来的数，上限 `4096`。
    /// 插件这一层只认 `1..4096`（单测会直接塞 1/2/8 这种小数跑两轮），案例侧统一钳到 `128..4096`。
    pub fn target_rounds(&self) -> u32 {
        Self::index_of("target_rounds")
            .and_then(|i| self.ui.get(i).copied())
            .unwrap_or(256.0)
            .round()
            .clamp(1.0, 4096.0) as u32
    }

    /// 设置迭代次数（目标轮数）。**不重置累积**：已经攒到第 n 轮，继续往新目标算；
    /// 调小到当前进度以下则停在当前图（不再派发新轮）。
    pub fn set_target_rounds(&mut self, rounds: f32) -> bool {
        self.set_param("target_rounds", rounds.round())
    }

    /// 当前迭代 / 总迭代：`(已完成轮数, 目标轮数)` —— 面板读数 `122/1024` 的来源。
    pub fn iteration(&self) -> (u32, u32) {
        let done = if let Some(g) = self.gpu_acc.as_ref() {
            g.rounds
        } else {
            self.acc.as_ref().map_or(0, |a| a.rounds)
        };
        (done, self.target_rounds())
    }

    /// 迭代进度文案：`当前/总`（例如 `122/1024`）。
    pub fn iteration_text(&self) -> String {
        let (done, total) = self.iteration();
        format!("{done}/{total}")
    }

    /// 换降噪算法，返回被换下来的旧降噪器（可保存后恢复）。
    ///
    /// 接口约定见 `denoise.rs`：吃线性 HDR 整幅图原地处理；默认 `NoDenoise` 直通。
    pub fn set_denoiser(&mut self, denoiser: Box<dyn Denoiser>) -> Box<dyn Denoiser> {
        std::mem::replace(&mut self.denoiser, denoiser)
    }

    /// 当前挂的降噪器名字。
    pub fn denoiser_name(&self) -> &str {
        self.denoiser.name()
    }

    /// 公共出图口（案例小样直接用，不经 `Pass`）：吃一份 `Input`，返回 BGRA8 整幅图。
    /// 与 `Renderer::frame` 共用同一条完整路径追踪链路。
    pub fn render_bgra(&mut self, input: &Input<'_>) -> (Vec<u32>, usize, usize) {
        let (w, h) = (input.pixels.0 as usize, input.pixels.1 as usize);
        if w == 0 || h == 0 {
            return (Vec::new(), 0, 0);
        }
        let scene = self.scene_from_input(input);
        let params = self.params_from_ui(geom23_render::environment_level(input.lights));
        let sig = Self::work_signature(input, &params, &self.ui, self.family, w, h);
        let target_rounds = self.target_rounds();
        let spp = Self::index_of("spp")
            .and_then(|i| self.ui.get(i).copied())
            .unwrap_or(1.0)
            .round()
            .clamp(1.0, 16.0) as u32;
        let rebuild = self.acc.as_ref().map_or(true, |a| !a.matches(w, h, sig));
        if rebuild {
            self.acc = Some(V2Accum::new(w, h, sig, params.clone(), target_rounds));
        }
        let acc = self.acc.as_mut().unwrap();
        // 迭代次数变了不重置累积：只改目标，已攒的轮数/样本继续用。
        acc.target_rounds = target_rounds;
        acc.step(&scene, input.camera, CPU_BUDGET_MS, spp);
        self.rays = acc.rays;
        let mut rgb = Vec::new();
        acc.resolve(&mut rgb);

        // 降噪接口：线性 HDR 解析图 → 降噪器（默认直通跳过）。
        if !self.denoiser.is_noop() {
            self.denoiser.denoise(&mut rgb, w, h);
        }
        // 逐像素写进**已分配**的缓冲（不 clear + extend：那是逐个 push，还得重新长一遍）。
        self.img.resize(w * h, 0);
        for (i, c) in rgb.iter().enumerate() {
            self.img[i] = Self::encode(*c);
        }
        self.img_size = (w, h);
        self.gpu_acc = None;
        self.err = None;
        (self.img.clone(), w, h)
    }

    /// 渲染一帧并把像素**留在插件里**（不返回整幅拷贝）。
    ///
    /// 为什么加这个：按显示分辨率 1:1 渲染时，整幅图动辄几百万像素，
    /// `render_bgra` 返回 `Vec` 就得**每帧克隆一份**（2560×1600 = 16 MB/帧，纯浪费）。
    /// 调用方要的只是「这一帧的像素」，用 [`Self::image`] 借一眼即可。
    pub fn render_into(&mut self, input: &Input<'_>) -> (usize, usize) {
        let (w, h) = (input.pixels.0 as usize, input.pixels.1 as usize);
        if w == 0 || h == 0 {
            return (0, 0);
        }
        self.render_bgra(input);
        (w, h)
    }

    /// 上一帧留在插件里的像素（BGRA，`render_into` 之后取）。
    pub fn image(&self) -> &[u32] {
        &self.img
    }

    /// GPU 档：用 Vulkan SPIR-V 多弹射内核派发一轮（种子 = 已完成轮数），
    /// 累进本渲染器自己的 `gpu_acc` 后解析整幅 BGRA8。
    ///
    /// 与 CPU 档共用同一份参数与场景快照（同一 `Input`），两档出图只是「谁来算」不同。
    /// 材质下标（场景表 `Input.textures`）→ GPU 槽位：`-1` 原样，`>= 0` 夹到 [`gpu::TEX_SETS`]。
    /// 场景表超过 4 套时，第 4 套之后在 GPU 档共用最后一槽（CPU 档按原下标取，不受限）。
    fn gpu_slot(tex: i32) -> i32 {
        if tex < 0 {
            -1
        } else {
            tex.min(gpu::TEX_SETS as i32 - 1)
        }
    }

    pub fn render_gpu(
        &mut self,
        input: &Input<'_>,
        gpu: &mut GpuViewport,
    ) -> Result<(Vec<u32>, usize, usize), String> {
        let (w, h) = (input.pixels.0 as usize, input.pixels.1 as usize);
        if w == 0 || h == 0 {
            return Ok((Vec::new(), 0, 0));
        }
        // 三角网格体：GPU 内核**支持**（`gen_v2.py` 里的 Möller–Trumbore 暴力遍历）。
        // 这里只挡「装不下」的情况（表槽位有限），不挡「有网格」——有网格是正常场景。
        gpu.ensure_active();
        let Some(tier) = gpu.compute_tier() else {
            let why = gpu.last_error().unwrap_or("后端未就绪");
            return Err(format!("V2 GPU 档不可用（{why}）"));
        };
        // 场景换了贴图表就重装贴图块（比 Arc 地址，不逐像素比）。
        // 贴图变了才整表传一次（那 9.4 MB 是**不常变**的资产）。
        // 没变就只传前缀：每帧真正变的只有头槽 / 图元 / 结点（约 181 KB）。
        let textures_changed = self.textures_changed(input.textures);
        if textures_changed {
            self.repack(input.textures);
        }
        let params = self.params_from_ui(geom23_render::environment_level(input.lights));
        let sig = Self::work_signature(input, &params, &self.ui, self.family, w, h);
        let target_rounds = self.target_rounds();
        // 迭代次数不进累积签名：调高目标时保留已算轮数继续累；调低则停在当前图。
        let rebuild = self
            .gpu_acc
            .as_ref()
            .map_or(true, |a| a.w != w || a.h != h || a.sig != sig);
        if rebuild {
            self.gpu_acc = Some(GpuAcc {
                w,
                h,
                sig,
                kind: input.kind,
                target_rounds,
                sum: vec![[0.0; 3]; w * h],
                rounds: 0,
            });
        } else if let Some(a) = self.gpu_acc.as_mut() {
            a.kind = input.kind;
            a.target_rounds = target_rounds;
        }
        self.acc = None;
        let rounds_done = self.gpu_acc.as_ref().map_or(0, |a| a.rounds);
        let want = self
            .gpu_acc
            .as_ref()
            .map_or(0, |a| a.target_rounds);
        if rounds_done < want {
            let seed = rounds_done;
            // toolkit 的 GPU 打包不反向依赖 engine：把 Input 用到的那几项映射成 GpuInput。
            let spheres: Vec<GpuSphere> = input
                .occluders
                .iter()
                .map(|o| GpuSphere {
                    center: o.center,
                    radius: o.radius,
                    diffuse_color: o.diffuse_color,
                    metallic: o.metallic,
                    roughness: o.roughness,
                    ior: o.ior,
                    specular_color: o.specular_color,
                    // 镜面工作流走 `0.08·specularColor`；金属工作流 F0 由 `ior` / `metallic` 派生
                    // （`pbr::Material::f0`）。
                    use_specular_workflow: o.use_specular_workflow,
                    refraction: o.refraction,
                    texture_kind: Self::gpu_slot(o.tex),
                })
                .collect();
            // 三角网格体：世界空间（按模型阵变换好）+ 该物体的 USD 材质。
            // GPU 内核是暴力遍历（不做 BVH），所以顶点位置与法线都直接进表。
            let mut tris: Vec<GpuTri> = Vec::new();
            for body in input.bodies {
                let nm = body
                    .model
                    .inverse()
                    .map(|m| m.transpose())
                    .unwrap_or(body.model);
                let wp = |p: [f32; 3]| body.model.mul_point(Vec3::from(p)).unwrap_or(Vec3::from(p));
                let wn = |n: [f32; 3]| {
                    let t = nm.transform_dir3(Vec3::from(n));
                    if t.length_squared() > 1.0e-12 {
                        t.normalized_or_zero()
                    } else {
                        Vec3::from(n)
                    }
                };
                for tri in body.view.indices.as_chunks::<3>().0 {
                    let (Some(pa), Some(pb), Some(pc)) = (
                        body.view.positions.get(tri[0] as usize),
                        body.view.positions.get(tri[1] as usize),
                        body.view.positions.get(tri[2] as usize),
                    ) else {
                        continue;
                    };
                    let na = body
                        .view
                        .normals
                        .get(tri[0] as usize)
                        .copied()
                        .unwrap_or([0.0, 0.0, 1.0]);
                    let nb = body
                        .view
                        .normals
                        .get(tri[1] as usize)
                        .copied()
                        .unwrap_or([0.0, 0.0, 1.0]);
                    let nc = body
                        .view
                        .normals
                        .get(tri[2] as usize)
                        .copied()
                        .unwrap_or([0.0, 0.0, 1.0]);
                    tris.push(GpuTri {
                        a: wp(*pa),
                        b: wp(*pb),
                        c: wp(*pc),
                        na: wn(na),
                        nb: wn(nb),
                        nc: wn(nc),
                        diffuse_color: body.diffuse_color,
                        metallic: body.metallic,
                        roughness: body.roughness,
                        ior: body.ior,
                        refraction: body.refraction,
                        // GPU 只收参数不重算：F0 由 SDK 那一处派生（`pbr::Material::f0`），
                        // 与 CPU 档吃的是同一个口径。
                        f0: geom23_render::pbr::Material {
                            diffuse_color: body.diffuse_color,
                            metallic: body.metallic,
                            roughness: body.roughness,
                            ior: body.ior,
                            specular_color: body.specular_color,
                            use_specular_workflow: body.use_specular_workflow,
                            refraction: body.refraction,
                        }
                        .f0(),
                    });
                }
            }
            // BVH：逃逸索引（免栈遍历）。网格体一多，暴力遍历会平方级变慢——
            // 建一次树，内核按包围盒剪枝。
            let bvh = geom23_3d::render::raytrace::gpu_bvh::GpuBvh::build(&tris);
            // 逆视图投影：取**相机那一份**（`Camera::inverse_view_projection`），
            // 与 CPU 档同源；求不出就退回自己算一次（不静默画歪）。
            let inv_vp = input
                .camera
                .inverse_view_projection()
                .unwrap_or_else(|| input.view_projection.inverse().unwrap_or(geom23_core::math::Mat4::IDENTITY));
            let frame = GpuInput {
                view_projection: input.view_projection,
                inv_view_projection: &inv_vp,
                sky: input.sky,
                has_ground: !input.ground.positions.is_empty(),
                plane_z: input.plane_z,
                ground_diffuse_color: input.ground_diffuse_color,
                ground_metallic: input.ground_metallic,
                ground_roughness: input.ground_roughness,
                spheres: &spheres,
                // 交的是**按叶子重排过**的那份（`bvh.tris`）：结点的 `first` 是这份数组里的偏移，
                // 交原始 `tris` 会让内核按偏移读到别的三角。
                tris: &bvh.tris,
                bvh: &bvh.nodes,
                lights: input.lights,
            };
            self.gpu_table.update(&frame, &params, seed, w, h)?;
            let kernel = ImageKernel {
                name: KERNEL_NAME,
                spv: Some(&self.spv),
                gles: Some(gpu_v2::gles_source()),
                channels: 3,
            };
            // 参数表分块上传：作业缓冲按整表建（贴图区在里面），
            // 这一帧只写前缀——贴图换了才整表传一次。
            let table = self.gpu_table.as_slice();
            let upload: &[f32] = if textures_changed {
                table
            } else {
                &table[..gpu_v2::PER_FRAME_LEN.min(table.len())]
            };
            let rgb = gpu
                .compute_image_prefix(&kernel, upload, gpu_v2::TABLE_LEN, (w as u32, h as u32))
                .map_err(|why| format!("V2 GPU 派发失败（{tier}）：{why}"))?;
            if rgb.len() != w * h * 3 {
                return Err(format!(
                    "V2 GPU 读回像素数不对：{} != {}",
                    rgb.len(),
                    w * h * 3
                ));
            }
            let acc = self.gpu_acc.as_mut().expect("刚建好");
            for (i, px) in rgb.chunks_exact(3).enumerate() {
                acc.sum[i][0] += px[0];
                acc.sum[i][1] += px[1];
                acc.sum[i][2] += px[2];
            }
            acc.rounds += 1;
        }
        self.encode_gpu();
        self.err = None;
        Ok((self.img.clone(), w, h))
    }

    /// 把 `gpu_acc` 的 `sum/rounds` 解析成线性 HDR、过降噪器、编码成 BGRA8 整幅图
    /// （与 CPU 档同一 `encode` 与同一降噪接口）。
    fn encode_gpu(&mut self) {
        let Self {
            gpu_acc,
            img,
            img_size,
            denoiser,
            lin_buf,
            ..
        } = self;
        let Some(acc) = gpu_acc.as_ref() else {
            return;
        };
        let inv = 1.0 / acc.rounds.max(1) as f32;
        let n = acc.sum.len();
        img.clear();
        img.reserve(n);
        if denoiser.is_noop() {
            for s in &acc.sum {
                img.push(Self::encode([s[0] * inv, s[1] * inv, s[2] * inv]));
            }
        } else {
            lin_buf.clear();
            lin_buf.reserve(n);
            for s in &acc.sum {
                lin_buf.push([s[0] * inv, s[1] * inv, s[2] * inv]);
            }
            denoiser.denoise(lin_buf.as_mut_slice(), acc.w, acc.h);
            for c in lin_buf.iter() {
                img.push(Self::encode(*c));
            }
        }
        *img_size = (acc.w, acc.h);
    }

    fn index_of(key: &str) -> Option<usize> {
        ROWS.iter().position(|r| r.0 == key)
    }

    /// 一帧工作的完整签名（变了就清空重累积）：场景版本 + 视口 + 相机 + 天空/地面/环境 +
    /// 全部面板参数 + 当前调试视图。
    ///
    /// 为什么不用 `accum::signature` 那一个：那只含 `stamp`/尺寸/几个参数，相机转动、
    /// 天空或地面材质改动时分不清「同一条累积」还是「换了一张图」，会把旧样本叠到新机位上。
    fn work_signature(
        input: &Input<'_>,
        params: &TraceParams,
        ui: &[f32],
        family: ShadeV2,
        w: usize,
        h: usize,
    ) -> u64 {
        fn mix(hs: &mut u64, v: u64) {
            *hs ^= v;
            *hs = hs.wrapping_mul(0x1000_0000_01b3);
        }
        let mut hs = 0xcbf2_9ce4_8422_2325u64;
        mix(&mut hs, input.stamp);
        mix(&mut hs, ((w.max(1) as u64) << 32) | h.max(1) as u64);
        for col in input.view_projection.cols.iter() {
            for v in col.iter() {
                mix(&mut hs, v.to_bits() as u64);
            }
        }
        for col in input.camera.view_projection().cols.iter() {
            for v in col.iter() {
                mix(&mut hs, v.to_bits() as u64);
            }
        }
        for c in [input.sky.zenith, input.sky.horizon] {
            for ch in c {
                mix(&mut hs, ch.to_bits() as u64);
            }
        }
        mix(&mut hs, geom23_render::environment_level(input.lights).to_bits() as u64);
        mix(&mut hs, input.dir.x.to_bits() as u64);
        mix(&mut hs, input.dir.y.to_bits() as u64);
        mix(&mut hs, input.dir.z.to_bits() as u64);
        mix(&mut hs, input.plane_z.to_bits() as u64);
        for ch in [
            input.ground_diffuse_color.r,
            input.ground_diffuse_color.g,
            input.ground_diffuse_color.b,
        ] {
            mix(&mut hs, ch as u64);
        }
        mix(&mut hs, input.ground_metallic.to_bits() as u64);
        mix(&mut hs, input.ground_roughness.to_bits() as u64);
        // 迭代次数不进工作签名：调高目标保留已攒样本继续累，而不是从第 0 轮重来。
        let skip_target = Self::index_of("target_rounds");
        for (i, v) in ui.iter().enumerate() {
            if Some(i) == skip_target {
                continue;
            }
            mix(&mut hs, v.to_bits() as u64);
        }
        mix(&mut hs, family as u64);
        mix(&mut hs, params.max_depth as u64);
        mix(&mut hs, input.occluders.len() as u64);
        for o in input.occluders {
            for c in [
                o.center.x,
                o.center.y,
                o.center.z,
                o.radius,
                o.metallic,
                o.roughness,
                o.ior,
                o.refraction,
            ] {
                mix(&mut hs, c.to_bits() as u64);
            }
        }
        hs
    }

    /// 从 `ui` 组装完整参数（含当前调试视图）。
    fn params_from_ui(&self, environment: f32) -> TraceParams {
        let v = |key: &str| -> f32 {
            Self::index_of(key).and_then(|i| self.ui.get(i).copied()).unwrap_or(0.0)
        };
        let b = |key: &str| v(key) > 0.5;
        TraceParams {
            max_depth: v("bounces").round() as u32,
            diffuse_max: v("diffuse_max").round() as u32,
            specular_max: v("specular_max").round() as u32,
            light_samples: v("light_samples").round() as u32,
            shadow_taps: v("shadow_taps").round() as u32,
            rr_start: v("rr_start").round() as u32,
            rr_min: v("rr_min"),
            rr_max: v("rr_max"),
            firefly: v("firefly"),
            clip: v("clip"),
            mis: b("mis"),
            nee: b("nee"),
            diffuse_on: b("diffuse_on"),
            specular_on: b("specular_on"),
            two_sided: b("two_sided"),
            smooth_normal: b("smooth_normal"),
            shade: self.family,
            aperture: v("aperture"),
            focus_dist: v("focus_dist"),
            shutter: v("shutter"),
            environment: [environment; 3],
        }
    }

    /// 把 `Input` 折成 SceneV2：球 → 独立 Primitive，材质 → Surface / TexturedMaterial。
    fn scene_from_input(&mut self, input: &Input<'_>) -> SceneV2 {
        let mut prims = Vec::new();
        let mut materials: Vec<Arc<dyn Material>> = Vec::new();

        // 地面材质（不进 BVH，解析求交）。
        let ground_basecolor = {
            let c = input.ground_diffuse_color;
            let lin = Rgba::from_srgb8(c);
            [lin.r, lin.g, lin.b]
        };
        let ground_idx = materials.len();
        materials.push(Arc::new(Surface::new(
            geom23_render::pbr::Material::new(
                ground_basecolor,
                input.ground_metallic,
                input.ground_roughness,
            ),
        )));

        // 解析球：一颗一个 Primitive（彼此独立、不用实例）。
        // `occluders` 是唯一场景输入；材质要么是数值（diffuse_color/metallic/roughness/ior/refraction），
        // 要么指一套贴图（`o.tex` = `input.textures` 的下标）。渲染器只按材质取图，不认识案例词汇。
        for (i, o) in input.occluders.iter().enumerate() {
            let diffuse_color = o.diffuse_color;
            let tex = if o.tex >= 0 {
                input.textures.get(o.tex as usize).cloned()
            } else {
                None
            };
            let mat_idx = if let Some(set) = tex {
                let idx = materials.len();
                materials.push(Arc::new(TexturedMaterial::new(set)));
                idx
            } else {
                let idx = materials.len();
                let mut m = geom23_render::pbr::Material::new(
                    diffuse_color,
                    o.metallic.clamp(0.0, 1.0),
                    o.roughness.clamp(0.04, 1.0),
                );
                m.ior = o.ior;
                m.specular_color = o.specular_color;
                m.use_specular_workflow = o.use_specular_workflow;
                m.refraction = o.refraction;
                materials.push(Arc::new(Surface::new(m)));
                idx
            };
            let _ = i;
            prims.push(Primitive {
                geom: Box::new(Sphere::new(o.center, o.radius)),
                material: mat_idx,
                visible: true,
            });
        }

        // 三角网格体（`Input.bodies`）：**世界空间**的三角 + 该物体的 USD 材质。
        //
        // 为什么这一段以前是空的：`Input.bodies` 早期只有几何、没有材质通道，
        // 于是「全货架没有一台渲染器消费 bodies」——画出来只能是白模。
        // 现在 `Body` 带上了 USD `UsdPreviewSurface` 的那几项（diffuseColor / metallic /
        // roughness / ior），网格体才有资格被光追着色。
        for body in input.bodies {
            let mat_idx = materials.len();
            let mut m = geom23_render::pbr::Material::new(
                body.diffuse_color,
                body.metallic.clamp(0.0, 1.0),
                body.roughness.clamp(0.04, 1.0),
            );
            m.ior = body.ior;
            m.specular_color = body.specular_color;
            m.use_specular_workflow = body.use_specular_workflow;
            m.refraction = body.refraction;
            materials.push(Arc::new(Surface::new(m)));

            // 顶点 → 世界（模型阵）；法线走**逆转置** `n' = normalize((M⁻¹)ᵀ n)`（平移不参与）。
            let nm = body
                .model
                .inverse()
                .map(|m| m.transpose())
                .unwrap_or(body.model);
            let wp = |p: [f32; 3]| body.model.mul_point(Vec3::from(p)).unwrap_or(Vec3::from(p));
            let wn = |n: [f32; 3]| {
                let t = nm.transform_dir3(Vec3::from(n));
                if t.length_squared() > 1.0e-12 {
                    t.normalized_or_zero()
                } else {
                    Vec3::from(n)
                }
            };
            // 索引按 3 个一组看：尾数不为 3 的倍数本来就不是合法三角，跳过即可。
            for tri in body.view.indices.as_chunks::<3>().0 {
                let (Some(pa), Some(pb), Some(pc)) = (
                    body.view.positions.get(tri[0] as usize),
                    body.view.positions.get(tri[1] as usize),
                    body.view.positions.get(tri[2] as usize),
                ) else {
                    continue;
                };
                let na = body
                    .view
                    .normals
                    .get(tri[0] as usize)
                    .copied()
                    .unwrap_or([0.0, 0.0, 1.0]);
                let nb = body
                    .view
                    .normals
                    .get(tri[1] as usize)
                    .copied()
                    .unwrap_or([0.0, 0.0, 1.0]);
                let nc = body
                    .view
                    .normals
                    .get(tri[2] as usize)
                    .copied()
                    .unwrap_or([0.0, 0.0, 1.0]);
                prims.push(Primitive {
                    geom: Box::new(Triangle::from_mesh(
                        wp(*pa).into(),
                        wp(*pb).into(),
                        wp(*pc).into(),
                        wn(na).into(),
                        wn(nb).into(),
                        wn(nc).into(),
                        true,
                    )),
                    material: mat_idx,
                    visible: true,
                });
            }
        }

        // 灯：SDK Light → Lamp。
        let lamps: Vec<Arc<dyn Emitter>> = input
            .lights
            .iter()
            .map(|l| Arc::new(Lamp::new(*l)) as Arc<dyn Emitter>)
            .collect();
        // 环境：场景天空两端色（唯一来源 `input.sky`）。
        let sky_c = input.sky;
        // 场景只给两端色（`Input::sky`），色温 / 暖调不在场景快照里，设 0 不另造第二份天空。
        let env = Environment::from_sky(sky_c.horizon, sky_c.zenith, 0.0, 1.0);

        SceneV2::new(
            prims,
            materials,
            lamps,
            env,
            input.plane_z,
            ground_idx,
            !input.ground.positions.is_empty(),
        )
    }

    /// 线性 HDR → BGRA8（sRGB 出口，唯一换算 `Rgba::to_srgb8`）。
    fn encode(linear: [f32; 3]) -> u32 {
        // **查表版** sRGB 转换（`linear_to_srgb8`）：逐像素一次 `powf` 在 1080p 上
        // 是每帧六百多万次 powf，实测吃掉一百多毫秒（CPU / GPU 两档都躲不掉——
        // GPU 档是读回之后才编码）。换成查表后整幅图 1~2 ms。
        let r = geom23_core::math::linear_to_srgb8(linear[0]) as u32;
        let g = geom23_core::math::linear_to_srgb8(linear[1]) as u32;
        let b = geom23_core::math::linear_to_srgb8(linear[2]) as u32;
        // 小端 BGRA。
        (0xFFu32 << 24) | (r << 16) | (g << 8) | b
    }
}

impl Renderer for RaytraceV2 {
    fn id(&self) -> &'static str {
        ID
    }
    fn label(&self) -> &'static str {
        LABEL
    }
    fn classes(&self) -> Vec<Class> {
        vec![Class {
            key: CLS,
            label: "完整路径追踪",
        }]
    }
    fn class(&self) -> &'static str {
        CLS
    }
    fn set_class(&mut self, key: &str) -> bool {
        key == CLS
    }
    fn subs(&self) -> Vec<Sub> {
        FAMILIES
            .iter()
            .map(|f| Sub {
                key: f.key(),
                label: f.label(),
            })
            .collect()
    }
    fn sub(&self) -> &'static str {
        self.family.key()
    }
    fn set_sub(&mut self, key: &str) -> bool {
        if let Some(f) = FAMILIES.iter().find(|f| f.key() == key) {
            if *f != self.family {
                self.family = *f;
                self.invalidate();
            }
            true
        } else {
            false
        }
    }
    fn params(&self) -> Vec<Param> {
        ROWS.iter()
            .zip(&self.ui)
            .map(|(r, v)| Param {
                key: r.0,
                label: r.1,
                value: match r.0 {
                    "#rounds" => self
                        .gpu_acc
                        .as_ref()
                        .map_or_else(|| self.acc.as_ref().map_or(0, |a| a.rounds), |g| g.rounds)
                        as f32,
                    "#rays" => self.rays as f32,
                    "#covered" => self
                        .gpu_acc
                        .as_ref()
                        .map_or_else(|| self.acc.as_ref().map_or(0, |a| a.covered()), |g| {
                            if g.rounds > 0 { g.w * g.h } else { 0 }
                        }) as f32,
                    _ => *v,
                },
                min: r.3,
                max: r.4,
                unit: r.5,
                readonly: r.6,
            })
            .collect()
    }
    fn groups(&self) -> Vec<(&'static str, usize)> {
        GROUPS.to_vec()
    }
    fn set_param(&mut self, key: &str, value: f32) -> bool {
        let Some(i) = Self::index_of(key) else {
            return false;
        };
        if ROWS[i].6 {
            return false; // 只读行
        }
        let v = value.clamp(ROWS[i].3, ROWS[i].4);
        // 面板每帧会把当前值回灌一遍：值没变就不许重置累积（否则画面永不收敛）。
        if (self.ui[i] - v).abs() <= 1.0e-4 {
            return true;
        }
        self.ui[i] = v;
        // 迭代次数只改目标：不重置已攒样本（其余参数变了才清累积重算）。
        if key != "target_rounds" {
            self.invalidate();
        }
        true
    }
    fn frame(&mut self, input: &Input<'_>, target: Target<'_>) -> Out {
        let (w, h) = (input.pixels.0 as usize, input.pixels.1 as usize);
        if w == 0 || h == 0 {
            return Out::Err("画幅为 0".to_string());
        }
        // CPU / GPU 由目标决定（已校验 Target 与 input.kind 自洽）。
        match target {
            Target::Soft(_) => {
                let _ = self.render_bgra(input);
                Out::Takeover {
                    parts: Vec::new(),
                    whole: true,
                }
            }
            Target::Gpu(mut gpu) => match self.render_gpu(input, &mut gpu) {
                Ok(_) => Out::Takeover {
                    parts: Vec::new(),
                    whole: true,
                },
                Err(why) => {
                    self.err = Some(why.clone());
                    Out::Err(why)
                }
            },
        }
    }
    fn image(&self) -> Option<(&[u32], usize, usize)> {
        let (w, h) = self.img_size;
        if w > 0 && h > 0 && self.img.len() == w * h {
            Some((&self.img, w, h))
        } else {
            None
        }
    }
    fn kinds(&self) -> Vec<Kind> {
        // 声明即兑现：CPU / Vulkan / GLES 三档都能出图（GLES 与 Vulkan 共用同源内核，
        // 只换参/出通道：`u_params` 纹理 + `gl_FragCoord`/`frag_color`）。
        Kind::ALL.to_vec()
    }
    fn stats(&self) -> (usize, &'static str) {
        match self.gpu_acc.as_ref().map(|a| a.kind) {
            Some(Kind::Gles) => (0, "完整路径追踪 · GLES ES3.0"),
            Some(_) => (0, "完整路径追踪 · Vulkan SPIR-V"),
            None => (0, "完整路径追踪（多弹射 + MIS + RR）"),
        }
    }
    /// 进度：GPU 累积轮 / 目标轮；CPU 走累积器。本档没有「无进度」的空档。
    fn progress(&self) -> Option<f32> {
        if let Some(g) = self.gpu_acc.as_ref() {
            return Some((g.rounds as f32 / g.target_rounds.max(1) as f32).clamp(0.0, 1.0));
        }
        Some(self.acc.as_ref().map_or(0.0, |a| a.progress()))
    }
    fn on_kind(&mut self, _kind: Kind) {
        self.invalidate();
    }
    fn invalidate(&mut self) {
        if let Some(a) = self.acc.as_mut() {
            a.reset();
        }
        self.gpu_acc = None;
        self.rays = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试用降噪器：把整幅图填成固定颜色，用来确认接口真的接到成图链路上。
    struct FillDenoiser {
        color: [f32; 3],
        name: &'static str,
    }

    impl Denoiser for FillDenoiser {
        fn name(&self) -> &str {
            self.name
        }
        fn denoise(&mut self, linear: &mut [[f32; 3]], _w: usize, _h: usize) {
            for p in linear.iter_mut() {
                *p = self.color;
            }
        }
    }

    /// 一个带太阳光 + 单球的小场景（40×32 以内），按闭包交出 `Input`。
    fn with_tiny_scene(w: u32, h: u32, kind: Kind, f: impl FnOnce(&Input<'_>)) {
        use geom23_core::math::{Color, Perspective, Vec3};
        use geom23_engine::renderer::pass::Occluder;
        use geom23_render::camera::{DEFAULT_ZFAR, DEFAULT_ZNEAR};
        use geom23_render::light::{Light, Distant};
        use geom23_render::scene::Sky;
        use geom23_render::soft::MeshView;
        use geom23_render::Camera;

        let empty: [[f32; 3]; 0] = [];
        let ground = MeshView::new(&empty, &empty, &[]);
        let persp = Perspective::new(
            36.0_f32.to_radians(),
            w as f32 / h as f32,
            DEFAULT_ZNEAR,
            DEFAULT_ZFAR,
        );
        let camera = Camera::from_look_at(
            Vec3::new(0.0, -4.0, 1.4),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::Z,
            &persp,
        );
        let dir = Vec3::new(0.35, 0.45, 1.0).normalized_or_zero();
        let lights = [
            Light::Distant(Distant {
                dir,
                color: Color::WHITE,
                intensity: 3.0,
                ..Distant::default()
            }),
            // USD规范要求：环境照明由 DomeLight 提供（§10.4）。
            Light::Dome(geom23_render::light::Dome::new(Color::WHITE, 0.2)),
        ];
        let sky = Sky {
            horizon: [0.35, 0.40, 0.45],
            zenith: [0.10, 0.15, 0.25],
        };
        let occ = [Occluder {
            center: Vec3::new(0.0, 0.0, 1.0),
            radius: 1.0,
            diffuse_color: [0.8, 0.5, 0.3],
            metallic: 0.0,
            roughness: 0.5,
            ior: 1.5,
            specular_color: [0.5; 3],
            use_specular_workflow: false,
            refraction: 0.0,
            tex: -1,
        }];
        let chain = geom23_render::post::Chain::default();
        let input = Input {
            view_projection: camera.view_projection(),
            camera: &camera,
            lights: &lights,
            sky,
            dir,
            ground,
            ground_diffuse_color: Color::from_hex(0x808080),
            ground_metallic: 0.0,
            ground_roughness: 0.6,
            bodies: &[],
            occluders: &occ,
            textures: &[],
            stamp: 1,
            ground_half: 10.0,
            plane_z: 0.0,
            pixels: (w, h),
            kind,
            post: &chain,
        };
        f(&input);
    }

    fn cheap_lighting(r: &mut RaytraceV2) {
        r.ui[RaytraceV2::index_of("bounces").unwrap()] = 2.0;
        r.ui[RaytraceV2::index_of("diffuse_max").unwrap()] = 1.0;
        r.ui[RaytraceV2::index_of("specular_max").unwrap()] = 2.0;
        r.ui[RaytraceV2::index_of("light_samples").unwrap()] = 1.0;
        r.ui[RaytraceV2::index_of("shadow_taps").unwrap()] = 1.0;
        r.ui[RaytraceV2::index_of("firefly").unwrap()] = 0.0;
    }

    #[test]
    fn registry_keys_are_unique() {
        let mut keys: Vec<&str> = ROWS.iter().map(|r| r.0).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), ROWS.len());
    }

    #[test]
    fn groups_cover_all_rows() {
        let total: usize = GROUPS.iter().map(|g| g.1).sum();
        assert_eq!(total, ROWS.len(), "分组行数必须覆盖全部参数行");
    }

    #[test]
    fn params_from_ui_defaults_are_valid() {
        let r = RaytraceV2::new();
        let p = r.params_from_ui(0.3);
        assert!(p.max_depth >= 1);
        assert!(p.mis && p.nee);
        assert_eq!(p.shade, ShadeV2::Beauty);
    }

    /// 四颗贴图球（`tex = 0..3`，图来自场景的 `Input.textures`）都能经完整链路出能量：
    /// 既「加上了」又不「发黑」。贴图在测试里自己造——渲染器 crate 不带任何资产。
    #[test]
    fn textured_balls_render_with_energy() {
        use geom23_core::math::{Color, Perspective, Vec3};
        use geom23_engine::renderer::pass::Occluder;
        use geom23_render::camera::{DEFAULT_ZFAR, DEFAULT_ZNEAR};
        use geom23_render::light::{Light, Distant};
        use geom23_render::material::texture::{Image, TextureSet};
        use geom23_render::scene::Sky;
        use geom23_render::soft::MeshView;
        use geom23_render::Camera;
        use std::sync::Arc;

        /// 造一套「平坦」贴图：四张 2×2 常量图，避免测试依赖任何落盘资产。
        fn flat_set(tint: [f32; 3]) -> TextureSet {
            let mut base = Image::new(2, 2);
            for p in base.px.iter_mut() {
                *p = [tint[0], tint[1], tint[2], 1.0];
            }
            let mut mr = Image::new(2, 2);
            for p in mr.px.iter_mut() {
                *p = [0.0, 0.5, 0.0, 1.0];
            }
            let mut normal = Image::new(2, 2);
            for p in normal.px.iter_mut() {
                *p = [0.5, 0.5, 1.0, 1.0];
            }
            let mut ao = Image::new(2, 2);
            for p in ao.px.iter_mut() {
                *p = [1.0, 1.0, 1.0, 1.0];
            }
            TextureSet {
                diffuse_color: base,
                metal_rough: mr,
                normal,
                occlusion: ao,
            }
        }

        let textures: Vec<Arc<TextureSet>> = vec![
            Arc::new(flat_set([0.55, 0.35, 0.18])),
            Arc::new(flat_set([0.45, 0.45, 0.45])),
            Arc::new(flat_set([0.40, 0.25, 0.15])),
            Arc::new(flat_set([0.20, 0.50, 0.45])),
        ];

        let empty: [[f32; 3]; 0] = [];
        let ground = MeshView::new(&empty, &empty, &[]);
        let (w, h) = (40u32, 32u32);
        let persp = Perspective::new(
            36.0_f32.to_radians(),
            w as f32 / h as f32,
            DEFAULT_ZNEAR,
            DEFAULT_ZFAR,
        );
        let camera = Camera::from_look_at(
            Vec3::new(0.0, -4.0, 1.4),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::Z,
            &persp,
        );
        let dir = Vec3::new(0.35, 0.45, 1.0).normalized_or_zero();
        let lights = [
            Light::Distant(Distant {
                dir,
                color: Color::WHITE,
                intensity: 3.0,
                ..Distant::default()
            }),
            // USD规范要求：环境照明由 DomeLight 提供（§10.4）。
            Light::Dome(geom23_render::light::Dome::new(Color::WHITE, 0.2)),
        ];
        let sky = Sky {
            horizon: [0.35, 0.40, 0.45],
            zenith: [0.10, 0.15, 0.25],
        };
        for kind in 0..4 {
            let occ = [Occluder {
                center: Vec3::new(0.0, 0.0, 1.0),
                radius: 1.0,
                diffuse_color: [1.0, 1.0, 1.0],
                metallic: 0.0,
                roughness: 0.5,
                ior: 1.5,
                specular_color: [0.5; 3],
                use_specular_workflow: false,
                refraction: 0.0,
                tex: kind as i32,
            }];
            let mut r = RaytraceV2::new();
            r.ui[RaytraceV2::index_of("target_rounds").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("bounces").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("diffuse_max").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("specular_max").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("light_samples").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("shadow_taps").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("firefly").unwrap()] = 0.0;
            let chain = geom23_render::post::Chain::default();
            let input = Input {
                view_projection: camera.view_projection(),
                camera: &camera,
                lights: &lights,
                    sky,
                dir,
                ground,
                ground_diffuse_color: Color::from_hex(0x808080),
                ground_metallic: 0.0,
                ground_roughness: 0.6,
                bodies: &[],
                occluders: &occ,
                textures: &textures,
                stamp: 1,
                ground_half: 10.0,
                plane_z: 0.0,
                pixels: (w, h),
                kind: Kind::Cpu,
                post: &chain,
            };
            let mut img = Vec::new();
            for _ in 0..64 {
                let (out, ow, oh) = r.render_bgra(&input);
                assert_eq!((ow, oh), (w as usize, h as usize));
                img = out;
                if r.params().iter().find(|p| p.key == "#rounds").unwrap().value >= 2.0 {
                    break;
                }
            }
            // 画面中心 5×5 是贴图球本体：必须有明显能量，不能整片黑。
            let mut sum = 0.0f64;
            let mut max = 0u32;
            for y in (h as usize / 2 - 2)..=(h as usize / 2 + 2) {
                for x in (w as usize / 2 - 2)..=(w as usize / 2 + 2) {
                    let px = img[y * w as usize + x];
                    let rr = (px >> 16) & 0xFF;
                    let gg = (px >> 8) & 0xFF;
                    let bb = px & 0xFF;
                    sum += (rr + gg + bb) as f64;
                    max = max.max(rr.max(gg).max(bb));
                }
            }
            assert!(max > 16, "贴图球 {kind} 中心区域发黑：max={max} sum={sum}");
            assert!(sum > 25.0 * 30.0, "贴图球 {kind} 中心区域能量过低：sum={sum}");
        }
    }

    /// Vulkan 档真派发：有太阳光 + 普通球的小场景，GPU 出图应有能量且与 CPU 均值同量级。
    /// 依据：`CAPABILITIES.md` A8「GPU 加速」——声明 `Kind::Vulkan` 就必须真能跑通整条内核。
    #[test]
    fn vulkan_gpu_path_renders_lit_scene_if_available() {
        use geom23_core::math::{Color, Perspective, Vec3};
        use geom23_engine::renderer::pass::Occluder;
        use geom23_render::camera::{DEFAULT_ZFAR, DEFAULT_ZNEAR};
        use geom23_render::gpu::GpuApi;
        use geom23_render::light::{Light, Distant};
        use geom23_render::scene::Sky;
        use geom23_render::soft::MeshView;
        use geom23_render::{Camera, GpuViewport};
        if !GpuViewport::available()[0] {
            return;
        }
        let empty: [[f32; 3]; 0] = [];
        let ground = MeshView::new(&empty, &empty, &[]);
        let (w, h) = (40u32, 32u32);
        let persp = Perspective::new(
            36.0_f32.to_radians(),
            w as f32 / h as f32,
            DEFAULT_ZNEAR,
            DEFAULT_ZFAR,
        );
        let camera = Camera::from_look_at(
            Vec3::new(0.0, -4.0, 1.4),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::Z,
            &persp,
        );
        let dir = Vec3::new(0.35, 0.45, 1.0).normalized_or_zero();
        let lights = [
            Light::Distant(Distant {
                dir,
                color: Color::WHITE,
                intensity: 3.0,
                ..Distant::default()
            }),
            // USD规范要求：环境照明由 DomeLight 提供（§10.4）。
            Light::Dome(geom23_render::light::Dome::new(Color::WHITE, 0.2)),
        ];
        let sky = Sky {
            horizon: [0.35, 0.40, 0.45],
            zenith: [0.10, 0.15, 0.25],
        };
        let occ = [Occluder {
            center: Vec3::new(0.0, 0.0, 1.0),
            radius: 1.0,
            diffuse_color: [0.8, 0.5, 0.3],
            metallic: 0.0,
            roughness: 0.5,
            ior: 1.5,
            specular_color: [0.5; 3],
            use_specular_workflow: false,
            refraction: 0.0,
            tex: -1,
        }];
        let chain = geom23_render::post::Chain::default();
        let input = Input {
            view_projection: camera.view_projection(),
            camera: &camera,
            lights: &lights,
            sky,
            dir,
            ground,
            ground_diffuse_color: Color::from_hex(0x808080),
            ground_metallic: 0.0,
            ground_roughness: 0.6,
            bodies: &[],
            occluders: &occ,
            textures: &[],
            stamp: 1,
            ground_half: 10.0,
            plane_z: 0.0,
            pixels: (w, h),
            kind: Kind::Vulkan,
            post: &chain,
        };
        let tune = |r: &mut RaytraceV2| {
            r.ui[RaytraceV2::index_of("target_rounds").unwrap()] = 4.0;
            r.ui[RaytraceV2::index_of("bounces").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("diffuse_max").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("specular_max").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("light_samples").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("shadow_taps").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("firefly").unwrap()] = 0.0;
        };
        let rounds_of = |r: &RaytraceV2| -> f32 {
            r.params()
                .iter()
                .find(|p| p.key == "#rounds")
                .map_or(0.0, |p| p.value)
        };
        // CPU 参考。
        let mut rc = RaytraceV2::new();
        tune(&mut rc);
        let mut cpu_img = Vec::new();
        for _ in 0..400 {
            cpu_img = rc.render_bgra(&input).0;
            if rounds_of(&rc) >= 4.0 {
                break;
            }
        }
        assert!(rounds_of(&rc) >= 4.0, "CPU 参考没攒够 4 轮");
        // GPU 真派发（每调一次 = 内核跑一轮并累进）。
        let mut rg = RaytraceV2::new();
        tune(&mut rg);
        let mut gpu = GpuViewport::new(w, h);
        gpu.set_preferred(GpuApi::Vulkan);
        let mut gpu_img = Vec::new();
        for _ in 0..4 {
            let (out, ow, oh) = rg
                .render_gpu(&input, &mut gpu)
                .unwrap_or_else(|why| panic!("Vulkan 派发失败：{why}"));
            assert_eq!((ow, oh), (w as usize, h as usize));
            gpu_img = out;
        }
        assert_eq!(rounds_of(&rg), 4.0, "GPU 档读完 4 轮后 #rounds 应为 4");
        let mean = |img: &[u32]| -> f64 {
            img.iter()
                .map(|px| (((px >> 16) & 255) + ((px >> 8) & 255) + (px & 255)) as f64)
                .sum::<f64>()
                / img.len() as f64
        };
        let (mc, mg) = (mean(&cpu_img), mean(&gpu_img));
        assert!(mg > 2.0, "GPU 出图过暗：mean={mg}");
        assert!(
            mg > mc * 0.4 && mg < mc * 2.5,
            "GPU 与 CPU 均值不同量级：cpu={mc:.3} gpu={mg:.3}"
        );
        // 中心 5×5 是受光球体：不能是背景那么暗或全黑。
        let mut center = 0.0f64;
        for y in (h as usize / 2 - 2)..=(h as usize / 2 + 2) {
            for x in (w as usize / 2 - 2)..=(w as usize / 2 + 2) {
                let px = gpu_img[y * w as usize + x];
                center += (((px >> 16) & 255) + ((px >> 8) & 255) + (px & 255)) as f64;
            }
        }
        assert!(center > 25.0 * 30.0, "GPU 球体中心能量过低：sum={center}");
    }

    /// Vulkan 档**三角网格体**：真派发一个带三角网格的场景，验证 GPU 内核的
    /// Möller–Trumbore 那一支真的画得出东西（不是只有球能画），
    /// 且与 CPU 参考同量级（两档必须同式）。
    #[test]
    fn vulkan_gpu_path_renders_triangle_body_if_available() {
        use geom23_core::math::{Color, Mat4, Perspective, Vec3};
        use geom23_engine::renderer::pass::Body;
        use geom23_render::camera::{DEFAULT_ZFAR, DEFAULT_ZNEAR};
        use geom23_render::gpu::GpuApi;
        use geom23_render::light::{Distant, Light};
        use geom23_render::scene::Sky;
        use geom23_render::soft::MeshView;
        use geom23_render::{Camera, GpuViewport};
        if !GpuViewport::available()[0] {
            return;
        }
        // 一张正对相机的方板（两片三角），法线 +Z。
        let positions: [[f32; 3]; 4] = [
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ];
        let normals: [[f32; 3]; 4] = [[0.0, 0.0, 1.0]; 4];
        let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
        let empty: [[f32; 3]; 0] = [];
        // 承接面：一块大平面（网格体 + 承接面同时在场，是 demo_mini 的同构场景）。
        let gp: [[f32; 3]; 4] = [
            [-8.0, -8.0, 0.0],
            [8.0, -8.0, 0.0],
            [8.0, 8.0, 0.0],
            [-8.0, 8.0, 0.0],
        ];
        let gn: [[f32; 3]; 4] = [[0.0, 0.0, 1.0]; 4];
        let gi: [u32; 6] = [0, 1, 2, 0, 2, 3];
        let ground = MeshView::new(&gp, &gn, &gi);
        let mesh = MeshView::new(&positions, &normals, &indices);
        let body = Body::with_material(
            mesh,
            Mat4::IDENTITY,
            [0.8, 0.5, 0.3],
            0.0,
            0.5,
            1.5,
            0.0,
            -1,
        );
        let (w, h) = (40u32, 32u32);
        let persp = Perspective::new(
            36.0_f32.to_radians(),
            w as f32 / h as f32,
            DEFAULT_ZNEAR,
            DEFAULT_ZFAR,
        );
        let camera = Camera::from_look_at(
            Vec3::new(0.0, -4.0, 1.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::Z,
            &persp,
        );
        let dir = Vec3::new(0.35, 0.45, 1.0).normalized_or_zero();
        let lights = [
            Light::Distant(Distant {
                dir,
                color: Color::WHITE,
                intensity: 3.0,
                ..Distant::default()
            }),
            Light::Dome(geom23_render::light::Dome::new(Color::WHITE, 0.2)),
        ];
        let sky = Sky {
            horizon: [0.35, 0.40, 0.45],
            zenith: [0.10, 0.15, 0.25],
        };
        let occ: [geom23_engine::renderer::pass::Occluder; 0] = [];
        let chain = geom23_render::post::Chain::default();
        let input = Input {
            view_projection: camera.view_projection(),
            camera: &camera,
            lights: &lights,
            sky,
            dir,
            ground,
            ground_diffuse_color: Color::from_hex(0x808080),
            ground_metallic: 0.0,
            ground_roughness: 0.6,
            bodies: &[body],
            occluders: &occ,
            textures: &[],
            stamp: 1,
            ground_half: 10.0,
            plane_z: 0.0,
            pixels: (w, h),
            kind: Kind::Vulkan,
            post: &chain,
        };
        let tune = |r: &mut RaytraceV2| {
            r.ui[RaytraceV2::index_of("target_rounds").unwrap()] = 4.0;
            r.ui[RaytraceV2::index_of("bounces").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("diffuse_max").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("specular_max").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("light_samples").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("shadow_taps").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("firefly").unwrap()] = 0.0;
        };
        // CPU 参考。
        let mut rc = RaytraceV2::new();
        tune(&mut rc);
        let mut cpu_img = Vec::new();
        for _ in 0..400 {
            cpu_img = rc.render_bgra(&input).0;
        }
        // GPU 真派发。
        let mut rg = RaytraceV2::new();
        tune(&mut rg);
        let mut gpu = GpuViewport::new(w, h);
        gpu.set_preferred(GpuApi::Vulkan);
        let mut gpu_img = Vec::new();
        for _ in 0..4 {
            let (out, ow, oh) = rg
                .render_gpu(&input, &mut gpu)
                .unwrap_or_else(|why| panic!("Vulkan 派发失败：{why}"));
            assert_eq!((ow, oh), (w as usize, h as usize));
            gpu_img = out;
        }
        let mean = |img: &[u32]| -> f64 {
            img.iter()
                .map(|px| (((px >> 16) & 255) + ((px >> 8) & 255) + (px & 255)) as f64)
                .sum::<f64>()
                / img.len() as f64
        };
        let (mc, mg) = (mean(&cpu_img), mean(&gpu_img));
        assert!(mg > 2.0, "GPU 出图过暗：mean={mg}");
        assert!(
            mg > mc * 0.4 && mg < mc * 2.5,
            "GPU 与 CPU 均值不同量级：cpu={mc:.3} gpu={mg:.3}"
        );
        // 中心那片是方板：不能是背景那么暗（画不出网格 = 只有球能画的症状）。
        let mut center = 0.0f64;
        for y in (h as usize / 2 - 2)..=(h as usize / 2 + 2) {
            for x in (w as usize / 2 - 2)..=(w as usize / 2 + 2) {
                let px = gpu_img[y * w as usize + x];
                center += (((px >> 16) & 255) + ((px >> 8) & 255) + (px & 255)) as f64;
            }
        }
        assert!(center > 25.0 * 30.0, "GPU 网格体中心能量过低：sum={center}");
    }
    /// Vulkan 档玻璃：真派发含玻璃球（ior 1.5 / 2.42，refraction=1）的场景，
    /// 验证 §25.4 的透射分支在 GPU 内核里真的跑通（不是黑球、不是不透明漫反射球），
    /// 且整幅均值与 CPU 参考同量级（CPU 两支同时追 / GPU Fresnel 抽签，8 轮累积后收敛）。
    #[test]
    fn vulkan_gpu_path_renders_glass_if_available() {
        use geom23_core::math::{Color, Perspective, Vec3};
        use geom23_engine::renderer::pass::Occluder;
        use geom23_render::camera::{DEFAULT_ZFAR, DEFAULT_ZNEAR};
        use geom23_render::gpu::GpuApi;
        use geom23_render::light::{Light, Distant};
        use geom23_render::scene::Sky;
        use geom23_render::soft::MeshView;
        use geom23_render::{Camera, GpuViewport};
        if !GpuViewport::available()[0] {
            return;
        }
        let empty: [[f32; 3]; 0] = [];
        let ground = MeshView::new(&empty, &empty, &[]);
        let (w, h) = (40u32, 32u32);
        let persp = Perspective::new(
            36.0_f32.to_radians(),
            w as f32 / h as f32,
            DEFAULT_ZNEAR,
            DEFAULT_ZFAR,
        );
        let camera = Camera::from_look_at(
            Vec3::new(0.0, -4.0, 1.4),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::Z,
            &persp,
        );
        let dir = Vec3::new(0.35, 0.45, 1.0).normalized_or_zero();
        let lights = [
            Light::Distant(Distant {
                dir,
                color: Color::WHITE,
                intensity: 3.0,
                ..Distant::default()
            }),
            // USD规范要求：环境照明由 DomeLight 提供（§10.4）。
            Light::Dome(geom23_render::light::Dome::new(Color::WHITE, 0.2)),
        ];
        let sky = Sky {
            horizon: [0.35, 0.40, 0.45],
            zenith: [0.10, 0.15, 0.25],
        };
        let occ = [Occluder {
            center: Vec3::new(0.0, 0.0, 1.0),
            radius: 1.0,
            diffuse_color: [0.95, 0.96, 0.98],
            metallic: 0.0,
            roughness: 0.02,
            ior: 2.42,
            specular_color: [0.5; 3],
            use_specular_workflow: false,
            refraction: 1.0,
            tex: -1,
        }];
        let chain = geom23_render::post::Chain::default();
        let input = Input {
            view_projection: camera.view_projection(),
            camera: &camera,
            lights: &lights,
            sky,
            dir,
            ground,
            ground_diffuse_color: Color::from_hex(0x808080),
            ground_metallic: 0.0,
            ground_roughness: 0.6,
            bodies: &[],
            occluders: &occ,
            textures: &[],
            stamp: 1,
            ground_half: 10.0,
            plane_z: 0.0,
            pixels: (w, h),
            kind: Kind::Vulkan,
            post: &chain,
        };
        let tune = |r: &mut RaytraceV2| {
            r.ui[RaytraceV2::index_of("target_rounds").unwrap()] = 8.0;
            r.ui[RaytraceV2::index_of("bounces").unwrap()] = 8.0;
            r.ui[RaytraceV2::index_of("diffuse_max").unwrap()] = 2.0;
            r.ui[RaytraceV2::index_of("specular_max").unwrap()] = 10.0;
            r.ui[RaytraceV2::index_of("light_samples").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("shadow_taps").unwrap()] = 1.0;
            r.ui[RaytraceV2::index_of("firefly").unwrap()] = 0.0;
        };
        let rounds_of = |r: &RaytraceV2| -> f32 {
            r.params()
                .iter()
                .find(|p| p.key == "#rounds")
                .map_or(0.0, |p| p.value)
        };
        let mut rc = RaytraceV2::new();
        tune(&mut rc);
        let mut cpu_img = Vec::new();
        for _ in 0..400 {
            cpu_img = rc.render_bgra(&input).0;
            if rounds_of(&rc) >= 8.0 {
                break;
            }
        }
        assert!(rounds_of(&rc) >= 8.0, "CPU 参考没攒够 8 轮");
        let mut rg = RaytraceV2::new();
        tune(&mut rg);
        let mut gpu = GpuViewport::new(w, h);
        gpu.set_preferred(GpuApi::Vulkan);
        let mut gpu_img = Vec::new();
        for _ in 0..8 {
            let (out, ow, oh) = rg
                .render_gpu(&input, &mut gpu)
                .unwrap_or_else(|why| panic!("Vulkan 玻璃场景派发失败：{why}"));
            assert_eq!((ow, oh), (w as usize, h as usize));
            gpu_img = out;
        }
        assert_eq!(rounds_of(&rg), 8.0);
        let mean = |img: &[u32]| -> f64 {
            img.iter()
                .map(|px| (((px >> 16) & 255) + ((px >> 8) & 255) + (px & 255)) as f64)
                .sum::<f64>()
                / img.len() as f64
        };
        let (mc, mg) = (mean(&cpu_img), mean(&gpu_img));
        assert!(mg > 2.0, "GPU 玻璃出图过暗：mean={mg}");
        assert!(
            mg > mc * 0.4 && mg < mc * 2.5,
            "GPU 玻璃与 CPU 均值不同量级：cpu={mc:.3} gpu={mg:.3}"
        );
        // 画面中心 5×5 是玻璃球：必须能透出背景/地面（非黑）。
        let mut center = 0.0f64;
        for y in (h as usize / 2 - 2)..=(h as usize / 2 + 2) {
            for x in (w as usize / 2 - 2)..=(w as usize / 2 + 2) {
                let px = gpu_img[y * w as usize + x];
                center += (((px >> 16) & 255) + ((px >> 8) & 255) + (px & 255)) as f64;
            }
        }
        assert!(center > 25.0 * 30.0, "GPU 玻璃球中心能量过低：sum={center}");
    }

    /// 迭代次数可设 + 读数 `当前/总`；调高目标不清空已攒轮数（继续累，不从头再来）。
    #[test]
    fn iteration_counter_is_settable_and_raising_target_keeps_samples() {
        with_tiny_scene(48, 36, Kind::Cpu, |input| {
            let mut r = RaytraceV2::new();
            cheap_lighting(&mut r);
            r.set_target_rounds(2.0);
            assert_eq!(r.iteration(), (0, 2));
            assert_eq!(r.iteration_text(), "0/2");
            for _ in 0..200 {
                let _ = r.render_bgra(input);
                if r.iteration().0 >= 2 {
                    break;
                }
            }
            assert_eq!(r.iteration(), (2, 2), "两轮应完成并读数 2/2");
            assert_eq!(r.iteration_text(), "2/2");
            let rays_at_2 = r.rays;
            assert!(r.set_target_rounds(8.0));
            // 目标变了，已完成轮数与射线数必须保留（没有重建累积）。
            assert_eq!(r.iteration(), (2, 8), "调高迭代次数清掉了已完成轮数");
            assert_eq!(r.rays, rays_at_2, "调高迭代次数重置了射线统计");
            let _ = r.render_bgra(input);
            assert!(r.iteration().0 >= 2, "继续累积后轮数不能倒退");
            assert!(r.rays >= rays_at_2);
            // 调低到当前进度以下：停在当前图，不再派发。
            assert!(r.set_target_rounds(1.0));
            assert_eq!(r.iteration().1, 1);
            let _ = r.render_bgra(input);
            assert!(r.iteration().0 >= 2);
        });
    }

    /// 迭代次数越高，结果离收敛参考图越近（噪点随轮数下降）。
    #[test]
    fn more_iterations_reduce_noise() {
        with_tiny_scene(24, 18, Kind::Cpu, |input| {
            let render = |rounds: u32| -> Vec<u32> {
                let mut r = RaytraceV2::new();
                cheap_lighting(&mut r);
                r.set_target_rounds(rounds as f32);
                for _ in 0..2000 {
                    let (img, _, _) = r.render_bgra(input);
                    if r.iteration().0 >= rounds {
                        return img;
                    }
                }
                panic!("没攒够 {rounds} 轮");
            };
            let rgb = |px: u32| -> [f64; 3] {
                [
                    ((px >> 16) & 255) as f64,
                    ((px >> 8) & 255) as f64,
                    (px & 255) as f64,
                ]
            };
            let mse = |a: &[u32], b: &[u32]| -> f64 {
                let mut s = 0.0;
                for (pa, pb) in a.iter().zip(b) {
                    let (ca, cb) = (rgb(*pa), rgb(*pb));
                    for k in 0..3 {
                        let d = ca[k] - cb[k];
                        s += d * d;
                    }
                }
                s / (a.len().max(1) as f64 * 3.0)
            };
            let reference = render(64);
            let one = render(1);
            let eight = render(8);
            let e1 = mse(&one, &reference);
            let e8 = mse(&eight, &reference);
            assert!(e1 > 1.0e-6, "1 轮与收敛参考图完全一样，测试场景没有随机性");
            assert!(
                e8 < e1 * 0.6,
                "迭代次数增加后噪声未下降：1 轮 MSE={e1:.3}，8 轮 MSE={e8:.3}"
            );
        });
    }

    /// CPU 成图链路接降噪器：默认直通不改像素，挂上自定义降噪器后其输出真的落到成图。
    #[test]
    fn cpu_render_uses_pluggable_denoiser() {
        with_tiny_scene(16, 12, Kind::Cpu, |input| {
            let mut plain = RaytraceV2::new();
            plain.set_target_rounds(1.0);
            let (base, _, _) = plain.render_bgra(input);
            assert_eq!(plain.denoiser_name(), "直通（不降噪）");

            let mut r = RaytraceV2::new();
            r.set_target_rounds(1.0);
            let old = r.set_denoiser(Box::new(FillDenoiser {
                color: [0.25, 0.5, 0.75],
                name: "测试填充",
            }));
            assert_eq!(old.name(), "直通（不降噪）");
            assert_eq!(r.denoiser_name(), "测试填充");
            assert!(!r.denoiser.is_noop());
            let (img, ow, oh) = r.render_bgra(input);
            assert_eq!((ow, oh), (16, 12));
            let want = RaytraceV2::encode([0.25, 0.5, 0.75]);
            assert!(img.iter().all(|&p| p == want), "降噪器输出没有落到 CPU 成图");
            assert_ne!(base, img, "挂降噪器后成图应当变化");
        });
    }

    /// GPU 编码链路同样走降噪接口：默认直通等于逐像素 `sum/rounds` 编码，挂降噪器后生效。
    #[test]
    fn gpu_encode_uses_pluggable_denoiser() {
        let sum = vec![
            [1.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            [5.0, 0.0, 0.0],
            [7.0, 0.0, 0.0],
        ];
        let acc = || GpuAcc {
            w: 2,
            h: 2,
            sig: 0,
            kind: Kind::Vulkan,
            target_rounds: 1,
            sum: sum.clone(),
            rounds: 2,
        };
        let mut r = RaytraceV2::new();
        r.gpu_acc = Some(acc());
        r.encode_gpu();
        let expect: Vec<u32> = sum
            .iter()
            .map(|s| RaytraceV2::encode([s[0] * 0.5, s[1] * 0.5, s[2] * 0.5]))
            .collect();
        assert_eq!(r.img, expect, "默认直通与直接平均编码应逐位一致");
        r.gpu_acc = Some(acc());
        r.set_denoiser(Box::new(FillDenoiser {
            color: [0.1, 0.2, 0.3],
            name: "测试填充",
        }));
        r.encode_gpu();
        let want = RaytraceV2::encode([0.1, 0.2, 0.3]);
        assert!(
            r.img.iter().all(|&p| p == want),
            "降噪器输出没有落到 GPU 编码成图"
        );
    }
}
