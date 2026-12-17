// USD 符合性待核：未过契约 §21 三闸
//! 是什么：光照贴图：把太阳可见度烘到承接面网格。**三个小类各一套独立参数 + 一份独立缓存**。
//! 参数和返回：LightmapPass::new/family/set_family/params/set_param/draw/stats/progress；
//!   SingleParams/JitterParams/SmoothParams 各自的 rows/set；`occluders` 把解析球折成遮挡体。
//! 一般用法：面板切到「光照贴图」时交给 `Pass::under`；改参数只作废本族缓存。
//! 用在案例：3D 案例 的「光照贴图」档
//! 公式：一律以 `00_doc/00_必读/03_geom23 USD 规范.md` §5.8 为准（本文件只把参数递进计算，不写第二份公式）
//! 符号：射线自格心沿 `L`（指向光源）出发；`v` 可见度 `0..=1`；`G` 格边长；`a_i` 第 i 档亮度
//! 核心思想：三族各自烘各自的格子、各自分档；档色 = 承接面基色 × 档亮度（不用纯白，避免地面比球还亮）

use geom23_3d::render::shadow::lightmap_tone;
use geom23_core::math::{Mat4, Vec3};

use geom23_engine::renderer::pass::{Input, Layer, Param, QuadMesh};

/// 光照贴图的小类（面板按钮组，无标题）。采样口径不同，参数集也完全不同。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightmapFamily {
    /// 一格一根射线：硬边、最快、阶梯最明显。
    Single,
    /// 2×2 抖动：硬边被打散成软边。
    Jitter,
    /// 2×2 抖动 + 3×3 平滑：当廉价的多次弹射近似。
    Smooth,
}

impl LightmapFamily {
    pub const ALL: [LightmapFamily; 3] = [
        LightmapFamily::Single,
        LightmapFamily::Jitter,
        LightmapFamily::Smooth,
    ];

    pub fn key(self) -> &'static str {
        match self {
            LightmapFamily::Single => "single",
            LightmapFamily::Jitter => "jitter",
            LightmapFamily::Smooth => "smooth",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LightmapFamily::Single => "单射线",
            LightmapFamily::Jitter => "抖动柔化",
            LightmapFamily::Smooth => "抖动+平滑",
        }
    }

    pub fn from_key(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.key() == text)
    }
}

/// 「一族一套参数」的生成器：一张表同时产出滑条行与写回分支（与 `map` 同一套写法）。
macro_rules! family_params {
    ($ty:ident { $($field:ident : $key:literal, $label:literal, $min:expr, $max:expr, $unit:literal;)* }) => {
        impl $ty {
            pub fn rows(&self) -> Vec<Param> {
                vec![
                    $( Param {
                        key: $key,
                        label: $label,
                        value: self.$field,
                        min: $min,
                        max: $max,
                        unit: $unit,
                        readonly: false,
                    } ),*
                ]
            }

            /// 写回一行；`false` = 不属于本族。
            pub fn set(&mut self, key: &str, value: f32) -> bool {
                match key {
                    $( $key => { self.$field = value.clamp($min, $max); true } )*
                    _ => false,
                }
            }
        }
    };
}

/// 三族共有的口径：本族自己报「读哪几个字段」。
trait LiteParams: Copy {
    fn grid(&self) -> f32;
    fn rows_per_frame(&self) -> f32;
    fn buckets(&self) -> f32;
    fn lift(&self) -> f32;
    fn gain(&self) -> f32;
    /// 抖动幅度（格）：单射线恒 0。
    fn amp(&self) -> f32;
    /// 平滑遍数：单射线/抖动族恒 0（不跑）。
    fn passes(&self) -> usize;
}

// ── ① 单射线：5 个参数 ──────────────────────────────────────────────────────

/// 单射线的参数：没有抖动幅度、没有平滑遍数。
#[derive(Clone, Copy, Debug)]
pub struct SingleParams {
    pub grid: f32,
    pub rows: f32,
    pub buckets: f32,
    pub lift: f32,
    pub gain: f32,
}

impl Default for SingleParams {
    fn default() -> Self {
        Self {
            grid: 96.0,
            rows: 8.0,
            buckets: 8.0,
            lift: 0.004,
            gain: 1.0,
        }
    }
}

family_params! {
    SingleParams {
        grid:    "single_grid",    "烘区格数", 16.0, 128.0, "";
        rows:    "single_rows",    "每帧行数", 1.0, 32.0, "";
        buckets: "single_buckets", "亮度档数", 2.0, 16.0, "";
        lift:    "single_lift",    "贴片抬升", 0.0005, 0.02, "m";
        gain:    "single_gain",    "亮度增益", 0.2, 2.0, "";
    }
}

impl LiteParams for SingleParams {
    fn grid(&self) -> f32 {
        self.grid
    }
    fn rows_per_frame(&self) -> f32 {
        self.rows
    }
    fn buckets(&self) -> f32 {
        self.buckets
    }
    fn lift(&self) -> f32 {
        self.lift
    }
    fn gain(&self) -> f32 {
        self.gain
    }
    /// 单射线没有抖动：幅度是**常量 0**，不是参数。
    fn amp(&self) -> f32 {
        0.0
    }
    /// 单射线没有平滑：遍数是**常量 0**。
    fn passes(&self) -> usize {
        0
    }
}

// ── ② 抖动柔化：6 个参数 ────────────────────────────────────────────────────

/// 抖动柔化的参数：多了抖动幅度，仍没有平滑遍数。
#[derive(Clone, Copy, Debug)]
pub struct JitterParams {
    pub grid: f32,
    pub rows: f32,
    pub buckets: f32,
    /// 抖动幅度（格）：`0` = 退回格心采样。
    pub amp: f32,
    pub lift: f32,
    pub gain: f32,
}

impl Default for JitterParams {
    fn default() -> Self {
        Self {
            grid: 96.0,
            rows: 8.0,
            buckets: 8.0,
            amp: 0.25,
            lift: 0.004,
            gain: 1.0,
        }
    }
}

family_params! {
    JitterParams {
        grid:    "jitter_grid",    "烘区格数", 16.0, 128.0, "";
        rows:    "jitter_rows",    "每帧行数", 1.0, 32.0, "";
        buckets: "jitter_buckets", "亮度档数", 2.0, 16.0, "";
        amp:     "jitter_amp",     "抖动幅度", 0.0, 0.5, "";
        lift:    "jitter_lift",    "贴片抬升", 0.0005, 0.02, "m";
        gain:    "jitter_gain",    "亮度增益", 0.2, 2.0, "";
    }
}

impl LiteParams for JitterParams {
    fn grid(&self) -> f32 {
        self.grid
    }
    fn rows_per_frame(&self) -> f32 {
        self.rows
    }
    fn buckets(&self) -> f32 {
        self.buckets
    }
    fn lift(&self) -> f32 {
        self.lift
    }
    fn gain(&self) -> f32 {
        self.gain
    }
    fn amp(&self) -> f32 {
        self.amp
    }
    fn passes(&self) -> usize {
        0
    }
}

// ── ③ 抖动+平滑：7 个参数 ───────────────────────────────────────────────────

/// 抖动+平滑的参数：抖动与平滑都有。
#[derive(Clone, Copy, Debug)]
pub struct SmoothParams {
    pub grid: f32,
    pub rows: f32,
    pub buckets: f32,
    pub amp: f32,
    /// 平滑遍数（3×3 邻域均值跑几遍）。
    pub passes: f32,
    pub lift: f32,
    pub gain: f32,
}

impl Default for SmoothParams {
    fn default() -> Self {
        Self {
            grid: 96.0,
            rows: 8.0,
            buckets: 8.0,
            amp: 0.25,
            passes: 1.0,
            lift: 0.004,
            gain: 1.0,
        }
    }
}

family_params! {
    SmoothParams {
        grid:    "smooth_grid",    "烘区格数", 16.0, 128.0, "";
        rows:    "smooth_rows",    "每帧行数", 1.0, 32.0, "";
        buckets: "smooth_buckets", "亮度档数", 2.0, 16.0, "";
        amp:     "smooth_amp",     "抖动幅度", 0.0, 0.5, "";
        passes:  "smooth_passes",  "平滑遍数", 1.0, 3.0, "";
        lift:    "smooth_lift",    "贴片抬升", 0.0005, 0.02, "m";
        gain:    "smooth_gain",    "亮度增益", 0.2, 2.0, "";
    }
}

impl LiteParams for SmoothParams {
    fn grid(&self) -> f32 {
        self.grid
    }
    fn rows_per_frame(&self) -> f32 {
        self.rows
    }
    fn buckets(&self) -> f32 {
        self.buckets
    }
    fn lift(&self) -> f32 {
        self.lift
    }
    fn gain(&self) -> f32 {
        self.gain
    }
    fn amp(&self) -> f32 {
        self.amp
    }
    fn passes(&self) -> usize {
        self.passes.round().clamp(1.0, 3.0) as usize
    }
}

// ── 缓存体：一族一份 ────────────────────────────────────────────────────────

/// 网格遮挡体探针：模型局部空间的 AABB + 逆矩阵。
///
/// 光照贴图不只认解析球（`occluders`），`Input::bodies` 里的三角网格也要挡光；
/// 射线先换到模型空间过 AABB，再对命中包围盒的网格逐三角形做 Möller–Trumbore。
struct BodyProbe<'a> {
    positions: &'a [[f32; 3]],
    indices: &'a [u32],
    inv: Mat4,
    min: Vec3,
    max: Vec3,
}

impl<'a> BodyProbe<'a> {
    fn new(view: geom23_render::soft::MeshView<'a>, model: Mat4) -> Option<Self> {
        let inv = model.inverse()?;
        let first = *view.positions.first()?;
        let mut min = Vec3::new(first[0], first[1], first[2]);
        let mut max = min;
        for p in view.positions {
            let p = Vec3::new(p[0], p[1], p[2]);
            min = min.min(p);
            max = max.max(p);
        }
        Some(Self {
            positions: view.positions,
            indices: view.indices,
            inv,
            min,
            max,
        })
    }

    /// 世界空间射线 `p + t·dir` 是否被本网格挡住（双面判定，不要求朝向）。
    fn blocks(&self, p: Vec3, dir: Vec3) -> bool {
        let o = self.inv.transform_point3(p);
        let d = self.inv.transform_dir3(dir);
        if !ray_hits_aabb(o, d, self.min, self.max) {
            return false;
        }
        for tri in self.indices.chunks_exact(3) {
            let (Some(pa), Some(pb), Some(pc)) = (
                self.positions.get(tri[0] as usize),
                self.positions.get(tri[1] as usize),
                self.positions.get(tri[2] as usize),
            ) else {
                continue;
            };
            let a = Vec3::new(pa[0], pa[1], pa[2]);
            let b = Vec3::new(pb[0], pb[1], pb[2]);
            let c = Vec3::new(pc[0], pc[1], pc[2]);
            let e1 = b - a;
            let e2 = c - a;
            let pv = d.cross(e2);
            let det = e1.dot(pv);
            if det.abs() < 1.0e-9 {
                continue;
            }
            let inv = 1.0 / det;
            let tv = o - a;
            let u = tv.dot(pv) * inv;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let qv = tv.cross(e1);
            let v = d.dot(qv) * inv;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = e2.dot(qv) * inv;
            if t > 1.0e-4 {
                return true;
            }
        }
        false
    }
}

/// 射线与轴对齐盒的 slab 求交（`t ∈ [0, +∞)`）。
fn ray_hits_aabb(o: Vec3, d: Vec3, min: Vec3, max: Vec3) -> bool {
    let mut tmin = 0.0f32;
    let mut tmax = f32::INFINITY;
    for (oi, di, lo, hi) in [
        (o.x, d.x, min.x, max.x),
        (o.y, d.y, min.y, max.y),
        (o.z, d.z, min.z, max.z),
    ] {
        if di.abs() < 1.0e-12 {
            if oi < lo || oi > hi {
                return false;
            }
            continue;
        }
        let inv = 1.0 / di;
        let mut t1 = (lo - oi) * inv;
        let mut t2 = (hi - oi) * inv;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmin > tmax {
            return false;
        }
    }
    tmax > 0.0
}

/// 一个光照贴图缓存：格子可见度 + 分档贴片，`P` 是**本族自己的**参数集。
struct LiteUnit<P: LiteParams> {
    params: P,
    /// 每格的太阳可见度（`0..=1`），行优先。
    tone: Vec<f32>,
    /// 已烘到第几行。
    baked: usize,
    /// 分档贴片。
    groups: Vec<QuadMesh>,
    /// 已烘的场景版本号；`u64::MAX` = 下一帧重烘。
    stamp: u64,
    plane_z: f32,
    half: f32,
    tris: usize,
}

impl<P: LiteParams> LiteUnit<P> {
    fn new(params: P) -> Self {
        Self {
            params,
            tone: Vec::new(),
            baked: 0,
            groups: Vec::new(),
            stamp: u64::MAX,
            plane_z: f32::NAN,
            half: f32::NAN,
            tris: 0,
        }
    }

    fn invalidate(&mut self) {
        self.stamp = u64::MAX;
        self.baked = 0;
    }

    /// 每边几格（夹在 8..=128：太小看不清影子，太大烘焙慢到不像交互）。
    fn cells(&self) -> usize {
        self.params.grid().round().clamp(8.0, 128.0) as usize
    }

    /// 亮度档数（夹在 2..=24）。
    fn buckets(&self) -> usize {
        self.params.buckets().round().clamp(2.0, 24.0) as usize
    }

    /// 每帧烘几行（夹在 1..=64）。
    fn rows_per_frame(&self) -> usize {
        self.params.rows_per_frame().round().clamp(1.0, 64.0) as usize
    }

    /// 采样点离地高（夹在 0.5mm..=2cm）。
    fn lift(&self) -> f32 {
        self.params.lift().clamp(0.0005, 0.02)
    }

    fn reset(&mut self, input: &Input<'_>) {
        let cells = self.cells();
        let size = cells * cells;
        if self.tone.len() != size {
            self.tone = vec![1.0; size];
        }
        self.tone.fill(1.0);
        self.baked = 0;
        let buckets = self.buckets();
        if self.groups.len() != buckets {
            self.groups = (0..buckets).map(|_| QuadMesh::new(0)).collect();
        }
        for g in &mut self.groups {
            g.clear();
        }
        self.stamp = input.stamp;
        self.plane_z = input.plane_z;
        self.half = input.ground_half.max(0.5);
    }

    /// 烘一行格：格心 + 本族抖动采样，取未被遮挡的比例。
    fn bake_row(&mut self, row: usize, input: &Input<'_>) {
        let cells = self.cells();
        let step = (self.half * 2.0) / cells as f32;
        let z = self.plane_z + self.lift();
        let amp = self.params.amp().clamp(0.0, 0.5);
        // 网格遮挡体每行只建一次探针（逆矩阵 + 局部 AABB）；解析球仍走 `occluders`。
        let probes: Vec<BodyProbe<'_>> = input
            .bodies
            .iter()
            .filter_map(|b| BodyProbe::new(b.view, b.model))
            .collect();
        // 采样偏移：幅度 0（或单射线）时只剩格心一根。
        let offsets: &[(f32, f32)] = if amp <= 0.0 {
            &[(0.0, 0.0)]
        } else {
            &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        };
        for col in 0..cells {
            let x = -self.half + (col as f32 + 0.5) * step;
            // `11` §一：承接面是 `z = plane_z` 的 XY 平面，所以第二轴是 `y`、高度是 `z`。
            let y = -self.half + (row as f32 + 0.5) * step;
            let mut vis = 0.0;
            for (dx, dy) in offsets {
                let p = Vec3::new(x + dx * amp * step, y + dy * amp * step, z);
                // 方向与符号约定：`input.dir` 指向光源，`occlusion(p, dir)` 内部朝这个方向求交；
                // 这里若传 `-dir`，射线朝地下打，永远不算遮挡 → 整张光照贴图全亮。
                let blocked = input
                    .occluders
                    .iter()
                    .any(|o| o.occlusion(p, input.dir) > 0.0)
                    || probes.iter().any(|b| b.blocks(p, input.dir));
                if !blocked {
                    vis += 1.0 / offsets.len() as f32;
                }
            }
            self.tone[row * cells + col] = vis;
        }
    }

    /// 3×3 平滑（一次「弹射」近似：相邻格的亮度把阴影边缘晕开一档）。跑 `passes` 遍。
    fn smooth_passes(&mut self, passes: usize) {
        for _ in 0..passes.max(1) {
            self.smooth_once();
        }
    }

    /// 单遍 3×3 邻域均值（边界格按实际邻格数取均值）。
    fn smooth_once(&mut self) {
        let cells = self.cells();
        let src = self.tone.clone();
        for row in 0..cells {
            for col in 0..cells {
                let mut acc = 0.0;
                let mut n = 0.0;
                for dr in -1i32..=1 {
                    for dc in -1i32..=1 {
                        let r = row as i32 + dr;
                        let c = col as i32 + dc;
                        if r < 0 || c < 0 || r >= cells as i32 || c >= cells as i32 {
                            continue;
                        }
                        acc += src[r as usize * cells + c as usize];
                        n += 1.0;
                    }
                }
                self.tone[row * cells + col] = if n > 0.0 { acc / n } else { 1.0 };
            }
        }
    }

    /// 把烘好的行按亮度分档铺成贴片。
    fn build_groups(&mut self) {
        for g in &mut self.groups {
            g.clear();
        }
        let cells = self.cells();
        let step = (self.half * 2.0) / cells as f32;
        // 与 `bake_row` 采样高度保持同一口径（`plane_z + lift`），不另抬 1.5 倍。
        let z = self.plane_z + self.lift();
        let buckets = self.buckets();
        let gain = self.params.gain().clamp(0.2, 2.0);
        for row in 0..self.baked.min(cells) {
            for col in 0..cells {
                let t = (self.tone[row * cells + col] * gain).clamp(0.0, 1.0);
                // 全亮的格不铺：覆盖层只属于「有遮挡」的地方。
                // 铺了会替掉承接面本身（连格子线一起盖掉），整块地面被洗成一片浅色。
                if t >= 0.999 {
                    continue;
                }
                let bucket = ((t * (buckets - 1) as f32).round() as usize).min(buckets - 1);
                let x0 = -self.half + col as f32 * step;
                let y0 = -self.half + row as f32 * step;
                self.groups[bucket].push_quad(x0, y0, x0 + step, y0 + step, z);
            }
        }
        self.tris = self.groups.iter().map(|g| g.triangles()).sum();
    }

    /// 分帧推进烘焙；返回本帧是否刚烘完（平滑在这一刻跑一次）。
    fn advance(&mut self, input: &Input<'_>) {
        let cells = self.cells();
        if self.baked >= cells {
            return;
        }
        let step_rows = self.rows_per_frame();
        let end = (self.baked + step_rows).min(cells);
        for row in self.baked..end {
            self.bake_row(row, input);
        }
        self.baked = end;
        if self.baked == cells {
            let passes = self.params.passes();
            if passes > 0 {
                self.smooth_passes(passes);
            }
        }
        self.build_groups();
    }

    fn progress(&self) -> f32 {
        self.baked as f32 / self.cells().max(1) as f32
    }
}

// ── 对外入口 ────────────────────────────────────────────────────────────────

/// 光照贴图族的实现：三族并存，切族不串值、不串缓存。
pub struct LightmapPass {
    family: LightmapFamily,
    single: LiteUnit<SingleParams>,
    jitter: LiteUnit<JitterParams>,
    smooth: LiteUnit<SmoothParams>,
}

impl Default for LightmapPass {
    fn default() -> Self {
        Self::new()
    }
}

impl LightmapPass {
    /// 开箱小类 = 平滑族（三族里最稳的那档）。
    ///
    /// **不读 `GEOM23_SUB`**：那个变量由 `engine::Pass::new` 读一次再 `set_sub` 下来，
    /// 本层再自己读一遍就成了「同一个变量、两条解释路径」——同进程里两台渲染器没法各选各的，
    /// 单测也得靠 `set_var` 污染全局。货架件只认构造参数与 `set_family`。
    pub fn new() -> Self {
        Self {
            family: LightmapFamily::Smooth,
            single: LiteUnit::new(SingleParams::default()),
            jitter: LiteUnit::new(JitterParams::default()),
            smooth: LiteUnit::new(SmoothParams::default()),
        }
    }

    pub fn family(&self) -> LightmapFamily {
        self.family
    }

    /// 切小类：**只作废接手的这一族**。
    pub fn set_family(&mut self, family: LightmapFamily) {
        if self.family != family {
            self.family = family;
            self.invalidate();
        }
    }

    /// 作废本族缓存（当前选中的那一族）。
    pub fn invalidate(&mut self) {
        match self.family {
            LightmapFamily::Single => self.single.invalidate(),
            LightmapFamily::Jitter => self.jitter.invalidate(),
            LightmapFamily::Smooth => self.smooth.invalidate(),
        }
    }

    /// 作废三族全部缓存（换大方案时用）。
    pub fn invalidate_all(&mut self) {
        self.single.invalidate();
        self.jitter.invalidate();
        self.smooth.invalidate();
    }

    /// 当前族的滑条行（5/6/7 条，只出本族读取的）。
    pub fn params(&self) -> Vec<Param> {
        match self.family {
            LightmapFamily::Single => self.single.params.rows(),
            LightmapFamily::Jitter => self.jitter.params.rows(),
            LightmapFamily::Smooth => self.smooth.params.rows(),
        }
    }

    /// 写回一行：按 key 前缀落到它所属的那一族（与当前选中哪族无关）。
    pub fn set_param(&mut self, key: &str, value: f32) -> bool {
        if self.single.params.set(key, value) {
            self.single.invalidate();
            return true;
        }
        if self.jitter.params.set(key, value) {
            self.jitter.invalidate();
            return true;
        }
        if self.smooth.params.set(key, value) {
            self.smooth.invalidate();
            return true;
        }
        false
    }

    pub fn stats(&self) -> (usize, &'static str) {
        let tris = match self.family {
            LightmapFamily::Single => self.single.tris,
            LightmapFamily::Jitter => self.jitter.tris,
            LightmapFamily::Smooth => self.smooth.tris,
        };
        (tris, "烘焙承接面")
    }

    /// 本族烘焙进度 `0..=1`（真实进度，不是动画）。
    pub fn progress(&self) -> f32 {
        match self.family {
            LightmapFamily::Single => self.single.progress(),
            LightmapFamily::Jitter => self.jitter.progress(),
            LightmapFamily::Smooth => self.smooth.progress(),
        }
    }

    /// 本族要画的那几层（烘格分组 + 亮度系数），**软光栅与 GPU 共用这一份**。
    ///
    /// 承接面 / 场景版本变了就重烘（只重烘本族）；进度由 `progress()` 如实报。
    pub fn layers(&mut self, input: &Input<'_>) -> Vec<Layer<'_>> {
        macro_rules! drive {
            ($unit:expr) => {{
                let u = $unit;
                if u.stamp != input.stamp
                    || (u.plane_z - input.plane_z).abs() > 1e-6
                    || (u.half - input.ground_half.max(0.5)).abs() > 1e-4
                {
                    u.reset(input);
                }
                u.advance(input);
            }};
        }
        match self.family {
            LightmapFamily::Single => drive!(&mut self.single),
            LightmapFamily::Jitter => drive!(&mut self.jitter),
            LightmapFamily::Smooth => drive!(&mut self.smooth),
        }

        // 档越高越亮。**基色 = 承接面基色**，亮度只靠 `brightness` 给。
        let (groups, buckets) = match self.family {
            LightmapFamily::Single => (&self.single.groups, self.single.buckets()),
            LightmapFamily::Jitter => (&self.jitter.groups, self.jitter.buckets()),
            LightmapFamily::Smooth => (&self.smooth.groups, self.smooth.buckets()),
        };
        let buckets = buckets.max(2);
        let mut out = Vec::new();
        for (i, group) in groups.iter().enumerate() {
            if group.triangles() == 0 {
                continue;
            }
            out.push(Layer {
                view: group.view(),
                model: Mat4::IDENTITY,
                brightness: lightmap_tone(i, buckets),
            });
        }
        out
    }

}


#[cfg(test)]
mod tests {
    use super::*;

    /// 三族各有一套参数：key 前缀不同、值互不影响。
    #[test]
    fn three_families_hold_independent_params() {
        let mut pass = LightmapPass::new();
        assert!(pass.set_param("single_gain", 1.8));
        assert!(pass.set_param("jitter_amp", 0.4));
        assert!(pass.set_param("smooth_rows", 3.0));

        pass.set_family(LightmapFamily::Jitter);
        let rows = pass.params();
        let amp = rows.iter().find(|p| p.key == "jitter_amp").unwrap();
        assert!((amp.value - 0.4).abs() < 1e-6);

        pass.set_family(LightmapFamily::Single);
        let rows = pass.params();
        let gain = rows.iter().find(|p| p.key == "single_gain").unwrap();
        assert!((gain.value - 1.8).abs() < 1e-6);
        // 单射线没有抖动/平滑两项。
        assert!(rows.iter().all(|p| p.key != "single_amp"));
        assert!(rows.iter().all(|p| p.key != "single_passes"));
    }

    /// 滑条数 == 该族真正读取的参数数（5/6/7）。
    #[test]
    fn each_family_exposes_only_its_own_rows() {
        let mut pass = LightmapPass::new();
        for (family, want) in [
            (LightmapFamily::Single, 5),
            (LightmapFamily::Jitter, 6),
            (LightmapFamily::Smooth, 7),
        ] {
            pass.set_family(family);
            assert_eq!(pass.params().len(), want, "{:?} 的滑条条数", family);
        }
    }

    /// 贴图族的 key 不被光照贴图接住。
    #[test]
    fn foreign_key_is_rejected() {
        let mut pass = LightmapPass::new();
        assert!(!pass.set_param("pcf_bias", 0.02));
        assert!(!pass.set_param("single_nothing", 1.0));
    }
}
