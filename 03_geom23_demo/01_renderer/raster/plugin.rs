// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染器 `geom23_render_raster` 的**契约实现**——`Renderer` 的十一个方法、三个大类的
//!   枚举与小类分派、几何共享缓存（`ShapeCache`）都在这里。
//! 参数和返回：`Raster`（结构体 + `impl Renderer`）。
//! 一般用法：`raster::Raster::new()`（门面 `raster/mod.rs` 再导出；案例从 `plugins()` 取）。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §三（大类）、§六（落点）、§八（契约）
//!
//! 为什么参数表不集中在这一层（与 `raytrace` / `raytrace_v2` 的 `ROWS` 不同）：
//! 光栅化是**多小类**渲染器——四个阴影族 + 三个烘格族各有独立参数集，切族只作废接手族的缓存
//! 集中成一张表就等于把「哪个键属于哪个族」再抄一遍，两份迟早对不上。
//! 一族那份表在 `map.rs` / `lightmap.rs` 的 `XxxParams::rows()` 里，本文件只做分派。

use crate::raster::bind::{ID, LABEL};
use crate::raster::{lightmap, map};

use geom23_engine::renderer::pass::{
    Class, Input, Kind, Layer, Out, Param, Part, Renderer, Stats, Sub, Target,
};
use geom23_render::light::Light;
use geom23_render::pipeline::SurfaceParams;

// 两个大类共用同一份公共类型：子模块里的 `super::Xxx` 经由上面的 `use` 解析。

/// 大类（产物形态）：贴片类 / 烘格类 / 无阴影。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cls {
    /// 光源空间深度图 → 覆盖率量化的贴片。
    Map,
    /// 承接面网格上的「太阳可见度」烘格。
    Lightmap,
    /// 不开阴影：只画承接面本体（吃灯），没有覆盖层、没有小类、没有参数。
    ///
    /// 存在的意义是**对照**：判断「暗块是阴影算错了还是着色本身偏暗」时，
    /// 需要一个能一键退到「无阴影」的档，而不是让用户去把每个小类参数调到 0。
    None,
}

impl Cls {
    const ALL: [Cls; 3] = [Cls::Map, Cls::Lightmap, Cls::None];

    fn key(self) -> &'static str {
        match self {
            Cls::Map => "map",
            Cls::Lightmap => "lightmap",
            Cls::None => "none",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Cls::Map => "阴影贴图",
            Cls::Lightmap => "光照贴图",
            Cls::None => "无阴影",
        }
    }

    fn from_key(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|c| c.key() == text)
    }
}

/// 光栅化渲染器：两个大类并存，切大类不串缓存。阴影贴图只是大类名，不是渲染器名。
pub struct Raster {
    class: Cls,
    map: map::MapPass,
    lightmap: lightmap::LightmapPass,
    /// 交出去的几何（`Out::Takeover` 的 `Part`）：按源缓冲身份共享，**不每帧深拷**。
    shapes: ShapeCache,
}

impl Default for Raster {
    fn default() -> Self {
        Self::new()
    }
}

impl Raster {
    pub fn new() -> Self {
        // 大类默认取 `map`：默认族是 PCF，起手就能看到软边。
        Self {
            class: Cls::Map,
            map: map::MapPass::new(),
            lightmap: lightmap::LightmapPass::new(),
            shapes: ShapeCache::default(),
        }
    }

    fn cls(&self) -> Cls {
        self.class
    }


}

/// 基色 × 亮度（线性空间乘完再编码回 sRGB）：覆盖层把 `a_k` 折进基色要用它。
///
/// **它只管「基色乘系数」，不承担着色**：`tint(base, a_k)` 之后仍要按环境项着色，
/// 两条通路用的是同一个环境项 `geom23_render::environment_level(input.lights)` 与同一份 `SurfaceParams::default()`（见 [`overlay_base`]）。
/// 旧注释写成「与 `draw_mesh_lit(.., ambient, &[], base)` 同一个算式」是错的——那个算式是
/// `(base + 0.04) × ambient`，`tint` 只是 `base × k`，把两者当等价就是上一版 CPU / GPU 出两幅画的根。
fn tint(base: geom23_core::math::Color, k: f32) -> geom23_core::math::Color {
    let lin = geom23_core::math::Rgba::from_srgb8(base);
    geom23_core::math::Rgba::new(lin.r * k, lin.g * k, lin.b * k, lin.a).to_srgb8()
}

/// 覆盖层基色 = 承接面基色 × 本层亮度系数 `a_k`（最终系数，不再归一）。
///
/// **两条出图通路共用这一处**，环境项也共用 `geom23_render::environment_level(input.lights)`：
/// - CPU：`draw_mesh_lit(…, &domes, overlay_base(..))`（`domes` 只含 `DomeLight`）
/// - GPU：装箱 `overlay_base(..)` + `SurfaceParams::default()`，环境项由 `DomeLight` 提供
///
/// 于是整条覆盖层在两侧都是 `(base · a_k + 0.04) · ambient`（`0.04` 是 `SurfaceParams::default()`
/// 给出的电介质环境镜面项，两侧同一份材质），差别只剩 GPU 侧基色过了一次 8 位编码。
/// 曾经 CPU 那半边是 `(base + 0.04) · a_k`：`a_k = 0` 时 CPU 全黑、GPU 是 `0.04 · ambient` 的灰，
/// 同一条阴影像素能差几十级——两条通路各写一遍公式就是这种病的来源。
fn overlay_base(base: geom23_core::math::Color, layer_brightness: f32) -> geom23_core::math::Color {
    tint(base, layer_brightness)
}

/// 一块共享几何：`(顶点, 法线, 索引)`，三者同源、同寿命，一起克隆一起丢。
type Shared = (
    std::sync::Arc<Vec<[f32; 3]>>,
    std::sync::Arc<Vec<[f32; 3]>>,
    std::sync::Arc<Vec<u32>>,
);

/// 交出去的几何按**源缓冲身份**共享：同一块源网格只拷一次，之后全是 `Arc::clone`。
///
/// 为什么不能每帧 `to_vec()`：早期案例 的承接面 + 阴影层合计 139,079 顶点 / 823,902 索引
/// = 6.6 MB。每帧深拷两件事一起坏：① 6.6 MB 的分配与拷贝；② **地址每帧都变**，而 GPU 视口的
/// 几何缓存键是「切片地址 + 长度」，于是永远不命中，摊平（13.9 万顶点交错化）每帧重跑 3.5 ms。
///
/// 键取「源切片指针 + 长度」，**但必须再加一层版本**（[`set_version`](Self::set_version)）：
/// 两个 pass 都是 `Vec::clear()` 之后再 `push`，容量不变 → 指针与长度都不变，内容却换了人。
/// 只按 `(ptr, len)` 认，改太阳方向、改 `lift`、光照贴图烘到下一行，都会命中上一次那份旧几何
/// ——画面停在旧阴影上，而且不报错。版本由 [`Raster::frame`] 按「进 pass 的全部输入」算。
#[derive(Default)]
struct ShapeCache {
    /// 本批几何的版本；一变就整表作废（旧块反正能从源重建）。
    ver: u64,
    entries: Vec<(usize, usize, Shared)>,
}

impl ShapeCache {
    /// 有多于这么多块就走一次清空：场景换得多也不会一路涨（这些块本来就能从源重建）。
    const CAP: usize = 64;

    /// 宣布「这一批几何是哪份输入算出来的」。版本不同 = 缓冲内容可能已经被就地改写。
    fn set_version(&mut self, ver: u64) {
        if self.ver != ver {
            self.ver = ver;
            self.entries.clear();
        }
    }

    fn share(&mut self, view: &geom23_render::soft::MeshView<'_>) -> Shared {
        let key = (view.positions.as_ptr() as usize, view.positions.len());
        if let Some((_, _, shared)) = self.entries.iter().find(|e| (e.0, e.1) == key) {
            return shared.clone();
        }
        let shared: Shared = (
            std::sync::Arc::new(view.positions.to_vec()),
            std::sync::Arc::new(view.normals.to_vec()),
            std::sync::Arc::new(view.indices.to_vec()),
        );
        if self.entries.len() >= Self::CAP {
            self.entries.clear();
        }
        self.entries.push((key.0, key.1, shared.clone()));
        shared
    }
}

/// 几颗标量折成一个版本号（FNV 式混一遍）：**只此一处**，别在调用点各写一遍。
fn mix(mut h: u64, v: u64) -> u64 {
    h ^= v;
    h.wrapping_mul(0x1000_0000_01b3)
}

/// 把一份只读网格交成自带所有权的片：数据共享（`Arc`），不逐帧深拷。
fn copy_part(
    shapes: &mut ShapeCache,
    view: &geom23_render::soft::MeshView<'_>,
    model: geom23_core::math::Mat4,
    base: geom23_core::math::Color,
    surface: SurfaceParams,
) -> Part {
    let (positions, normals, indices) = shapes.share(view);
    Part {
        positions,
        normals,
        indices,
        model,
        base,
        selected: false,
        surface,
    }
}

/// 这一帧的几何版本：**进两个 pass 的全部输入与实际产出**都混进来。
///
/// 只挂 `stamp` 不够——`PlanarShadow` 每次调用都会按当前太阳方向重算层顶点（同一条 `Vec`，
/// 指针不变）；光照贴图则是每帧往前烘几行，同样就地改写。所以太阳方向、地面尺寸、大类/小族、
/// 全参数与 **`layers()` 实际产出的几何指纹**（各层顶点/索引长度与档色）都进去：
/// 这样既覆盖「本帧刚烘出的行」，也覆盖「换大类/小族但数值碰巧相同」。
fn geometry_version(
    input: &Input<'_>,
    class: Cls,
    sub_key: &str,
    params: &[f32],
    layers: &[Layer<'_>],
) -> u64 {
    let mut h = 0x9e37_79b9_7f4a_7c15u64;
    h = mix(h, input.stamp);
    h = mix(h, input.dir.x.to_bits() as u64);
    h = mix(h, input.dir.y.to_bits() as u64);
    h = mix(h, input.dir.z.to_bits() as u64);
    h = mix(h, input.plane_z.to_bits() as u64);
    h = mix(h, input.ground_half.to_bits() as u64);
    h = mix(h, class as u64);
    for b in sub_key.as_bytes() {
        h = mix(h, *b as u64);
    }
    for v in params {
        h = mix(h, v.to_bits() as u64);
    }
    for (i, layer) in layers.iter().enumerate() {
        h = mix(h, i as u64);
        h = mix(h, layer.view.positions.len() as u64);
        h = mix(h, layer.view.indices.len() as u64);
        h = mix(h, layer.brightness.to_bits() as u64);
    }
    h
}

impl Renderer for Raster {
    fn id(&self) -> &'static str {
        ID
    }

    /// 面板与日志上的名字：**中文**。`id` 留给环境变量与键位（`geom23_render_raster`）。
    fn label(&self) -> &'static str {
        LABEL
    }

    fn classes(&self) -> Vec<Class> {
        Cls::ALL
            .iter()
            .map(|c| Class {
                key: c.key(),
                label: c.label(),
            })
            .collect()
    }

    fn class(&self) -> &'static str {
        self.cls().key()
    }

    fn set_class(&mut self, key: &str) -> bool {
        let Some(cls) = Cls::from_key(key) else {
            return false;
        };
        if self.class != cls {
            self.class = cls;
            // 换大类：**只作废接手那一大类的缓存**（与 `set_sub` 同粒度）。
            // 为什么不是 `invalidate()`：另一个大类的缓存与这次切换无关——它的参数没动、
            // 它的 pass 输入没动，废掉只会让它下次切回来时白重算一遍（`lightmap` 的烘格尤其贵）。
            match cls {
                Cls::Map => self.map.invalidate_all(),
                Cls::Lightmap => self.lightmap.invalidate_all(),
                // 无阴影不生成任何覆盖层，没有自己的缓存可废。
                Cls::None => {}
            }
        }
        true
    }

    fn subs(&self) -> Vec<Sub> {
        match self.class {
            Cls::Map => map::MapFamily::ALL
                .iter()
                .map(|f| Sub {
                    key: f.key(),
                    label: f.label(),
                })
                .collect(),
            Cls::Lightmap => lightmap::LightmapFamily::ALL
                .iter()
                .map(|f| Sub {
                    key: f.key(),
                    label: f.label(),
                })
                .collect(),
            // 无阴影没有小类：阴影怎么算都还没发生，给按钮只会让人以为「这档还能调」。
            Cls::None => Vec::new(),
        }
    }

    fn sub(&self) -> &'static str {
        match self.class {
            Cls::Map => self.map.family().key(),
            Cls::Lightmap => self.lightmap.family().key(),
            Cls::None => "",
        }
    }

    /// 切小类：**只作废接手小类的缓存**（其余小类的值与缓存原样保留）。
    fn set_sub(&mut self, key: &str) -> bool {
        match self.class {
            Cls::Map => match map::MapFamily::from_key(key) {
                Some(f) => {
                    self.map.set_family(f);
                    true
                }
                None => false,
            },
            Cls::Lightmap => match lightmap::LightmapFamily::from_key(key) {
                Some(f) => {
                    self.lightmap.set_family(f);
                    true
                }
                None => false,
            },
            Cls::None => false,
        }
    }

    fn params(&self) -> Vec<Param> {
        match self.class {
            Cls::Map => self.map.params(),
            Cls::Lightmap => self.lightmap.params(),
            Cls::None => Vec::new(),
        }
    }

    /// 写参数：**两层分派**——先按当前大类选 pass，再由该 pass 按 key 前缀落到族。
    ///
    /// 两层语义各不相同，注释里必须说清是哪一层（以前两边都只写「与选中哪族无关」，读起来像打架）：
    /// - **大类**（`Raster` 这一层）：选中 `lightmap` / `none` 时，`map` 的 key 一律 `false`——
    ///   那一类此刻没有这个旋钮，静默吞掉才是错的。
    /// - **小类**（`MapPass` / `LightmapPass` 这一层）：选中 `hard` 时写 `pcf_bias` **仍然落进
    ///   `pcf` 族**并返回 `true`，因为 key 自带族前缀，一族的值永远改自己那份。
    fn set_param(&mut self, key: &str, value: f32) -> bool {
        match self.class {
            Cls::Map => self.map.set_param(key, value),
            Cls::Lightmap => self.lightmap.set_param(key, value),
            Cls::None => false,
        }
    }

    /// 两个大类都画**同一份层次**，只是三个后端走的通道不同。
    ///
    /// - CPU：直接画进软光栅（承接面吃灯 + 覆盖层按亮度系数铺）。
    /// - GPU：装箱成两批交给案例——承接面一批（吃灯）、覆盖层一批（亮度折进基色、不吃灯）。
    fn frame(&mut self, input: &Input<'_>, target: Target<'_>) -> Out {
        // 先算层次（含按 stamp 重烘），软/硬两条通路共用这一份，不各算一遍。
        // 承接面基色只有一个来源：快照里的 `ground_diffuse_color`（渲染器不许自带承接面色）。
        // 先把版本需要的标量快照出来（`layers()` 会可变借走 map/lightmap 到它结束）。
        let class = self.class;
        let sub_key = self.sub();
        let params: Vec<f32> = self.params().iter().map(|p| p.value).collect();
        let layers = match class {
            Cls::Map => self.map.layers(input),
            Cls::Lightmap => self.lightmap.layers(input),
            // 无阴影：一层覆盖都不生成——不跑深度图、也不烘格。
            Cls::None => Vec::new(),
        };
        // 几何版本挪到 `layers()` 之后：本帧刚烘出的行（贴片几何变化）也计入，
        // 不再晚一帧才失效。
        let ver = geometry_version(input, class, sub_key, &params, &layers);
        // 亮度口径：每层带的就是最终系数 `a_k ∈ [SHADOW_FLOOR, SHADOW_LIT]`，
        // 直接按 `承接面基色 × a_k` 用——不再乘一层「地面受光后亮度」的归一。
        //
        // 那层归一（旧的 `lit_gain`）是实现自己加的口径，规范里没有：它把 1.00 重新标成
        // 「地面看起来多亮」，于是 `lit_gain > 1` 时 `a_k > 1`（半影
        // 外缘会出一圈白边）、`lit_gain < 1` 时最浅档比地面暗（同一病症的暗边）。而它本身
        // 要靠一支法线算 `n·L`：那支法线写成 `+Y`（承接面在 `11` §一 里是 `+Z`）时，
        // 太阳到天顶就整片塌成环境光——同一个缺陷已经踩过一次，所以整段删掉。
        match target {
            Target::Soft(soft) => {
                // 不复用上一台渲染器留在 `SoftRenderer` 上的状态：切档/前后帧不同渲染器时
                // 剔除、深度写、天空方向色都必须回到 Raster 自己的口径。
                // 剔除缺省**剔背面**（§27.3，与 GPU 实体管线 `CullMode::Back` 同一组三角形）；
                // 双面材质由 `draw_mesh_surface` 在那一件上关掉再还原（§29.2）。
                soft.set_cull(geom23_render::soft::Cull::Back);
                soft.set_depth_write(true);
                soft.set_sky_tint(None);
                // 观察方向从相机来（BRDF 的 `v`）；与光追档同一份 `brdf`。
                soft.set_eye(input.camera.eye());
                // L0 承接面：材质与球同源（场景地面对象的 metallic / roughness），
                // 不能退成 `SurfaceParams::default()`，否则光栅档与光追档地面质感不一致。
                soft.draw_mesh_surface(
                    &input.ground,
                    &geom23_core::math::Mat4::IDENTITY,
                    input.view_projection,
                    input.lights,
                    input.ground_diffuse_color,
                    SurfaceParams::new(input.ground_metallic, input.ground_roughness),
                );
                // L1 覆盖层：基色 = 承接面基色 × `a_k`，环境项只来自灯表里的 `DomeLight`（§10.4）——
                // 与 GPU 臂同一个算式（见 `overlay_base` 的注释），不给直射灯。
                let domes: Vec<Light> = input
                    .lights
                    .iter()
                    .filter(|l| matches!(l, Light::Dome(_)))
                    .copied()
                    .collect();
                for layer in &layers {
                    soft.draw_mesh_lit(
                        &layer.view,
                        &layer.model,
                        input.view_projection,
                        &domes,
                        overlay_base(input.ground_diffuse_color, layer.brightness),
                    );
                }
                Out::Done
            }
            Target::Gpu(_) => {
                // 先挂版本：两个 pass 都是「同一条 Vec 就地改写」，只按 `(ptr, len)` 认会命中旧几何。
                self.shapes.set_version(ver);
                let ground_surface =
                    SurfaceParams::new(input.ground_metallic, input.ground_roughness);
                // 承接面与覆盖层**同法线（`+Z`，`11` §一）同口径**：覆盖层靠基色压低亮度，
                // 环境项由案例按 `geom23_render::environment_level(input.lights)` 给（与 CPU 臂同一算式，见 `overlay_base`）。
                // `SurfaceParams::default()` = 金属 0 / 粗糙 1 的电介质：与 CPU 侧
                // `draw_mesh_lit` 内部那份 `SurfaceParams::default()` **是同一个值**，不是「另一个材质」。
                // 整帧只提交一次（GPU 侧一次 = 一帧）。
                let mut parts = Vec::with_capacity(1 + layers.len());
                parts.push(copy_part(
                    &mut self.shapes,
                    &input.ground,
                    geom23_core::math::Mat4::IDENTITY,
                    input.ground_diffuse_color,
                    ground_surface,
                ));
                for layer in &layers {
                    parts.push(copy_part(
                        &mut self.shapes,
                        &layer.view,
                        layer.model,
                        overlay_base(input.ground_diffuse_color, layer.brightness),
                        SurfaceParams::default(),
                    ));
                }
                // 后端档位：这一格真的出图了（6 格全通），但只接管底层。
                Out::Takeover { parts, whole: false }
            }
        }
    }

    fn stats(&self) -> Stats {
        match self.class {
            Cls::Map => self.map.stats(),
            Cls::Lightmap => self.lightmap.stats(),
            // 无阴影：没有阴影图，也没有烘格，三角形数就是 0。
            Cls::None => (0, "无阴影：不生成深度图 / 不烘格"),
        }
    }

    /// 阴影贴图同步算完 → `Some(1.0)`；光照贴图分帧烘焙 → 真实进度；
    /// 无阴影档**没有进度这个概念**（没深度图、没烘格）→ `None`，不是 `1.0`。
    fn progress(&self) -> Option<f32> {
        match self.class {
            Cls::Map => Some(1.0),
            Cls::Lightmap => Some(self.lightmap.progress()),
            Cls::None => None,
        }
    }

    /// 换后端：作废全部缓存（目标换了，旧块不能复用），**参数不动**。
    fn on_kind(&mut self, _kind: Kind) {
        self.invalidate();
    }

    fn invalidate(&mut self) {
        self.map.invalidate_all();
        self.lightmap.invalidate_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 三个大类、各自的小类数与参数数（4 + 3 + 0 = 7 套）。
    #[test]
    fn three_classes_report_their_own_subs() {
        let mut r = Raster::new();
        assert_eq!(r.classes().len(), 3);
        assert_eq!(r.class(), "map");
        assert_eq!(r.subs().len(), 4);
        assert!(r.set_class("lightmap"));
        assert_eq!(r.subs().len(), 3);
        assert!(r.set_sub("smooth"));
        assert_eq!(r.sub(), "smooth");
        assert!(!r.set_class("nope"));
        assert!(!r.set_sub("pcf"));
    }

    /// 「无阴影」：没有小类、没有参数、切过去不串别的类的缓存。
    #[test]
    fn shadowless_class_has_no_sub_and_no_param() {
        let mut r = Raster::new();
        assert!(r.set_class("none"));
        assert_eq!(r.class(), "none");
        assert!(r.subs().is_empty(), "无阴影不该有夹类按钮");
        assert_eq!(r.sub(), "");
        assert!(r.params().is_empty(), "无阴影没有可调参数");
        assert!(!r.set_sub("pcf"), "无阴影不接受小类");
        assert!(!r.set_param("pcf_bias", 0.1), "无阴影不接受参数写回");
        assert_eq!(r.stats().0, 0);
        // 无阴影档没有「进度」这个概念：`None`，不是 `1.0`（`1.0` 专属「真的算完了」）。
        assert_eq!(r.progress(), None);
        // 切回去，阴影贴图那套参数还在。
        assert!(r.set_class("map"));
        assert!(!r.params().is_empty(), "阴影贴图的参数不该因为切过无阴影而丢");
        assert_eq!(r.progress(), Some(1.0), "阴影贴图同步算完 = 真的完成");
    }

    /// 写回的两层语义：**大类挡、小类不挡**（`map.rs` 与 `plugin.rs` 的注释各说一层）。
    #[test]
    fn param_write_is_gated_by_class_but_not_by_family() {
        let mut r = Raster::new();
        // 小类不挡：选中 `hard` 时写 `pcf_bias` 仍然落进 `pcf` 族。
        assert!(r.set_sub("hard"));
        assert!(r.set_param("pcf_bias", 0.031), "族前缀路由不看当前小类");
        assert!(r.set_sub("pcf"));
        let bias = r.params().into_iter().find(|p| p.key == "pcf_bias").unwrap();
        assert!((bias.value - 0.031).abs() < 1e-6, "值应落在 pcf 族自己那份里");
        // 大类挡：同一个 key，换到大类 `lightmap` 后必须 `false`。
        assert!(r.set_class("lightmap"));
        assert!(!r.set_param("pcf_bias", 0.05), "不属于当前大类的 key 一律拒绝");
        assert!(r.set_class("map"));
        let bias = r.params().into_iter().find(|p| p.key == "pcf_bias").unwrap();
        assert!((bias.value - 0.031).abs() < 1e-6, "被拒的写入不能偷偷改到值");
    }

    /// 换大类只作废接手那一大类：另一个大类的参数原样留着（与 `set_sub` 同粒度）。
    #[test]
    fn class_switch_keeps_the_other_class_params() {
        let mut r = Raster::new();
        assert!(r.set_param("pcf_bias", 0.02));
        assert!(r.set_class("lightmap"));
        // 挑一条可写行，并取量程内的值（只读行会拒绝写回，量程外的值会被夹住——都不是本条要验的）。
        let row = r
            .params()
            .into_iter()
            .find(|p| !p.readonly && p.max > p.min)
            .expect("光照贴图至少有一条可写滑条");
        let (key, want) = (row.key, row.min + (row.max - row.min) * 0.5);
        assert!(r.set_param(key, want));
        assert!(r.set_class("map"));
        assert!(r.set_class("lightmap"));
        let back = r.params().into_iter().find(|p| p.key == key).unwrap();
        assert!(
            (back.value - want).abs() < 1e-6,
            "换大类不该动另一个大类的参数：{} 期望 {} 实得 {}",
            key,
            want,
            back.value
        );
    }

    /// 接入面 `keys()` 的契约：**该渲染器全部可写键**，必须覆盖每一种「大类 × 小类」的
    /// `params()`——不是「当前面板上那几行」。
    ///
    /// 光追档只有一个大类，所以那边 `keys() == params()`；光栅化有三大类七小类，
    /// `keys()` 是七族并集。同名不同义，靠这条把「并集」这一侧锁死。
    #[test]
    fn keys_cover_every_class_and_family() {
        let mut r = Raster::new();
        let keys = crate::raster::bind::keys();
        for cls in r.classes() {
            assert!(r.set_class(&cls.key));
            for sub in r.subs() {
                assert!(r.set_sub(&sub.key));
                for p in r.params() {
                    assert!(
                        keys.contains(&p.key),
                        "选出 {}/{} 的行 {} 没进 keys()",
                        cls.key,
                        sub.key,
                        p.key
                    );
                }
            }
        }
    }

    /// 小类切换不串值：切回去还是原来那份。
    #[test]
    fn sub_switch_keeps_params() {
        let mut r = Raster::new();
        assert!(r.set_sub("pcf"));
        assert!(r.set_param("pcf_bias", 0.03));
        assert!(r.set_sub("hard"));
        assert!(r.set_sub("pcf"));
        let bias = r.params().into_iter().find(|p| p.key == "pcf_bias").unwrap();
        assert!((bias.value - 0.03).abs() < 1e-6);
    }

    /// 几何缓存：**版本一变就整表作废**，版本相同才认 `(指针, 长度)`。
    ///
    /// 这条守的是「就地改写」那个坑：两个 pass 都是 `Vec::clear()` 后重推，指针与长度不变、
    /// 内容却换了人。只按 `(ptr, len)` 认会命中旧几何——画面停在旧阴影上，还不报错。
    #[test]
    fn shape_cache_drops_every_entry_when_the_version_changes() {
        let mut cache = ShapeCache::default();
        let pos = vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let nrm = vec![[0.0f32, 0.0, 1.0]; 3];
        let idx = vec![0u32, 1, 2];
        let view = geom23_render::soft::MeshView::new(&pos, &nrm, &idx);

        cache.set_version(7);
        let first = cache.share(&view);
        // 同一版本、同一块源：第二次必须复用，不再深拷（`Arc` 计数能看出来）。
        let again = cache.share(&view);
        assert!(std::sync::Arc::ptr_eq(&first.0, &again.0), "同版本同源必须复用");
        assert_eq!(std::sync::Arc::strong_count(&first.0), 3, "同版本应命中缓存");

        cache.set_version(8);
        let after = cache.share(&view);
        assert!(
            !std::sync::Arc::ptr_eq(&first.0, &after.0),
            "版本变了必须重拷一份，不能把旧块当成新几何交出去"
        );
    }
}

