// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**常见材质库**——把「金 / 银 / 铜 / 铁 / 钢 / 铝 / PP / ABS / PC / PE / 石膏 / 镜子 / 玻璃」
//!   十三种常见材质做成一张只读表，每一项都是 [`Material`]（内藏 `geom23_usd::Surface`）的一个预设值。
//! 参数和返回：[`Preset`]（十三种）→ `Preset::{material, family, key, label}`；
//!   [`Family`]（金属 / 非金属 / 透射）→ `Family::{ALL, label, key}`。
//! 一般用法：
//! ```ignore
//! let brass = Preset::Gold.material();          // 只读表里的一项（Material 内是 UsdPreviewSurface）
//! for p in Preset::ALL { panel.row(p.label(), p.material()); }   // 面板按表遍历，不手抄 13 行
//! ```
//! 用在案例：`00_model/library/example/showcase`（13 颗材质球）
//! 落点：本表是材质**数值**的唯一出处；写进场景时经 `ModelStage::push_material(name, &Material)`
//!   变成 `/World/Looks/<name>` 下的一份 `UsdPreviewSurface`（渲染器私有 `refraction` 记在
//!   `/World/Looks` 组 prim 的 `geom23:refraction:<name>` 上，见 `stage.rs` 文件头），
//!   场景里不再另存一份材质数值。
//! 公式：无。每一项就是一组 USD `UsdPreviewSurface` 输入（`diffuseColor` / `metallic` /
//!   `roughness`；玻璃再加 `ior` 与渲染器私有 `refraction`），**不含任何系数**
//! 符号：diffuse_color = USD `inputs:diffuseColor`（进 `Surface` 前解码成线性 `ColorLinear`）；
//!   metallic = `inputs:metallic`；roughness = `inputs:roughness`；
//!   ior = `inputs:ior`；refraction = 渲染器私有折射界面权重（**不是** `inputs:opacity`，§8）
//! 核心思想：**一张表，一个真值**。以前「金长什么样」散在案例里，每个案例自己
//!   `Material::new(Color::rgb(255, 215, 0), 1.0, 0.2)`，第二处写成 `0.3` 就出现两种金。
//!   现在金的数值只在 [`Preset::material`] 里出现一次，案例与面板读同一项。
//!
//! ## 三个族按**物理**分，不按行业习惯分
//!
//! - **金属**：`metallic = 1`，基色是 `F0`，入射光全反射。镜子也在这一族——镜子就是一块
//!   抛光金属面，它的金属度是真 `1.0`，不是「玻璃类里的一个特例」。
//! - **非金属**：`metallic = 0`，基色就是本体的颜色，镜面 + 漫反射。塑料与石膏都在这里
//!   （石膏是涂层漫反射，和塑料同属电介质，区别只在粗糙度 `0.88` 对 `0.12..0.55`）。
//! - **透射**：光能穿过本体。今天只有玻璃一项，参数见下一节。
//!
//! 判据是「能量怎么走」：金属把入射光全反射（基色染色反射），非金属分成镜面 + 漫反射，
//! 透射还要多一条「穿过本体」。三族各对应一个字段组合，面板按族排就不会出现
//! 「镜子和石膏挤在玻璃类里」这种按商品分类的错位。
//!
//! ## 金属的基色是 F0，不是调色板上的「金属色」
//!
//! 金属的 `diffuse_color` 取**测得的垂直入射反射率 `F0`**（换成 sRGB 显示色），不是画家习惯的
//! 「金的黄、铜的橙」。后果要说清楚：铁 / 钢 / 铝在基色上几乎同色（它们本来就都是中性高反射），
//! 看起来的差别来自**粗糙度**与**反光环境**，不来自基色。想要「铁锈色 / 氧化铜绿」，那是
//! 金属表面的**电介质涂层**，是另一种材质，不是金属本体——本表不冒充。
//!
//! 数值来源：`F0` 取常见测量表的线性值再转 sRGB（金 `1.000 / 0.766 / 0.336`、
//! 银 `0.972 / 0.960 / 0.915`、铜 `0.955 / 0.638 / 0.538`、铁 `0.560 / 0.570 / 0.580`、
//! 钢 `0.63 / 0.64 / 0.66`、铝 `0.913 / 0.921 / 0.925`）；粗糙度取「同一材质、常见加工面」
//! 的中位值（抛光 / 拉丝 / 铸造都在 `0.1..0.35` 这一档，具体值见每一项的注释）。
//!
//! ## 透射族只有一项，参数已经接上
//!
//! USD `UsdPreviewSurface` 没有透射（transmission）输入：`inputs:opacity` 是镂空/透明，
//! §8 明确禁止用透射冒充它。所以 [`Preset::Glass`] 的物质参数按能表达的两项给：
//! USD `inputs:ior = 1.5`（折射率），以及渲染器私有的折射界面权重 `refraction = 0.9`
//! （`Material` 的私有字段，**不是** USD 输入）。渲染器直接读这两个参数
//! （`Material::ior()` / `Material::refraction()`），不再靠「材质自报是不是玻璃」。
//!
//! 视口光栅档没有折射通路，玻璃仍按不透明的光滑浅色面画；光追档
//! （`library/example/raytrace.rs`）把 `ior` / `refraction` 交给 `Occluder`，按折射界面追。
//!
//! ## 本文件不做的事
//!
//! - **不写第二份映射**：材质 → 渲染器参数只有 `Material::render_surface()` 一个转换点，
//!   这里只给 `Material`，不碰 `SurfaceParams`。
//! - **不预乘基色系数**：`Material` 没有 `tint` 字段（USD 材质图里要染色走 `Source::Mul`）；
//!   「这一版整体偏冷」是场景/后期的事，不该预先烘进库里。
//! - **不读环境变量、不认案例**：库是数据，挑哪一个由调用方决定。

use geom23_core::math::Color;

use super::Material;

/// 玻璃的折射率（USD `inputs:ior`，规范默认 `1.5`）。
pub const GLASS_IOR: f32 = 1.5;

/// 玻璃的折射界面权重（渲染器私有，**不是** USD `inputs:opacity`）。
/// 材质库里只写这一处；光追案例读 `Material::refraction()`，不自己定常数。
pub const GLASS_REFRACTION: f32 = 0.9;

/// 材质的三个族：金属 / 非金属 / 透射。**按能量怎么走分**；面板按这三组排，`Preset::ALL` 同序。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// 金属：`metallic = 1.0`，基色是 `F0`，入射光全反射。镜子在这一族。
    Metal,
    /// 非金属：`metallic = 0.0`，基色是本体的颜色，镜面 + 漫反射。塑料与石膏在这一族。
    NonMetal,
    /// 透射：光能穿过本体。今天只有玻璃（带 USD `inputs:ior` + 渲染器私有 `refraction`）。
    Transmissive,
}

impl Family {
    /// 三族，按面板展示顺序。
    pub const ALL: &'static [Family] = &[Family::Metal, Family::NonMetal, Family::Transmissive];

    /// 稳定标识（存档 / 日志 / 环境变量用），全小写 ASCII。
    pub const fn key(self) -> &'static str {
        match self {
            Self::Metal => "metal",
            Self::NonMetal => "nonmetal",
            Self::Transmissive => "transmissive",
        }
    }

    /// 面板上的中文标题。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Metal => "金属",
            Self::NonMetal => "非金属",
            Self::Transmissive => "透射",
        }
    }
}

/// 十三种常见材质。名字是**物理名**，不是商品名：`Pp` 就是聚丙烯，不按牌号分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    // ── 金属 ───────────────────────────────────────────────────────────────
    /// 金：`F0` 偏黄、高反射。
    Gold,
    /// 银：`F0` 最中性、三通道几乎相等；本表里最亮的金属本体。
    Silver,
    /// 铜：`F0` 明显偏红橙（三通道差最大的金属之一）。
    Copper,
    /// 铁：中性灰、偏暗；未加工面粗糙度较高。
    Iron,
    /// 钢：铁的合金，`F0` 稍高一点点，但**比铁更光**——区分它俩的是粗糙度不是基色。
    Steel,
    /// 铝：`F0` 高且中性，接近银；靠更低的反射对比度与银区分。
    Aluminium,
    /// 镜子：抛光金属面，`roughness = 0.02`——本表最光滑的一项。金属度是真 `1.0`。
    Mirror,

    // ── 非金属 ─────────────────────────────────────────────────────────────
    /// 聚丙烯（PP）：本色乳白、蜡感、漫反射为主。
    Pp,
    /// ABS：常见米白工程塑料，比 PP 硬、光泽略高。
    Abs,
    /// 聚碳酸酯（PC）：本色几乎无色，光泽高（本色是透明料，本表按不透光近似给）。
    Pc,
    /// 聚乙烯（PE）：比 PP 更乳白、更哑。
    Pe,
    /// 石膏：涂层漫反射，`roughness = 0.88`——本表最哑的一项。
    Plaster,

    // ── 透射 ───────────────────────────────────────────────────────────────
    /// 玻璃：透明料。`inputs:ior = GLASS_IOR`，渲染器私有 `refraction = GLASS_REFRACTION`；
    /// 光栅视口画成光滑浅色实体，光追档按折射界面追。
    Glass,
}

impl Preset {
    /// 全表，**按 [`Family`] 分组顺序**：前 7 金属、中 5 非金属、末 1 透射。
    pub const ALL: &'static [Preset] = &[
        Preset::Gold,
        Preset::Silver,
        Preset::Copper,
        Preset::Iron,
        Preset::Steel,
        Preset::Aluminium,
        Preset::Mirror,
        Preset::Pp,
        Preset::Abs,
        Preset::Pc,
        Preset::Pe,
        Preset::Plaster,
        Preset::Glass,
    ];

    /// 所属族（面板用）。
    pub const fn family(self) -> Family {
        match self {
            Self::Gold
            | Self::Silver
            | Self::Copper
            | Self::Iron
            | Self::Steel
            | Self::Aluminium
            | Self::Mirror => Family::Metal,
            Self::Pp | Self::Abs | Self::Pc | Self::Pe | Self::Plaster => Family::NonMetal,
            Self::Glass => Family::Transmissive,
        }
    }

    /// 稳定标识（存档 / 日志 / 环境变量用），全小写 ASCII；**改了就是存档不兼容**。
    pub const fn key(self) -> &'static str {
        match self {
            Self::Gold => "gold",
            Self::Silver => "silver",
            Self::Copper => "copper",
            Self::Iron => "iron",
            Self::Steel => "steel",
            Self::Aluminium => "aluminium",
            Self::Mirror => "mirror",
            Self::Pp => "pp",
            Self::Abs => "abs",
            Self::Pc => "pc",
            Self::Pe => "pe",
            Self::Plaster => "plaster",
            Self::Glass => "glass",
        }
    }

    /// 面板上的中文名。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gold => "金",
            Self::Silver => "银",
            Self::Copper => "铜",
            Self::Iron => "铁",
            Self::Steel => "钢",
            Self::Aluminium => "铝",
            Self::Mirror => "镜子",
            Self::Pp => "PP",
            Self::Abs => "ABS",
            Self::Pc => "PC",
            Self::Pe => "PE",
            Self::Plaster => "石膏",
            Self::Glass => "玻璃",
        }
    }

    /// 预设的材质值。
    ///
    /// 每一项只写 USD `UsdPreviewSurface` 的三个基本输入 `(sRGB 基色, metallic, roughness)`，
    /// 其余输入取规范默认值；玻璃再加 `ior` 与渲染器私有 `refraction`。
    pub fn material(self) -> Material {
        match self {
            // 金属：metallic = 1，diffuseColor = F0（进 Surface 前从 sRGB 解码成线性）；
            // 粗糙度是「常见加工面」的中位值。
            Self::Gold => Material::new(Color::from_hex(0xFFE39D), 1.0, 0.15),
            Self::Silver => Material::new(Color::from_hex(0xFCFAF5), 1.0, 0.08),
            Self::Copper => Material::new(Color::from_hex(0xFAD1C2), 1.0, 0.18),
            Self::Iron => Material::new(Color::from_hex(0xC5C7C8), 1.0, 0.35),
            Self::Steel => Material::new(Color::from_hex(0xD0D1D4), 1.0, 0.28),
            Self::Aluminium => Material::new(Color::from_hex(0xF5F6F6), 1.0, 0.22),
            Self::Mirror => Material::new(Color::WHITE, 1.0, 0.02),

            // 非金属：metallic = 0，diffuseColor = 本体色。
            Self::Pp => Material::new(Color::from_hex(0xF2F1EC), 0.0, 0.35),
            Self::Abs => Material::new(Color::from_hex(0xDAD6CC), 0.0, 0.45),
            Self::Pc => Material::new(Color::from_hex(0xE4EDF0), 0.0, 0.12),
            Self::Pe => Material::new(Color::from_hex(0xF0EFE8), 0.0, 0.55),
            Self::Plaster => Material::new(Color::from_hex(0xE9E5DB), 0.0, 0.88),

            // 透射：USD `inputs:ior` + 渲染器私有折射权重（不是 opacity）。
            Self::Glass => {
                let mut m = Material::new(Color::from_hex(0xEAF4F6), 0.0, 0.04);
                m.set_ior(GLASS_IOR);
                m.set_refraction(GLASS_REFRACTION);
                m
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 表的形状：13 项、按族顺序、每族 7 / 5 / 1；`key` 与 `label` 都不许重。
    #[test]
    fn the_table_has_the_documented_shape() {
        assert_eq!(Preset::ALL.len(), 13);
        assert_eq!(
            Family::ALL,
            &[Family::Metal, Family::NonMetal, Family::Transmissive]
        );

        // 每族项数，与文件头那张表一一对应。
        for (family, expected) in [
            (Family::Metal, 7),
            (Family::NonMetal, 5),
            (Family::Transmissive, 1),
        ] {
            let n = Preset::ALL.iter().filter(|p| p.family() == family).count();
            assert_eq!(n, expected, "{} 族的项数不对", family.key());
        }
        // ALL 必须按族顺序排：面板顺序 = 表顺序，不再二次排序。
        let rank = |f: Family| Family::ALL.iter().position(|g| *g == f).unwrap();
        let mut last = 0usize;
        for p in Preset::ALL {
            let r = rank(p.family());
            assert!(r >= last, "{} 的族顺序乱了", p.key());
            last = r;
        }

        // key 全小写 ASCII 且唯一（存档标识）；label 唯一（面板标题）。
        let mut keys: Vec<&str> = Vec::new();
        let mut labels: Vec<&str> = Vec::new();
        for p in Preset::ALL {
            let k = p.key();
            assert!(!k.is_empty(), "空 key");
            assert!(
                k.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()),
                "{k} 不是全小写 ASCII"
            );
            assert!(!keys.contains(&k), "key 重复：{k}");
            keys.push(k);
            let l = p.label();
            assert!(!labels.contains(&l), "label 重复：{l}");
            labels.push(l);
        }
    }

    /// 每一项都是合法材质：`UsdPreviewSurface` 常量表面、量程内、非 NaN、不透明。
    #[test]
    fn every_preset_is_a_legal_material() {
        for p in Preset::ALL {
            let m = p.material();
            let s = m
                .folded()
                .unwrap_or_else(|| panic!("{} 该是常量 UsdPreviewSurface", p.key()));
            assert!(
                s.metallic.is_finite() && (0.0..=1.0).contains(&s.metallic),
                "{} 的金属度越界：{}",
                p.key(),
                s.metallic
            );
            assert!(
                s.roughness.is_finite() && (0.0..=1.0).contains(&s.roughness),
                "{} 的粗糙度越界：{}",
                p.key(),
                s.roughness
            );
            assert_eq!(
                s.opacity,
                1.0,
                "{} 的 opacity 默认 1.0（镂空/透明，不是透射）",
                p.key()
            );
            assert!(
                m.refraction().is_finite() && (0.0..=1.0).contains(&m.refraction()),
                "{} 的折射权重越界：{}",
                p.key(),
                m.refraction()
            );
            assert!(m.surface().is_untextured(), "{} 不该带贴图图", p.key());
            assert_eq!(
                m.diffuse_color().a,
                255,
                "{} 是实体材质，不该带 alpha",
                p.key()
            );
        }
    }

    /// 族与物理口径一致：金属 `metallic = 1`、非金属与透射 `metallic = 0`；
    /// 透射族只有玻璃，且带真实透射参数（USD `inputs:ior` + 渲染器私有 `refraction`）。
    #[test]
    fn metalness_follows_the_family() {
        for p in Preset::ALL {
            let m = p.material();
            match p.family() {
                Family::Metal => assert_eq!(m.metallic(), 1.0, "{} 必须是金属", p.key()),
                Family::NonMetal | Family::Transmissive => {
                    assert_eq!(m.metallic(), 0.0, "{} 必须是电介质", p.key())
                }
            }
            if p.family() == Family::Transmissive {
                assert_eq!(
                    m.ior(),
                    GLASS_IOR,
                    "{} 的折射率该来自 USD inputs:ior",
                    p.key()
                );
                assert!(
                    m.refraction() > 0.0,
                    "{} 该带渲染器私有折射权重（不是自报种类）",
                    p.key()
                );
            } else {
                assert_eq!(m.refraction(), 0.0, "{} 不该带折射权重", p.key());
            }
        }
        // 镜子归金属：这不是「玻璃类里的特例」，它的金属度就是真 1.0。
        assert_eq!(Preset::Mirror.family(), Family::Metal);
        assert_eq!(Preset::Mirror.material().refraction(), 0.0, "镜子不透光");
        // 石膏归非金属：与塑料同族，只靠粗糙度区分。
        assert_eq!(Preset::Plaster.family(), Family::NonMetal);
    }

    /// 镜面是本表最光滑的一项、石膏是最哑的一项。
    #[test]
    fn mirror_and_plaster_are_the_two_extremes() {
        let mirror = Preset::Mirror.material().roughness();
        let plaster = Preset::Plaster.material().roughness();
        assert!(mirror <= 0.02, "镜子该是近镜面：{mirror}");
        assert!(plaster >= 0.85, "石膏该是全哑：{plaster}");
        for p in Preset::ALL {
            let r = p.material().roughness();
            assert!(r >= mirror, "{} 比镜子还光：{r}", p.key());
            assert!(r <= plaster, "{} 比石膏还哑：{r}", p.key());
        }
    }

    /// 十三项两两不等：表里复制粘贴漏改一行，这条立刻红。
    #[test]
    fn no_two_presets_collide() {
        for (i, a) in Preset::ALL.iter().enumerate() {
            for b in &Preset::ALL[i + 1..] {
                assert_ne!(
                    a.material(),
                    b.material(),
                    "{} 与 {} 的材质完全相同",
                    a.key(),
                    b.key()
                );
            }
        }
    }

    /// 金属的基色是 `F0`：三通道都高（不像「调色板黄」那样某一通道塌到底）。
    /// 金/铜允许偏色，但红通道仍是最亮的那一路；铁/钢/铝/银三通道差别很小。
    #[test]
    fn metal_base_colors_are_reflectance_not_palette() {
        let neutral = [
            Preset::Iron,
            Preset::Steel,
            Preset::Aluminium,
            Preset::Silver,
        ];
        for p in neutral {
            let c = p.material().diffuse_color();
            let spread = c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
            assert!(spread <= 12, "{} 该是中性的：{c:?}", p.key());
            assert!(c.r >= 190, "{} 的 F0 该是亮的：{c:?}", p.key());
        }
        let gold = Preset::Gold.material().diffuse_color();
        assert!(
            gold.r >= gold.g && gold.g >= gold.b,
            "金的 F0 该从红到蓝递减：{gold:?}"
        );
        let copper = Preset::Copper.material().diffuse_color();
        assert!(copper.g > copper.b, "铜该偏红橙（绿 > 蓝）：{copper:?}");
    }

    /// 库不新增第二个转换点：`render_surface()` 递出去的数就是从 `geom23_usd::fold_surface` 折出来的。
    #[test]
    fn the_library_adds_no_second_mapping() {
        for p in Preset::ALL {
            let m = p.material();
            let s = m.render_surface();
            let f = m.folded().expect("常量表面");
            assert_eq!(s.metallic, m.metallic(), "{} 被二次折算", p.key());
            assert_eq!(s.roughness, m.roughness(), "{} 被二次折算", p.key());
            assert_eq!(
                s.metallic,
                f.metallic,
                "{} 的 render_surface 该来自 fold_surface",
                p.key()
            );
            assert_eq!(
                s.roughness,
                f.roughness,
                "{} 的 render_surface 该来自 fold_surface",
                p.key()
            );
        }
    }

    /// 表是只读的：同一项每次取到同一份材质，玻璃的透射参数就在材质里。
    #[test]
    fn presets_are_repeatable_table_values() {
        assert_eq!(Preset::Plaster.material(), Preset::Plaster.material());
        assert_eq!(Preset::Gold.material(), Preset::Gold.material());
        assert_ne!(Preset::Plaster.material(), Preset::Gold.material());

        let glass = Preset::Glass.material();
        assert_eq!(glass.ior(), GLASS_IOR);
        assert_eq!(glass.refraction(), GLASS_REFRACTION);
    }
}
