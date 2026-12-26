//! 调整图层里的「色调」类：曲线与色阶（`图像.md` §4 `adjust`）。
//!
//! 曲线用分段线性近似（Photoshop 的样条曲线由案例侧给点，本层只做求值），
//! 色阶是 Photoshop 标准的「输入黑场 / 白场 / 灰度系数 / 输出黑场 / 白场」五参数。
//! 两者都只动颜色通道，alpha 原样穿过。

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;

/// 曲线上的一个控制点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvePoint {
    /// 输入 0..=1。
    pub input: f32,
    /// 输出 0..=1。
    pub output: f32,
}

impl CurvePoint {
    /// 新建控制点。
    pub const fn new(input: f32, output: f32) -> Self {
        Self { input, output }
    }
}

/// 输入 → 输出的分段线性映射。
#[derive(Clone, Debug, PartialEq)]
pub struct ToneCurve {
    points: Vec<CurvePoint>,
}

impl ToneCurve {
    /// 恒等曲线（两点：`0→0`、`1→1`）。
    pub fn identity() -> Self {
        Self {
            points: vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(1.0, 1.0)],
        }
    }

    /// 从控制点构造：至少两点、`input` 严格递增且落在 `0..=1`。
    pub fn from_points(points: Vec<CurvePoint>) -> Result<Self> {
        if points.len() < 2 {
            return Err(ImageError::Unsupported("曲线至少需要两个控制点"));
        }
        for pair in points.windows(2) {
            if pair[1].input <= pair[0].input {
                return Err(ImageError::Unsupported("曲线的 input 必须严格递增"));
            }
        }
        if points[0].input < 0.0 || points[points.len() - 1].input > 1.0 {
            return Err(ImageError::Unsupported("曲线的 input 必须落在 0..=1"));
        }
        Ok(Self { points })
    }

    /// 控制点（给 UI 画曲线用）。
    pub fn points(&self) -> &[CurvePoint] {
        &self.points
    }

    /// 求值：段内线性插值，两端夹住。
    pub fn evaluate(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        let first = self.points[0];
        if x <= first.input {
            return first.output;
        }
        for pair in self.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if x <= b.input {
                let span = b.input - a.input;
                let t = if span > 0.0 {
                    (x - a.input) / span
                } else {
                    0.0
                };
                return a.output + (b.output - a.output) * t;
            }
        }
        self.points[self.points.len() - 1].output
    }

    /// 应用整块缓冲。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        map_color_channels(buf, |v| self.evaluate(v))
    }
}

/// 色阶。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    /// 输入黑场 0..=1。
    pub in_black: f32,
    /// 输入白场 0..=1，必须大于 `in_black`。
    pub in_white: f32,
    /// 灰度系数，`1.0` 为不变。
    pub gamma: f32,
    /// 输出黑场。
    pub out_black: f32,
    /// 输出白场。
    pub out_white: f32,
}

impl Levels {
    /// 恒等色阶。
    pub const fn new() -> Self {
        Self {
            in_black: 0.0,
            in_white: 1.0,
            gamma: 1.0,
            out_black: 0.0,
            out_white: 1.0,
        }
    }

    /// 应用整块缓冲。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        if self.in_white <= self.in_black {
            return Err(ImageError::Unsupported("色阶：in_white 必须大于 in_black"));
        }
        if self.gamma <= 0.0 || !self.gamma.is_finite() {
            return Err(ImageError::Unsupported("色阶：gamma 必须为有限正数"));
        }
        let span = self.in_white - self.in_black;
        let inv_gamma = 1.0 / self.gamma;
        map_color_channels(buf, |v| {
            let t = ((v - self.in_black) / span).clamp(0.0, 1.0);
            let shaped = t.powf(inv_gamma);
            self.out_black + shaped * (self.out_white - self.out_black)
        })
    }
}

impl Default for Levels {
    fn default() -> Self {
        Self::new()
    }
}

/// 逐颜色通道映射，跳过 alpha；CMYK / Lab 不接（印刷口径要等 icc）。
pub(crate) fn map_color_channels(buf: &mut ImageBuffer, f: impl Fn(f32) -> f32) -> Result<()> {
    let layout = buf.desc().layout;
    match layout {
        ChannelLayout::Gray
        | ChannelLayout::GrayAlpha
        | ChannelLayout::Rgb
        | ChannelLayout::Rgba => {}
        _ => {
            return Err(ImageError::Unsupported(
                "调整图层只接通 RGBA / 灰度，CMYK 与 Lab 待三期",
            ))
        }
    }

    let channels = layout.channels() as usize;
    let alpha_pos = layout.alpha_index();
    for px in buf.data_mut().chunks_exact_mut(channels) {
        for (i, slot) in px.iter_mut().enumerate() {
            if Some(i) != alpha_pos {
                *slot = f(*slot);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn rgba() -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: 2,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        )
    }

    #[test]
    fn identity_curve_is_identity() {
        let curve = ToneCurve::identity();
        for v in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            assert!((curve.evaluate(v) - v).abs() < 1e-6);
        }
    }

    #[test]
    fn curve_points_must_increase() {
        assert!(matches!(
            ToneCurve::from_points(vec![CurvePoint::new(0.5, 0.0), CurvePoint::new(0.5, 1.0)]),
            Err(ImageError::Unsupported(_))
        ));
        assert!(ToneCurve::from_points(vec![CurvePoint::new(0.0, 0.0)]).is_err());
    }

    #[test]
    fn curve_interpolates_and_clamps() {
        let curve = ToneCurve::from_points(vec![
            CurvePoint::new(0.0, 0.0),
            CurvePoint::new(0.5, 1.0),
            CurvePoint::new(1.0, 1.0),
        ])
        .expect("monotonic");
        assert!((curve.evaluate(0.25) - 0.5).abs() < 1e-6);
        assert_eq!(curve.evaluate(-1.0), 0.0);
        assert_eq!(curve.evaluate(2.0), 1.0);
    }

    #[test]
    fn curve_apply_keeps_alpha() {
        let mut buf = ImageBuffer::new(rgba());
        buf.data_mut()
            .copy_from_slice(&[0.25, 0.5, 0.75, 0.5, 0.0, 0.0, 0.0, 0.5]);
        let curve = ToneCurve::from_points(vec![
            CurvePoint::new(0.0, 0.0),
            CurvePoint::new(0.5, 0.25),
            CurvePoint::new(1.0, 1.0),
        ])
        .expect("monotonic");
        curve.apply(&mut buf).expect("rgba");
        assert_eq!(buf.data()[3], 0.5);
        assert!((buf.data()[1] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn levels_maps_black_white_and_gamma() {
        let mut buf = ImageBuffer::new(rgba());
        buf.data_mut()
            .copy_from_slice(&[0.0, 0.5, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let levels = Levels {
            in_black: 0.2,
            in_white: 0.8,
            gamma: 1.0,
            out_black: 0.0,
            out_white: 1.0,
        };
        levels.apply(&mut buf).expect("rgba");
        assert_eq!(buf.data()[0], 0.0);
        assert!((buf.data()[1] - 0.5).abs() < 1e-6);
        assert_eq!(buf.data()[2], 1.0);
    }

    #[test]
    fn levels_rejects_inverted_range() {
        let mut buf = ImageBuffer::new(rgba());
        let levels = Levels {
            in_black: 0.8,
            in_white: 0.2,
            ..Levels::new()
        };
        assert!(matches!(
            levels.apply(&mut buf),
            Err(ImageError::Unsupported(_))
        ));
    }
}
