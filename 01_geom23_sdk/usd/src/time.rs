// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §23 时间与烘焙、§24 边界与并置文件（sidecar）。
//! 参数和返回：`BakePolicy` / `SAMPLES_PER_PERIOD` / `wave_sample_step`；`Sidecar` / `Pick` /
//! `ElemKind` / `EditMode` / `Tool` / `NavState`。
//! 一般用法：`BakePolicy` 是程序化动画 → `timeSamples` 的唯一出口，**不进文件**（§23）；
//! sidecar 只放 USD 语义之外的东西，绑定 `usda` 内容哈希（§24）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§23（23.1–23.12）、§24（24.1–24.12）、§17 J23–J24。

use crate::bag::UnknownValue;
use crate::types::{AssetPath, Interp, ScenePath, Token};

/// 正弦一个周期至少多少个采样点。16 点 ⇒ 相位误差 ≤ 1/16 周期（22.5°）（§23）。
pub const SAMPLES_PER_PERIOD: u32 = 16;

/// 烘焙策略。程序化动画 → timeSamples 的唯一出口。**不进文件**（§23）。
#[derive(Clone, Debug, PartialEq)]
pub struct BakePolicy {
    /// 采样步长（秒/帧），通常 `1 / frames_per_second`。
    pub step: f64,
    /// 采样区间（秒）。`None` = 取动画自身的 min/max。
    pub range: Option<(f64, f64)>,
    /// 烘焙后的插值。正弦/运动必须 `Linear`；阶跃必须 `Held`。
    pub interp: Interp,
    /// 单属性采样数上限；超限按整数倍抽稀 + 诊断。
    pub max_samples: u32,
    /// 是否把程序化参数写进 `customData`（`geom23:wave`），以便再导入可恢复。
    pub keep_procedural: bool,
}

impl Default for BakePolicy {
    fn default() -> Self {
        Self {
            step: 1.0 / 30.0,
            range: None,
            interp: Interp::Linear,
            max_samples: 1_000_000,
            keep_procedural: false,
        }
    }
}

impl BakePolicy {
    /// 由帧率构造默认步长。
    pub fn from_fps(fps: f64) -> Self {
        Self {
            step: 1.0 / fps.max(1.0),
            ..Self::default()
        }
    }
}

/// 23.3：周期 `T` 的轴要满足 `k · fps · T ≥ SAMPLES_PER_PERIOD`，取最小整数 `k`，
/// 采样步长 `1/(k·fps)`。返回 `(k, step_seconds)`；`fps`/`period` 非正时返回 `None`。
pub fn wave_sample_step(fps: f64, period_seconds: f64) -> Option<(u32, f64)> {
    if fps <= 0.0 || period_seconds <= 0.0 || !fps.is_finite() || !period_seconds.is_finite() {
        return None;
    }
    let need = SAMPLES_PER_PERIOD as f64;
    let samples_per_period_at_1 = fps * period_seconds;
    let k = (need / samples_per_period_at_1).ceil();
    let k = if k < 1.0 { 1 } else { k as u32 };
    Some((k, 1.0 / (k as f64 * fps)))
}

/// 编辑模式（sidecar 用，属于会话状态，永不进 USD）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EditMode {
    #[default]
    Object,
    Vertex,
    Edge,
    Face,
}

/// 当前工具（sidecar 用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Move,
    Rotate,
    Scale,
}

/// 导航态（相机 rig 的枢轴/距离/朝向），属于会话状态，永不进 USD（§24.6）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavState {
    pub pivot: [f32; 3],
    pub distance: f32,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
}

impl Default for NavState {
    fn default() -> Self {
        Self {
            pivot: [0.0, 0.0, 0.0],
            distance: 5.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        }
    }
}

/// sidecar 顶层。与 `x.usda` 同目录的 `x.geom23.json`，只放 USD 语义之外的东西（§24）。
#[derive(Clone, Debug, PartialEq)]
pub struct Sidecar {
    /// 格式版本，整数，只加不改。
    pub version: u32,
    /// 关联的 USD 文件：路径 + 内容哈希。哈希不符就拒绝加载，防止错配（§24.2）。
    pub usd: (AssetPath, [u8; 32]),
    /// 选中集。
    pub selection: Vec<Pick>,
    /// 编辑模式与当前工具（对象/点/边/面，移动/旋转/缩放）。
    pub mode: (EditMode, Tool),
    /// 导航态（相机 rig 的枢轴/距离/偏航俯仰/拖动策略）。
    pub nav: NavState,
    /// 后期链参数：bloom / denoise / exposure / AA / AI。
    pub post: Vec<(Token, UnknownValue)>,
    /// 渲染质量档、采样数、调试视图。
    pub render: Vec<(Token, UnknownValue)>,
    /// 导入时折掉的组合决策：`(prim, 变体集, 选中项)`。
    pub composition: Vec<(ScenePath, Token, Token)>,
}

impl Sidecar {
    /// 新建并绑定 USD 内容哈希。
    pub fn new(usd_path: AssetPath, usd_hash: [u8; 32]) -> Self {
        Self {
            version: 1,
            usd: (usd_path, usd_hash),
            selection: Vec::new(),
            mode: (EditMode::Object, Tool::Move),
            nav: NavState::default(),
            post: Vec::new(),
            render: Vec::new(),
            composition: Vec::new(),
        }
    }

    /// 24.2：sidecar 绑定 USD 内容哈希；不符则拒绝加载。
    pub fn matches_usd(&self, usd_hash: &[u8; 32]) -> bool {
        &self.usd.1 == usd_hash
    }
}

/// 元素种类（选择用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElemKind {
    Vertex,
    Edge,
    Face,
    Object,
}

/// 一条选择。只允许往返后还能重新解析的键（§24）。
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub path: ScenePath,
    /// `None` = 整个对象。
    pub elem: Option<ElemKind>,
    /// 元素索引。面 = 面号；点 = 点号；**边 = 两个点号升序对**（§24.4）。
    pub idx: Option<[u32; 2]>,
}

impl Pick {
    /// 24.4：边用两个点号升序对存储（禁止用 `EdgeId`/`{a,b}` 派生 id 当键）。
    pub fn edge(path: ScenePath, a: u32, b: u32) -> Self {
        let pair = if a <= b { [a, b] } else { [b, a] };
        Self {
            path,
            elem: Some(ElemKind::Edge),
            idx: Some(pair),
        }
    }

    pub fn face(path: ScenePath, face: u32) -> Self {
        Self {
            path,
            elem: Some(ElemKind::Face),
            idx: Some([face, 0]),
        }
    }

    pub fn vertex(path: ScenePath, v: u32) -> Self {
        Self {
            path,
            elem: Some(ElemKind::Vertex),
            idx: Some([v, 0]),
        }
    }

    pub fn object(path: ScenePath) -> Self {
        Self {
            path,
            elem: None,
            idx: None,
        }
    }

    /// 边选择的升序点对是否规范（24.4）。
    pub fn is_canonical_edge(&self) -> bool {
        self.elem != Some(ElemKind::Edge)
            || matches!(self.idx, Some([a, b]) if a <= b)
    }
}
