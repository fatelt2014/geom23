// 代码风格鸿蒙化
// USD 未涉及：抗锯齿只作用于引擎软光栅 / 内置视口的颜色输出，不读写 USD。
/*!
是什么：**引擎抗锯齿唯一参数配置表**——光栅化渲染器（`RasterCpu`）与内置视口渲染器
（`ViewportCpu`）共用的全部抗锯齿开关与参数都集中在本文件，调抗锯齿只改这里，不在调用点
另写一份常量。

当前实现（**文字 / 2D 矢量 / 3D 图形三条路径分开处理**，V2 同口径）：
- **文字**：随 SDK 内置 HarmonyOS Sans SC Regular；字形轮廓按 **0.1 设备像素自适应细分**
  后走解析覆盖率光栅化（每像素 16 条子扫描线 + 横向解析重叠），整数笔位 / 基线落位，
  字形覆盖率直接在线性预乘缓冲按 `coverage × color.a` 混合（不做 sRGB 覆盖率压暗）；
- **2D 矢量**：路径先变换到像素空间再按 **0.1 设备像素容差** 自适应展平，解析覆盖率光栅化
  （默认 16 条子扫描线 + 横向解析覆盖），不经过 3D 的 MSAA / SSAA / TAA / FXAA；
- **3D 图形**：四套独立方案 + 一份策略表（`09_aa/`）——
  `01_msaa.rs` 边缘多重采样、`02_ssaa.rs` 全画幅超采样入口（算法在 SDK `geom23_soft::ssaa`）、
  `03_taa` 多帧历史混合 + Halton 抖动（算法在 SDK `geom23_image::taa`，已内联进 `09_aa/00_mod.rs`）、
  `04_fxaa.rs` 屏幕空间亮度边缘混合（算法在 SDK `geom23_image::fxaa`，本文件只转发配置阈值）、
  `05_policy.rs` 质量档 × 技术选择 × 设备能力策略表；UI 覆盖层在 3D 出图之后绘制，不进 3D AA。

路径追踪渲染器的抗锯齿由采样器抖动 + 每轮样本数提供，口径归
`03_3d/01_renderer/01_parameter.rs` 的 `spp` / `target_rounds`，本文件不重复定义。

怎么用：
1. 直接改下面「一、默认值」里的常量（`ENABLED` / `MODE` / `SSAA_SCALE` / `APPLY_RASTER`
   / `APPLY_VIEWPORT`）后重新编译；
2. 或运行时用环境变量覆盖（见「二、环境变量」），不必改源码：
   - 3D 软光栅 / 内置视口 SSAA：`GEOM23_AA_MODE=off|ssaa`、`GEOM23_AA_SCALE=1..=4`、
     `GEOM23_AA_RASTER=0|1`、`GEOM23_AA_VIEWPORT=0|1`；
   - 2D / UI / 面板采样档位：`GEOM23_AA_BACKDROP_SAMPLES`、
     `GEOM23_AA_UI_GLYPH_SAMPLES`、`GEOM23_AA_UI_SHAPE_SAMPLES`、
     `GEOM23_AA_PANEL_GLYPH_SAMPLES`、`GEOM23_AA_PANEL_BOARD_SAMPLES`（取值 `1..=8`；
     矢量路径纵向子扫描线数 = 档位 × 4，`4` = 每像素 16 条子扫描线 + 横向解析覆盖）。

边界：
- `SSAA_SCALE` 越大边缘越平滑：不透明场景只对边缘像素按 `scale²` 采样（不是全画幅按平方放大），
  默认 `4` = 边缘每像素 16 子样本（17 级覆盖率）；含半透明件时才退回全画幅超采样，填充开销按平方增长；
- 所有超采样 / 降采样都在 `geom23_soft` 内完成，零三方依赖、无 `unsafe`；
- 改抗锯齿参数不需要改 `01_parameter.rs` 的渲染参数表，两者互不重复真值。
*/

use std::sync::OnceLock;

/// 抗锯齿模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AntialiasMode {
    /// 关闭：按 1× 原始画幅光栅化，不做超采样。
    Off,
    /// 超采样抗锯齿：按 [`AntialiasConfig::ssaa_scale`] × 同倍数子样本做边缘自适应重采样。
    Ssaa,
}

impl AntialiasMode {
    /// 解析文本（大小写不敏感）：`off` / `none` / `0` = [`AntialiasMode::Off`]；
    /// `ssaa` / `on` / `1` = [`AntialiasMode::Ssaa`]；其余返回 `None`。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "0" | "false" => Some(Self::Off),
            "ssaa" | "on" | "1" | "true" => Some(Self::Ssaa),
            _ => None,
        }
    }
}

/// 3D 抗锯齿质量档（V2 `23_aa::AaLevel` 同口径）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AaLevel {
    /// 关闭全部 3D 抗锯齿。
    Off,
    /// 低：仅 FXAA。
    Low,
    /// 中：MSAA 2×（多采样不足时 SSAA 2× 代偿）。
    Medium,
    /// 高（默认）：MSAA 4× + TAA 8 帧历史。
    High,
    /// 极高：MSAA 4× + TAA 16 帧历史。
    Ultra,
    /// 自动：按视口大小 / 省电 / 能力自动选档。
    Auto,
}

impl AaLevel {
    /// 解析档位文本：`off/low/medium/high/ultra/auto`（大小写不敏感）。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "0" => Some(Self::Off),
            "low" | "1" => Some(Self::Low),
            "medium" | "mid" | "2" => Some(Self::Medium),
            "high" | "3" => Some(Self::High),
            "ultra" | "4" => Some(Self::Ultra),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }
}

/// 3D 抗锯齿技术选择（V2 `23_aa::AaTech` 同口径：自动 / 四套独立方案）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AaTech {
    /// 按档位策略表自动组合（默认）。
    Auto,
    /// 全画幅超采样：按倍率放大渲染后 box / tent 降采样。
    Ssaa,
    /// 边缘多重采样：只在轮廓像素做多子样本解析覆盖。
    Msaa,
    /// 时间抗锯齿：多帧历史混合，限制历史权重防拖影。
    Taa,
    /// 屏幕空间抗锯齿：亮度边缘检测 + 沿线双线性混合。
    Fxaa,
}

impl AaTech {
    /// 解析技术文本：`auto/ssaa/msaa/taa/fxaa`（大小写不敏感）。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "auto" | "0" => Some(Self::Auto),
            "ssaa" | "supersample" | "1" => Some(Self::Ssaa),
            "msaa" | "multisample" | "2" => Some(Self::Msaa),
            "taa" | "temporal" | "3" => Some(Self::Taa),
            "fxaa" | "4" => Some(Self::Fxaa),
            _ => None,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 一、默认值（改这里即改抗锯齿默认行为）
// ═══════════════════════════════════════════════════════════════════════════

/// 抗锯齿总开关：`false` 等价于 [`AntialiasMode::Off`]。
pub const ENABLED: bool = true;
/// 默认抗锯齿模式（见 [`AntialiasMode`]，仅用于旧 `GEOM23_AA_MODE=off` 总开关口径）。
pub const MODE: AntialiasMode = AntialiasMode::Ssaa;
/// 3D 抗锯齿质量档默认值（`High` = MSAA 4×；`Auto` 默认不叠加 TAA，避免无抖动/无运动矢量时重影与闪屏；本文件可按需改）。
pub const AA_LEVEL: AaLevel = AaLevel::High;
/// 3D 抗锯齿技术默认选择（Auto = 按档位策略表组合；也可强制 msaa/ssaa/taa/fxaa；要时间抗锯齿需显式设 taa）。
pub const AA_TECH: AaTech = AaTech::Auto;
/// TAA 高 / 极高档历史帧数（V2 `23_aa::policy` 同口径）。
pub const TAA_HISTORY_HIGH: u32 = 8;
/// TAA 极高档历史帧数。
pub const TAA_HISTORY_ULTRA: u32 = 16;
/// TAA 历史邻域夹紧强度（V2 `TaaDesc::clamp` 同口径，`0` = 不夹紧会拖影；
/// 每档按 8/255 颜色级向 3×3 当前帧邻域外扩，压住运动鬼影）。
pub const TAA_CLAMP: f32 = 1.0;
/// FXAA 边缘对比度阈值（V2 口径 0.06，sRGB 显示空间亮度）。
pub const FXAA_EDGE_THRESHOLD: f32 = 0.06;
/// FXAA 亚像素上限（0.75，越大越保守、越不糊）。
pub const FXAA_SUBPIXEL_QUALITY: f32 = 0.75;
/// FXAA 沿边缘搜索步数（V2 口径 8 步 × 4 轮）。
pub const FXAA_SEARCH_STEPS: u32 = 8;
/// 默认超采样倍数（每轴子样本数）：`4` = 边缘每像素 16 个子样本；`1` = 不做超采样。
pub const SSAA_SCALE: u32 = 4;
/// 超采样倍数下限（`1` = 1×，无超采样）。
pub const SSAA_SCALE_MIN: u32 = 1;
/// 超采样倍数上限（防止误填过大值导致填充开销爆炸）。
pub const SSAA_SCALE_MAX: u32 = 4;
/// 光栅化渲染器（`RasterCpu`）是否应用抗锯齿。
pub const APPLY_RASTER: bool = true;
/// 内置视口渲染器（`ViewportCpu`）是否应用抗锯齿。
pub const APPLY_VIEWPORT: bool = true;

/// 二维背景 / 画布采样档位（矢量纵向子扫描线数 = 档位 × 4；默认 `4` = 每像素 16 条 + 横向解析覆盖）。
/// 作用于 `10_graphic_2d` 与 `21_ui_components` 的二维视口 / 矢量图形。
pub const BACKDROP_SAMPLES: u32 = 4;
/// UI 文字字形覆盖率采样档位（每轴子样本数）。
pub const UI_GLYPH_SAMPLES: u32 = 4;
/// UI 矢量图形（圆角、图标等）填充采样档位（每轴子样本数）。
pub const UI_SHAPE_SAMPLES: u32 = 4;
/// 性能面板文字字形覆盖率采样档位（每轴子样本数）。
pub const PANEL_GLYPH_SAMPLES: u32 = 4;
/// 性能面板圆角底板填充采样档位（每轴子样本数）。
pub const PANEL_BOARD_SAMPLES: u32 = 4;
/// 采样档位下限（`1` = 每轴 1 档，矢量纵向子扫描线数 4 条；完全关闭用 3D `MODE=off`）
pub const SAMPLES_MIN: u32 = 1;
/// 采样档位上限（防止误填过大值导致 2D / UI 绘制开销爆炸）。
pub const SAMPLES_MAX: u32 = 8;

/// 默认参数全集；[`config`] 读取失败或未设环境变量时回落到这里。
pub const DEFAULT: AntialiasConfig = AntialiasConfig {
    mode: if ENABLED { MODE } else { AntialiasMode::Off },
    level: AA_LEVEL,
    tech: AA_TECH,
    ssaa_scale: SSAA_SCALE,
    apply_raster: APPLY_RASTER,
    apply_viewport: APPLY_VIEWPORT,
    backdrop_samples: BACKDROP_SAMPLES,
    ui_glyph_samples: UI_GLYPH_SAMPLES,
    ui_shape_samples: UI_SHAPE_SAMPLES,
    panel_glyph_samples: PANEL_GLYPH_SAMPLES,
    panel_board_samples: PANEL_BOARD_SAMPLES,
};

// ═══════════════════════════════════════════════════════════════════════════
// 二、环境变量（运行时覆盖默认值；改文件后可不设）
// ═══════════════════════════════════════════════════════════════════════════

/// 抗锯齿模式环境变量：`off` / `ssaa`。
pub const ENV_MODE: &str = "GEOM23_AA_MODE";
/// 3D 质量档环境变量：`off / low / medium / high / ultra / auto`。
pub const ENV_LEVEL: &str = "GEOM23_AA_LEVEL";
/// 3D 技术环境变量：`auto / msaa / ssaa / taa / fxaa`。
pub const ENV_TECH: &str = "GEOM23_AA_TECH";
/// 超采样倍数环境变量：`1..=4`（每轴子样本数）。
pub const ENV_SCALE: &str = "GEOM23_AA_SCALE";
/// 光栅化渲染器开关环境变量：`0` / `1`。
pub const ENV_RASTER: &str = "GEOM23_AA_RASTER";
/// 内置视口渲染器开关环境变量：`0` / `1`。
pub const ENV_VIEWPORT: &str = "GEOM23_AA_VIEWPORT";
/// 二维背景 / 画布合成采样档位环境变量：`1..=8`。
pub const ENV_BACKDROP_SAMPLES: &str = "GEOM23_AA_BACKDROP_SAMPLES";
/// UI 文字字形采样档位环境变量：`1..=8`。
pub const ENV_UI_GLYPH_SAMPLES: &str = "GEOM23_AA_UI_GLYPH_SAMPLES";
/// UI 矢量图形采样档位环境变量：`1..=8`。
pub const ENV_UI_SHAPE_SAMPLES: &str = "GEOM23_AA_UI_SHAPE_SAMPLES";
/// 性能面板文字字形采样档位环境变量：`1..=8`。
pub const ENV_PANEL_GLYPH_SAMPLES: &str = "GEOM23_AA_PANEL_GLYPH_SAMPLES";
/// 性能面板圆角底板采样档位环境变量：`1..=8`。
pub const ENV_PANEL_BOARD_SAMPLES: &str = "GEOM23_AA_PANEL_BOARD_SAMPLES";

// ═══════════════════════════════════════════════════════════════════════════
// 三、参数值对象与读取
// ═══════════════════════════════════════════════════════════════════════════

/// 抗锯齿可调参数全集（引擎内唯一真值；由本文件常量 / 环境变量折出）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AntialiasConfig {
    /// 模式：关闭 / SSAA（兼容旧开关）。
    pub mode: AntialiasMode,
    /// 3D 抗锯齿质量档。
    pub level: AaLevel,
    /// 3D 抗锯齿技术选择。
    pub tech: AaTech,
    /// 每轴超采样倍数（`1..=SSAA_SCALE_MAX`；`1` 等价无超采样）。
    pub ssaa_scale: u32,
    /// 光栅化渲染器是否应用。
    pub apply_raster: bool,
    /// 内置视口渲染器是否应用。
    pub apply_viewport: bool,
    /// 二维背景 / 画布合成采样档位（每轴子样本数）。
    pub backdrop_samples: u32,
    /// UI 文字字形采样档位（每轴子样本数）。
    pub ui_glyph_samples: u32,
    /// UI 矢量图形采样档位（每轴子样本数）。
    pub ui_shape_samples: u32,
    /// 性能面板文字字形采样档位（每轴子样本数）。
    pub panel_glyph_samples: u32,
    /// 性能面板圆角底板采样档位（每轴子样本数）。
    pub panel_board_samples: u32,
}

impl AntialiasConfig {
    /// 夹取非法值：倍数夹到 `SSAA_SCALE_MIN..=SSAA_SCALE_MAX`；关闭模式下倍数归一成 `1`；
    /// 其余采样档位夹到 `SAMPLES_MIN..=SAMPLES_MAX`。
    #[must_use]
    pub const fn normalized(mut self) -> Self {
        if self.ssaa_scale < SSAA_SCALE_MIN {
            self.ssaa_scale = SSAA_SCALE_MIN;
        } else if self.ssaa_scale > SSAA_SCALE_MAX {
            self.ssaa_scale = SSAA_SCALE_MAX;
        }
        if matches!(self.mode, AntialiasMode::Off) {
            self.ssaa_scale = 1;
        }
        self.backdrop_samples = clamp_samples(self.backdrop_samples);
        self.ui_glyph_samples = clamp_samples(self.ui_glyph_samples);
        self.ui_shape_samples = clamp_samples(self.ui_shape_samples);
        self.panel_glyph_samples = clamp_samples(self.panel_glyph_samples);
        self.panel_board_samples = clamp_samples(self.panel_board_samples);
        self
    }

    /// 对光栅化渲染器实际应使用的每轴子样本数；`1` 表示按 1× 直接画（不超采样）。
    #[must_use]
    pub const fn raster_scale(self) -> u32 {
        let config = self.normalized();
        if !config.apply_raster {
            1
        } else {
            config.ssaa_scale
        }
    }

    /// 对内置视口渲染器实际应使用的每轴子样本数；`1` 表示按 1× 直接画（不超采样）。
    #[must_use]
    pub const fn viewport_scale(self) -> u32 {
        let config = self.normalized();
        if !config.apply_viewport {
            1
        } else {
            config.ssaa_scale
        }
    }

    /// 是否对光栅化渲染器开启超采样（子样本数 > 1）。
    #[must_use]
    pub const fn raster_enabled(self) -> bool {
        self.raster_scale() > 1
    }

    /// 是否对内置视口渲染器开启超采样（子样本数 > 1）。
    #[must_use]
    pub const fn viewport_enabled(self) -> bool {
        self.viewport_scale() > 1
    }
}

/// 当前生效的抗锯齿配置：默认值 + 环境变量覆盖（解析失败 / 越界时回落默认并夹取）。
///
/// 读取一次后进程内缓存（`OnceLock`），运行时切换环境变量需重启案例进程生效。
#[must_use]
pub fn config() -> AntialiasConfig {
    static CACHED: OnceLock<AntialiasConfig> = OnceLock::new();
    *CACHED.get_or_init(load_config)
}

/// 读取并合并环境变量（公开供单测 / 诊断直接验证，不经过缓存）。
#[must_use]
pub fn load_config() -> AntialiasConfig {
    let mode = std::env::var(ENV_MODE)
        .ok()
        .and_then(|text| AntialiasMode::parse(&text))
        .unwrap_or(DEFAULT.mode);
    let level = std::env::var(ENV_LEVEL)
        .ok()
        .and_then(|text| AaLevel::parse(&text))
        .unwrap_or(DEFAULT.level);
    let tech = std::env::var(ENV_TECH)
        .ok()
        .and_then(|text| AaTech::parse(&text))
        .unwrap_or(DEFAULT.tech);
    let ssaa_scale = std::env::var(ENV_SCALE)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
        .unwrap_or(DEFAULT.ssaa_scale);
    let apply_raster = std::env::var(ENV_RASTER)
        .ok()
        .and_then(|text| parse_bool(&text))
        .unwrap_or(DEFAULT.apply_raster);
    let apply_viewport = std::env::var(ENV_VIEWPORT)
        .ok()
        .and_then(|text| parse_bool(&text))
        .unwrap_or(DEFAULT.apply_viewport);
    AntialiasConfig {
        mode,
        level,
        tech,
        ssaa_scale,
        apply_raster,
        apply_viewport,
        backdrop_samples: env_samples(ENV_BACKDROP_SAMPLES, DEFAULT.backdrop_samples),
        ui_glyph_samples: env_samples(ENV_UI_GLYPH_SAMPLES, DEFAULT.ui_glyph_samples),
        ui_shape_samples: env_samples(ENV_UI_SHAPE_SAMPLES, DEFAULT.ui_shape_samples),
        panel_glyph_samples: env_samples(ENV_PANEL_GLYPH_SAMPLES, DEFAULT.panel_glyph_samples),
        panel_board_samples: env_samples(ENV_PANEL_BOARD_SAMPLES, DEFAULT.panel_board_samples),
    }
    .normalized()
}

/// 读取一个采样档位环境变量；未设 / 非法时回落 `fallback`，合法值随后交给 [`AntialiasConfig::normalized`] 夹取。
fn env_samples(name: &str, fallback: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
        .unwrap_or(fallback)
}

/// 采样档位夹取。
const fn clamp_samples(value: u32) -> u32 {
    if value < SAMPLES_MIN {
        SAMPLES_MIN
    } else if value > SAMPLES_MAX {
        SAMPLES_MAX
    } else {
        value
    }
}

/// 当前 3D 抗锯齿质量档。
#[must_use]
pub fn level() -> AaLevel {
    config().level
}

/// 当前 3D 抗锯齿技术选择。
#[must_use]
pub fn tech() -> AaTech {
    config().tech
}

/// 二维背景 / 画布合成采样档位（`1` = 无超采样）。
#[must_use]
pub fn backdrop_samples() -> u32 {
    config().backdrop_samples
}

/// UI 文字字形采样档位。
#[must_use]
pub fn ui_glyph_samples() -> u32 {
    config().ui_glyph_samples
}

/// UI 矢量图形采样档位。
#[must_use]
pub fn ui_shape_samples() -> u32 {
    config().ui_shape_samples
}

/// 性能面板文字字形采样档位。
#[must_use]
pub fn panel_glyph_samples() -> u32 {
    config().panel_glyph_samples
}

/// 性能面板圆角底板采样档位。
#[must_use]
pub fn panel_board_samples() -> u32 {
    config().panel_board_samples
}

/// 光栅化渲染器当前应使用的超采样倍数（`1` = 关闭）。
#[must_use]
pub fn raster_scale() -> u32 {
    config().raster_scale()
}

/// 内置视口渲染器当前应使用的超采样倍数（`1` = 关闭）。
#[must_use]
pub fn viewport_scale() -> u32 {
    config().viewport_scale()
}

/// 解析布尔文本：`1/true/on/yes` → `true`，`0/false/off/no` → `false`，其余 `None`。
fn parse_bool(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_constants() {
        let config = DEFAULT.normalized();
        assert_eq!(config.mode, AntialiasMode::Ssaa);
        assert_eq!(config.ssaa_scale, SSAA_SCALE);
        assert_eq!(config.apply_raster, APPLY_RASTER);
        assert_eq!(config.apply_viewport, APPLY_VIEWPORT);
        assert_eq!(config.backdrop_samples, BACKDROP_SAMPLES);
        assert_eq!(config.ui_glyph_samples, UI_GLYPH_SAMPLES);
        assert_eq!(config.ui_shape_samples, UI_SHAPE_SAMPLES);
        assert_eq!(config.panel_glyph_samples, PANEL_GLYPH_SAMPLES);
        assert_eq!(config.panel_board_samples, PANEL_BOARD_SAMPLES);
        assert!(config.raster_enabled());
        assert!(config.viewport_enabled());
        assert_eq!(config.raster_scale(), SSAA_SCALE);
        assert_eq!(config.viewport_scale(), SSAA_SCALE);
    }

    #[test]
    fn normalized_clamps_scale_and_off_disables_supersampling() {
        let too_big = AntialiasConfig {
            mode: AntialiasMode::Ssaa,
            ssaa_scale: 999,
            apply_raster: true,
            apply_viewport: true,
            ..DEFAULT
        }
        .normalized();
        assert_eq!(too_big.ssaa_scale, SSAA_SCALE_MAX);
        let zero = AntialiasConfig {
            mode: AntialiasMode::Ssaa,
            ssaa_scale: 0,
            apply_raster: true,
            apply_viewport: true,
            ..DEFAULT
        }
        .normalized();
        assert_eq!(zero.ssaa_scale, SSAA_SCALE_MIN);
        let off = AntialiasConfig {
            mode: AntialiasMode::Off,
            ssaa_scale: 4,
            apply_raster: true,
            apply_viewport: true,
            ..DEFAULT
        }
        .normalized();
        assert_eq!(off.ssaa_scale, 1);
        assert_eq!(off.raster_scale(), 1);
        assert_eq!(off.viewport_scale(), 1);
        let samples = AntialiasConfig {
            backdrop_samples: 0,
            ui_glyph_samples: 99,
            ui_shape_samples: 0,
            panel_glyph_samples: 99,
            panel_board_samples: 1,
            ..DEFAULT
        }
        .normalized();
        assert_eq!(samples.backdrop_samples, SAMPLES_MIN);
        assert_eq!(samples.ui_glyph_samples, SAMPLES_MAX);
        assert_eq!(samples.ui_shape_samples, SAMPLES_MIN);
        assert_eq!(samples.panel_glyph_samples, SAMPLES_MAX);
        assert_eq!(samples.panel_board_samples, 1);
    }

    #[test]
    fn per_renderer_switches_are_independent() {
        let only_raster = AntialiasConfig {
            mode: AntialiasMode::Ssaa,
            ssaa_scale: 3,
            apply_raster: true,
            apply_viewport: false,
            ..DEFAULT
        };
        assert_eq!(only_raster.raster_scale(), 3);
        assert_eq!(only_raster.viewport_scale(), 1);
        assert!(only_raster.raster_enabled());
        assert!(!only_raster.viewport_enabled());
    }

    #[test]
    fn parsers_handle_valid_and_invalid_text() {
        assert_eq!(AntialiasMode::parse(" SSAA "), Some(AntialiasMode::Ssaa));
        assert_eq!(AntialiasMode::parse("off"), Some(AntialiasMode::Off));
        assert_eq!(AntialiasMode::parse("fxaa"), None);
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool("on"), Some(true));
        assert_eq!(parse_bool("0"), Some(false));
        assert_eq!(parse_bool("off"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }
}
