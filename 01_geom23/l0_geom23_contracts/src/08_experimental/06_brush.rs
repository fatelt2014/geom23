//! 笔刷契约（Experimental，`00_doc/00_契约.md` §7）。
//!
//! 要点：笔划事件流 + 笔刷参数；2D 绘画与三维雕刻共用。
//! 采样口径复用 `input::PointerEvent`（位置、压感、倾角、时间）。

use crate::base::Point2D;

/// 笔刷种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushKind {
    /// 绘画。
    Paint,
    /// 擦除。
    Erase,
    /// 涂抹。
    Smudge,
    /// 雕刻（三维）。
    Sculpt,
}

/// 笔刷参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrushParams {
    /// 半径，逻辑单位。
    pub radius: f32,
    /// 硬度 0..1。
    pub hardness: f32,
    /// 采样间距，相对半径的倍数。
    pub spacing: f32,
    /// 流量 0..1。
    pub flow: f32,
}

impl Default for BrushParams {
    fn default() -> Self {
        Self {
            radius: 8.0,
            hardness: 0.5,
            spacing: 0.25,
            flow: 1.0,
        }
    }
}

/// 一个笔划采样点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeSample {
    /// 位置，逻辑单位、Y 向下。
    pub pos: Point2D,
    /// 压感 0..1。
    pub pressure: f32,
    /// 倾角。
    pub tilt: Point2D,
    /// 时间，秒。
    pub time: f64,
}

/// 笔划接收方：绘画落在 2D 画布，雕刻落在三维网格。
pub trait StrokeSink {
    /// 开始一笔。
    fn begin(&mut self, params: &BrushParams);

    /// 采样。
    fn sample(&mut self, sample: &StrokeSample);

    /// 结束；`cancelled` 为真时应回滚本笔。
    fn end(&mut self, cancelled: bool);
}

/// 笔刷：只描述参数，不描述落笔实现。
pub trait Brush {
    /// 种类。
    fn kind(&self) -> BrushKind;

    /// 当前参数。
    fn params(&self) -> BrushParams;

    /// 改参数（面板拖动时逐帧调用）。
    fn set_params(&mut self, params: BrushParams);
}
