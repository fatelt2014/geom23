// USD 符合性待核：未过契约 §21 三闸
//! 是什么：滑条：与后端无关的拖拽状态机。
//! 参数和返回：SliderTrack 与按下、拖动、释放三个状态转移。
//! 一般用法：拖拽起点由调用方在按下时记下，控件不存帧间状态。
//! 用在案例：panel_parameter 的参数滑条（经 engine::widget）

/// 一次滑条拖拽的起点状态。
///
/// 只记起点指针位置、起始值与每像素增量；拖动中的值由 [`SliderDrag::value_at`]
/// 按当前指针位置现算，不在本结构里累加。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderDrag {
    /// 按下时的指针 x（屏幕像素）。
    start_x: f32,
    /// 按下时控件的值。
    start_value: f32,
    /// 每像素对应的值变化量（右拖增大为正）。
    units_per_px: f32,
}

impl SliderDrag {
    /// 按下时记录起点：`units_per_px` 为每像素对应的值变化（右拖增大为正）。
    ///
    /// 非有限的增量按 0 处理：脏增量不该把后续值带成 NaN。
    pub fn begin(x: f32, start_value: f32, units_per_px: f32) -> Self {
        Self {
            start_x: x,
            start_value,
            units_per_px: if units_per_px.is_finite() {
                units_per_px
            } else {
                0.0
            },
        }
    }

    /// 按下时的值（起点）。
    pub fn start_value(&self) -> f32 {
        self.start_value
    }

    /// 用当前指针 x 按绝对位移算值：`起点值 + (x - 起点 x) × 每像素增量`。
    ///
    /// 指针或起点非有限值（NaN / ∞）时回退到起点值：脏指针不该把值带成 NaN。
    pub fn value_at(&self, x: f32) -> f32 {
        if !x.is_finite() || !self.start_x.is_finite() || !self.start_value.is_finite() {
            return self.start_value;
        }
        self.start_value + (x - self.start_x) * self.units_per_px
    }
}

/// 滑条控件（立即模式；拖拽状态由调用方持有）。
///
/// 控件本身无状态：按下时调 [`Slider::begin_drag`] 记下起点，拖动中用
/// [`SliderDrag::value_at`] 现算值，抬起时丢弃这次拖拽。
pub struct Slider;

impl Slider {
    /// 按下时开始一次拖拽，记录起点指针 x 与起始值。
    ///
    /// `units_per_px` 为每像素对应的值变化（右拖增大为正）；返回的 [`SliderDrag`]
    /// 在拖动中用 [`SliderDrag::value_at`] 现算值。
    pub fn begin_drag(x: f32, start_value: f32, units_per_px: f32) -> SliderDrag {
        SliderDrag::begin(x, start_value, units_per_px)
    }
}

/// 滑条轨道的几何（全 pt）：一条底轨 + 「已填」段 + 手柄，位置由比例换算。
///
/// 状态机（[`SliderDrag`]）回答「拖到这里值多少」，本结构回答「值是这个比例，三段各画在哪」。
/// 两者都只出数、不画：皮厚与配色（底轨色、已填色、手柄色）归调用方——那是设计稿的活。
///
/// `frac` 一律按 `0..=1` 夹住，非有限值当 0；这样漏一个脏指针不会把轨道画到面板外面去。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderTrack {
    /// 轨道左端 x（pt）。
    pub x: f32,
    /// 轨道基线 y（pt，底轨的顶边）。
    pub y: f32,
    /// 轨道长（pt）。
    pub w: f32,
    /// 底轨厚度（pt）。
    pub bar_h: f32,
    /// 手柄宽（pt）。
    pub knob_w: f32,
    /// 手柄高（pt）。
    pub knob_h: f32,
    /// 手柄中线相对「比例点」的左移量（pt）。默认 `2.0`：让手柄看起来压在刻度上。
    pub knob_shift: f32,
}

impl SliderTrack {
    /// 默认皮厚：底轨 3、手柄 5×7、左移 2。
    pub const DEFAULT_BAR_PT: f32 = 3.0;
    /// 默认手柄宽（pt）。
    pub const DEFAULT_KNOB_W_PT: f32 = 5.0;
    /// 默认手柄高（pt）。
    pub const DEFAULT_KNOB_H_PT: f32 = 7.0;
    /// 默认手柄左移（pt）。
    pub const DEFAULT_KNOB_SHIFT_PT: f32 = 2.0;

    /// 按默认皮厚造一条轨道。
    pub fn new(x_pt: f32, y_pt: f32, w_pt: f32) -> Self {
        Self::with_skin(
            x_pt,
            y_pt,
            w_pt,
            Self::DEFAULT_BAR_PT,
            Self::DEFAULT_KNOB_W_PT,
            Self::DEFAULT_KNOB_H_PT,
            Self::DEFAULT_KNOB_SHIFT_PT,
        )
    }

    /// 指定皮厚造一条轨道（换设计稿时用）。
    pub fn with_skin(
        x_pt: f32,
        y_pt: f32,
        w_pt: f32,
        bar_pt: f32,
        knob_w_pt: f32,
        knob_h_pt: f32,
        knob_shift_pt: f32,
    ) -> Self {
        Self {
            x: x_pt,
            y: y_pt,
            w: w_pt,
            bar_h: bar_pt,
            knob_w: knob_w_pt,
            knob_h: knob_h_pt,
            knob_shift: knob_shift_pt,
        }
    }

    /// 比例夹到 `0..=1`；非有限值当 0（脏指针不把轨道画飞）。
    pub fn clamp_frac(&self, frac: f32) -> f32 {
        if frac.is_finite() {
            frac.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// 底轨 `(x, y, w, h)`（pt）。
    pub fn bar_rect(&self) -> (f32, f32, f32, f32) {
        (self.x, self.y, self.w, self.bar_h)
    }

    /// 「已填」段 `(x, y, w, h)`（pt）。比例不大于 0 时返回 `None`（没有可画的宽度）。
    pub fn fill_rect(&self, frac: f32) -> Option<(f32, f32, f32, f32)> {
        let t = self.clamp_frac(frac);
        if t <= 0.0 {
            return None;
        }
        Some((self.x, self.y, self.w * t, self.bar_h))
    }

    /// 手柄 `(x, y, w, h)`（pt）：纵向以底轨为中心对齐。
    pub fn knob_rect(&self, frac: f32) -> (f32, f32, f32, f32) {
        let t = self.clamp_frac(frac);
        (
            self.x + self.w * t - self.knob_shift,
            self.y - (self.knob_h - self.bar_h) * 0.5,
            self.knob_w,
            self.knob_h,
        )
    }

    /// 指针 x（pt）落在轨道上的比例：`0..=1` 夹住；轨道长为 0 时返回 0。
    ///
    /// 和 [`SliderDrag`] 的分工：拖拽中用 `SliderDrag::value_at` 按位移算值，
    /// 直接点在轨道某处（跳转）时用本方法把指针位置换成比例。
    pub fn frac_at(&self, x_pt: f32) -> f32 {
        if !x_pt.is_finite() || !self.w.is_finite() || self.w == 0.0 {
            return 0.0;
        }
        self.clamp_frac((x_pt - self.x) / self.w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_value_is_absolute_not_accumulated() {
        let drag = SliderDrag::begin(100.0, 2.0, 0.5);
        assert_eq!(drag.start_value(), 2.0);
        assert_eq!(drag.value_at(120.0), 12.0);
        // 回到 x=90：按绝对位移现算，不是在 12.0 上再叠一次位移。
        assert_eq!(drag.value_at(90.0), -3.0);
    }

    #[test]
    fn zero_units_per_px_keeps_start_value() {
        let drag = SliderDrag::begin(50.0, 7.0, 0.0);
        assert_eq!(drag.value_at(500.0), 7.0);
    }

    #[test]
    fn non_finite_pointer_falls_back_to_start_value() {
        let drag = SliderDrag::begin(0.0, 3.0, 0.25);
        assert_eq!(drag.value_at(f32::NAN), 3.0);
        assert_eq!(drag.value_at(f32::INFINITY), 3.0);
        assert_eq!(drag.value_at(-f32::INFINITY), 3.0);
    }

    #[test]
    fn non_finite_units_per_px_is_treated_as_zero() {
        let drag = SliderDrag::begin(0.0, 4.0, f32::NAN);
        assert_eq!(drag.value_at(100.0), 4.0);
    }

    fn track() -> SliderTrack {
        SliderTrack::new(20.0, 140.0, 200.0)
    }

    #[test]
    fn bar_is_the_full_run_at_the_base_line() {
        assert_eq!(track().bar_rect(), (20.0, 140.0, 200.0, 3.0));
    }

    #[test]
    fn fill_grows_with_the_fraction_and_vanishes_at_zero() {
        assert_eq!(track().fill_rect(0.0), None);
        assert_eq!(track().fill_rect(0.25), Some((20.0, 140.0, 50.0, 3.0)));
        assert_eq!(track().fill_rect(1.0), Some((20.0, 140.0, 200.0, 3.0)));
    }

    #[test]
    fn knob_is_centred_on_the_base_line_and_shifted_by_the_skin() {
        // 比例点 20 + 200×0.5 = 120，再左移 2；纵向 (7-3)/2 = 2 高于底轨。
        assert_eq!(track().knob_rect(0.5), (118.0, 138.0, 5.0, 7.0));
        assert_eq!(track().knob_rect(0.0), (18.0, 138.0, 5.0, 7.0));
    }

    #[test]
    fn fraction_is_clamped_and_dirty_input_falls_back() {
        let t = track();
        assert_eq!(t.frac_at(120.0), 0.5);
        assert_eq!(t.frac_at(-100.0), 0.0);
        assert_eq!(t.frac_at(1.0e9), 1.0);
        assert_eq!(t.frac_at(f32::NAN), 0.0);
        // 非有限的比例也按 0 画，不把轨道画飞。
        assert_eq!(t.fill_rect(f32::NAN), None);
        assert_eq!(t.knob_rect(f32::INFINITY), (18.0, 138.0, 5.0, 7.0));
    }
}
