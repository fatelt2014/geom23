// USD 符合性待核：未过契约 §21 三闸
//! 是什么：推拉缩放。
//! 参数和返回：DollyNav 的 on_wheel 与 step。
//! 一般用法：不改视场角，改相机距离。
//! 用在案例：3D 案例

use geom23_core::math::Vec3;

/// 每档靠近到上一档的 90%。
pub const STEP_RATIO: f32 = 0.9;
/// 距离下限：1 毫米。再近就穿进模型内部。
pub const MIN_DISTANCE: f32 = 1.0e-3;
/// 距离上限：100 公里。再远浮点精度开始可见抖动。
pub const MAX_DISTANCE: f32 = 1.0e5;
/// 精密触控板的一「档」折算成多少像素。滚轮一格通常报 120，走 `lines = true` 分支。
pub const WHEEL_PIXELS_PER_STEP: f32 = 30.0;
/// 传统滚轮一格折算的档数。
pub const LINES_PER_NOTCH: f32 = 1.0;

/// 靠近比例 `0.9^steps`。`steps > 0` 靠近，`steps < 0` 远离。
pub fn ratio(steps: f32) -> f32 {
    if !steps.is_finite() {
        return 1.0;
    }
    STEP_RATIO.powf(steps)
}

/// 推拉后的距离，夹在 `[MIN_DISTANCE, MAX_DISTANCE]`。到边界后继续滚不做任何事。
pub fn distance_after(distance: f32, steps: f32) -> f32 {
    if !distance.is_finite() {
        return MIN_DISTANCE;
    }
    (distance * ratio(steps)).clamp(MIN_DISTANCE, MAX_DISTANCE)
}

/// 以光标为锚推拉：`target` 朝 `anchor` 走，`distance` 同步缩小。
///
/// ```text
/// r = 0.9^steps
/// target   = lerp(target, anchor, 1 - r)
/// distance = clamp(distance × r)
/// ```
///
/// `1 - r` 就是「靠近的比例」：拉近一半，target 走到一半。这样锚点在屏幕上
/// 保持不动，用户放大的是「想看的地方」而不是屏幕中心。
/// 远离（`steps < 0`）时 `1 - r < 0`，target 顺势反向退开，anchor 仍然稳定。
pub fn zoom_toward(target: &mut Vec3, distance: &mut f32, anchor: Vec3, steps: f32) {
    if !steps.is_finite() || steps == 0.0 || !anchor.is_finite() {
        return;
    }
    let r = ratio(steps);
    let before = *distance;
    *distance = distance_after(*distance, steps);
    // 撞到上下限时，按**实际**发生的距离变化推 target，避免「视觉没变、目标点却跑了」。
    let travelled = if before > 0.0 && before.is_finite() { 1.0 - (*distance / before) } else { 1.0 - r };
    *target = target.lerp(anchor, travelled);
}

/// 触控板 / 高精度滚轮的连续增量 → 档数。
pub fn steps_from_wheel(delta_px: f32) -> f32 {
    if !delta_px.is_finite() {
        return 0.0;
    }
    delta_px / WHEEL_PIXELS_PER_STEP
}

/// 滚轮累积器：把「这帧滚了多少」换成「档数」，带触控板连续量与滚轮离散量两条路。
#[derive(Clone, Copy, Debug, Default)]
pub struct DollyNav {
    accum: f32,
}

impl DollyNav {
    pub fn new() -> Self {
        Self::default()
    }

    /// 收到一次滚轮事件，返回档数（正数靠近）。
    ///
    /// `lines == true` 表示事件单位是「行」（传统滚轮，一格通常 3 行）；
    /// 否则是像素增量（精密触控板），按 `WHEEL_PIXELS_PER_STEP` 折算，不「一格一档」。
    pub fn on_wheel(&mut self, delta: f32, lines: bool) -> f32 {
        if !delta.is_finite() {
            return 0.0;
        }
        let steps = if lines { delta / 3.0 * LINES_PER_NOTCH } else { steps_from_wheel(delta) };
        self.accum += steps;
        steps
    }

    /// 自上次调用以来累计的档数，并清零（帧末结算用）。
    pub fn take_accum(&mut self) -> f32 {
        let value = self.accum;
        self.accum = 0.0;
        value
    }

    pub fn reset(&mut self) {
        self.accum = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_step_is_ninety_percent() {
        assert!((distance_after(10.0, 1.0) - 9.0).abs() < 1e-5);
        assert!((distance_after(10.0, -1.0) - 11.111_111).abs() < 1e-4);
        assert_eq!(ratio(0.0), 1.0);
    }

    #[test]
    fn distance_is_clamped_at_both_ends() {
        assert_eq!(distance_after(1.0, 1.0e6), MIN_DISTANCE);
        assert_eq!(distance_after(1.0, -1.0e6), MAX_DISTANCE);
        // 已经在下限，继续靠近不动。
        assert_eq!(distance_after(MIN_DISTANCE, 5.0), MIN_DISTANCE);
    }

    #[test]
    fn zoom_toward_moves_target_and_distance_together() {
        let mut target = Vec3::ZERO;
        let mut distance = 10.0_f32;
        let anchor = Vec3::new(0.0, 0.0, 4.0);
        zoom_toward(&mut target, &mut distance, anchor, 1.0);
        assert!((distance - 9.0).abs() < 1e-5);
        assert!((target - anchor * 0.1).length() < 1e-5);
    }

    #[test]
    fn zoom_toward_clamped_distance_keeps_anchor_stable() {
        let mut target = Vec3::ZERO;
        let mut distance = MIN_DISTANCE;
        zoom_toward(&mut target, &mut distance, Vec3::new(0.0, 0.0, 1.0), 10.0);
        // 距离已在下限，target 不该被推走。
        assert_eq!(distance, MIN_DISTANCE);
        assert_eq!(target, Vec3::ZERO);
    }

    #[test]
    fn wheel_steps_from_precision_delta() {
        assert!((steps_from_wheel(30.0) - 1.0).abs() < 1e-6);
        assert_eq!(steps_from_wheel(f32::NAN), 0.0);

        let mut nav = DollyNav::new();
        assert!((nav.on_wheel(60.0, false) - 2.0).abs() < 1e-6);
        assert!((nav.on_wheel(3.0, true) - 1.0).abs() < 1e-6);
        assert!((nav.take_accum() - 3.0).abs() < 1e-6);
        assert_eq!(nav.take_accum(), 0.0);
    }
}
