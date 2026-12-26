//! 锐化类滤镜（`图像.md` §4 `filter`）。
//!
//! 本期接通 USM（非锐化蒙版）＝「原图 − 高斯模糊」再按 amount 加回；
//! 智能锐化要按边缘方向做可选降噪，随三期接。

use crate::blur::GaussianBlur;
use crate::buffer::ImageBuffer;
use crate::error::Result;

/// 非锐化蒙版（USM）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnsharpMask {
    /// 模糊半径，像素。
    pub radius: f32,
    /// 强度，`1.0` 为原样加回一倍差值。
    pub amount: f32,
    /// 阈值 0..=1：差值低于它的像素不动，避免放大噪点。
    pub threshold: f32,
}

impl UnsharpMask {
    /// Photoshop 缺省：1px / 100% / 0。
    pub const fn new() -> Self {
        Self {
            radius: 1.0,
            amount: 1.0,
            threshold: 0.0,
        }
    }

    /// 应用。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let mut blurred = buf.clone();
        GaussianBlur::new(self.radius).apply(&mut blurred)?;

        let clamp_output = !buf.desc().depth.is_float();
        for (dst, smooth) in buf.data_mut().iter_mut().zip(blurred.data().iter()) {
            let diff = *dst - *smooth;
            if diff.abs() < self.threshold {
                continue;
            }
            let value = *dst + diff * self.amount;
            *dst = if clamp_output {
                value.clamp(0.0, 1.0)
            } else {
                value
            };
        }
        Ok(())
    }
}

impl Default for UnsharpMask {
    fn default() -> Self {
        Self::new()
    }
}

/// 智能锐化。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmartSharpen {
    /// 半径，像素。
    pub radius: f32,
    /// 强度百分比 0..=100。
    pub amount_percent: f32,
    /// 降噪 0..=1。
    pub reduce_noise: f32,
    /// 是否只锐化阴影 / 高光（Photoshop 的「阴影 / 高光」页签）。
    pub fade_amount: f32,
}

impl SmartSharpen {
    /// 应用：USM 的加强版——差值先按 `reduce_noise` 做软阈值收缩（压掉小差值 = 噪点），
    /// 再按 `fade_amount` 限制过冲（把白边 / 黑边押回一个比例），最后按 `amount_percent` 加回。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let radius = self.radius.max(0.0);
        let amount = (self.amount_percent / 100.0).max(0.0);
        if amount <= 0.0 {
            return Ok(());
        }
        let mut blurred = buf.clone();
        GaussianBlur::new(radius).apply(&mut blurred)?;

        let denoise = self.reduce_noise.clamp(0.0, 1.0);
        // 软阈值：|diff| < 0.05 视为噪声，按 denoise 衰减；差值越大衰减越少。
        let knee = 0.05_f32;
        let fade = self.fade_amount.clamp(0.0, 1.0);
        let clamp_output = !buf.desc().depth.is_float();
        for (dst, smooth) in buf.data_mut().iter_mut().zip(blurred.data().iter()) {
            let mut diff = *dst - *smooth;
            if denoise > 0.0 {
                let weight = (diff.abs() / knee).min(1.0);
                diff *= 1.0 - denoise * (1.0 - weight);
            }
            // 过冲抑制：最多把像素推离原值 ±fade（fade 越大越保守）。
            let limit = if fade > 0.0 { fade } else { f32::INFINITY };
            let boosted = (diff * amount).clamp(-limit, limit);
            let value = *dst + boosted;
            *dst = if clamp_output {
                value.clamp(0.0, 1.0)
            } else {
                value
            };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn gray_3x3() -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D {
                width: 3,
                height: 3,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::new(desc);
        buf.data_mut()
            .copy_from_slice(&[0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0]);
        buf
    }

    #[test]
    fn usm_increases_local_contrast() {
        let mut buf = gray_3x3();
        let before = buf.data()[4];
        UnsharpMask::new().apply(&mut buf).expect("usm");
        assert!(buf.data()[4] > before, "{} vs {before}", buf.data()[4]);
    }

    #[test]
    fn threshold_suppresses_small_differences() {
        let mut buf = ImageBuffer::filled(
            ImageDesc::new(
                Extent2D {
                    width: 3,
                    height: 3,
                },
                ChannelLayout::Gray,
                BitDepth::F32,
            ),
            0.5,
        );
        let before = buf.clone();
        let mut mask = UnsharpMask::new();
        mask.threshold = 0.9;
        mask.apply(&mut buf).expect("usm");
        assert_eq!(buf, before);
    }

    #[test]
    fn smart_sharpen_raises_contrast_and_survives_denoise() {
        let mut buf = gray_3x3();
        let before = buf.data()[4];
        let sharpen = SmartSharpen {
            radius: 1.0,
            amount_percent: 100.0,
            reduce_noise: 0.5,
            fade_amount: 0.0,
        };
        sharpen.apply(&mut buf).expect("智能锐化");
        assert!(
            buf.data()[4] > before,
            "中心被加强：{} vs {before}",
            buf.data()[4]
        );
    }

    #[test]
    fn smart_sharpen_zero_amount_is_noop() {
        let mut buf = gray_3x3();
        let before = buf.clone();
        SmartSharpen {
            radius: 2.0,
            amount_percent: 0.0,
            reduce_noise: 0.0,
            fade_amount: 0.0,
        }
        .apply(&mut buf)
        .expect("零强度");
        assert_eq!(buf, before);
    }

    #[test]
    fn fade_amount_caps_the_overshoot() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 7,
                height: 7,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        );
        // 硬边：中心 1.0、四周 0.0，模糊后中心明显变暗，锐化会把中心推过 1.0。
        let mut inner = ImageBuffer::new(desc);
        inner.data_mut()[3 * 7 + 3] = 1.0;
        let mut free = inner.clone();
        let mut capped = inner.clone();
        SmartSharpen {
            radius: 2.0,
            amount_percent: 100.0,
            reduce_noise: 0.0,
            fade_amount: 0.0,
        }
        .apply(&mut free)
        .expect("无上限");
        SmartSharpen {
            radius: 2.0,
            amount_percent: 100.0,
            reduce_noise: 0.0,
            fade_amount: 0.01,
        }
        .apply(&mut capped)
        .expect("有上限");
        let center = 3 * 7 + 3;
        let overshoot = free.data()[center] - 1.0;
        assert!(overshoot > 0.02, "无上限时明显过冲：{overshoot}");
        assert!(
            capped.data()[center] - 1.0 <= 0.01 + 1e-6,
            "过冲被压到 0.01 以内：{}",
            capped.data()[center] - 1.0
        );
    }
}
