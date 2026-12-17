// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**50 万立方体的场景**——只做一件事：把 500,000 个随机立方体塞进场景，
//!   用「静态合批」把它们变成 100 多份可直接提交的大网格，交给内置视口渲染器。
//! 参数和返回：`Scene::new(cubes)` 建场景；`chunks()` / `camera()` / `lights()` / `sky()` 取视图。
//! 一般用法：案例侧只读，不改几何（几何只有一处生成点：本文件）。
//! 用在案例：`demo_geometry_pipeline`（本文件即场景本体）。
//!
//! ## 为什么必须合批，而不是 50 万个 `Item`
//!
//! 内置视口渲染器的 GPU 链是「一对缓冲 + 逐实例 `push_constants` + 区间 `draw_indexed`」，
//! 也就是**每个 `Item` 一次绘制调用**。50 万次调用在任何驱动上都是每帧几百毫秒起步，
//! 与三角形数无关。所以这里先把立方体烘到**静态合批**里：每 4096 个立方体一份
//! （98,304 顶点 / 147,456 索引 / 12 面 × 4096 = 49,152 个三角形），
//! 场景只剩 100 多份网格，GPU 一次提交就能推完 600 万三角形。
//!
//! 合批的代价写清楚：**立方体一旦烘进块里就不能单独移动**。这是静态合批的定义，
//! 不是缺陷——要动单个立方体，就得上「实例化渲染」（每实例一份变换），那条路本仓还没有。
//!
//! ## 颜色为什么按「色桶」分块
//!
//! `Item::base` 是**每份网格一个基色**，不是每顶点色。500,000 个立方体要八种颜色，
//! 唯一不改 SDK 的做法是：按颜色分桶，同色的立方体凑成一份网格。每个立方体只属于一块，
//! 所以颜色不会互相覆盖；而每块都横跨整个体积，画面才是「随机撒的彩色方块」而不是色块团。
//!
//! ## 这些活现在归谁
//!
//! 合批、分桶、包围球全在 `geom23_3d::geom::batch`（`bake` + `BatchCaps` + `BatchKey`），
//! 随机数在 `geom23_core::math::Rand`，「这一帧交哪几块」在 `geom23_3d::culling::cull_chunks`。
//! 本文件只留**这个案例自己的东西**：撒布范围、边长、调色板、浮动曲线，以及开场机位与天光。

use std::f32::consts::FRAC_PI_2;

use geom23_3d::camera::controller::{OrbitController, OrbitLimits};
use geom23_3d::culling::{self, transform_aabb, BoundSphere};
use geom23_3d::geom::batch::{bake as bake_batches, BatchCaps, BatchKey};
use geom23_3d::geom::lod::LodChain;
use geom23_3d::geom::primitive::cube;
use geom23_3d::geom::spatial::{self, grid_key};
use geom23_3d::geom::{Mesh, Vertex3D};
use geom23_anim::{AnimBank, Wave};
use geom23_core::math::{Aabb3, Color, Mat4, Quat, Rand, Vec2, Vec3};
use geom23_demo_light::{Lamp, Lighting};
use geom23_demo_ui::env;
use geom23_render::sky::{FrameLighting, SkyGradient, SkyLight};
use geom23_render::{Camera, Light, Scene as World};

/// 环境光强度：50 万个方块挤在一起时太阳只照到朝光面，其余面全靠环境光；
/// 天光那点量会把整堆压成「灰黑色的地毯」，0.32 是「看得出八色、又不压平明暗」的量。
const ENV_LAMP_INTENSITY: f32 = 0.32;

/// 默认立方体数：用户点名要的那个数。
pub const CUBES_DEFAULT: usize = 500_000;
/// 每块装多少个立方体：2048 × 24 顶点 = 49,152 顶点，2048 × 36 索引 = 73,728。
///
/// 这是**上限**，不是切法：真正的块是「空间格 × 色桶」（见 [`CELL`]），合批只在
/// 一格一桶超过 2048 个时才继续往下切（50 万档下每格每桶约 1300 个，不会切）。
/// 块数因此由空间格数决定（50 万档 = 48 格 × 8 桶 ≈ 384 块），不再等于「总块数 = 立方体数 / 2048」。
pub const CHUNK_CUBES: usize = 2048;
/// 空间格边长（米）：块必须**空间紧凑**，否则每块 AABB 都是整场盒，
/// 视锥剔除、Hi-Z 遮挡、LOD 选层三条判据全部失去分辨力（都算同一个数）。
///
/// 16×16×12 的场盒按 5 m 切 = 4×4×3 = 48 格，每格约 1.04 万个立方体；
/// 格的半对角约 4.3 m，LOD 的 `dist` 与屏幕误差才是各块各算各的。
const CELL: f32 = 5.0;
/// 立方体边长区间（米）：小一点才装得进 500,000 个而不糊成实心块。
const EDGE_RANGE: (f32, f32) = (0.16, 0.30);
/// 撒布体积：X/Y 半宽 8 m，Z 从 0 到 12 m（「随机放下」= 从地面往上随手扔）。
///
/// 这两个数是**密度**旋钮，不是美术选择：50 万个 0.23 m 的方块总容积约 6000 m³，
/// 而 16×16×12 的体积是 3072 m³——略过饱和，方块会互相穿插，画面才像「堆了一地」
/// 而不是「撒了一把芝麻」。
const SPREAD: f32 = 8.0;
const HEIGHT: f32 = 12.0;
/// 世界坐标 Z 向上（`11` §一），相机 up 恒为 +Z。
pub const UP: Vec3 = Vec3::Z;

/// 八种颜色：够让 50 万块看起来是混色的，又不至于糊成一片噪声。
const PALETTE: [Color; 8] = [
    Color::from_hex(0xE4843A),
    Color::from_hex(0x4FA3D1),
    Color::from_hex(0x8FCB5A),
    Color::from_hex(0xD9C43F),
    Color::from_hex(0xB57EDC),
    Color::from_hex(0xE06A6A),
    Color::from_hex(0x3FBFA0),
    Color::from_hex(0x9AA3B2),
];

/// 一份静态合批 + 这个案例给它配的「浮动曲线」。
///
/// 几何与包围球由 `geom23_3d::geom::batch::bake` 产出（合批、分桶、包围球都是库里的事），
/// 这里只是把 `Batched` 的三条数组**原样搬过来**（move，不复制）；`phase / amp / sway / rate`
/// 才是案例自己的口味：每块一个相位，整堆才不像一块整体。
///
/// 名字叫 `Block` 而不是 `Chunk`：toolkit 的 `geom::chunk::Chunk` 是「**一个网格内部**按空间切的
/// 索引段」（`{aabb, first, count}`，三角形号区间）；这里的 `Block` 是「一整个独立网格 + 一条浮动曲线」，
/// 两者不是一回事。同名会让人以为能互相替换——一个 `Chunk` 里装不下顶点数组。
pub struct Block {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub color: Color,
    /// 色桶序号：合批时按它分组，单测靠它验「八色都用上了」。
    pub bucket: u8,
    /// 块中心与半径（世界空间）：只给「CPU 档挑最近的几块」用，不参与绘制。
    pub center: Vec3,
    pub radius: f32,
    /// 块里有几个立方体（面板对账用）。
    pub cubes: usize,
    /// 浮动相位（弧度）：块与块之间用黄金角错开，避免整堆一起上下。
    pub phase: f32,
    /// 上下浮动幅度（米）与横向漂移幅度（米）。
    pub amp: f32,
    pub sway: f32,
    /// 角速度（弧度/秒）：「缓慢」= 0.3~0.6，一个来回要十几秒。
    pub rate: f32,
}

impl Block {
    pub fn triangles(&self) -> u64 {
        self.indices.len() as u64 / 3
    }

    /// 包围球（世界空间）：预算剔除的输入单元。
    pub fn sphere(&self) -> BoundSphere {
        BoundSphere::new(self.center, self.radius)
    }

    /// 渲染侧借用：位置 / 法线 / 索引三条切片（零拷贝，数组本来就是这个布局）。
    pub fn view(&self) -> geom23_render::soft::MeshView<'_> {
        geom23_render::soft::MeshView::new(&self.positions, &self.normals, &self.indices)
    }

    /// 这一块在第 `t` 秒的模型矩阵：上下 + 轻微横向漂移，三个轴不同频，看着才不机械。
    ///
    /// **只活在测试里**：这是「逐对象聚合」的老写法，留着当 SoA 通道组的等价性基准
    /// （`scene_matches_channel_bank`）。运行期一律走 [`Scene::anim`]。
    ///
    /// **为什么动画挂在模型矩阵上**：合批之后顶点已经烘死在世界空间，改一个立方体的位置
    /// 就得重写它那 24 个顶点；50 万个立方体每帧重写 1200 万顶点是几百毫秒的事。
    /// 而 `Item::model` 是现成的每实例通道——每帧只算 244 个 `Mat4`（几十微秒），
    /// 顶点数据一个字节都不动，`gpu/viewport.rs` 的几何缓存照样命中。
    ///
    /// 代价写在明处：**同一块里的 2048 个立方体共用一条曲线**。它们在世界里是随机散布的
    /// （不是空间相邻），所以看起来仍是「一大片各按各的节奏缓慢浮动」。
    #[cfg(test)]
    pub fn model(&self, t: f32) -> Mat4 {
        let w = t * self.rate;
        Mat4::translation(Vec3::new(
            self.sway * (w * 0.7 + self.phase * 1.7).sin(),
            self.sway * (w * 0.6 + self.phase * 1.3).cos(),
            self.amp * (w + self.phase).sin(),
        ))
    }
}

/// 场景：500,000 个立方体（烘成 100 多份静态合批）+ 一层天光 + 一台轨道相机。
pub struct Scene {
    pub chunks: Vec<Block>,
    /// 与 `chunks` 一一对应的包围球：预算剔除的输入（每帧现建会白分配一次）。
    spheres: Vec<BoundSphere>,
    /// 与 `chunks` 一一对应的本地包围盒（几何已烘在世界空间；矩阵模式下再按模型矩阵变换）。
    aabbs: Vec<Aabb3>,
    /// 每块离线预烘的 LOD 三档链；未启用时为空，第 0 档仍是块本体。
    lods: Vec<LodChain>,
    /// 浮动通道组：九条轴（平移三 / 旋转三 / 缩放三），平移三轴是动态正弦，
    /// 姿态与缩放是常量轴（被静态剥离）。每帧 `sample(t) + compose()` 只合成脏节点。
    pub anim: AnimBank,
    pub light: Lighting,
    /// 灯 / 天空的**派生视图**（真值在 `light` 的 USD 舞台，`Lighting::apply` 读回）；案例不往里手塞。
    pub world: World,
    pub lighting: FrameLighting,
    /// 立方体总数（面板「当前模型数量」读它，不是块数）。
    pub cubes: usize,
    /// 动画时间（秒）：`advance` 推进，`Block::model` 吃它。
    pub t: f32,
    /// 动画暂停（`Space` 键）：截图与对账要一个不动的画面。
    pub paused: bool,
    rig: OrbitController,
}

impl Scene {
    pub fn new(cubes: usize) -> Self {
        let mut light = Lighting::new();
        light.clear_lamps();
        // 环境光提一档：50 万个方块挤在一起时，太阳只照到朝上/朝光的面，其余面全靠环境光；
        // 天光给的那点量在这个密度下会把整堆压成「灰黑色的地毯」，颜色（八色分桶）就白分了。
        // 0.32 是「看得出颜色、又不至于把明暗压平」的量。
        //
        // 环境照明只能来自 `DomeLight`（规范 §10.4），所以这是一盏**穹顶光灯**，写在灯表里：
        // 案例只声明「要一盏 0.32 的穹顶光」，落 `/World/Lights` 与派生回 `world` 都归 `Lighting`。
        let mut dome = Lamp::dome();
        dome.set_intensity(ENV_LAMP_INTENSITY);
        light.lamps_mut().push(dome);
        light.set_sky_light(sky_light());
        light.set_sky_on(true);
        let mut scene = Self {
            chunks: Vec::new(),
            spheres: Vec::new(),
            aabbs: Vec::new(),
            lods: Vec::new(),
            anim: AnimBank::new(0),
            lighting: light.frame(),
            world: World::empty(),
            light,
            cubes: 0,
            t: 0.0,
            paused: false,
            rig: rig_picked(),
        };
        scene.rebuild(cubes);
        scene
    }

    /// 重建整片立方体。**几何只有这一处生成点**：改数量就调这里。
    pub fn rebuild(&mut self, cubes: usize) {
        self.cubes = cubes.max(1);
        self.chunks = bake(self.cubes, seed_from_env());
        self.spheres = self.chunks.iter().map(Block::sphere).collect();
        // 块本地包围盒走 toolkit 的 `AabbCache`（同一个「顶点数组 → Aabb」的事，换场景时 `clear` 一次即可）。
        // 块顶点没有版本号（`chunks[].positions` 是裸数组），传 `0` 走「不缓存、每次算」那条——
        // 这里是重建场景时才跑一次，不心疼；怕的是拿旧盒剔块（问题 17）。
        let mut cache = culling::AabbCache::new();
        self.aabbs = self
            .chunks
            .iter()
            .map(|c| cache.aabb(&c.positions, 0))
            .collect();
        // LOD 三档离线预烘（`GEOM23_CUBES_LOD=0` 关）：只在重建时烘一次，运行时按屏幕误差选档。
        self.lods = if lod_enabled() {
            self.chunks.iter().map(build_lod_chain).collect()
        } else {
            Vec::new()
        };
        // 通道组跟着几何一起重建：节点数 = 块数，曲线来自每块的 `phase/amp/sway/rate`。
        self.anim = channel_bank(&self.chunks);
        self.refresh();
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// 全精度总面数：一块不落（不剔除、不降 LOD），每块都是 12 面 × 立方体数。
    pub fn total_triangles(&self) -> u64 {
        self.chunks.iter().map(|c| c.triangles()).sum()
    }

    /// 顶点总数（面板「几何规模」那行读它，也顺便解释内存去哪了）。
    pub fn total_vertices(&self) -> u64 {
        self.chunks.iter().map(|c| c.positions.len() as u64).sum()
    }

    /// 本项目几何占用的近似字节数（位置 + 法线 + 索引）。
    pub fn bytes(&self) -> u64 {
        self.total_vertices() * 24
            + self
                .chunks
                .iter()
                .map(|c| c.indices.len() as u64)
                .sum::<u64>()
                * 4
    }

    /// 全部块的包围球（块级剔除的输入，库内 `cull_chunks` 按它排序）。
    pub fn spheres(&self) -> &[BoundSphere] {
        &self.spheres
    }

    /// 每块世界包围盒：矩阵模式按通道组模型矩阵平移，着色器模式模型为单位阵（几何已烘世界空间）。
    pub fn world_aabbs(&self, matrix_mode: bool) -> Vec<Aabb3> {
        let models = self.anim.buffer().model.as_slice();
        self.aabbs
            .iter()
            .enumerate()
            .map(|(i, local)| {
                if matrix_mode {
                    transform_aabb(local, &models.get(i).copied().unwrap_or(Mat4::IDENTITY))
                } else {
                    *local
                }
            })
            .collect()
    }

    /// 某块的 LOD 链（未启用 / 越界时 `None`）。
    pub fn lod_chain(&self, index: usize) -> Option<&LodChain> {
        self.lods.get(index)
    }

    /// 某块在指定 LOD 档的三角形数（`0` 档 = 块本体）。
    pub fn lod_triangles(&self, index: usize, level: usize) -> u64 {
        match self.lods.get(index) {
            Some(chain) => chain.level(level).map(|m| m.triangle_count() as u64).unwrap_or(0),
            None => self.chunks[index].triangles(),
        }
    }

    /// 台架诊断：整场景聚合包围盒 `(min, max)`，与每块包围盒半对角长度（米）。
    ///
    /// 只在重建后读一次，供剔除粒度对账——块盒如果覆盖整个撒布体积，视锥 / 遮挡都剔不掉整块。
    pub fn aabb_summary(&self) -> (Vec3, Vec3, Vec<f32>) {
        let mut scene = Aabb3::EMPTY;
        let mut halves = Vec::with_capacity(self.aabbs.len());
        for a in &self.aabbs {
            if a.is_empty() {
                continue;
            }
            scene.expand(a.min);
            scene.expand(a.max);
            halves.push(a.size().length() * 0.5);
        }
        (scene.min, scene.max, halves)
    }

    /// 每块 LOD 链各档的 `(顶点数, 三角形数)`；未启用 LOD 时为空。
    ///
    /// 台架对账用：粗档被 `LodChain::build` 丢掉时，链里只剩第 0 档；
    /// 聚类合并率低就表现为各档面数压不下来。
    pub fn lod_summary(&self) -> Vec<Vec<(usize, usize)>> {
        self.lods
            .iter()
            .map(|chain| {
                chain
                    .levels()
                    .iter()
                    .map(|m| (m.vertices().len(), m.triangle_count()))
                    .collect()
            })
            .collect()
    }

    /// 提交顺序下的每块浮动参数 `[振幅, 相位, 角速度]`（GPU 档喂顶点着色器）。
    ///
    /// 与 `picked` 提交顺序**同一顺序**，`out` 是复用缓冲（零分配）。
    ///
    /// 口径取 Y 轴（上下浮动）：`sway·cos(0.6·w + 1.3φ)` 等价于 `sway·sin(0.6·w·t + (1.3φ + π/2))`，
    /// 与 `channel_bank` 的 y 轴逐字同源——所以上表之后，GPU 档与 CPU 档看到的是**同一组参数**，
    /// 不再出现「渲染器按黄金角自己算相位」那套第二语义。
    ///
    /// 注意：顶点着色器只做 `y += …`，X / Z 两轴的横向漂移只有 CPU 档看得见。
    pub fn anim_params(&self, order: &[u32], out: &mut Vec<[f32; 3]>) {
        out.clear();
        out.extend(order.iter().map(|&i| {
            let c = &self.chunks[i as usize];
            [c.sway, c.phase * 1.3 + FRAC_PI_2, c.rate * 0.6]
        }));
    }

    /// 推进动画时间。`dt` 由案例给（秒），一眼都不看墙钟——测试才好复现。
    ///
    /// 上限 0.1 s：窗口被拖动 / 切后台回来时 `dt` 可能是几秒，不夹一下会让整堆瞬移。
    ///
    /// 主循环已改走 `Playback` + [`Scene::set_time`]，这条留作「累加 dt」的入口
    /// （单测与离线烘焙用），所以库里没人调它是正常的。
    #[allow(dead_code)]
    pub fn advance(&mut self, dt: f32) {
        if self.paused || !dt.is_finite() {
            return;
        }
        self.t += dt.clamp(0.0, 0.1);
    }

    /// 直接定时间（统一时间轴的另一半：主循环走 `Playback` 时由它写 `t`）。
    ///
    /// 与 [`Scene::advance`] 是同一个 `t` 的两条入口：`advance` 给「累加 dt」的用法
    /// （测试、离线烘焙），`set_time` 给「时间轴已经算好 t」的用法（案例主循环）。
    /// 两者都**不碰几何**——浮动只在通道组和变换缓冲里发生。
    pub fn set_time(&mut self, t: f32) {
        if self.paused || !t.is_finite() {
            return;
        }
        self.t = t.max(0.0);
    }

    pub fn camera(&self, aspect: f32) -> Camera {
        self.rig.camera(aspect, UP)
    }

    /// 相机眼睛位置（挑最近的块要用它）。
    pub fn eye(&self) -> Vec3 {
        self.rig.eye()
    }

    pub fn orbit(&mut self, dx: f32, dy: f32, height_pt: f32) {
        self.rig.rotate(dx, dy, height_pt);
    }

    pub fn zoom(&mut self, delta: f32, lines: bool) {
        let steps = if lines { delta } else { delta / 120.0 };
        self.rig.zoom_by((steps * -0.12).exp());
    }

    pub fn reset(&mut self) {
        self.rig = rig_picked();
    }

    /// 当前预设机位名（面板 / 台架记录用）：`open` / `side` / `diag`。
    pub fn rig_name(&self) -> &'static str {
        rig_from_env()
    }

    pub fn sky(&self) -> SkyGradient {
        self.lighting.atmosphere
    }

    pub fn sky_tint(&self) -> ([f32; 3], [f32; 3]) {
        let g = self.sky();
        (g.zenith, g.horizon)
    }

    pub fn lights(&self) -> &[Light] {
        &self.world.lights
    }

    pub fn refresh(&mut self) {
        self.lighting = self.light.apply(&mut self.world);
        // 环境光只能来自 `DomeLight`（规范 §10.4），那盏穹顶光在 `Scene::new` 里就进了**灯表**
        // （`LampKind::Dome`，0.32）：写舞台、派生回 `world.lights` 都由 `Lighting::apply` 做。
        // 案例不再自己造灯往 `world.lights` 里塞（那会多出一份只活在渲染侧的假真值）。
    }
}

/// 合批：把 `cubes` 个随机立方体按色桶烘成若干份静态网格。
///
/// 三件事都不在本文件里做：随机撒布用 `math::Rand`，烘网格 + 分桶 + 包围球用
/// `geom::batch::bake`（吃 `primitive::cube(1.0)` 当基础网格，别处不再手搓 6 面 24 顶点）。
/// 本函数只负责「案例口味」：撒在哪、多大、朝哪、什么颜色、每块浮动多快。
/// 立方体中心 → 空间格下标（每轴 4 bit，合批桶键的高位）。
///
/// 分块必须按空间切：早先按「色桶 + 出现顺序」每 2048 个切一刀，随机撒布的立方体
/// 让每一刀都铺满整场，于是每块 AABB 都是 16.4×16.4×12.3 m 的整场盒——
/// 视锥判不出差别、Hi-Z 的屏幕矩形永远过不了面积门槛、LOD 的 `dist` 每块都相同，
/// 三条判据等于全部关掉。
fn cell_key(p: Vec3) -> u32 {
    grid_key(
        p,
        Vec3::splat(CELL),
        spatial::BITS_4,
        Vec3::new(-SPREAD, -SPREAD, 0.0),
    )
}

fn bake(cubes: usize, seed: u64) -> Vec<Block> {
    let mut rng = Rand::new(seed);
    let mut instances: Vec<(Mat4, BatchKey)> = Vec::with_capacity(cubes);
    for _ in 0..cubes {
        let center = Vec3::new(rng.sym(SPREAD), rng.sym(SPREAD), rng.range(0.0, HEIGHT));
        let half = rng.range(EDGE_RANGE.0, EDGE_RANGE.1) * 0.5;
        // 两次旋转：先绕 Z 转 yaw，再绕 X 倾一点，方块才有「扔下来」的随机姿态。
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        let tilt = rng.range(-0.6, 0.6);
        let bucket = rng.pick_index(PALETTE.len());
        let rot = Quat::from_axis_angle(Vec3::Z, yaw) * Quat::from_axis_angle(Vec3::X, tilt);
        // `cube(1.0)` 的半边长是 1，缩放 `half` 就把边长做成区间里的随机值。
        instances.push((
            Mat4::from_trs(center, rot, Vec3::new(half, half, half)),
            // 桶键 = 空间格（高位）+ 色桶（低 8 位）：合批按它分组，块才落在格子里。
            BatchKey::new((cell_key(center) << 8) | bucket as u32),
        ));
    }

    let base = cube(1.0);
    // 单块上限按「块内立方体数」换算成顶点 / 索引数，交给合批去切。
    let per_verts = base.vertices().len();
    let per_idx = base.indices().len();
    let caps = BatchCaps::new(CHUNK_CUBES * per_verts, CHUNK_CUBES * per_idx);
    let batches = bake_batches(base.view(), &instances, caps);

    let mut chunks: Vec<Block> = Vec::with_capacity(batches.len());
    for (index, batch) in batches.into_iter().enumerate() {
        // 桶键低 8 位是色桶，高位是空间格：取低 8 位才是颜色。
        let bucket = (batch.key.0 & 0xFF) as usize % PALETTE.len();
        chunks.push(Block {
            // 三条数组直接 move 过来：不复压一遍，也不改格式。
            positions: batch.positions,
            normals: batch.normals,
            indices: batch.indices,
            color: PALETTE[bucket],
            bucket: bucket as u8,
            center: batch.center,
            radius: batch.radius,
            cubes: batch.instances,
            // 浮动：相位按黄金角错开（0.618… 圈），相邻块的节奏永远不会撞在一起。
            phase: index as f32 * GOLDEN,
            amp: rng.range(0.18, 0.42),
            sway: rng.range(0.04, 0.12),
            rate: rng.range(0.30, 0.55),
        });
    }
    chunks
}

/// 把每块的浮动口味**按通道类型摊平成三条正弦轴**（`geom23-anim` 的输入）。
///
/// 老写法是每块一个 `Block::model(t)`：一个节点跳四处取数、算完写回自己的矩阵（逐对象聚合）。
/// 这里改成三条通道各三条连续数组：偏置 / 幅度 / 角速度 / 相位——求值循环只碰连续内存，
/// 搬运工是 `geom23_anim`，本文件只负责「口味」。
///
/// 三轴不同频的老口径原样保留：X 用 `0.7×` 角速度、相位 `×1.7`；Y 用 `0.6×`、相位 `×1.3`
/// 且是余弦（`+π/2` 相位等价）；Z 是上下浮动本体。
fn channel_bank(chunks: &[Block]) -> AnimBank {
    let mut bank = AnimBank::new(chunks.len());
    let x = Wave::from_parts(
        &chunks
            .iter()
            .map(|c| (0.0, c.sway, c.rate * 0.7, c.phase * 1.7))
            .collect::<Vec<_>>(),
    );
    let y = Wave::from_parts(
        &chunks
            .iter()
            .map(|c| (0.0, c.sway, c.rate * 0.6, c.phase * 1.3 + FRAC_PI_2))
            .collect::<Vec<_>>(),
    );
    let z = Wave::from_parts(
        &chunks
            .iter()
            .map(|c| (0.0, c.amp, c.rate, c.phase))
            .collect::<Vec<_>>(),
    );
    bank.set_translation_waves(&x, &y, &z);
    bank
}

/// 块与块之间的相位差：黄金角（一整圈除以 φ²），任意两块都不会同相。
const GOLDEN: f32 = 2.399_963_2;

/// 开场机位：从高处俯看整堆方块，距离 30 m，yaw 0.9 / pitch 0.55 弧度。
/// 主案例开场机位：50 万立方体那套（目标 (0,0,4)、距离 30 m、pitch 0.55）。
///
/// 和六案例的 `cases::case_rig`（距离 13 m、pitch 0.42）**不是同一台相机**，不要合并：
/// 主案例场景是 16×16×12 m 的立方体云，退到 30 m 才装得全；六案例的实例云更小更稀，
/// 退到 26 m 以上视锥剔除就恒 0，读数会看着像"剔除坏了"。
fn opening_rig() -> OrbitController {
    OrbitController::from_angles(
        Vec3::new(0.0, 0.0, 4.0),
        30.0,
        0.9,
        0.55,
        OrbitLimits::new(1.4, 4.0, 120.0),
    )
}

/// 侧视 45° 台架机位（#14/#15/#33 A/B 取数用）：目标 (0,0,4)，距离 14 m，
/// yaw π/4（45°），pitch 0.30 rad（≈17.2° 仰角，接近平视）。
///
/// 参数全部写死、可复跑：场景撒布 16×16×12 m（`SPREAD=8`、`HEIGHT=12`），
/// 相机在侧前方 14 m 处略抬眼，便于把体积的近 / 远端压进视锥前后缘。
fn side_rig() -> OrbitController {
    OrbitController::from_angles(
        Vec3::new(0.0, 0.0, 4.0),
        14.0,
        std::f32::consts::FRAC_PI_4,
        0.30,
        OrbitLimits::new(1.4, 1.4, 120.0),
    )
}

/// 45° 高角度俯瞰台架机位（#14 第三机位）：目标 (0,0,4)，距离 22 m，
/// yaw π/4（45° 方位），pitch 0.785 rad（45° 俯角）。
///
/// 与 [`side_rig`] 方位同为 45° 但俯仰更高：一个看体积侧面纵深，一个从斜上方压
/// 顶面；三机位覆盖俯瞰 / 侧视 / 斜俯三种视锥包络。参数写死、可复跑，不依赖鼠标。
fn diag_rig() -> OrbitController {
    OrbitController::from_angles(
        Vec3::new(0.0, 0.0, 4.0),
        22.0,
        std::f32::consts::FRAC_PI_4,
        std::f32::consts::FRAC_PI_4,
        OrbitLimits::new(1.4, 1.4, 120.0),
    )
}

/// 预设机位名：`open`（开场俯瞰，默认）/ `side`（侧视 45° 平视）/ `diag`（45° 斜俯）。
///
/// 由 `GEOM23_CUBES_RIG` 选；写死常量在 [`opening_rig`] / [`side_rig`] / [`diag_rig`]，
/// 台架记录照着复跑。缺省 / 未识别值落回 `open`，不影响已有开局画面。
fn rig_from_env() -> &'static str {
    match env::text("GEOM23_CUBES_RIG").as_deref() {
        Some("side") | Some("side45") | Some("profile") => "side",
        Some("diag") | Some("diag45") | Some("top") => "diag",
        _ => "open",
    }
}

/// 按预设环境变量取相机控制器；`reset()` 与 `new()` 同一条入口，不会两套归位。
fn rig_picked() -> OrbitController {
    match rig_from_env() {
        "side" => side_rig(),
        "diag" => diag_rig(),
        _ => opening_rig(),
    }
}

/// 开场天光：太阳 45° / 305°（与 `demo_min` / `demo_perf` 同一份开场天空）。
fn sky_light() -> SkyLight {
    let mut light = SkyLight::from_sun_angles(45.0, 305.0);
    light.drive_sun = true;
    light
}

/// 种子：默认固定（截图可复现），`GEOM23_CUBES_SEED` 可换一批随机。
fn seed_from_env() -> u64 {
    env::num::<u64>("GEOM23_CUBES_SEED").unwrap_or(0x5EED_2312)
}

/// 离线预烘一块的 LOD 三档链：1.0 / 0.5 / 0.25 面，运行期按屏幕误差选档（见 `lod.rs`）。
///
/// 这里只预烘档位，不做运行时簇剔除，也不做可见性缓冲。
fn build_lod_chain(chunk: &Block) -> LodChain {
    let verts: Vec<Vertex3D> = chunk
        .positions
        .iter()
        .zip(chunk.normals.iter())
        .map(|(p, n)| Vertex3D::new(Vec3::from(*p), Vec3::from(*n), Vec2::ZERO, Vec3::X))
        .collect();
    let mesh = Mesh::from_triangles(verts, chunk.indices.clone());
    LodChain::build(&mesh, &[1.0, 0.5, 0.25])
}

/// LOD 预烘开关：`GEOM23_CUBES_LOD=0`（或 `off` / `false`）关，缺省开。
///
/// 原来这里自己判 `trim() != "0"`：`GEOM23_CUBES_LOD=false` 会被当成**开**，
/// 与 `lib.rs` 里 `env_flag` 的口径相反。现在两者共用 `demo_ui::env::flag`——
/// 同一个变量的真/假只留一套写法。
fn lod_enabled() -> bool {
    env::flag("GEOM23_CUBES_LOD", true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 合批之后**面数一点都不能少**：每立方体 12 面，块数按色桶切。
    #[test]
    fn every_cube_lands_in_exactly_one_chunk() {
        let scene = Scene::new(10_000);
        assert_eq!(scene.cubes, 10_000);
        let baked: usize = scene.chunks.iter().map(|c| c.cubes).sum();
        assert_eq!(baked, 10_000, "10 万个立方体必须一个不少地烘进块里");
        assert_eq!(scene.total_triangles(), 10_000 * 12);
        assert_eq!(scene.total_vertices(), 10_000 * 24);
    }

    /// 每块的索引必须落在自己的顶点表里，且每立方体恰好 36 个索引。
    #[test]
    fn indices_stay_inside_their_chunk() {
        let scene = Scene::new(9_000);
        for chunk in &scene.chunks {
            assert_eq!(chunk.indices.len(), chunk.cubes * 36);
            let verts = chunk.positions.len() as u32;
            assert!(
                chunk.indices.iter().all(|&i| i < verts),
                "索引越界会直接崩"
            );
            assert_eq!(chunk.normals.len(), chunk.positions.len());
        }
    }

    /// 颜色分桶：每块只有一个基色，且八个颜色都用上了（否则「混色」是假的）。
    #[test]
    fn chunks_are_colour_bucketed() {
        let scene = Scene::new(40_000);
        let mut used = std::collections::BTreeSet::new();
        for chunk in &scene.chunks {
            used.insert(chunk.bucket);
            // 同一块里只有一个色桶 —— 否则 `Item::base` 一色管一块的口径就破了。
            assert_eq!(
                (chunk.color.r, chunk.color.g, chunk.color.b),
                (
                    PALETTE[chunk.bucket as usize].r,
                    PALETTE[chunk.bucket as usize].g,
                    PALETTE[chunk.bucket as usize].b
                )
            );
        }
        assert_eq!(used.len(), PALETTE.len(), "八种颜色都该出现");
    }

    /// LOD 预烘：每块都有至少一层链，且粗档位面数不多于本体（第 0 层）。
    #[test]
    fn lod_chain_built_per_chunk() {
        let scene = Scene::new(20_000);
        for i in 0..scene.chunk_count() {
            let chain = scene.lod_chain(i).expect("重建时应烘出 LOD 链");
            assert!(chain.len() >= 1);
            let base = chain.level(0).map(|m| m.triangle_count()).unwrap_or(0);
            for m in chain.levels() {
                assert!(m.triangle_count() <= base, "粗档位不该比本体还密");
            }
        }
    }

    /// 固定种子：同一批随机必须给出同一份几何（截图对比要可复现）。
    #[test]
    fn same_seed_same_geometry() {
        let a = bake(2_000, 7);
        let b = bake(2_000, 7);
        assert_eq!(a.len(), b.len());
        assert_eq!(
            a[0].positions.first(),
            b[0].positions.first()
        );
        assert_eq!(a[0].indices.len(), b[0].indices.len());
    }

    /// 浮动真的在动，且**幅度有界**：`amp + sway` 之内，不能把方块送到天上。
    #[test]
    fn floating_moves_but_stays_in_range() {
        let scene = Scene::new(6_000);
        let chunk = &scene.chunks[0];
        let a = chunk.model(0.0);
        let b = chunk.model(1.7);
        assert_ne!(a, b, "1.7 秒之后必须换了个位置");
        let limit = chunk.amp + chunk.sway + 1e-4;
        for t in [0.0f32, 1.3, 4.9, 11.0, 37.5] {
            let m = chunk.model(t);
            // 平移列就是第 4 列（列主序）。
            let d = (m.cols[3][0].abs() + m.cols[3][1].abs() + m.cols[3][2].abs()).max(0.0);
            assert!(d <= limit * 3.0, "t={t} 位移 {d} 超界（上限 {limit}）");
        }
    }

    /// 相位按黄金角错开：任意两块的相位差不能是 0（否则整堆像一块）。
    #[test]
    fn phases_are_staggered() {
        let scene = Scene::new(20_000);
        assert!(scene.chunks.len() > 3);
        for pair in scene.chunks.windows(2) {
            assert!((pair[0].phase - pair[1].phase).abs() > 1.0);
        }
    }

    /// 暂停之后时间不推进（`Space` 键的语义，也保证截图能定帧）。
    #[test]
    fn pause_freezes_time() {
        let mut scene = Scene::new(2_000);
        scene.advance(0.5);
        let t = scene.t;
        scene.paused = true;
        scene.advance(0.5);
        assert_eq!(scene.t, t);
        // 一次给十秒也只会前进 0.1 秒（夹紧，防止切后台回来瞬移）。
        scene.paused = false;
        scene.advance(10.0);
        assert!((scene.t - t - 0.1).abs() < 1e-5);
    }

    /// 通道化（SoA）与逐块老写法必须逐节点同解：改的是数据组织，不是动画本身。
    #[test]
    fn scene_matches_channel_bank() {
        let mut scene = Scene::new(30_000);
        assert!(scene.chunk_count() > 8);
        for t in [0.0f32, 1.7, 6.4, 21.0] {
            scene.anim.sample(t);
            scene.anim.compose();
            for (i, chunk) in scene.chunks.iter().enumerate() {
                let want = chunk.model(t);
                let got = scene.anim.buffer().model[i];
                for c in 0..4 {
                    for r in 0..4 {
                        assert!(
                            (want.cols[c][r] - got.cols[c][r]).abs() < 1e-5,
                            "t={t} 块 {i} 第 ({r},{c}) 项: {} vs {}",
                            want.cols[c][r],
                            got.cols[c][r]
                        );
                    }
                }
            }
        }
    }

    /// 静态剥离的读数必须对得上：九条轴里六条（姿态三 + 缩放三）是常量。
    #[test]
    fn bank_strips_six_static_axes() {
        let scene = Scene::new(8_000);
        let report = scene.anim.report();
        assert_eq!(report.nodes, scene.chunk_count());
        assert_eq!(report.static_axes, 6);
        assert_eq!(report.dynamic_axes, 3);
    }
}
