// USD 符合性待核：未过契约 §21 三闸
//! 是什么：阴影：深度图族与平面投影族。
//! 参数和返回：深度图的硬阴影、PCF、方差与级联；平面投影含分层半影。
//! 一般用法：软光栅与 GPU 两条路共用同一份阴影数据。
//! 用在案例：`03` 的装配点取本文的贴片与档色（本文不认识任何渲染器名）
//! 公式：深度图 z = (P_light·V_light·p).z / w；遮挡判定 z ≥ z_map + bias；PCF 覆盖率 = (1/N)·Σ[z ≥ z_map(i)]；平面投影 p' = p − ((p − p0)·n / (L·n))·L；档色 = SHADOW_FLOOR + (SHADOW_LIT − SHADOW_FLOOR)·(1 − cov)
//! 符号：p 世界坐标；P_light、V_light 光源的投影与视图矩阵；z_map 深度图采样值；bias 深度偏移；N 采样数；L 光线方向；n 投影片法线；p0 平面上一点；cov 覆盖率
//! 核心思想：深度图族比较「着色点深度」与「光源看到的最近深度」判遮挡，bias 治自阴影痤疮、PCF 多采样平均软化边缘；平面投影族把几何沿 L 压到平面上，配模板缓冲防止重叠区域重复加深

use geom23_core::math::{Mat4, Plane, Ray, Vec3};
use geom23_render::soft::MeshView;

/// 贴片四角相对 texel 中心的外扩比例：`0.75` texel，相邻贴片才不留缝。
const QUAD_OVERLAP: f32 = 0.75;
/// 黄金角（弧度）：半影各层的方位按它递增，8 个方向不会挤在一起。
const GOLDEN_ANGLE: f32 = 2.399_963_2;

// ── 档色（全库唯一一份，`03` 只调不改） ─────────────────────

/// 完全遮挡处的亮度系数（乘在承接面基色上）。
pub const SHADOW_FLOOR: f32 = 0.10;
/// 半影外缘的亮度系数：与「受光的承接面」对齐（>1 是因为地面本身被主光提亮过）。
/// 少了它，最浅档的贴片会比周围地面更亮，看起来一圈白边。
pub const SHADOW_LIT: f32 = 1.00;
/// 光照贴图最暗档的亮度系数（`0.06`）。
pub const LIGHTMAP_FLOOR: f32 = 0.06;

/// 是什么：覆盖率 → 档色系数（乘在承接面基色上）。
/// 参数：`cov` 覆盖率，`0` = 全受光、`1` = 全遮挡（`NaN` 按全遮挡）。
/// 用在哪：几何投影族与贴图族共用的**唯一**取色口径。
pub fn coverage_tone(cov: f32) -> f32 {
    let cov = if cov.is_finite() {
        cov.clamp(0.0, 1.0)
    } else {
        1.0
    };
    SHADOW_FLOOR + (SHADOW_LIT - SHADOW_FLOOR) * (1.0 - cov)
}

/// 是什么：覆盖率档位 → 档色系数。`level` 号档（`0` 号最浅、末档最深），整族共 `levels` 档。
/// 用在哪：贴图族的 `cov_k = (k + 0.5) / levels`。
pub fn level_tone(level: usize, levels: usize) -> f32 {
    coverage_tone((level as f32 + 0.5) / levels.max(2) as f32)
}

/// 是什么：光照贴图的亮度档 → 亮度系数。`0` 号档最暗、末档最亮。
/// 用在哪：光照贴图两族的 `a_i = 0.06 + 0.94·i/(buckets − 1)`。
pub fn lightmap_tone(bucket: usize, buckets: usize) -> f32 {
    let n = buckets.max(2) as f32;
    let t = bucket as f32 / (n - 1.0);
    LIGHTMAP_FLOOR + (1.0 - LIGHTMAP_FLOOR) * t
}


// ── 光源空间 ────────────────────────────────────────────────────────────────

/// 一张光源空间的正交投影：世界点 ↔ `(u, v, s)`。
///
/// `s` 是沿光线行进方向的世界距离（米，可正可负），比存 `0..1` 的归一化深度更好读：
/// 偏移（bias）直接写米，「差 1 cm 算不算被挡住」在代码里一眼可查。
#[derive(Clone, Copy, Debug)]
pub struct LightView {
    center: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    half: f32,
    depth_half: f32,
    res: u32,
}

impl LightView {
    /// 建一张光源空间正交框。
    ///
    /// 参数：`dir_toward_light` 从表面指向光源的单位向量；`center` 世界空间框心；
    /// `half` 框的半边长（米，`u`/`v` 共用）；`depth_half` 沿光线方向的半宽（米）；
    /// `res` 边长 texel 数（`0` 按 `1` 处理）。
    pub fn new(
        dir_toward_light: Vec3,
        center: Vec3,
        half: f32,
        depth_half: f32,
        res: u32,
    ) -> Self {
        // 光线**行进**方向是「指向光源」的反向；`right/up` 由它和世界上方向右手定出来。
        // 方向与符号约定：入参必须是 `L`（指向光源），本行是全函数唯一一次取负；
        // `s` 沿 `forward` 递增，所以「遮挡物 `s` 更小」= 「挡在接收点之前」（`11` §二「阴影空间」）。
        // 另注意：`forward.z.abs()` 这一支对应 `11` §一「世界上方向 = `+Z`」；换 up 轴时必改。
        let forward = -dir_toward_light;
        let (right, up) = if forward.z.abs() > 0.95 {
            let right = Vec3::X;
            (
                right,
                forward.cross(right).try_normalized().unwrap_or(Vec3::Y),
            )
        } else {
            let right = Vec3::Z.cross(forward).try_normalized().unwrap_or(Vec3::X);
            (
                right,
                forward.cross(right).try_normalized().unwrap_or(Vec3::Z),
            )
        };
        Self {
            center,
            right,
            up,
            forward,
            half,
            depth_half,
            res: res.max(1),
        }
    }

    /// 世界点 → `(u, v, s)`：`u/v` 在 `0..1`（贴图坐标），`s` 沿光线行进方向的世界距离。
    pub fn project(&self, p: Vec3) -> (f32, f32, f32) {
        let d = p - self.center;
        (
            d.dot(self.right) / (2.0 * self.half) + 0.5,
            d.dot(self.up) / (2.0 * self.half) + 0.5,
            d.dot(self.forward),
        )
    }

    /// 贴图坐标 + 接收面高度 → 该 texel 的光线打在 `z = plane_z` 上的世界点。
    ///
    /// 光几乎平行于接收面（`travel.z ≈ 0`）时投不出落地交点，返回 `None`。
    // 方向与符号约定：沿 `forward`（行进方向）从框心推到接收面，所以 `s` 为正、落点在光线的"下游"；
    // 接收面是 `z = plane_z` 的 XY 平面（`11` §一：`+Z` 是上方向，`travel.z < 0` 才是朝下打地面）。
    pub fn ground_point(&self, u: f32, v: f32, plane_z: f32) -> Option<Vec3> {
        if self.forward.z.abs() < 1e-4 {
            return None;
        }
        let base = self.center
            + self.right * ((u - 0.5) * 2.0 * self.half)
            + self.up * ((v - 0.5) * 2.0 * self.half);
        let s = (plane_z - base.z) / self.forward.z;
        let p = base + self.forward * s;
        p.is_finite().then_some(p)
    }

    /// 贴图坐标 → 缓冲下标。落在 `0..1` 之外返回 `None`（= 这张图没有信息）。
    pub fn texel(&self, u: f32, v: f32) -> Option<usize> {
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
            return None;
        }
        let res = self.res as usize;
        let x = ((u * self.res as f32) as usize).min(res - 1);
        let y = ((v * self.res as f32) as usize).min(res - 1);
        Some(y * res + x)
    }

    /// 边长 texel 数。
    pub fn res(&self) -> u32 {
        self.res
    }

    /// 框的半边长（米）。
    pub fn half(&self) -> f32 {
        self.half
    }

    /// 沿光线方向的半宽（米）。
    pub fn depth_half(&self) -> f32 {
        self.depth_half
    }

    /// 框心（世界空间）。
    pub fn center(&self) -> Vec3 {
        self.center
    }
}

// ── 深度图 ──────────────────────────────────────────────────────────────────

/// 覆盖率口径。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    /// 单次比较：最近邻、硬边，texel 阶梯可见。
    Hard,
    /// 3×3 邻域比较均值：阶梯被打散，边缘软一档。
    Pcf,
    /// 切比雪夫不等式（一阶 / 二阶矩）：自带软边，但会漏光。
    Variance,
}

/// 一个投射体：摊平后的网格视图 + 模型矩阵。
///
/// 视图借用调用方的顶点缓冲（`soft::MeshView` 同款），本模块不复制顶点。
#[derive(Clone, Copy, Debug)]
pub struct ShadowCaster<'a> {
    pub mesh: MeshView<'a>,
    pub model: Mat4,
}

impl<'a> ShadowCaster<'a> {
    pub const fn new(mesh: MeshView<'a>, model: Mat4) -> Self {
        Self { mesh, model }
    }
}

/// 一张图的规格：覆盖半径（米）+ 边长 texel 数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapSpec {
    pub half: f32,
    pub res: u32,
}

impl MapSpec {
    pub const fn new(half: f32, res: u32) -> Self {
        Self { half, res }
    }
}

/// 一张阴影图：最近遮挡深度 + 方差阴影要用的矩。
///
/// 三组缓冲一次光栅化同时写：`min_s` 给 `Hard` / `Pcf`，`sum_s` / `sum_s2` / `count`
/// 给 `Variance`（均值与方差）。这样切口径不需要重建整张图。
#[derive(Clone, Debug)]
pub struct ShadowMap {
    view: LightView,
    /// 每 texel 最近遮挡深度（米）；空 texel = `+∞`。
    min_s: Vec<f32>,
    sum_s: Vec<f32>,
    sum_s2: Vec<f32>,
    count: Vec<f32>,
    /// 方差口径的模糊结果：均值、二阶矩（3×3 覆盖数加权）。
    mean1: Vec<f32>,
    mean2: Vec<f32>,
}

impl ShadowMap {
    /// 按规格建一张空图（全 `+∞`，等于「没有任何遮挡」）。
    pub fn new(view: LightView) -> Self {
        let n = (view.res as usize).saturating_mul(view.res as usize);
        Self {
            view,
            min_s: vec![f32::INFINITY; n],
            sum_s: vec![0.0; n],
            sum_s2: vec![0.0; n],
            count: vec![0.0; n],
            mean1: vec![f32::INFINITY; n],
            mean2: vec![0.0; n],
        }
    }

    /// 换一张光源空间框（级联按方案换了覆盖半径时用）。
    ///
    /// 容量变了就重建缓冲，容量没变只覆盖框——每帧的稳态不重新分配。
    pub fn set_view(&mut self, view: LightView) {
        let n = (view.res as usize).saturating_mul(view.res as usize);
        if self.min_s.len() != n {
            *self = Self::new(view);
            return;
        }
        self.view = view;
    }

    /// 当前光源空间框。
    pub fn view(&self) -> &LightView {
        &self.view
    }

    /// 清空：所有 texel 回到「没有遮挡」。
    pub fn clear(&mut self) {
        self.min_s.fill(f32::INFINITY);
        self.sum_s.fill(0.0);
        self.sum_s2.fill(0.0);
        self.count.fill(0.0);
        self.mean1.fill(f32::INFINITY);
        self.mean2.fill(0.0);
    }

    /// 主光栅化：清空 + 逐三角写进深度与矩 + 收口方差。
    pub fn build(&mut self, casters: &[ShadowCaster<'_>]) {
        self.min_s.fill(f32::INFINITY);
        self.sum_s.fill(0.0);
        self.sum_s2.fill(0.0);
        self.count.fill(0.0);
        let view = self.view;
        for caster in casters {
            for tri in caster.mesh.indices.chunks_exact(3) {
                let mut p = [(0.0f32, 0.0f32, 0.0f32); 3];
                let mut ok = true;
                for (slot, index) in tri.iter().enumerate() {
                    let Some(local) = caster.mesh.positions.get(*index as usize) else {
                        ok = false;
                        break;
                    };
                    let world = caster
                        .model
                        .transform_point3(Vec3::new(local[0], local[1], local[2]));
                    let (u, v, s) = view.project(world);
                    p[slot] = (u * view.res as f32, v * view.res as f32, s);
                }
                if !ok {
                    continue;
                }
                self.raster(p);
            }
        }
        self.finish_variance();
    }

    /// 一个三角形写进深度图：重心坐标扫 texel，同时维护最近深度与一阶/二阶矩。
    ///
    /// 入参是**贴图空间的像素坐标 + 沿光线深度**（`build` 已经投过一遍）。
    pub fn raster(&mut self, p: [(f32, f32, f32); 3]) {
        let res = self.view.res as f32;
        let mut p = p;
        let mut area0 = (p[1].0 - p[0].0) * (p[2].1 - p[0].1)
            - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
        // 投射体没有「正面」：光从哪边来，屏幕绕向就翻一次。绕向为负时把后两个顶点互换，
        // 让重心坐标恒为正——否则整张图一个 texel 都写不进去（阴影贴图看起来「什么都没有」）。
        if area0 < 0.0 {
            p.swap(1, 2);
            area0 = -area0;
        }
        let [(x0, y0, s0), (x1, y1, s1), (x2, y2, s2)] = p;
        let area = area0;
        if !area.is_finite() || area.abs() < 1e-9 {
            return;
        }
        let inv = 1.0 / area;
        let bx0 = x0.min(x1).min(x2).floor().max(0.0);
        let bx1 = x0.max(x1).max(x2).ceil().min(res - 1.0);
        let by0 = y0.min(y1).min(y2).floor().max(0.0);
        let by1 = y0.max(y1).max(y2).ceil().min(res - 1.0);
        if bx0 > bx1 || by0 > by1 {
            return;
        }
        let side = res as usize;
        for ty in by0 as usize..=by1 as usize {
            let py = ty as f32 + 0.5;
            for tx in bx0 as usize..=bx1 as usize {
                let px = tx as f32 + 0.5;
                let w0 = ((x1 - px) * (y2 - py) - (x2 - px) * (y1 - py)) * inv;
                if w0 < 0.0 {
                    continue;
                }
                let w1 = ((x2 - px) * (y0 - py) - (x0 - px) * (y2 - py)) * inv;
                if w1 < 0.0 {
                    continue;
                }
                let w2 = 1.0 - w0 - w1;
                if w2 < 0.0 {
                    continue;
                }
                let s = w0 * s0 + w1 * s1 + w2 * s2;
                if !s.is_finite() {
                    continue;
                }
                let index = ty * side + tx;
                if s < self.min_s[index] {
                    self.min_s[index] = s;
                }
                self.sum_s[index] += s;
                self.sum_s2[index] += s * s;
                self.count[index] += 1.0;
            }
        }
    }

    /// 矩 → 均值/方差，再做一次 3×3 覆盖数加权模糊（`Variance` 的半影宽度全靠这一步）。
    pub fn finish_variance(&mut self) {
        let res = self.view.res as usize;
        for index in 0..self.min_s.len() {
            let n = self.count[index];
            if n > 0.0 {
                self.mean1[index] = self.sum_s[index] / n;
                self.mean2[index] = self.sum_s2[index] / n;
            } else {
                self.mean1[index] = f32::INFINITY;
                self.mean2[index] = 0.0;
            }
        }
        // 模糊：只统计有覆盖的邻居，权重用覆盖数——空 texel 不能把均值拉成 NaN。
        let mut out1 = vec![f32::INFINITY; self.mean1.len()];
        let mut out2 = vec![0.0; self.mean2.len()];
        for ty in 0..res {
            for tx in 0..res {
                let mut wsum = 0.0f32;
                let mut m1 = 0.0f32;
                let mut m2 = 0.0f32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let x = tx as i32 + dx;
                        let y = ty as i32 + dy;
                        if x < 0 || y < 0 || x >= res as i32 || y >= res as i32 {
                            continue;
                        }
                        let index = y as usize * res + x as usize;
                        let w = self.count[index];
                        if w <= 0.0 {
                            continue;
                        }
                        wsum += w;
                        m1 += self.mean1[index] * w;
                        m2 += self.mean2[index] * w;
                    }
                }
                let index = ty * res + tx;
                if wsum > 0.0 {
                    out1[index] = m1 / wsum;
                    out2[index] = m2 / wsum;
                }
            }
        }
        self.mean1 = out1;
        self.mean2 = out2;
    }

    /// 覆盖率：`1` = 这条光线干净（受光），`0` = 完全被挡住。
    ///
    /// `bias` 是深度比较的容差（米，世界单位）：接收面自己也要落进深度图，
    /// 不给容差会把「自己」判成遮挡物（shadow acne）。
    pub fn lit(&self, coverage: Coverage, bias: f32, p: Vec3) -> f32 {
        let (u, v, s) = self.view.project(p);
        // 接收点在深度图覆盖范围之外：当作「没信息」，按受光处理（真实实现里是视锥外采样）。
        if s.abs() > self.view.depth_half {
            return 1.0;
        }
        let Some(index) = self.view.texel(u, v) else {
            return 1.0;
        };
        match coverage {
            Coverage::Hard => self.hard(index, s, bias),
            Coverage::Pcf => {
                let res = self.view.res as i32;
                let tx = (u * self.view.res as f32) as i32;
                let ty = (v * self.view.res as f32) as i32;
                let mut sum = 0.0f32;
                let mut taps = 0.0f32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let x = tx + dx;
                        let y = ty + dy;
                        if x < 0 || y < 0 || x >= res || y >= res {
                            continue;
                        }
                        sum += self.hard((y * res + x) as usize, s, bias);
                        taps += 1.0;
                    }
                }
                sum / taps.max(1.0)
            }
            Coverage::Variance => self.chebyshev(index, s, bias),
        }
    }

    /// 单次比较：遮挡深度比接收点更靠近光源（差超过 `bias`）就是在阴影里。
    fn hard(&self, index: usize, s: f32, bias: f32) -> f32 {
        if self.min_s[index] + bias < s {
            0.0
        } else {
            1.0
        }
    }

    /// 切比雪夫不等式：`P(d > 遮挡深度)` 的估计就是受光比例。
    fn chebyshev(&self, index: usize, s: f32, bias: f32) -> f32 {
        let m1 = self.mean1[index];
        if !m1.is_finite() {
            return 1.0;
        }
        let d = s - bias;
        if d <= m1 {
            return 1.0;
        }
        let variance = (self.mean2[index] - m1 * m1).max(1e-6);
        let delta = d - m1;
        let p = variance / (variance + delta * delta);
        p.clamp(0.0, 1.0)
    }
}

/// 1~N 张阴影图 + 级联选择：`split > 0` 且图多于一张时，按接收点到框心的 XZ 距离选图。
///
/// 单图方案（`specs` 一张、`split = 0`）和级联方案（`specs` 两张、`split > 0`）共用
/// 同一份入口，调用方只换参数。
#[derive(Clone, Debug)]
pub struct ShadowMaps {
    maps: Vec<ShadowMap>,
    center: Vec3,
    depth_half: f32,
    bias: f32,
    coverage: Coverage,
    split: f32,
}

impl ShadowMaps {
    /// 空集合：一张图都没有，`lit` 一律返回受光。
    pub fn new(center: Vec3, depth_half: f32, bias: f32) -> Self {
        Self {
            maps: Vec::new(),
            center,
            depth_half,
            bias,
            coverage: Coverage::Hard,
            split: 0.0,
        }
    }

    /// 已建图张数。
    pub fn len(&self) -> usize {
        self.maps.len()
    }

    /// 是否一张图都没有。
    pub fn is_empty(&self) -> bool {
        self.maps.is_empty()
    }

    /// 丢掉所有图（切回几何族时释放缓冲，不留一座看不见的显存/内存）。
    pub fn clear(&mut self) {
        self.maps.clear();
    }

    /// 第一张图的光源空间框（贴片生成要用它把 texel 反投到接收面）。
    pub fn first_view(&self) -> Option<&LightView> {
        self.maps.first().map(ShadowMap::view)
    }

    /// 某点该查哪张图的光源空间框（级联按 XZ 距离选；单图方案恒为第一张）。
    pub fn view_for(&self, p: Vec3) -> Option<&LightView> {
        self.pick(p).map(ShadowMap::view)
    }

    /// 重建全部图：按 `specs` 建/复用缓冲，重新光栅化，并把口径与级联半径记下来。
    ///
    /// 参数：`dir_toward_light` 指向光源的单位向量；`specs` 每张图的覆盖半径与分辨率
    /// （张数变了才重建缓冲）；`coverage` 覆盖率口径；`split` 级联切换半径（米，
    /// `0` = 不分级）；`casters` 本帧的投射体。
    pub fn rebuild(
        &mut self,
        dir_toward_light: Vec3,
        specs: &[MapSpec],
        coverage: Coverage,
        split: f32,
        casters: &[ShadowCaster<'_>],
    ) {
        self.coverage = coverage;
        self.split = split;
        if self.maps.len() != specs.len() {
            self.maps = specs
                .iter()
                .map(|spec| {
                    ShadowMap::new(LightView::new(
                        dir_toward_light,
                        self.center,
                        spec.half,
                        self.depth_half,
                        spec.res,
                    ))
                })
                .collect();
        }
        for (map, spec) in self.maps.iter_mut().zip(specs.iter()) {
            map.set_view(LightView::new(
                dir_toward_light,
                self.center,
                spec.half,
                self.depth_half,
                spec.res,
            ));
            map.build(casters);
        }
    }

    /// 按级联规则挑图。
    fn pick(&self, p: Vec3) -> Option<&ShadowMap> {
        if self.split > 0.0 && self.maps.len() > 1 {
            let d = Vec3::new(p.x - self.center.x, 0.0, p.z - self.center.z).length();
            if d <= self.split {
                self.maps.first()
            } else {
                self.maps.get(1).or_else(|| self.maps.first())
            }
        } else {
            self.maps.first()
        }
    }

    /// 覆盖率（`1` = 受光）。没有图时一律受光，调用方不必先判空。
    pub fn lit(&self, p: Vec3) -> f32 {
        self.pick(p)
            .map(|map| map.lit(self.coverage, self.bias, p))
            .unwrap_or(1.0)
    }
}

// ── 覆盖率 → 地面贴片 ───────────────────────────────────────────────────────

/// 一档覆盖率的贴片网格：所有落在这一档的 texel 拼成一块，一次 draw call 画完。
#[derive(Clone, Debug, Default)]
pub struct Decal {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl Decal {
    /// 清空（容量留着，逐帧复用）。
    pub fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        self.indices.clear();
    }

    /// 三角形数。
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// 是否一个四边形都没有。
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }

    pub fn normals(&self) -> &[[f32; 3]] {
        &self.normals
    }

    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// 追加一个贴地四边形（四个角按 texel 中心外扩 [`QUAD_OVERLAP`] texel，避免相邻贴片留缝）。
    pub fn push_quad(&mut self, corners: [Vec3; 4]) {
        let base = self.positions.len() as u32;
        for corner in corners {
            self.positions.push(corner.to_array());
            self.normals.push([0.0, 1.0, 0.0]);
        }
        self.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// 按覆盖率分档的一叠贴片：`levels` 档，下标 `0` 是最浅一档。
#[derive(Clone, Debug)]
pub struct DecalSet {
    levels: Vec<Decal>,
}

impl DecalSet {
    /// 建 `levels` 档（`0` 按 `1` 处理）。
    pub fn new(levels: usize) -> Self {
        let levels = levels.max(1);
        Self {
            levels: (0..levels).map(|_| Decal::default()).collect(),
        }
    }

    /// 档数。
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    /// 是否一档都没有画东西。
    pub fn is_empty(&self) -> bool {
        self.levels.iter().all(Decal::is_empty)
    }

    /// 按档取贴片（浅 → 深）。
    pub fn levels(&self) -> &[Decal] {
        &self.levels
    }

    /// 本帧贴片三角形总数。
    pub fn triangle_count(&self) -> usize {
        self.levels.iter().map(Decal::triangle_count).sum()
    }

    /// 清空所有档。
    pub fn clear(&mut self) {
        for decal in &mut self.levels {
            decal.clear();
        }
    }

    /// 逐 texel 求覆盖率、量化成档、拼四边形。
    ///
    /// 每个 texel 的接收点 = 该 texel 的光线打在 `z = plane_z` 上的点：正交光源下就是它的
    /// 投影，于是贴片的疏密天然等于深度图分辨率，硬阴影的 texel 阶梯原样可见。
    ///
    /// 参数：`maps` 本帧的阴影图（只取第一张的框；级联的选图在 `maps.lit` 里做）；
    /// `plane_z` 接收面高度；`extent` 接收面半边长（米，`|x|`、`|y|` 都按它裁）。
    pub fn rebuild(&mut self, maps: &ShadowMaps, plane_z: f32, extent: f32) {
        self.clear();
        let Some(view) = maps.first_view().copied() else {
            return;
        };
        let res = view.res();
        let levels = self.levels.len();
        let step = 1.0 / res as f32;
        let half_texel = QUAD_OVERLAP * step;
        for ty in 0..res {
            for tx in 0..res {
                let u = (tx as f32 + 0.5) * step;
                let v = (ty as f32 + 0.5) * step;
                let Some(center) = view.ground_point(u, v, plane_z) else {
                    continue;
                };
                // 接收面之外不铺（贴片只属于这块地面）。
                if center.x.abs() > extent || center.y.abs() > extent {
                    continue;
                }
                let coverage = 1.0 - maps.lit(center);
                if coverage <= 0.5 / levels as f32 {
                    continue;
                }
                let level = ((coverage * levels as f32).ceil() as usize).clamp(1, levels);
                let mut quad = [Vec3::ZERO; 4];
                let mut ok = true;
                for (slot, (uu, vv)) in [
                    (u - half_texel, v + half_texel),
                    (u + half_texel, v + half_texel),
                    (u + half_texel, v - half_texel),
                    (u - half_texel, v - half_texel),
                ]
                .into_iter()
                .enumerate()
                {
                    match view.ground_point(uu.clamp(0.0, 1.0), vv.clamp(0.0, 1.0), plane_z) {
                        Some(p) => quad[slot] = p,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    continue;
                }
                // `level` 越大越深；下标 0 留给「最浅一档」，所以减一。
                self.levels[level - 1].push_quad(quad);
            }
        }
    }
}

// ── 几何族：平面投影 + 分层半影 ──────────────────────────────────────────────

/// 一层投影阴影：一份「被投到接收面上」的顶点 + 深浅与抬升。
///
/// 长度在构造时就定死（= 所有投射体的顶点数之和），之后只改写内容、不重新分配。
#[derive(Clone, Debug, Default)]
pub struct PlanarLayer {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
    tone: f32,
    lift: f32,
    valid: bool,
}

impl PlanarLayer {
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }

    pub fn normals(&self) -> &[[f32; 3]] {
        &self.normals
    }

    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// 深浅：`0` = 最外圈（最浅的一层），`1` = 正对光源的一层（最深）。
    ///
    /// 本模块不选颜色——调用方在自己的「最浅」「最深」两个色之间按它插值。
    pub fn tone(&self) -> f32 {
        self.tone
    }

    /// 本层的抬升后世界 `z`（接收面高度 `plane_z` 加上层间抬升）：同深度的层会互相压制，
    /// 越晚画的层必须越高。注意世界 `+Z` 向上（`11` §一），不是旧文档写的 `y`。
    pub fn lift(&self) -> f32 {
        self.lift
    }

    /// 本层这一帧是否成立（光几乎平行接收面时投不出落地阴影）。
    pub fn is_valid(&self) -> bool {
        self.valid
    }

    /// 三角形数。
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// 平面投影阴影（含分层半影）：把投射体顶点沿光线压到一块水平接收面上。
///
/// 层 `i` 的抖动角从太阳视半径线性收到 `0`（最外圈先画、最浅；最后一层正对光源、最深），
/// 方位走黄金角。单层就是「平面投影」，多层就是「分层半影」。
#[derive(Clone, Debug)]
pub struct PlanarShadow {
    layers: Vec<PlanarLayer>,
    plane_z: f32,
}

impl PlanarShadow {
    /// 按投射体顶点总数预分配每一层。
    ///
    /// 参数：`casters` 本帧的投射体（只用来定缓冲尺寸与索引）；`layers` 层数（含最内层）；
    /// `plane_z` 接收面高度；`lift_step` 层间抬升步长（米）。
    pub fn new(casters: &[ShadowCaster<'_>], layers: usize, plane_z: f32, lift_step: f32) -> Self {
        let total: usize = casters.iter().map(|c| c.mesh.positions.len()).sum();
        let mut out = Vec::with_capacity(layers);
        for i in 0..layers {
            let mut indices = Vec::new();
            let mut offset = 0u32;
            for caster in casters {
                indices.extend(caster.mesh.indices.iter().map(|index| index + offset));
                offset += caster.mesh.positions.len() as u32;
            }
            out.push(PlanarLayer {
                positions: vec![[0.0; 3]; total],
                // 几何族不吃光照，法线只求「存在且有限」——给个朝上的常量就够（`11` §一：上是 `+Z`）。
                normals: vec![[0.0, 0.0, 1.0]; total],
                indices,
                tone: 0.0,
                lift: plane_z + lift_step * (i + 1) as f32,
                valid: false,
            });
        }
        Self {
            layers: out,
            plane_z,
        }
    }

    /// 层数。
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    /// 是否一层都没有。
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// 按层取（浅 → 深）。
    pub fn layers(&self) -> &[PlanarLayer] {
        &self.layers
    }

    /// 前 `active` 层的三角形总数（只数本帧成立的那些）。
    pub fn triangle_count(&self, active: usize) -> usize {
        self.layers
            .iter()
            .take(active.min(self.layers.len()))
            .filter(|layer| layer.valid)
            .map(PlanarLayer::triangle_count)
            .sum()
    }

    /// 重算前 `active` 层：沿光线方向把每个投射体顶点打到 `z = plane_z`。
    ///
    /// 参数：`dir_toward_light` 指向光源的单位向量；`sun_radius` 太阳视半径（弧度），
    /// 决定半影最外圈与最内层的夹角；`active` 本帧要几层（`>= layers` 时全算）。
    pub fn rebuild(
        &mut self,
        dir_toward_light: Vec3,
        sun_radius: f32,
        active: usize,
        casters: &[ShadowCaster<'_>],
    ) {
        let active = active.min(self.layers.len());
        if active == 0 {
            return;
        }
        let plane_z = self.plane_z;
        let (u, v) = jitter_basis(dir_toward_light);
        for (i, layer) in self.layers.iter_mut().take(active).enumerate() {
            let t = if active <= 1 {
                1.0
            } else {
                i as f32 / (active - 1) as f32
            };
            let angle = sun_radius * (1.0 - t);
            let light = jitter(dir_toward_light, u, v, angle, i as f32 * GOLDEN_ANGLE);
            // 光线的**行进**方向：从光源射向接收面，与「指向光源」相反。
            let travel = -light;

            layer.tone = t;
            let mut written = 0usize;
            // 投影点落在 `z = plane_z` 平面后，再沿世界 +Z 抬到本层高度（`lift`）：
            // 不抬的话各层与承接面同深度，会被深度测试整层剔掉（`11` §一：+Z 向上）。
            let layer_z = layer.lift;
            // 方向与符号约定：`11` §一 `+Z` 是上方向，所以 `travel.z < 0` 才表示光真的朝下打到
            // `z = plane_z` 上；若哪天 `dir` 被误当成传播方向传进来，`travel.z` 会变正、整层作废——最早的报警点。
            let valid = travel.z < -1e-3;
            for caster in casters {
                for local in caster.mesh.positions {
                    let world = caster
                        .model
                        .transform_point3(Vec3::new(local[0], local[1], local[2]));
                    // 光几乎平行接收面时投影点会飞到无穷远：这一层整层作废，不留半个多边形。
                    if valid {
                        match project_onto_plane(world, travel, plane_z) {
                            Some(flat) if flat.is_finite() => {
                                layer.positions[written] = [flat.x, flat.y, layer_z];
                            }
                            // 退化顶点（正好落在接收面上 → 交点为 t≈0，或光线几乎平行面）：
                            // 取竖向落点顶上。**一个顶点退化不该让整层阴影消失**（原先是整层作废，
                            // 球底与地面相切时半影整层不见，几何族等于没画）。
                            _ => {
                                layer.positions[written] = [world.x, world.y, layer_z];
                            }
                        }
                    }
                    written += 1;
                }
            }
            layer.valid = valid && written == layer.positions.len();
        }
        // `active` 之外的层保留的是上一帧的几何：必须显式作废，
        // 否则 `layers()` 遍历全部层时会把旧阴影当成本帧结果画出来。
        for layer in self.layers.iter_mut().skip(active) {
            layer.valid = false;
        }
    }
}

/// 把世界点沿光线行进方向打到 `z = plane_z` 上。
///
/// 这就是 `core::math` 的「射线 × 平面」：接收面是 `Plane::from_point_normal`，光线是 `Ray`。
/// 本模块不另写一份交点公式（「同一换算只允许一处实现」）。
// 方向与符号约定：`travel` 是**行进**方向（`−L`），函数内只接受朝下的光线（`travel.z < 0`），
// 因为接收面法线固定为 `+Z`（`11` §一）；这里不再取负，取负的职责在 `rebuild` 那一行。
fn project_onto_plane(p: Vec3, travel: Vec3, plane_z: f32) -> Option<Vec3> {
    if travel.z >= -1e-3 {
        return None;
    }
    let plane = Plane::from_point_normal(Vec3::new(0.0, 0.0, plane_z), Vec3::Z);
    let t = Ray::new(p, travel).intersects_plane(&plane)?;
    Some(p + travel * t)
}

/// 抖动基底：垂直于 `light` 的一对单位向量，用来把光方向在锥面内转一个小角度。
fn jitter_basis(light: Vec3) -> (Vec3, Vec3) {
    let up = if light.z.abs() > 0.95 { Vec3::X } else { Vec3::Z };
    let u = light.cross(up).try_normalized().unwrap_or(Vec3::X);
    let v = light.cross(u).try_normalized().unwrap_or(Vec3::Z);
    (u, v)
}

/// 把「指向光源」的方向在锥面内转 `angle` 弧度、方位 `phi`。
fn jitter(light: Vec3, u: Vec3, v: Vec3, angle: f32, phi: f32) -> Vec3 {
    if angle <= 0.0 {
        return light;
    }
    let (sin, cos) = angle.sin_cos();
    (light * cos + (u * phi.cos() + v * phi.sin()) * sin)
        .try_normalized()
        .unwrap_or(light)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 造一份「位置 + 法线 + 索引」，法线一律朝上（本模块不吃光照，法线只求有限）。
    fn quad(
        positions: Vec<[f32; 3]>,
        indices: Vec<u32>,
    ) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>) {
        let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
        (positions, normals, indices)
    }

    fn caster<'a>(mesh: MeshView<'a>, model: Mat4) -> ShadowCaster<'a> {
        ShadowCaster::new(mesh, model)
    }

    /// 一盏从 `+Z` 垂直打下来的太阳（`11` §一：世界上方向是 `+Z`）。
    fn sun() -> Vec3 {
        Vec3::Z
    }

    #[test]
    fn light_view_projects_center_to_half_and_round_trips() {
        let view = LightView::new(sun(), Vec3::new(0.0, 0.0, 0.0), 4.0, 8.0, 64);
        let (u, v, s) = view.project(Vec3::ZERO);
        assert!((u - 0.5).abs() < 1e-6 && (v - 0.5).abs() < 1e-6);
        assert!(s.abs() < 1e-6, "框心处沿光线深度应为 0");
        // 贴图坐标 → 接收面 → 再投影，回到同一对 uv。
        let p = view.ground_point(u, v, 0.0).unwrap();
        let (u2, v2, _) = view.project(p);
        assert!((u2 - u).abs() < 1e-5 && (v2 - v).abs() < 1e-5);
    }

    #[test]
    fn empty_map_lights_everything_and_a_blocker_shades() {
        let mut maps = ShadowMaps::new(Vec3::ZERO, 8.0, 0.01);
        maps.rebuild(
            sun(),
            &[MapSpec::new(4.0, 32)],
            Coverage::Hard,
            0.0,
            &[],
        );
        let p = Vec3::new(0.2, 0.0, 0.1);
        assert_eq!(maps.lit(p), 1.0, "没有投射体时该点必须受光");

        // 在接收点正上方放一块 2×2 的遮挡板：同一束光上有东西 → 变暗。
        let blocker_positions = vec![
            [-1.0, -1.0, 2.0],
            [1.0, -1.0, 2.0],
            [-1.0, 1.0, 2.0],
            [1.0, 1.0, 2.0],
        ];
        let (pos, nrm, idx) = quad(blocker_positions, vec![0, 2, 1, 1, 2, 3]);
        let view = MeshView::new(&pos, &nrm, &idx);
        let casters = [caster(view, Mat4::IDENTITY)];
        maps.rebuild(
            sun(),
            &[MapSpec::new(4.0, 32)],
            Coverage::Hard,
            0.0,
            &casters,
        );
        assert_eq!(maps.lit(p), 0.0, "正下方的点必须落在阴影里");
        assert_eq!(maps.lit(Vec3::new(3.5, 0.0, 3.5)), 1.0, "遮挡板之外仍受光");
    }

    #[test]
    fn cascade_picks_the_near_map_inside_the_split() {
        let mut maps = ShadowMaps::new(Vec3::ZERO, 8.0, 0.01);
        let specs = [MapSpec::new(4.0, 32), MapSpec::new(12.0, 16)];
        maps.rebuild(sun(), &specs, Coverage::Pcf, 3.0, &[]);
        assert_eq!(maps.len(), 2);
        let near = maps.view_for(Vec3::new(1.0, 0.0, 0.0)).copied().unwrap();
        let far = maps.view_for(Vec3::new(9.0, 0.0, 0.0)).copied().unwrap();
        assert!((near.half() - 4.0).abs() < 1e-6, "切分半径内该用近图");
        assert!((far.half() - 12.0).abs() < 1e-6, "切分半径外该用远图");
    }

    #[test]
    fn planar_layers_project_a_point_onto_the_plane() {
        let positions = vec![[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
        let (pos, nrm, idx) = quad(positions, vec![0, 1, 2]);
        let view = MeshView::new(&pos, &nrm, &idx);
        let casters = [caster(view, Mat4::IDENTITY)];

        let mut planar = PlanarShadow::new(&casters, 1, 0.0, 0.001);
        planar.rebuild(sun(), 0.0, 1, &casters);
        let layer = &planar.layers()[0];
        assert!(layer.is_valid(), "垂直光线下这一层该成立");
        assert!((layer.tone() - 1.0).abs() < 1e-6, "单层就是最深层");
        for flat in layer.positions() {
            assert!(
                (flat[2] - 0.001).abs() < 1e-6,
                "顶点必须压到 z = 0 后再沿 +Z 抬到本层高度（0.001），实际 {}",
                flat[2]
            );
        }
    }

    #[test]
    fn planar_rebuild_invalidates_layers_past_active() {
        let positions = vec![[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
        let (pos, nrm, idx) = quad(positions, vec![0, 1, 2]);
        let view = MeshView::new(&pos, &nrm, &idx);
        let casters = [caster(view, Mat4::IDENTITY)];
        let mut planar = PlanarShadow::new(&casters, 4, 0.0, 0.001);
        planar.rebuild(sun(), 0.0, 4, &casters);
        assert!(planar.layers().iter().all(|l| l.is_valid()));
        // 只算前两层：后两层必须作废，不能留下上一轮的有效几何。
        planar.rebuild(sun(), 0.0, 2, &casters);
        assert!(planar.layers()[..2].iter().all(|l| l.is_valid()));
        assert!(planar.layers()[2..].iter().all(|l| !l.is_valid()));
    }

    #[test]
    fn planar_layers_are_invalid_when_light_is_parallel_to_the_plane() {
        let positions = vec![[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
        let (pos, nrm, idx) = quad(positions, vec![0, 1, 2]);
        let view = MeshView::new(&pos, &nrm, &idx);
        let casters = [caster(view, Mat4::IDENTITY)];
        let mut planar = PlanarShadow::new(&casters, 2, 0.0, 0.001);
        // 光线几乎平行于接收面：投不出落地阴影，整层作废。
        planar.rebuild(Vec3::X, 0.0, 2, &casters);
        assert!(planar.layers().iter().all(|l| !l.is_valid()));
        assert_eq!(planar.triangle_count(2), 0, "作废的层不报三角形");
    }

    #[test]
    fn decals_quantize_coverage_into_levels() {
        let blocker_positions = vec![
            [-1.0, -1.0, 2.0],
            [1.0, -1.0, 2.0],
            [-1.0, 1.0, 2.0],
            [1.0, 1.0, 2.0],
        ];
        let (pos, nrm, idx) = quad(blocker_positions, vec![0, 2, 1, 1, 2, 3]);
        let view = MeshView::new(&pos, &nrm, &idx);
        let casters = [caster(view, Mat4::IDENTITY)];
        let mut maps = ShadowMaps::new(Vec3::ZERO, 8.0, 0.01);
        maps.rebuild(sun(), &[MapSpec::new(4.0, 32)], Coverage::Hard, 0.0, &casters);

        let mut decals = DecalSet::new(4);
        decals.rebuild(&maps, 0.0, 4.0);
        // 硬阴影只有「全挡 / 全亮」两种覆盖率 → 只该有最深的一档有贴片。
        assert!(decals.levels()[3].triangle_count() > 0, "最深一档该有贴片");
        assert!(decals.levels()[0].is_empty(), "没有中间覆盖率时浅档为空");
        assert!(decals.triangle_count() > 0);
    }

    #[test]
    fn clearing_maps_makes_everything_lit_again() {
        let mut maps = ShadowMaps::new(Vec3::ZERO, 8.0, 0.01);
        maps.rebuild(sun(), &[MapSpec::new(4.0, 16)], Coverage::Variance, 0.0, &[]);
        assert!(!maps.is_empty());
        maps.clear();
        assert!(maps.is_empty());
        assert!(maps.first_view().is_none());
        assert_eq!(maps.lit(Vec3::new(1.0, 0.0, 1.0)), 1.0);
    }

    /// 档色：全受光是 `SHADOW_LIT`、全遮挡是 `SHADOW_FLOOR`，中间单调。
    #[test]
    fn coverage_tone_spans_floor_to_lit() {
        assert!((coverage_tone(0.0) - SHADOW_LIT).abs() < 1e-6);
        assert!((coverage_tone(1.0) - SHADOW_FLOOR).abs() < 1e-6);
        assert!(coverage_tone(f32::NAN) == SHADOW_FLOOR, "坏值按全遮挡");
        assert!(coverage_tone(0.25) > coverage_tone(0.75), "覆盖率越高越暗");
        assert!(coverage_tone(-1.0) <= SHADOW_LIT && coverage_tone(9.0) >= SHADOW_FLOOR);
    }

    /// 档位档色：0 号档最浅、末档最深，且与 `coverage_tone` 同口径。
    #[test]
    fn level_tone_is_monotonic_and_matches_coverage() {
        let (levels, first, last) = (6, level_tone(0, 6), level_tone(5, 6));
        assert!(first > last, "0 号档必须比末档亮");
        assert!((last - coverage_tone(5.5 / 6.0)).abs() < 1e-6);
        let mut prev = first;
        for k in 1..levels {
            let cur = level_tone(k, 6);
            assert!(cur < prev, "第 {k} 档必须比上一档暗");
            prev = cur;
        }
    }

    /// 光照贴图档色：最暗 0.06、最亮 1.00。
    #[test]
    fn lightmap_tone_spans_floor_to_white() {
        assert!((lightmap_tone(0, 8) - LIGHTMAP_FLOOR).abs() < 1e-6);
        assert!((lightmap_tone(7, 8) - 1.0).abs() < 1e-6);
        assert!(lightmap_tone(3, 8) < lightmap_tone(4, 8), "档越高越亮");
        assert!((lightmap_tone(0, 1) - LIGHTMAP_FLOOR).abs() < 1e-6, "单档不除零");
    }
}
