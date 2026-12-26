//! DPI / 安全区 / 时间单位换算（公共层，`平台适配.md` §8）。
//!
//! 这是「各平台口径 → 家族口径」的唯一换算点：
//!
//! - 坐标：物理像素 → **vp**（除以窗口 `scale_factor`），Y 向下（§2.6）；
//! - 时间：平台时钟基准 → **秒（f64）**（扣掉 `time_origin`）；
//! - 显示器信息、安全区、DPI 的统一口径也在这里。

use geom23_contracts::base::{Extent2D, Point2D};
use geom23_contracts::input::{InputSink, KeyEvent, PointerEvent};

use crate::backend::{RawInput, RawKey, RawPointer};

/// 安全区（避让区），逻辑单位。
///
/// 鸿蒙取避让区、macOS 取刘海与底部栏；Windows / Linux 恒为全零（§6）。
/// 类型本体在契约 `window::Insets`（一名词一处定义），这里只再导出，
/// 供平台内部沿用 `Insets` 名。
pub use geom23_contracts::window::Insets;

/// 屏幕度量：一次归一化要用到的全部静态量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenMetrics {
    /// 缩放因子（逻辑单位 → 物理像素），必须为正。
    pub scale_factor: f32,
    /// 窗口客户区物理像素尺寸。
    pub size_px: Extent2D,
    /// 安全区，逻辑单位。
    pub safe_area: Insets,
    /// 是否暗色模式，直接来自系统配置（§6 暗色模式）。
    pub dark_mode: bool,
}

impl Default for ScreenMetrics {
    fn default() -> Self {
        Self {
            scale_factor: 1.0,
            size_px: Extent2D::default(),
            safe_area: Insets::ZERO,
            dark_mode: false,
        }
    }
}

/// 归一化上下文：屏幕度量 + 时间基准。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NormalizeContext {
    /// 屏幕度量。
    pub metrics: ScreenMetrics,
    /// 平台时间基准，秒；`stamp - time_origin` 即家族秒。
    pub time_origin: f64,
}

impl NormalizeContext {
    /// 物理像素 → 逻辑单位；`scale_factor` 非正时按 1 处理，不产生除零。
    pub fn px_to_vp(&self, px: f64) -> f64 {
        let scale = self.metrics.scale_factor;
        if scale > 0.0 {
            px / f64::from(scale)
        } else {
            px
        }
    }

    /// 逻辑单位 → 物理像素，与 [`Self::px_to_vp`] 互逆。
    pub fn vp_to_px(&self, vp: f64) -> f64 {
        let scale = self.metrics.scale_factor;
        if scale > 0.0 {
            vp * f64::from(scale)
        } else {
            vp
        }
    }

    /// 平台时间戳 → 家族秒。
    pub fn seconds(&self, stamp: f64) -> f64 {
        stamp - self.time_origin
    }

    /// 指针归一化：像素 → vp、时间戳 → 秒。
    pub fn pointer(&self, raw: &RawPointer) -> PointerEvent {
        PointerEvent {
            device: raw.device,
            pointer: raw.pointer,
            kind: raw.kind,
            button: raw.button,
            pos: Point2D {
                x: self.px_to_vp(raw.pos_px.x),
                y: self.px_to_vp(raw.pos_px.y),
            },
            pressure: raw.pressure,
            tilt: raw.tilt,
            wheel_delta: raw.wheel_delta,
            time: self.seconds(raw.stamp),
        }
    }

    /// 按键归一化：只换时间单位，修饰键与键码原样透传。
    pub fn key(&self, raw: &RawKey) -> KeyEvent {
        KeyEvent {
            key: raw.key,
            modifiers: raw.modifiers,
            state: raw.state,
            time: self.seconds(raw.stamp),
        }
    }

    /// 分发一条原始事件到 `sink`；`DrainInput` 阶段由队列逐条调用。
    ///
    /// 不做手势识别、不去重（§8：手势识别归 ui）。
    pub fn dispatch(&self, raw: RawInput, sink: &mut dyn InputSink) {
        match raw {
            RawInput::Pointer(p) => sink.pointer(&self.pointer(&p)),
            RawInput::Key(k) => sink.key(&self.key(&k)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn px_vp_round_trip() {
        let ctx = NormalizeContext {
            metrics: ScreenMetrics {
                scale_factor: 1.5,
                ..ScreenMetrics::default()
            },
            time_origin: 0.0,
        };
        assert_eq!(ctx.px_to_vp(150.0), 100.0);
        assert_eq!(ctx.vp_to_px(100.0), 150.0);
    }

    #[test]
    fn time_origin_is_subtracted() {
        let ctx = NormalizeContext {
            metrics: ScreenMetrics::default(),
            time_origin: 10.0,
        };
        assert_eq!(ctx.seconds(12.5), 2.5);
    }

    #[test]
    fn zero_scale_does_not_divide() {
        let ctx = NormalizeContext {
            metrics: ScreenMetrics {
                scale_factor: 0.0,
                ..ScreenMetrics::default()
            },
            time_origin: 0.0,
        };
        assert_eq!(ctx.px_to_vp(42.0), 42.0);
    }
}
