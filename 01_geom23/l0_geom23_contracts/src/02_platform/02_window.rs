//! 窗口与显示器契约（Stable）。

use crate::base::Extent2D;

/// 显示器标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DisplayId(pub u32);

/// 一个显示器的静态信息。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayInfo {
    /// 标识。
    pub id: DisplayId,
    /// 缩放因子（逻辑单位 → 物理像素）。
    pub scale_factor: f32,
    /// 物理像素尺寸。
    pub size_px: Extent2D,
    /// 是否 HDR。
    pub hdr: bool,
}

/// 折叠态（鸿蒙折叠屏是约束来源，按最严约束定义契约）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FoldState {
    /// 无折叠能力，或平台尚未上报。
    #[default]
    Unknown,
    /// 折叠态（小屏）。
    Folded,
    /// 展开态（大屏）。
    Unfolded,
    /// 半折叠（悬停 / 台面）。
    HalfFolded,
}

/// 安全区（避让区），逻辑单位；无安全区平台四值全零。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    /// 左边距。
    pub left: f32,
    /// 上边距。
    pub top: f32,
    /// 右边距。
    pub right: f32,
    /// 下边距。
    pub bottom: f32,
}

impl Insets {
    /// 四值全零。
    pub const ZERO: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };
}

/// 窗口状态快照。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowState {
    /// 缩放因子。
    pub scale_factor: f32,
    /// 是否暗色模式（主题默认跟随）。
    pub dark_mode: bool,
    /// 是否全屏。
    pub fullscreen: bool,
    /// 折叠态；非折叠设备为 [`FoldState::Unknown`]。
    pub fold: FoldState,
    /// 安全区（避让区），逻辑单位；无安全区平台为 [`Insets::ZERO`]。
    pub safe_area: Insets,
    /// 像素密度（96 DPI 时为 1.0）；`0` 表示未上报。
    pub density: f32,
}

/// 窗口与显示器事件。
pub trait WindowEvents {
    /// 窗口状态变化。
    fn on_state(&mut self, state: WindowState);

    /// 显示器集合变化。
    fn on_displays(&mut self, displays: &[DisplayInfo]);
}
