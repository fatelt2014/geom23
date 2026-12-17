// USD 符合性待核：未过契约 §21 三闸
//! 是什么：阴影贴图族：几何投影与深度图贴片两族算法。**每个小类一套独立参数 + 一份独立缓存**。
//! 参数和返回：MapPass::new/family/set_family/params/set_param/draw/stats；
//!   PlanarParams/HardParams/PcfParams/VarianceParams 各自的 rows/set。
//! 一般用法：面板切到「阴影贴图」时交给 `Pass::under`；改参数只作废本族缓存。
//! 用在案例：3D 案例 的「阴影贴图」档
//! 公式：一律以 `00_doc/00_必读/03_geom23 USD 规范.md` §5.2–5.7 为准（本文件只把参数递进 toolkit，不写第二份公式）
//! 符号：`L` 指向光源、传播方向 = `-L`（见 `00_doc/00_必读/03_geom23 USD 规范.md §27`）；`n` 承接面法线；`p0` 面上一点
//! 核心思想：一族一个 `XxxParams` + 一族一个缓存体；四族并存、互不共享字段、互不作废对方缓存

use geom23_3d::render::shadow::{
    Coverage, DecalSet, MapSpec, PlanarShadow, ShadowCaster, ShadowMaps, coverage_tone,
    level_tone,
};
use geom23_core::math::{Mat4, Quat, Vec3};
use geom23_render::soft::MeshView;

use geom23_engine::renderer::pass::{Body, Input, Layer, Param};

// 档色常量只在 toolkit 定义一份：`raster/mod.rs` 不再反推亮度区间（那层归一已删），
// 所以这里也不重导出——要用就走 `geom23_3d::render::shadow::`。

/// 几何族层数上限是常量，不做滑条。
const MAX_LAYERS: usize = 8;

/// 阴影贴图的小类（面板按钮组，无标题）。每支算法口径独立，参数也独立。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapFamily {
    /// 几何族：把投射体沿光线压到承接面，多层叠出半影。
    Planar,
    /// 贴图族 · 硬边：单次深度比较，texel 阶梯可见。
    Hard,
    /// 贴图族 · PCF：3×3 邻域均值，边缘软一档。
    Pcf,
    /// 贴图族 · 方差：切比雪夫矩，自带软边但会漏光。
    Variance,
}

impl MapFamily {
    pub const ALL: [MapFamily; 4] = [
        MapFamily::Planar,
        MapFamily::Hard,
        MapFamily::Pcf,
        MapFamily::Variance,
    ];

    pub fn key(self) -> &'static str {
        match self {
            MapFamily::Planar => "planar",
            MapFamily::Hard => "hard",
            MapFamily::Pcf => "pcf",
            MapFamily::Variance => "variance",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MapFamily::Planar => "几何投影",
            MapFamily::Hard => "硬边贴图",
            MapFamily::Pcf => "PCF 软边",
            MapFamily::Variance => "方差贴图",
        }
    }

    /// 从 `GEOM23_SUB` / 命令行解析。
    pub fn from_key(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.key() == text)
    }
}

/// 「一族一套参数」的生成器：**一张表同时产出滑条行与写回分支**，两边不可能漂移。
///
/// 用法见下方四个 `XxxParams`；`$min`/`$max` 就是面板量程，写回时同源 `clamp`。
macro_rules! family_params {
    ($ty:ident { $($field:ident : $key:literal, $label:literal, $min:expr, $max:expr, $unit:literal;)* }) => {
        impl $ty {
            /// 本族的滑条行（顺序即画面顺序）。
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

            /// 写回一行；`false` = 这个 key 不属于本族（不吞、不猜）。
            pub fn set(&mut self, key: &str, value: f32) -> bool {
                match key {
                    $( $key => { self.$field = value.clamp($min, $max); true } )*
                    _ => false,
                }
            }
        }
    };
}

// ── ① 几何投影：3 个参数 ────────────────────────────────────────────────────

/// 几何投影的参数（半影半径 / 层数 / 层间抬升）——只属于这一族。
#[derive(Clone, Copy, Debug)]
pub struct PlanarParams {
    /// 太阳视半径（度）：最外层张角。
    pub radius: f32,
    /// 层数（1..=8）。
    pub layers: f32,
    /// 层间抬升（米）。
    pub lift: f32,
}

impl Default for PlanarParams {
    fn default() -> Self {
        Self {
            radius: 9.0,
            layers: 8.0,
            lift: 0.0006,
        }
    }
}

family_params! {
    PlanarParams {
        radius: "planar_radius", "半影半径", 1.0, 20.0, "°";
        layers: "planar_layers", "层数", 1.0, 8.0, "";
        lift:   "planar_lift",   "层间抬升", 0.0, 0.004, "m";
    }
}

impl PlanarParams {
    fn layers_usize(&self) -> usize {
        (self.layers.round().max(1.0) as usize).min(MAX_LAYERS)
    }
}

// ── ②③④ 贴图族：三套参数，各 5/6/7 个 ─────────────────────────────────────

/// 贴图族的公共口径：本族自己报「读哪几个字段」，缓存体只认这组取值。
trait MapParams: Copy {
    fn res(&self) -> f32;
    fn half(&self) -> f32;
    fn depth(&self) -> f32;
    /// 已经乘过本族修正（方差族的 `bleed`）的深度偏移。
    fn bias(&self) -> f32;
    fn decal(&self) -> f32;
    fn levels(&self) -> f32;
    fn coverage() -> Coverage;
}

/// 硬边贴图的参数：没有档数（档数恒 2，是常量）。
#[derive(Clone, Copy, Debug)]
pub struct HardParams {
    pub res: f32,
    pub half: f32,
    pub depth: f32,
    pub bias: f32,
    pub decal: f32,
}

impl Default for HardParams {
    fn default() -> Self {
        Self {
            res: 128.0,
            half: 8.0,
            depth: 6.0,
            bias: 0.01,
            decal: 0.0015,
        }
    }
}

family_params! {
    HardParams {
        res:   "hard_res",   "贴图分辨率", 16.0, 512.0, "";
        half:  "hard_half",  "覆盖半宽", 2.0, 20.0, "m";
        depth: "hard_depth", "深度半宽", 1.0, 20.0, "m";
        bias:  "hard_bias",  "深度偏移", 0.0, 0.05, "";
        decal: "hard_decal", "贴片抬升", 0.0, 0.006, "m";
    }
}

impl MapParams for HardParams {
    fn res(&self) -> f32 {
        self.res
    }
    fn half(&self) -> f32 {
        self.half
    }
    fn depth(&self) -> f32 {
        self.depth
    }
    fn bias(&self) -> f32 {
        self.bias
    }
    fn decal(&self) -> f32 {
        self.decal
    }
    /// 硬边只有亮/暗两档：档数是**常量**，不是参数。
    fn levels(&self) -> f32 {
        2.0
    }
    fn coverage() -> Coverage {
        Coverage::Hard
    }
}

/// PCF 软边的参数。
#[derive(Clone, Copy, Debug)]
pub struct PcfParams {
    pub res: f32,
    pub half: f32,
    pub depth: f32,
    pub bias: f32,
    pub levels: f32,
    pub decal: f32,
}

impl Default for PcfParams {
    fn default() -> Self {
        Self {
            res: 128.0,
            half: 8.0,
            depth: 6.0,
            bias: 0.01,
            levels: 6.0,
            decal: 0.0015,
        }
    }
}

family_params! {
    PcfParams {
        res:    "pcf_res",    "贴图分辨率", 16.0, 512.0, "";
        half:   "pcf_half",   "覆盖半宽", 2.0, 20.0, "m";
        depth:  "pcf_depth",  "深度半宽", 1.0, 20.0, "m";
        bias:   "pcf_bias",   "深度偏移", 0.0, 0.05, "";
        levels: "pcf_levels", "贴片档数", 2.0, 8.0, "";
        decal:  "pcf_decal",  "贴片抬升", 0.0, 0.006, "m";
    }
}

impl MapParams for PcfParams {
    fn res(&self) -> f32 {
        self.res
    }
    fn half(&self) -> f32 {
        self.half
    }
    fn depth(&self) -> f32 {
        self.depth
    }
    fn bias(&self) -> f32 {
        self.bias
    }
    fn decal(&self) -> f32 {
        self.decal
    }
    fn levels(&self) -> f32 {
        self.levels
    }
    fn coverage() -> Coverage {
        Coverage::Pcf
    }
}

/// 方差贴图的参数：比 PCF 多一个漏光补偿。
#[derive(Clone, Copy, Debug)]
pub struct VarianceParams {
    pub res: f32,
    pub half: f32,
    pub depth: f32,
    pub bias: f32,
    pub levels: f32,
    pub decal: f32,
    /// 漏光补偿：乘在深度偏移上，越大越能压掉漏光（也越容易自阴影）。
    pub bleed: f32,
}

impl Default for VarianceParams {
    fn default() -> Self {
        Self {
            res: 128.0,
            half: 8.0,
            depth: 6.0,
            bias: 0.01,
            levels: 6.0,
            decal: 0.0015,
            bleed: 1.5,
        }
    }
}

family_params! {
    VarianceParams {
        res:    "var_res",    "贴图分辨率", 16.0, 512.0, "";
        half:   "var_half",   "覆盖半宽", 2.0, 20.0, "m";
        depth:  "var_depth",  "深度半宽", 1.0, 20.0, "m";
        bias:   "var_bias",   "深度偏移", 0.0, 0.05, "";
        levels: "var_levels", "贴片档数", 2.0, 8.0, "";
        decal:  "var_decal",  "贴片抬升", 0.0, 0.006, "m";
        bleed:  "var_bleed",  "漏光补偿", 0.5, 4.0, "×";
    }
}

impl MapParams for VarianceParams {
    fn res(&self) -> f32 {
        self.res
    }
    fn half(&self) -> f32 {
        self.half
    }
    fn depth(&self) -> f32 {
        self.depth
    }
    /// 方差口径的漏光靠加大深度偏移压：本族自己的 `bias × bleed`。
    fn bias(&self) -> f32 {
        self.bias * self.bleed
    }
    fn decal(&self) -> f32 {
        self.decal
    }
    fn levels(&self) -> f32 {
        self.levels
    }
    fn coverage() -> Coverage {
        Coverage::Variance
    }
}

// ── 缓存体：一族一份 ────────────────────────────────────────────────────────

/// 几何投影的缓存：一份压平几何 + 它的有效键。
struct PlanarUnit {
    params: PlanarParams,
    /// 压平几何（`PlanarShadow::new` 按构造时的顶点数定死每层容量）。
    shadow: Option<PlanarShadow>,
    /// 建缓存时的 `lift`：变了要重建缓冲。
    built_lift: f32,
    /// 建缓存时的顶点总数：加/删投射体后不重建就会写越界。
    built_verts: usize,
    /// 建缓存时的层数：改层数后不重建就会少层/留下旧层。
    built_layers: usize,
    stamp: u64,
    tris: usize,
}

impl PlanarUnit {
    fn new() -> Self {
        Self {
            params: PlanarParams::default(),
            shadow: None,
            built_lift: f32::NAN,
            built_verts: 0,
            built_layers: 0,
            stamp: u64::MAX,
            tris: 0,
        }
    }

    fn invalidate(&mut self) {
        self.stamp = u64::MAX;
    }

    fn rebuild(&mut self, input: &Input<'_>) {
        if self.stamp == input.stamp {
            return;
        }
        self.stamp = input.stamp;
        let p = self.params;
        let views: Vec<ShadowCaster<'_>> = input
            .bodies
            .iter()
            .map(|b: &Body<'_>| ShadowCaster::new(b.view, b.model))
            .collect();
        let verts: usize = input.bodies.iter().map(|b| b.view.positions.len()).sum();
        let layers = p.layers_usize();
        if self.shadow.is_none()
            || (self.built_lift - p.lift).abs() > 1e-7
            || self.built_verts != verts
            || self.built_layers != layers
        {
            self.shadow = Some(PlanarShadow::new(
                &views,
                layers,
                input.plane_z,
                p.lift,
            ));
            self.built_lift = p.lift;
            self.built_verts = verts;
            self.built_layers = layers;
        }
        if let Some(planar) = self.shadow.as_mut() {
            planar.rebuild(
                input.dir,
                p.radius.to_radians(),
                layers,
                &views,
            );
            self.tris = planar.triangle_count(planar.len());
        }
    }

    /// 本族要画的那几层（几何 + 亮度系数），**软光栅与 GPU 共用这一份**。
    fn layers(&mut self, input: &Input<'_>) -> Vec<Layer<'_>> {
        self.rebuild(input);
        let Some(planar) = self.shadow.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for layer in planar.layers() {
            if !layer.is_valid() || layer.indices().is_empty() {
                continue;
            }
            // `tone`：0 = 最浅一层，1 = 正对光源（最深）；顶点里已带抬升。
            let k = layer.tone().clamp(0.0, 1.0);
            // 基色 = 承接面基色，亮度只由本层的深淡给：
            // 最深处就是 `SHADOW_FLOOR` 倍基色，不会死黑；取色一律走 toolkit 的 `coverage_tone`。
            let brightness = coverage_tone(k);
            out.push(Layer {
                view: MeshView::new(layer.positions(), layer.normals(), layer.indices()),
                model: Mat4::IDENTITY,
                brightness,
            });
        }
        out
    }
}

/// 贴图族的缓存：一张深度图 + 一组贴片，`P` 是**本族自己的**参数集。
struct TextureUnit<P: MapParams> {
    params: P,
    maps: Option<ShadowMaps>,
    /// 建图时的 `(depth, bias)`：任一变了要重建。
    built_key: (f32, f32),
    decals: Option<DecalSet>,
    stamp: u64,
    tris: usize,
}

impl<P: MapParams> TextureUnit<P> {
    fn new(params: P) -> Self {
        Self {
            params,
            maps: None,
            built_key: (f32::NAN, f32::NAN),
            decals: None,
            stamp: u64::MAX,
            tris: 0,
        }
    }

    fn invalidate(&mut self) {
        self.stamp = u64::MAX;
    }

    fn levels_usize(&self) -> usize {
        self.params.levels().round().max(2.0) as usize
    }

    fn rebuild(&mut self, input: &Input<'_>) {
        if self.stamp == input.stamp {
            return;
        }
        self.stamp = input.stamp;
        let p = self.params;
        let views: Vec<ShadowCaster<'_>> = input
            .bodies
            .iter()
            .map(|b: &Body<'_>| ShadowCaster::new(b.view, b.model))
            .collect();

        if self.maps.is_none()
            || (self.built_key.0 - p.depth()).abs() > 1e-7
            || (self.built_key.1 - p.bias()).abs() > 1e-7
        {
            self.maps = Some(ShadowMaps::new(Vec3::ZERO, p.depth(), p.bias()));
            self.built_key = (p.depth(), p.bias());
        }
        let levels = self.levels_usize();
        if self.decals.as_ref().map(|d| d.len() != levels).unwrap_or(true) {
            self.decals = Some(DecalSet::new(levels));
        }
        // 量程就是 16–512；这里再按内存上限截断一次，
        // 是**安全阀**：不改量程、不改默认值，只在拿到越界取值时少给精度。
        let specs = [MapSpec::new(p.half(), p.res().round().clamp(16.0, 512.0) as u32)];
        if let Some(maps) = self.maps.as_mut() {
            maps.rebuild(input.dir, &specs, P::coverage(), 0.0, &views);
        }
        if let (Some(maps), Some(decals)) = (self.maps.as_ref(), self.decals.as_mut()) {
            decals.rebuild(maps, input.plane_z, input.ground_half);
        }
        self.tris = self
            .decals
            .as_ref()
            .map(|d| d.triangle_count())
            .unwrap_or(0);
    }

    /// 本族要画的那几层（几何 + 亮度系数），**软光栅与 GPU 共用这一份**。
    fn layers(&mut self, input: &Input<'_>) -> Vec<Layer<'_>> {
        self.rebuild(input);
        let Some(decals) = self.decals.as_ref() else {
            return Vec::new();
        };
        // 档越深越黑；整体按本族 `decal` 抬一点避免 z 冲突。
        // 世界 `+Z` 向上（`11` §一），所以抬升必须加在世界 z 上，不能加在 y 上。
        let lift = Mat4::from_trs(
            Vec3::new(0.0, 0.0, self.params.decal()),
            Quat::IDENTITY,
            Vec3::ONE,
        );
        let count = decals.len().max(1);
        let mut out = Vec::new();
        for (level, decal) in decals.levels().iter().enumerate() {
            if decal.is_empty() {
                continue;
            }
            // 覆盖率档位：0 号档最浅（半影外缘），末档最深（全遮挡）。档位 → 亮度走 `level_tone`。
            let brightness = level_tone(level, count);
            out.push(Layer {
                view: MeshView::new(decal.positions(), decal.normals(), decal.indices()),
                model: lift,
                brightness,
            });
        }
        out
    }
}

// ── 对外入口 ────────────────────────────────────────────────────────────────

/// 阴影贴图族的实现：四族并存，切族不串值、不串缓存。
pub struct MapPass {
    family: MapFamily,
    planar: PlanarUnit,
    hard: TextureUnit<HardParams>,
    pcf: TextureUnit<PcfParams>,
    variance: TextureUnit<VarianceParams>,
}

impl Default for MapPass {
    fn default() -> Self {
        Self::new()
    }
}

impl MapPass {
    /// 开箱小类 = PCF（四族里的默认那档）。
    ///
    /// **不读 `GEOM23_SUB`**：那个变量由 `engine::Pass::new` 读一次再 `set_sub` 下来，
    /// 本层再自己读一遍就成了「同一个变量、两条解释路径」——同进程里两台渲染器没法各选各的，
    /// 单测也得靠 `set_var` 污染全局。货架件只认构造参数与 `set_family`。
    pub fn new() -> Self {
        Self {
            family: MapFamily::Pcf,
            planar: PlanarUnit::new(),
            hard: TextureUnit::new(HardParams::default()),
            pcf: TextureUnit::new(PcfParams::default()),
            variance: TextureUnit::new(VarianceParams::default()),
        }
    }

    pub fn family(&self) -> MapFamily {
        self.family
    }

    /// 切小类：**只作废接手的这一族**（其余三族的值与缓存原样保留）。
    pub fn set_family(&mut self, family: MapFamily) {
        if self.family != family {
            self.family = family;
            self.invalidate();
        }
    }

    /// 作废本族缓存（当前选中的那一族）。
    pub fn invalidate(&mut self) {
        match self.family {
            MapFamily::Planar => self.planar.invalidate(),
            MapFamily::Hard => self.hard.invalidate(),
            MapFamily::Pcf => self.pcf.invalidate(),
            MapFamily::Variance => self.variance.invalidate(),
        }
    }

    /// 作废四族全部缓存（换大方案时用）。
    pub fn invalidate_all(&mut self) {
        self.planar.invalidate();
        self.hard.invalidate();
        self.pcf.invalidate();
        self.variance.invalidate();
    }

    /// 当前族的滑条行（只出本族真正读取的那几个，3/5/6/7 条）。
    pub fn params(&self) -> Vec<Param> {
        match self.family {
            MapFamily::Planar => self.planar.params.rows(),
            MapFamily::Hard => self.hard.params.rows(),
            MapFamily::Pcf => self.pcf.params.rows(),
            MapFamily::Variance => self.variance.params.rows(),
        }
    }

    /// 写回一行：在**本大类（`map`）内部**按 key 前缀落到它所属的那一族，与当前选中哪个
    /// **小类**无关。
    ///
    /// 注意层级：跨**大类**（例如选中 `lightmap` 时写 `pcf_bias`）由 `Raster::set_param` 挡在
    /// 外面并返回 `false`；本函数只管大类内部这四族的路由，两处注释说的不是同一件事。
    /// 这样一族的 key 永远改的是自己那份值：`pcf_bias` 不会碰到 `var_bias`。
    pub fn set_param(&mut self, key: &str, value: f32) -> bool {
        if self.planar.params.set(key, value) {
            // 只有当前族才需要立刻重算；其余族下次切回去时 stamp 自然失效。
            self.planar.invalidate();
            return true;
        }
        if self.hard.params.set(key, value) {
            self.hard.invalidate();
            return true;
        }
        if self.pcf.params.set(key, value) {
            self.pcf.invalidate();
            return true;
        }
        if self.variance.params.set(key, value) {
            self.variance.invalidate();
            return true;
        }
        false
    }

    /// 本族读数：`(三角形数, 口径)`。
    pub fn stats(&self) -> (usize, &'static str) {
        match self.family {
            MapFamily::Planar => (self.planar.tris, "平面投影 / 分层半影"),
            MapFamily::Hard => (self.hard.tris, "深度图 / 硬边"),
            MapFamily::Pcf => (self.pcf.tris, "深度图 / PCF"),
            MapFamily::Variance => (self.variance.tris, "深度图 / 方差"),
        }
    }

    /// 本族要画的那几层（几何 + 亮度系数），**软光栅与 GPU 共用这一份**。
    pub fn layers(&mut self, input: &Input<'_>) -> Vec<Layer<'_>> {
        match self.family {
            MapFamily::Planar => self.planar.layers(input),
            MapFamily::Hard => self.hard.layers(input),
            MapFamily::Pcf => self.pcf.layers(input),
            MapFamily::Variance => self.variance.layers(input),
        }
    }

}


#[cfg(test)]
mod tests {
    use super::*;

    /// 四族各有一套参数：key 前缀不同、值互不影响。
    #[test]
    fn four_families_hold_independent_params() {
        let mut pass = MapPass::new();
        assert!(pass.set_param("pcf_bias", 0.03));
        assert!(pass.set_param("var_levels", 4.0));
        assert!(pass.set_param("hard_res", 256.0));
        assert!(pass.set_param("planar_layers", 3.0));

        // 当前族（PCF）看到的是自己的那一份。
        pass.set_family(MapFamily::Pcf);
        let bias = pass
            .params()
            .into_iter()
            .find(|p| p.key == "pcf_bias")
            .expect("PCF 有自己的 bias");
        assert!((bias.value - 0.03).abs() < 1e-6);

        // 方差族仍是自己的默认值 0.01，没有被 PCF 的那次写回带跑。
        pass.set_family(MapFamily::Variance);
        let rows = pass.params();
        let vb = rows.iter().find(|p| p.key == "var_bias").unwrap();
        assert!((vb.value - 0.01).abs() < 1e-6, "var_bias 被别的族改动了");
        let vl = rows.iter().find(|p| p.key == "var_levels").unwrap();
        assert!((vl.value - 4.0).abs() < 1e-6);
    }

    /// 滑条数 == 该族真正读取的参数数（3/5/6/7）。
    #[test]
    fn each_family_exposes_only_its_own_rows() {
        let mut pass = MapPass::new();
        for (family, want) in [
            (MapFamily::Planar, 3),
            (MapFamily::Hard, 5),
            (MapFamily::Pcf, 6),
            (MapFamily::Variance, 7),
        ] {
            pass.set_family(family);
            assert_eq!(pass.params().len(), want, "{:?} 的滑条条数", family);
        }
    }

    /// 一族之外的 key 不被任何族接住（不吞、不猜）。
    #[test]
    fn foreign_key_is_rejected() {
        let mut pass = MapPass::new();
        assert!(!pass.set_param("rt_spp", 2.0));
        assert!(!pass.set_param("hl_grid", 64.0));
        assert!(!pass.set_param("pcf_nothing", 1.0));
    }
}
