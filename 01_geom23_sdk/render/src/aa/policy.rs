// USD 符合性待核：未过契约 §21 三闸
//! 是什么：档位到技术组合的映射。
//! 参数和返回：Level 六档；AaCaps；Plan；plan(level, path, caps)；RebuildGate（300ms 防抖）。
//! 一般用法：查询得到方案后按 need_rebuild 在帧末重建。
//! 用在案例：暂无

use super::fxaa::FxaaDesc;
use super::msaa::{COMMON_SAMPLES, MsaaDesc, Resolve, pick_samples, vram_bytes};
use super::ssaa::{SsaaDesc, target_size, vram_bytes as ssaa_vram_bytes};
use super::taa::TaaDesc;

// 渲染路径本身归 `core::view`（`engine` 的 `render` 是可选 feature，`Telemetry` 必须在
// 所有 feature 组合下都能拿到它，所以类型不能住在本 crate）。这里只 `pub use` 一次，
// 让 `aa::policy::Path` 与门面导出的 `AaPath` 继续可用，**不新增第二份定义**。
pub use geom23_core::view::Path;

/// 画质档位。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    /// 关闭（排障用：「先关掉画质看看还花屏吗」）。
    Off,
    /// 低：集成显卡 / 远程桌面；开局默认就是这一档，见 [`DEFAULT_LEVEL`]。
    Low,
    /// 中：单采样代偿下落成 SSAA 2×（整帧 4 倍填充），不作开局默认。
    Medium,
    /// 高：独立显卡。
    High,
    /// 极致：截屏 / 演示。
    Ultra,
    /// 自动：按 `caps` 一次性评估。
    Auto,
}

impl Level {
    /// 档位名，给设置界面用。
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "关闭",
            Self::Low => "低",
            Self::Medium => "中",
            Self::High => "高",
            Self::Ultra => "极致",
            Self::Auto => "自动",
        }
    }

    /// 降一档（`Auto` 以下不越过 `Off`）。
    ///
    /// **只用于降档**：升档会重建 target，必须由用户手动触发。
    pub const fn down(self) -> Self {
        match self {
            Self::Auto | Self::Ultra => Self::High,
            Self::High => Self::Medium,
            Self::Medium => Self::Low,
            Self::Low | Self::Off => Self::Off,
        }
    }

    /// 两档之间取低者。
    pub const fn min(self, other: Self) -> Self {
        // `Auto` 不能参与大小比较（它是要被解析的输入），先各自解析掉再比。
        let a = if matches!(self, Self::Auto) {
            Self::Medium
        } else {
            self
        };
        let b = if matches!(other, Self::Auto) {
            Self::Medium
        } else {
            other
        };
        if (a as u8) <= (b as u8) { a } else { b }
    }
}

/// 设备输入：只摘本模块用得到的字段。
///
/// 这不是 `gpu::caps::Caps` 的副本——`gpu` 落地后由适配层从这里填，
/// 本模块不认识设备枚举与扩展名，因此也不会跟着 `gpu` 的演进改签名。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AaCaps {
    /// 最大采样数（1/2/4/8，桌面可能 16）。
    pub max_samples: u8,
    /// 单边最大纹理尺寸。
    pub max_texture_dim: u32,
    /// 设备允许的最大未压缩位深（32 = RGBA8 原始；16 = 只接受 16bpp 及以下）。
    pub max_tex_bpp: u16,
    /// 是否支持浮点颜色目标（TAA 的历史缓冲需要）。
    pub float_targets: bool,
    /// 是否集成显卡（Auto 规则 1）。
    pub integrated_gpu: bool,
    /// 是否省电模式（Auto 规则 3）。
    pub battery_saver: bool,
    /// 是否高 DPI（2D 在高 DPI 下才值得上 SSAA）。
    pub high_dpi: bool,
    /// 视口物理像素尺寸。
    pub viewport: (u32, u32),
    /// 可用显存字节数（0 表示未知，跳过预检）。
    pub free_vram_bytes: u64,
}

impl Default for AaCaps {
    fn default() -> Self {
        Self {
            max_samples: 8,
            max_texture_dim: 16384,
            max_tex_bpp: 32,
            float_targets: true,
            integrated_gpu: false,
            battery_saver: false,
            high_dpi: false,
            viewport: (1920, 1080),
            free_vram_bytes: 0,
        }
    }
}

impl AaCaps {
    /// 「没有任何设备限制」的一份能力表：采样数 8、纹理 16384、浮点目标可用、显存不预检。
    ///
    /// 用途只有一个：让**与设备无关**的调用方（案例面板、离线出图）走同一条 `plan` 逻辑，
    /// 不必为了「我不想按显卡猜」而另写一份档位表。
    pub const UNLIMITED: Self = Self {
        max_samples: 8,
        max_texture_dim: 16384,
        max_tex_bpp: 32,
        float_targets: true,
        integrated_gpu: false,
        battery_saver: false,
        high_dpi: true,
        viewport: (1920, 1080),
        free_vram_bytes: 0,
    };
}

/// 设备无关的档位解析：等价 `plan(level, path, &AaCaps::UNLIMITED)`。
///
/// **抗锯齿与设备无关**是本仓的明文口径：技术组合只由「档位 + 路径」决定，
/// 设备差异只影响「实际能不能开满」，那属于设备侧的事（`gpu` 落地后再由适配层
/// 用带 `caps` 的那一版做降级并记 `Limit`），不该渗进技术选择。
pub fn plan_plain(level: Level, path: Path) -> Plan {
    plan(level, path, &AaCaps::UNLIMITED)
}

/// 默认档位：三维默认只开 FXAA；TAA 是可选项，SSAA 只作画质对照档。
///
/// 选 [`Level::Low`] 而不是 [`Level::Medium`] 的理由：本工程两条后端都是单采样，
/// 「中」档在单采样代偿下落成 SSAA 2×（整帧 4 倍填充），不适合当开局默认；
/// FXAA 是一遍屏幕空间后处理，成本最低且不放大渲染分辨率。
///
/// **「默认」全库只有这一处定义**：[`Level::default()`] 与 [`default_plan`] 都从这里取。
pub const DEFAULT_LEVEL: Level = Level::Low;

/// [`Level::default()`] 就是这个常量，不再另给一个默认值。
///
/// 曾经有两套：`Level` 派生的 `Default` 落在 `Medium`（注释也写「中：默认」），
/// 开局 `default_plan()` 却走 [`DEFAULT_LEVEL`]（`Low`），调用方走哪条就落哪一档。
impl Default for Level {
    fn default() -> Self {
        DEFAULT_LEVEL
    }
}

/// 默认计划（设备无关）：开局档位 = [`DEFAULT_LEVEL`]。
pub fn default_plan(path: Path) -> Plan {
    plan_plain(DEFAULT_LEVEL, path)
}

/// 交互期降档：拖拽 / 连续输入期间，去掉 SSAA 放大、MSAA 多重采样与 TAA 时域
/// 累积，只保留屏幕空间 FXAA；静止后由调用方换回空闲计划。
///
/// 为什么这样砍：
/// - SSAA 按倍率放大整帧渲染分辨率，成本随倍率平方涨，交互期不该付这笔；
/// - TAA 在相机持续移动时历史对不上，只会拖影（突变即失效）；
/// - FXAA 只过一遍屏幕空间边缘混合，留着不丢边缘，是交互期的兜底抗锯齿。
///
/// 返回的是**派生副本**：不改调用方手里的空闲计划，静止时直接还原即可。
pub fn interactive_downgrade(base: Plan) -> Plan {
    Plan {
        msaa: 1,
        resolve: base.resolve,
        fxaa: base.fxaa,
        taa: false,
        taa_history: 0,
        ssaa: 1,
        max_tex_bpp: base.max_tex_bpp,
        limited_by: base.limited_by,
    }
}

/// 用户可选的**算法**（12-14 加）：档位定「花多少」，算法定「走哪条路」。
///
/// 为什么放在 SDK 而不是案例：算法选择的结果（`Plan` 的哪个字段被裁掉）是**规范语义**，
/// 早期案例 的调试台必须逐字节一致。案例只负责把它画出来。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tech {
    /// 自动：完全按档位策略（默认）。
    #[default]
    Auto,
    /// 只用超采样：SSAA 倍率取档位给的，不叠 TAA / FXAA。
    Ssaa,
    /// 只用多重采样：本档没有多采样缓冲时按同子样本数落成 SSAA（单采样代偿）。
    Msaa,
    /// 只用时域累积：SSAA 退回 1×，不叠 FXAA；浮点历史缺失时如实关闭。
    Taa,
    /// 只用屏幕空间：SSAA 退回 1×，不开 TAA。
    Fxaa,
}

impl Tech {
    /// 全部五种（面板顺序 = 这个数组的顺序）。
    pub const ALL: [Tech; 5] = [Tech::Auto, Tech::Ssaa, Tech::Msaa, Tech::Taa, Tech::Fxaa];

    /// 稳定的短键（面板回写 / 环境变量用，改文案不改键）。
    pub const fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Ssaa => "ssaa",
            Self::Msaa => "msaa",
            Self::Taa => "taa",
            Self::Fxaa => "fxaa",
        }
    }

    /// 面板上显示的名字。
    pub const fn name(self) -> &'static str {
        match self {
            // 算法名就用缩写，不缀中文（中文解释放文档与说明行，面板上不加括号后缀）。
            Self::Auto => "Auto",
            Self::Ssaa => "SSAA",
            Self::Msaa => "MSAA",
            Self::Taa => "TAA",
            Self::Fxaa => "FXAA",
        }
    }

    /// 短键 → 枚举（环境变量与面板动作共用这一处）。
    pub fn from_key(text: &str) -> Option<Self> {
        let t = text.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|x| x.key() == t)
    }
}

/// 算法对档位底稿做的**裁剪**：只关掉不该叠的、把倍率压回去，不新增任何阈值或倍率。
///
/// `caps` 只用来判断「本档有没有浮点历史 / 多采样缓冲」，决定 TAA 能不能留、MSAA 要不要落成 SSAA。
/// 这两条与单采样代偿规则是同一份口径——`plan` 出底稿，这里只做减法。
pub fn trim(plan: Plan, tech: Tech, caps: &AaCaps, multisample_available: bool) -> Plan {
    let mut p = plan;
    match tech {
        Tech::Auto => {}
        Tech::Ssaa => {
            p.msaa = 1;
            p.taa = false;
            p.taa_history = 0;
            p.fxaa = false;
        }
        Tech::Msaa => {
            p.taa = false;
            p.taa_history = 0;
            p.fxaa = false;
            if !multisample_available {
                // 没有多采样缓冲：按 §二 用同子样本数的 SSAA 代偿（至少 2×）。
                p.ssaa = p.ssaa.max(2);
                p.msaa = 1;
                p.limited_by = Some(Limit::Samples);
            }
        }
        Tech::Taa => {
            p.ssaa = 1;
            p.msaa = 1;
            p.fxaa = false;
            if !caps.float_targets {
                p.taa = false;
                p.taa_history = 0;
            }
        }
        Tech::Fxaa => {
            p.ssaa = 1;
            p.msaa = 1;
            p.taa = false;
            p.taa_history = 0;
            p.fxaa = true;
        }
    }
    // 单采样后端：任何技术下残留的 MSAA 都要落成同子样本数的 SSAA（单采样代偿）。
    // 这条对 `Auto` / `Ssaa` 也必须生效——否则「中」档（= MSAA 2×）在 CPU 软光栅上
    // 会被 `pick_samples` 压成 1，整份计划变成空的，面板上写着「中」画面却一处没抗，
    // 用户只会以为抗锯齿坏了。
    if !multisample_available && p.msaa > 1 {
        p.ssaa = p.ssaa.max(p.msaa.min(4));
        p.msaa = 1;
        p.limited_by = Some(Limit::Samples);
    }
    p
}

/// 被什么限制降了级。非 `None` 时调用方应记一条 diag——
/// 「用户设了 4×，实际 2×」必须让人知道，而不是静默变清晰度。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Limit {
    /// 设备最大采样数不够。
    Samples,
    /// 单边纹理尺寸上限截断了 SSAA 倍率。
    TextureDim,
    /// 可用显存不够，降了一档。
    Vram,
}

/// 一档对应的具体技术组合。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plan {
    /// MSAA 采样数（1 = 关闭）。
    pub msaa: u8,
    /// resolve 方式。
    pub resolve: Resolve,
    /// 是否开 FXAA（后处理，sRGB 之后）。
    pub fxaa: bool,
    /// 是否开 TAA（tone map 之前）。
    pub taa: bool,
    /// TAA 历史累积帧数（`taa == false` 时无意义）。
    pub taa_history: u8,
    /// SSAA 倍率（1 = 关闭）。
    pub ssaa: u8,
    /// 允许的纹理最大位深，交给 `gpu::compress::support` 选格式。
    pub max_tex_bpp: u16,
    /// 被限制降级的来源。
    pub limited_by: Option<Limit>,
}

impl Plan {
    /// 全部关闭（`Level::Off` + 3D 路径的结果）。
    pub const OFF: Self = Self {
        msaa: 1,
        resolve: Resolve::Average,
        fxaa: false,
        taa: false,
        taa_history: 0,
        ssaa: 1,
        max_tex_bpp: 8,
        limited_by: None,
    };

    /// 与上一份计划相比是否需要重建 render target。
    ///
    /// 只有采样数、SSAA 倍率、TAA 开关三项需要重建；FXAA 与 `max_tex_bpp` 不需要。
    pub fn needs_rebuild_from(&self, previous: &Self) -> bool {
        self.msaa != previous.msaa || self.ssaa != previous.ssaa || self.taa != previous.taa
    }

    /// 本计划的显存估算（字节）。`path` 决定是否算深度附件。
    pub fn estimated_vram_bytes(&self, path: Path, viewport: (u32, u32)) -> u64 {
        let depth_bpp = match path {
            Path::Canvas2d => 0,
            Path::Viewport3d => 32,
        };
        let msaa = vram_bytes(viewport, self.msaa, 32, depth_bpp);
        let ssaa = ssaa_vram_bytes(viewport, self.ssaa, 32);
        msaa.saturating_add(ssaa)
    }

    /// 对应的 MSAA 描述。
    pub fn msaa_desc(&self) -> MsaaDesc {
        MsaaDesc {
            samples: self.msaa,
            resolve: self.resolve,
        }
    }

    /// 对应的 SSAA 描述。
    pub fn ssaa_desc(&self) -> SsaaDesc {
        SsaaDesc::new(self.ssaa)
    }

    /// 对应的 TAA 描述。
    pub fn taa_desc(&self) -> TaaDesc {
        TaaDesc {
            history_len: self.taa_history.max(1),
            ..TaaDesc::default()
        }
    }

    /// 对应的 FXAA 描述。关闭时质量档不生效。
    pub fn fxaa_desc(&self) -> FxaaDesc {
        FxaaDesc::default()
    }
}

/// 档位 → 技术组合。纯函数，无状态。
pub fn plan(level: Level, path: Path, caps: &AaCaps) -> Plan {
    let level = match level {
        Level::Auto => auto_level(caps),
        other => other,
    };

    let mut limited_by = None;
    let (want_msaa, fxaa, taa, history, want_ssaa, bpp) = match (path, level) {
        // 2D：解析覆盖率永远开，只有 SSAA 随档位变（且只在导出/高 DPI 时值得）。
        (Path::Canvas2d, Level::Off | Level::Low | Level::Medium) => (1, false, false, 0, 1, 8),
        (Path::Canvas2d, Level::High) => {
            let ssaa = if caps.high_dpi { 2 } else { 1 };
            (1, false, false, 0, ssaa, 32)
        }
        (Path::Canvas2d, Level::Ultra) => (1, false, false, 0, 4, 32),
        (Path::Canvas2d, Level::Auto) => unreachable!("Auto 已在上面解析"),

        (Path::Viewport3d, Level::Off) => (1, false, false, 0, 1, 8),
        (Path::Viewport3d, Level::Low) => (1, true, false, 0, 1, 8),
        (Path::Viewport3d, Level::Medium) => (2, false, false, 0, 1, 16),
        (Path::Viewport3d, Level::High) => (4, false, true, 8, 1, 32),
        (Path::Viewport3d, Level::Ultra) => (4, false, true, 16, 1, 32),
        (Path::Viewport3d, Level::Auto) => unreachable!("Auto 已在上面解析"),
    };

    // 采样数按设备能力向下取最近可用值。
    let mut msaa = pick_samples(want_msaa, COMMON_SAMPLES);
    let capped = pick_samples(caps.max_samples.min(8), COMMON_SAMPLES);
    let mut ssaa_fallback = 1;
    if msaa > capped {
        // 设备给不了这么多子样本：3D 视口用**同子样本数**的 SSAA 代偿，
        // 否则「中」档在单采样后端上会退化成空计划（画面一处没抗，面板却写着「中」）。
        if path == Path::Viewport3d {
            ssaa_fallback = want_msaa.min(capped.max(1) * 2).min(4);
        }
        msaa = capped;
        limited_by = Some(Limit::Samples);
    }
    let want_ssaa = want_ssaa.max(ssaa_fallback);
    // 浮点历史缓冲都没有就别开 TAA（开了就是一条全屏拖影）。
    let taa = taa && caps.float_targets;
    if taa && !caps.float_targets {
        limited_by = Some(Limit::Samples);
    }

    // SSAA 按单边上限截断。
    let (_, effective_ssaa) = target_size(caps.viewport, want_ssaa, caps.max_texture_dim);
    if effective_ssaa < want_ssaa && limited_by.is_none() {
        limited_by = Some(Limit::TextureDim);
    }

    // 纹理位深取「档位允许」与「设备支持」的低者。
    let max_tex_bpp = bpp.min(caps.max_tex_bpp.max(1));

    let resolve = match path {
        // 2D 有大量半透明叠层，平均 resolve 会把边缘拉暗。
        Path::Canvas2d => Resolve::Sample0,
        Path::Viewport3d => Resolve::Average,
    };

    let mut plan = Plan {
        msaa,
        resolve,
        fxaa,
        taa,
        taa_history: if taa { history } else { 0 },
        ssaa: effective_ssaa,
        max_tex_bpp,
        limited_by,
    };

    // 显存预检：不够就先降采样数、再降 SSAA，绝不让分配失败。
    if caps.free_vram_bytes > 0 {
        let mut guard = 0;
        while plan.estimated_vram_bytes(path, caps.viewport) > caps.free_vram_bytes && guard < 8 {
            if plan.msaa > 1 {
                plan.msaa = pick_samples(plan.msaa - 1, COMMON_SAMPLES);
            } else if plan.ssaa > 1 {
                plan.ssaa -= 1;
            } else {
                break;
            }
            plan.limited_by = Some(Limit::Vram);
            guard += 1;
        }
    }

    plan
}

/// Auto 档的三条规则，一次性评估。
fn auto_level(caps: &AaCaps) -> Level {
    // 「> 1440p」按像素量判断：高 1440 或宽 2560 以上都算大视口。
    let large_viewport = caps.viewport.1 > 1440 || caps.viewport.0 > 2560;
    let mut level = if caps.integrated_gpu || large_viewport {
        Level::Medium
    } else {
        Level::High
    };
    // 规则 2：没有浮点目标 → TAA 不可用 → 不允许 High 以上（High 的意义就在于 TAA）。
    if !caps.float_targets {
        level = level.min(Level::Medium);
    }
    // 规则 3：省电模式降一档。
    if caps.battery_saver {
        level = level.down();
    }
    level
}

/// 重建防抖：拖动滑块时不重建几十次，停手 300 ms 后一次重建。
///
/// 用法：`request(plan, now_ms)` 记录待应用计划；每帧末调 `poll(now_ms)`，
/// 返回 `Some(plan)` 时在**帧末提交点**重建（不在帧中间）。
#[derive(Clone, Debug, Default)]
pub struct RebuildGate {
    pending: Option<Plan>,
    last_change_ms: u64,
    has_request: bool,
}

/// 防抖窗口，毫秒。停手这么久才真正重建。
pub const REBUILD_DEBOUNCE_MS: u64 = 300;

impl RebuildGate {
    /// 空状态。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记录一个待应用计划。拖动滑块会连续调用，**每次调用都重置计时**，
    /// 因此停手 300 ms 内不会真正应用。
    pub fn request(&mut self, plan: Plan, now_ms: u64) {
        self.last_change_ms = now_ms;
        self.pending = Some(plan);
        self.has_request = true;
    }

    /// 到点就交出待应用计划（只交一次）。
    pub fn poll(&mut self, now_ms: u64) -> Option<Plan> {
        let pending = self.pending?;
        if now_ms.saturating_sub(self.last_change_ms) < REBUILD_DEBOUNCE_MS {
            return None;
        }
        self.pending = None;
        self.has_request = false;
        Some(pending)
    }

    /// 是否有待应用计划。
    pub fn is_pending(&self) -> bool {
        self.has_request
    }

    /// 立即取走待应用计划（窗口 resize 这类必须马上生效的场合用）。
    pub fn take_now(&mut self) -> Option<Plan> {
        self.has_request = false;
        self.pending.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps() -> AaCaps {
        AaCaps::default()
    }

    /// 默认只有一处定义：`Level::default()` 与开局计划都必须落在 `DEFAULT_LEVEL`。
    #[test]
    fn default_level_is_the_only_default() {
        assert_eq!(Level::default(), DEFAULT_LEVEL, "Level::default() 必须等于 DEFAULT_LEVEL");
        assert_eq!(Level::default(), Level::Low, "文档侧统一「默认低」");
        let p = default_plan(Path::Viewport3d);
        assert!(p.fxaa, "开局默认（低档）该开 FXAA");
        assert_eq!((p.msaa, p.ssaa, p.taa), (1, 1, false), "开局默认不放大分辨率、不做时域累积");
    }

    #[test]
    fn two_d_never_enables_fxaa_or_taa() {
        for level in [
            Level::Off,
            Level::Low,
            Level::Medium,
            Level::High,
            Level::Ultra,
        ] {
            let p = plan(level, Path::Canvas2d, &caps());
            assert!(!p.fxaa, "{level:?} 的 2D 不该开 FXAA");
            assert!(!p.taa, "{level:?} 的 2D 不该开 TAA");
            assert_eq!(p.msaa, 1, "{level:?} 的 2D 默认不做 MSAA");
        }
    }

    #[test]
    fn three_d_table_matches_doc() {
        let c = caps();
        assert_eq!(plan(Level::Off, Path::Viewport3d, &c).msaa, 1);
        assert!(plan(Level::Low, Path::Viewport3d, &c).fxaa);
        assert_eq!(plan(Level::Low, Path::Viewport3d, &c).msaa, 1);
        assert_eq!(plan(Level::Medium, Path::Viewport3d, &c).msaa, 2);
        let high = plan(Level::High, Path::Viewport3d, &c);
        assert_eq!(high.msaa, 4);
        assert!(high.taa);
        assert_eq!(high.taa_history, 8);
        let ultra = plan(Level::Ultra, Path::Viewport3d, &c);
        assert_eq!(ultra.taa_history, 16);
    }

    #[test]
    fn two_d_ssaa_only_when_high_dpi_or_ultra() {
        let mut c = caps();
        c.high_dpi = false;
        assert_eq!(plan(Level::High, Path::Canvas2d, &c).ssaa, 1);
        c.high_dpi = true;
        assert_eq!(plan(Level::High, Path::Canvas2d, &c).ssaa, 2);
        assert_eq!(plan(Level::Ultra, Path::Canvas2d, &c).ssaa, 4);
    }

    #[test]
    fn msaa_is_capped_by_device() {
        let mut c = caps();
        c.max_samples = 2;
        let p = plan(Level::High, Path::Viewport3d, &c);
        assert_eq!(p.msaa, 2);
        assert_eq!(p.limited_by, Some(Limit::Samples));
    }

    #[test]
    fn taa_disabled_without_float_targets() {
        let mut c = caps();
        c.float_targets = false;
        let p = plan(Level::High, Path::Viewport3d, &c);
        assert!(!p.taa);
        assert_eq!(p.taa_history, 0);
    }

    #[test]
    fn ssaa_is_capped_by_texture_dim() {
        let mut c = caps();
        c.high_dpi = true;
        c.viewport = (3840, 2160);
        c.max_texture_dim = 8192;
        let p = plan(Level::Ultra, Path::Canvas2d, &c);
        assert_eq!(p.ssaa, 2);
        assert_eq!(p.limited_by, Some(Limit::TextureDim));
    }

    #[test]
    fn vram_precheck_steps_down_instead_of_failing() {
        let mut c = caps();
        c.viewport = (3840, 2160);
        c.free_vram_bytes = 200 * 1024 * 1024; // 200 MB，装不下 4K 4× MSAA 的 297 MB
        let p = plan(Level::Ultra, Path::Viewport3d, &c);
        assert_eq!(p.limited_by, Some(Limit::Vram));
        assert!(p.estimated_vram_bytes(Path::Viewport3d, c.viewport) <= c.free_vram_bytes);
    }

    #[test]
    fn auto_prefers_medium_on_integrated() {
        let mut c = caps();
        c.integrated_gpu = true;
        c.viewport = (1920, 1080);
        assert_eq!(auto_level(&c), Level::Medium);
    }

    #[test]
    fn auto_prefers_medium_on_large_viewport() {
        let mut c = caps();
        c.integrated_gpu = false;
        c.viewport = (2560, 1600);
        assert_eq!(auto_level(&c), Level::Medium);
    }

    #[test]
    fn auto_uses_high_on_discrete_small_viewport() {
        let mut c = caps();
        c.viewport = (1920, 1080);
        assert_eq!(auto_level(&c), Level::High);
    }

    #[test]
    fn auto_drops_one_step_on_battery() {
        let mut c = caps();
        c.viewport = (1920, 1080);
        c.battery_saver = true;
        assert_eq!(auto_level(&c), Level::Medium);
    }

    #[test]
    fn auto_without_float_targets_never_exceeds_medium() {
        let mut c = caps();
        c.viewport = (1920, 1080);
        c.float_targets = false;
        assert_eq!(auto_level(&c), Level::Medium);
    }

    #[test]
    fn rebuild_required_only_for_samples_ssaa_and_taa() {
        let base = plan(Level::Medium, Path::Viewport3d, &caps());
        // 只改 FXAA 与位深：不需要重建。
        let fxaa_changed = Plan {
            fxaa: !base.fxaa,
            max_tex_bpp: 32,
            ..base
        };
        assert!(!fxaa_changed.needs_rebuild_from(&base));

        let samples_changed = Plan { msaa: 4, ..base };
        assert!(samples_changed.needs_rebuild_from(&base));

        let ssaa_changed = Plan { ssaa: 2, ..base };
        assert!(ssaa_changed.needs_rebuild_from(&base));

        let taa_changed = Plan {
            taa: true,
            taa_history: 8,
            ..base
        };
        assert!(taa_changed.needs_rebuild_from(&base));
    }

    #[test]
    fn gate_debounces_until_user_stops() {
        let mut gate = RebuildGate::new();
        let p = plan(Level::High, Path::Viewport3d, &caps());
        gate.request(p, 1_000);
        assert!(gate.is_pending());
        assert_eq!(gate.poll(1_100), None, "还没停手");
        // 拖动中继续改：计时重置。
        gate.request(p, 1_200);
        assert_eq!(gate.poll(1_400), None);
        // 停手 300ms 后放行。
        assert_eq!(gate.poll(1_500), Some(p));
        assert_eq!(gate.poll(2_000), None, "只交一次");
        assert!(!gate.is_pending());
    }

    #[test]
    fn gate_take_now_ignores_debounce() {
        let mut gate = RebuildGate::new();
        let p = plan(Level::Low, Path::Viewport3d, &caps());
        gate.request(p, 0);
        assert_eq!(gate.take_now(), Some(p));
        assert_eq!(gate.take_now(), None);
    }

    #[test]
    fn level_min_and_down_are_monotonic() {
        assert_eq!(Level::Ultra.down(), Level::High);
        assert_eq!(Level::Off.down(), Level::Off);
        assert_eq!(Level::High.min(Level::Medium), Level::Medium);
        assert_eq!(Level::High.min(Level::Auto), Level::Medium);
    }

    #[test]
    fn plan_off_is_quiet() {
        let p = plan(Level::Off, Path::Viewport3d, &caps());
        assert_eq!(p.msaa, 1);
        assert!(!p.fxaa && !p.taa && p.ssaa == 1);
        assert_eq!(p.taa_history, 0);
    }

    #[test]
    fn default_plan_is_fxaa_only_on_3d() {
        let p = default_plan(Path::Viewport3d);
        assert!(p.fxaa, "默认三维计划必须开 FXAA");
        assert!(!p.taa, "默认不带 TAA（可选，不默认开）");
        assert_eq!(p.ssaa, 1, "SSAA 只作画质对照，默认不放大");
        assert_eq!(p.msaa, 1, "默认不上 MSAA 多重采样");
    }

    #[test]
    fn interactive_downgrade_strips_heavy_tech_but_keeps_fxaa() {
        let base = plan(Level::Ultra, Path::Viewport3d, &caps());
        let fast = interactive_downgrade(base);
        assert_eq!(fast.msaa, 1);
        assert!(!fast.taa);
        assert_eq!(fast.taa_history, 0);
        assert_eq!(fast.ssaa, 1);
        assert_eq!(fast.fxaa, base.fxaa, "FXAA 保留");
        assert_eq!(fast.max_tex_bpp, base.max_tex_bpp, "位深策略不动");
    }

    #[test]
    fn interactive_downgrade_is_pure_copy() {
        let base = plan(Level::High, Path::Viewport3d, &caps());
        let fast = interactive_downgrade(base);
        // 派生副本不回写原计划：静止后还原 base 仍带 TAA / SSAA。
        assert!(base.taa);
        assert!(fast != base);
    }
}
