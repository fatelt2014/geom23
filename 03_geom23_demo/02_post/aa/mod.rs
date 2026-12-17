// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**本案例的抗锯齿本体**——四档（关闭 / 低 / 中 / 高）→ SSAA 倍率 → 渲染尺寸 →
//!   上屏前的面积平均下采样。像素一个都不在这里算：全部交 SDK 的 `render::aa`（`AaStage` / `ssaa`）。
//! 参数和返回：`Ssaa::new(viewport)`；`set_index` / `index` / `quality` / `plan` / `render_size` /
//!   `label` / `section` / `apply` / `passthrough` / `finish` / `advance` / `note` / `set_viewport`。
//! 一般用法：每帧「先问 `render_size()` 建软目标 → 画 → `passthrough()` 或 `finish()` → 上屏 → `advance()`」。
//! 用在案例：`geom23-demo-aa`（本案例唯一一处抗锯齿语义）。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`、`00_doc/00_必读/03_geom23 USD 规范.md` §4.13。
//!
//! ## 为什么档位表在案例、算法在 SDK
//!
//! 本案例只演示**一种算法**：SSAA。SDK 的 `policy::plan` 那张表是「MSAA 为主的四件套」
//! （低 = FXAA / 中 = MSAA 2× / 高 = MSAA 4× + TAA），在单采样后端上代偿之后
//! 只剩 2× / 2× / 4× 三档，凑不出「低 / 中 / 高」的台阶。所以这里只做一件事：
//! **声明「哪个档位配几倍」**（[`QUALITIES`]，全案例唯一的倍率表），
//! 倍率的合法区间（1..=`MAX_FACTOR`）、目标尺寸与单边截断、下采样算子仍然全部走 SDK。
//! 档位底稿仍由 `policy::plan` 出，再经 `trim(Tech::Ssaa)` 裁掉 MSAA / TAA / FXAA——
//! 案例不复制任何算法、不自己算面积平均。

use geom23_demo_ui::aa as ui_aa;
use geom23_demo_ui::{Action, Section};
use geom23_render::aa::{self, ssaa, AaCaps, AaStage, Level, Limit, Plan};

/// 本档后端能不能提供**多采样缓冲**（一次渲染交出 N 张子样本平面）。
///
/// 现状：CPU 软光栅每像素一次着色——不提供。所以 MSAA 这条在本案例只读、由 SSAA 代偿，
/// 面板上写明原因，不给「假开关」。
pub const MULTISAMPLE_AVAILABLE: bool = false;

/// 一档：面板回写用的短键 + SDK 的档位名 + SSAA 倍率。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// 稳定的短键（`aa.level.<key>`；改文案不改键）。
    pub key: &'static str,
    /// SDK 的档位（名字与排序都取它，案例不另造一份档位枚举）。
    pub level: Level,
    /// 这一档的 SSAA 倍率（1 = 关闭）。
    pub factor: u8,
}

impl Quality {
    /// 面板上显示的名字（`关闭` / `低` / `中` / `高`）：只有一个来源，就是 SDK 的档位名。
    pub fn name(self) -> &'static str {
        self.level.name()
    }
}

/// 四档，顺序 = 面板按钮顺序：关闭 1× / 低 2× / 中 3× / 高 4×。
///
/// 倍率取合法集合（1..=4），且**单调**：每高一档，整帧填充面积按倍率平方涨，
/// 面板上的「渲染分辨率」跟着涨——这就是本案例要给人看的那条台阶。
pub const QUALITIES: [Quality; 4] = [
    Quality {
        key: "off",
        level: Level::Off,
        factor: 1,
    },
    Quality {
        key: "low",
        level: Level::Low,
        factor: 2,
    },
    Quality {
        key: "medium",
        level: Level::Medium,
        factor: 3,
    },
    Quality {
        key: "high",
        level: Level::High,
        factor: 4,
    },
];

/// 开局档（`低` = 2×）：首帧别突然付 4 倍填充；2× 已经能明显看出边缘差别。
pub const DEFAULT_INDEX: usize = 1;

/// 面板说明行：本档唯一不可用项的原因写在面板上（别只留在文档里）。
const NOTE: &str = "固定 SSAA：档位只改倍率";

/// 抗锯齿本体：四档 + 一份设备能力 + 一份已生效计划 + 一台 SDK 装配台。
pub struct Ssaa {
    index: usize,
    /// 设备能力：SSAA 单边上限与「自动」评估的唯一输入。
    caps: AaCaps,
    /// 已生效的计划（`render_size()` 读它，所以倍率与软目标尺寸永远一致）。
    plan: Plan,
    stage: AaStage,
    /// 客户区物理像素（`render_size()` 的基数）。
    viewport: (u32, u32),
}

impl Ssaa {
    /// 建一份：默认档，视口尺寸随后由 `set_viewport` 校准入。
    pub fn new(viewport: (u32, u32)) -> Self {
        let mut me = Self {
            index: DEFAULT_INDEX,
            caps: caps_for(viewport),
            plan: Plan::OFF,
            stage: AaStage::new(),
            viewport: (viewport.0.max(1), viewport.1.max(1)),
        };
        // 开局档位也能用环境变量定：`GEOM23_AA_LEVEL=off|low|medium|high`
        // （与其它案例的 `GEOM23_*` 同一套规则：只影响开局，运行期以面板为准）。
        if let Ok(text) = std::env::var("GEOM23_AA_LEVEL") {
            let want = text.trim().to_ascii_lowercase();
            if let Some(i) = QUALITIES.iter().position(|q| q.key == want) {
                me.index = i;
            }
        }
        me.commit();
        me
    }

    /// 当前档序号。
    pub fn index(&self) -> usize {
        self.index
    }

    /// 当前档。
    pub fn quality(&self) -> Quality {
        QUALITIES[self.index]
    }

    /// 已生效的计划（只读，诊断与面板用）。
    pub fn plan(&self) -> Plan {
        self.plan
    }

    /// 换档：离散操作（点按钮），立即重建软目标，不防抖。
    ///
    /// 返回 `true` = 需要重建 render target（软目标尺寸变了）。
    pub fn set_index(&mut self, index: usize) -> bool {
        let index = index.min(QUALITIES.len() - 1);
        if index == self.index {
            return false;
        }
        let before = self.plan.ssaa;
        self.index = index;
        self.commit();
        self.plan.ssaa != before
    }

    /// 视口物理尺寸变了：重评估一次计划（SSAA 的单边上限与视口有关）。
    pub fn set_viewport(&mut self, px: (u32, u32)) {
        let px = (px.0.max(1), px.1.max(1));
        if px == self.viewport {
            return;
        }
        self.viewport = px;
        self.caps = caps_for(px);
        self.commit();
    }

    /// 客户区物理像素。
    pub fn viewport(&self) -> (u32, u32) {
        self.viewport
    }

    /// 本档的渲染尺寸（含 SSAA 倍率）与真正生效的倍率：建软目标就按它。
    ///
    /// 尺寸不在这里乘：`ssaa::target_size` 一并处理「单边上限截断」，倍率因此可能与档位表不同，
    /// 面板报的是**真正生效**的那个数。
    pub fn render_size(&self) -> ((u32, u32), u8) {
        ssaa::target_size(self.viewport, self.plan.ssaa.max(1), self.caps.max_texture_dim)
    }

    /// 面板「当前抗锯齿」那一行的值：`低（SSAA 2×）` / `关闭`。
    ///
    /// 说「真正在跑」不说「用户想要」：被单边上限截断时这里印的就是实际倍率。
    pub fn label(&self) -> String {
        if self.plan.ssaa <= 1 {
            return "关闭".to_owned();
        }
        format!("{}（SSAA {}×）", self.quality().name(), self.plan.ssaa)
    }

    /// 抗锯齿面板那一段（`demo_ui::aa` 是全库唯一版式，案例只填数）。
    pub fn section(&self) -> Section {
        let levels: Vec<ui_aa::Item> = QUALITIES
            .iter()
            .enumerate()
            .map(|(i, q)| (q.key.to_owned(), q.name().to_owned(), i == self.index))
            .collect();
        let ((rw, rh), factor) = self.render_size();
        let params = vec![
            ui_aa::Param {
                key: "aa_ssaa".to_owned(),
                label: "超采样倍率".to_owned(),
                value: factor as f32,
                min: 1.0,
                max: ssaa::MAX_FACTOR as f32,
                text: format!("{factor}×"),
                readonly: true,
            },
            ui_aa::Param {
                key: "aa_render".to_owned(),
                label: "渲染分辨率".to_owned(),
                value: 0.0,
                min: 0.0,
                max: 0.0,
                text: format!("{rw}×{rh}"),
                readonly: true,
            },
            ui_aa::Param {
                key: "aa_filter".to_owned(),
                label: "下采样".to_owned(),
                value: 0.0,
                min: 0.0,
                max: 0.0,
                text: filter_name(factor).to_owned(),
                readonly: true,
            },
        ];
        // 算法那一排不给：本案例只演示 SSAA 一种，列一排「选了也不生效」的按钮就是假开关。
        ui_aa::section(&levels, &[], &params, Some(NOTE))
    }

    /// 面板动作落地：只认档位那一排（`Pick.index` = [`QUALITIES`] 的下标）。
    pub fn apply(&mut self, actions: &[Action]) -> bool {
        let mut rebuilt = false;
        for act in actions {
            let Action::Pick { key, index } = act else {
                continue;
            };
            if key == ui_aa::K_LEVEL {
                rebuilt |= self.set_index(*index);
            }
        }
        rebuilt
    }

    /// 本帧的降级说明（`None` = 全部按计划生效）。
    pub fn note(&self) -> Option<&'static str> {
        self.stage.note()
    }

    /// 源与目标同尺寸且本帧无后处理 → 源色即成品，调用方可跳过 `finish`（省一次整幅复制）。
    pub fn passthrough(&mut self, sw: usize, sh: usize, dw: usize, dh: usize) -> bool {
        self.stage.passthrough(sw, sh, dw, dh)
    }

    /// 上屏前的最后一道：SSAA 面积平均下采样，返回 `(&像素, 宽, 高)`。
    pub fn finish(
        &mut self,
        src: &[u32],
        sw: usize,
        sh: usize,
        dw: usize,
        dh: usize,
    ) -> (&[u32], usize, usize) {
        self.stage.finish(src, sw, sh, dw, dh)
    }

    /// 帧末：抖动序号前进一格（本案例不开 TAA，这一步只是把契约走全）。
    pub fn advance(&mut self) {
        self.stage.advance();
    }

    /// 作废历史（resize / 切渲染器 / 切后端 / 场景突变）。
    pub fn invalidate(&mut self) {
        self.stage.invalidate();
    }

    /// 把「档位 → 计划」写进装配台。计划一变就作废历史（倍率变了，旧缓冲没有意义）。
    fn commit(&mut self) {
        let plan = resolve(&self.caps, self.quality());
        let rebuild = plan.ssaa != self.plan.ssaa;
        self.plan = plan;
        self.stage.set_plan(plan);
        if rebuild {
            self.stage.invalidate();
        }
    }
}

/// 档位 → 计划：档位底稿归 `policy::plan`，裁剪归 `trim`，本案例只补「用几倍」。
///
/// 单边上限在这里就截断（`target_size`），所以 `plan.ssaa` 从写进装配台那一刻起就是**真值**，
/// 面板、渲染尺寸、下采样倍率三处不会各说一套。
fn resolve(caps: &AaCaps, q: Quality) -> Plan {
    let base = aa::plan(q.level, aa::Path::Viewport3d, caps);
    let mut plan = aa::trim(base, aa::Tech::Ssaa, caps, MULTISAMPLE_AVAILABLE);
    let want = q.factor.min(ssaa::MAX_FACTOR);
    let (_, factor) = ssaa::target_size(caps.viewport, want, caps.max_texture_dim);
    plan.ssaa = factor;
    // 档位表选的倍率被单边上限截断时如实记一条（降级必须让人知道）。
    plan.limited_by = if factor < want {
        Some(Limit::TextureDim)
    } else {
        None
    };
    plan
}

/// 本档的能力表：按「CPU 软光栅单采样」填（与 早期案例 的 `AaControl` 同一份口径）。
///
/// - `max_samples = 1`：没有多采样缓冲；
/// - `float_targets = false`：颜色历史是 8 位 sRGB，没有浮点历史；
/// - `max_texture_dim = 16384`：SSAA 单边上限；
/// - `integrated_gpu = true`：软光栅等价集显（本案例不切「自动」，这一项只影响档位解析的兜底）；
/// - `free_vram_bytes = 0`：CPU 走内存，不做显存预检。
fn caps_for(viewport: (u32, u32)) -> AaCaps {
    let mut caps = AaCaps {
        max_samples: 1,
        max_texture_dim: 16384,
        max_tex_bpp: 32,
        float_targets: false,
        integrated_gpu: true,
        battery_saver: false,
        high_dpi: true,
        viewport,
        free_vram_bytes: 0,
    };
    if let Some(dim) = env_u32("GEOM23_AA_MAX_TEX") {
        caps.max_texture_dim = dim;
    }
    caps
}

/// 一个 `u32` 环境变量（写错当没写：面板上的数不该因为拼错一个词变成 0）。
fn env_u32(key: &str) -> Option<u32> {
    std::env::var(key).ok().and_then(|t| t.trim().parse().ok())
}

/// 下采样算子的名字：由 SDK 的倍率判据给（倍率决定箱式还是帐篷权重）。
fn filter_name(factor: u8) -> &'static str {
    if factor <= 1 {
        return "—（未放大）";
    }
    if ssaa::needs_tent_filter(factor) {
        "帐篷权重"
    } else {
        "箱式平均"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 四档的键、名字、倍率：单调递增、关闭就是 1×、不超过 SDK 上限。
    #[test]
    fn four_steps_are_monotonic_and_capped() {
        assert_eq!(QUALITIES.len(), 4);
        let names: Vec<&str> = QUALITIES.iter().map(|q| q.name()).collect();
        assert_eq!(names, vec!["关闭", "低", "中", "高"]);
        assert_eq!(QUALITIES[0].factor, 1, "关闭 = 1×，不许有例外");
        for pair in QUALITIES.windows(2) {
            assert!(
                pair[1].factor > pair[0].factor,
                "高一档必须更贵：{:?} → {:?}",
                pair[0],
                pair[1]
            );
        }
        assert!(QUALITIES.iter().all(|q| q.factor <= aa::ssaa::MAX_FACTOR));
    }

    /// 计划里只剩 SSAA：MSAA / TAA / FXAA 三项在每一档都必须是关的。
    #[test]
    fn plan_carries_ssaa_only() {
        let caps = caps_for((1280, 800));
        for q in QUALITIES {
            let plan = resolve(&caps, q);
            assert_eq!(plan.msaa, 1, "{} 档不该开多重采样", q.name());
            assert!(!plan.taa, "{} 档不该开时域累积", q.name());
            assert!(!plan.fxaa, "{} 档不该开屏幕空间", q.name());
            assert_eq!(plan.ssaa, q.factor, "{} 档的倍率要原样生效", q.name());
        }
    }

    /// 渲染尺寸 = 客户区 × 倍率，倍率 1 时就是客户区本身。
    #[test]
    fn render_size_follows_the_factor() {
        let mut aa = Ssaa::new((320, 200));
        aa.set_index(0);
        assert_eq!(aa.render_size(), ((320, 200), 1));
        assert_eq!(aa.label(), "关闭");
        aa.set_index(3);
        assert_eq!(aa.render_size(), ((1280, 800), 4));
        assert_eq!(aa.label(), "高（SSAA 4×）");
    }

    /// 单边上限截断：倍率落不下来时如实降级，而不是按档位表报数。
    #[test]
    fn texture_limit_truncates_and_says_so() {
        let mut caps = caps_for((1600, 1200));
        caps.max_texture_dim = 2000;
        let plan = resolve(&caps, QUALITIES[3]);
        assert!(plan.ssaa < QUALITIES[3].factor, "2000 单边装不下 4×");
        assert_eq!(plan.limited_by, Some(Limit::TextureDim));
    }

    /// 面板动作用 `index` 定位档位表：这是案例与 `demo_ui::aa` 之间唯一的约定。
    #[test]
    fn panel_action_picks_the_level() {
        let mut aa = Ssaa::new((320, 200));
        aa.apply(&[Action::Pick {
            key: ui_aa::K_LEVEL.to_owned(),
            index: 3,
        }]);
        assert_eq!(aa.quality().name(), "高");
        // 别的键不归本段管。
        aa.apply(&[Action::Pick {
            key: "other".to_owned(),
            index: 0,
        }]);
        assert_eq!(aa.quality().name(), "高");
    }
}
