// USD 符合性待核：未过契约 §21 三闸
//! 是什么：手绘面板的帧适配：读数块测量与绘制。
//! 参数和返回：测量行数与最宽行宽，再把遥测行画进当前帧。
//! 一般用法：面板盒宽高先量后画，避免二次布局。
//! 用在案例：3D 案例 的性能面板

use geom23_core::math::color::Color;

use crate::app::Frame;
use crate::stats::{LineSink, Tone};

/// 读数块测量 sink：只数行数与最宽行宽，不留行文本。
pub struct MeasureSink<'b, 'a> {
    frame: &'b Frame<'a>,
    px: f32,
    count: usize,
    max_w: f32,
}

impl<'b, 'a> MeasureSink<'b, 'a> {
    /// `px` 为量字宽用的字号（物理像素）。
    pub fn new(frame: &'b Frame<'a>, px: f32) -> Self {
        Self {
            frame,
            px,
            count: 0,
            max_w: 0.0,
        }
    }

    /// 行数。
    pub fn count(&self) -> usize {
        self.count
    }

    /// 最宽行宽（物理像素）。
    pub fn max_w(&self) -> f32 {
        self.max_w
    }

    /// 取回 `(行数, 最宽行宽)`。
    pub fn finish(self) -> (usize, f32) {
        (self.count, self.max_w)
    }
}

impl<'b, 'a> LineSink for MeasureSink<'b, 'a> {
    fn line(&mut self, text: &str, _tone: Tone) {
        let (w, _h) = self.frame.measure_px(text, self.px);
        self.max_w = self.max_w.max(w);
        self.count += 1;
    }
}

/// 读数块绘制 sink：拿到 `&str` 立刻画进当前帧，不持有行文本。
pub struct DrawSink<'b, 'a> {
    frame: &'b mut Frame<'a>,
    x: f32,
    y: f32,
    pt: f32,
    step: f32,
    tone_color: fn(Tone) -> Color,
}

impl<'b, 'a> DrawSink<'b, 'a> {
    /// `pt` 为字号（pt），`step` 为行间纵向步长（物理像素）；`tone_color` 把语义色翻成案例配色。
    pub fn new(
        frame: &'b mut Frame<'a>,
        x: f32,
        y: f32,
        pt: f32,
        step: f32,
        tone_color: fn(Tone) -> Color,
    ) -> Self {
        Self {
            frame,
            x,
            y,
            pt,
            step,
            tone_color,
        }
    }
}

impl<'b, 'a> LineSink for DrawSink<'b, 'a> {
    fn line(&mut self, text: &str, tone: Tone) {
        self.frame.text(text, self.x, self.y, self.pt, (self.tone_color)(tone));
        self.y += self.step;
    }
}
