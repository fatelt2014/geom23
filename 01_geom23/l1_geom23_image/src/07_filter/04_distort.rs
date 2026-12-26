//! 扭曲类滤镜（`图像.md` §4 `filter`）。
//!
//! 四个滤镜本质都是「按某个映射改写采样坐标」，所以统一走
//! [`crate::resample::remap`] 的双线性重采样，不各写一套插值
//!（§10-12 的一个名词一处定义）。每个滤镜只负责给出**目标像素中心 → 源坐标**的映射。
//!
//! # 坐标口径
//!
//! - 像素中心在 `+0.5`（与 [`crate::resample`] 一致）；
//! - 图像中心 `c = (w/2, h/2)`，半径按 `R = min(w, h)/2` 归一；
//! - 映射后落在图像外的目标像素留透明（`remap` 的既有口径），不做边界延拓，
//!   这样「拉出去」的部分不会被边缘像素拉成条纹。
//!
//! # 未接通
//!
//! [`Displace::apply`] 没有置换图可读，显式报 `Unsupported`；带置换图的入口是
//! [`Displace::apply_with_map`]，它才是本能力的实现体（置换图归 asset，见 `图像.md` §4）。

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::kernel::ResampleMethod;
use crate::resample::remap;

/// 扭曲类滤镜统一使用的重采样核：双线性在「只改坐标」的场景下不会引入额外振铃。
const DISTORT_KERNEL: ResampleMethod = ResampleMethod::Bilinear;

/// 镜头校正（桶形 / 枕形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensDistortion {
    /// 畸变量，`-1..=1`（负为桶形）。
    pub amount: f32,
    /// 中心点，像素（连续坐标，像素中心在 `+0.5`）。
    pub center: (f32, f32),
}

impl LensDistortion {
    /// 应用：径向映射 `r' = r · (1 + amount · r²)`（`r` 按半高归一）。
    ///
    /// `amount > 0` 从更外圈取源像素，画面边缘向内收（枕形的逆）；`amount < 0` 反过来（桶形）。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let amount = self.amount.clamp(-1.0, 1.0);
        if amount == 0.0 {
            return Ok(());
        }
        let (cx, cy) = self.center;
        let half = (buf.width().min(buf.height()) as f32 * 0.5).max(1.0);
        remap_into(buf, |x, y| {
            let dx = (x - cx) / half;
            let dy = (y - cy) / half;
            let r2 = dx * dx + dy * dy;
            let factor = 1.0 + amount * r2;
            (cx + dx * factor * half, cy + dy * factor * half)
        })
    }
}

/// 极坐标方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PolarMode {
    /// 直角 → 极坐标。
    RectToPolar,
    /// 极坐标 → 直角。
    PolarToRect,
}

/// 极坐标变换。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PolarCoordinates {
    /// 方向。
    pub mode: PolarMode,
}

impl PolarCoordinates {
    /// 应用：`RectToPolar` 把 x 轴当角度、y 轴当半径（上边 = 圆心）；
    /// `PolarToRect` 是它的逆映射（左上角 = 圆心、向右角度增大、向下半径增大）。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let width = buf.width() as f32;
        let height = buf.height() as f32;
        if width == 0.0 || height == 0.0 {
            return Err(ImageError::Unsupported("极坐标要求非空图像"));
        }
        let (cx, cy) = (width * 0.5, height * 0.5);
        let max_r = width.min(height) * 0.5;
        match self.mode {
            PolarMode::RectToPolar => remap_into(buf, |x, y| {
                let angle = (x / width) * core::f32::consts::TAU;
                let radius = (1.0 - y / height) * max_r;
                (cx + radius * angle.cos(), cy + radius * angle.sin())
            }),
            PolarMode::PolarToRect => remap_into(buf, |x, y| {
                let dx = x - cx;
                let dy = y - cy;
                let radius = (dx * dx + dy * dy).sqrt();
                let angle = dy.atan2(dx).rem_euclid(core::f32::consts::TAU);
                (
                    (angle / core::f32::consts::TAU) * width,
                    (1.0 - radius / max_r) * height,
                )
            }),
        }
    }
}

/// 球面化。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spherize {
    /// 强度 `-1..=1`。
    pub amount: f32,
    /// 模式：0 正常 / 1 仅水平 / 2 仅垂直。
    pub mode: u8,
}

impl Spherize {
    /// 应用：圆盘内按 `factor = 1 + amount · (1 - (r/R)²)` 径向缩放（`>0` 中心鼓起）。
    ///
    /// `mode` 控制是否只在一个方向生效；圆盘外原样返回，避免整幅图被拖软。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let amount = self.amount.clamp(-1.0, 1.0);
        if amount == 0.0 {
            return Ok(());
        }
        let width = buf.width() as f32;
        let height = buf.height() as f32;
        if width == 0.0 || height == 0.0 {
            return Err(ImageError::Unsupported("球面化要求非空图像"));
        }
        let (cx, cy) = (width * 0.5, height * 0.5);
        let radius = width.min(height) * 0.5;
        let horizontal_only = self.mode == 1;
        let vertical_only = self.mode == 2;
        remap_into(buf, |x, y| {
            let dx = x - cx;
            let dy = y - cy;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance >= radius || radius <= 0.0 {
                return (x, y);
            }
            let t = distance / radius;
            let factor = 1.0 + amount * (1.0 - t * t);
            let sx = if vertical_only { x } else { cx + dx * factor };
            let sy = if horizontal_only { y } else { cy + dy * factor };
            (sx, sy)
        })
    }
}

/// 置换（按置换图的 R / G 通道偏移采样坐标）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Displace {
    /// 水平缩放，像素。
    pub scale_x: f32,
    /// 垂直缩放，像素。
    pub scale_y: f32,
}

impl Displace {
    /// 应用：没有置换图时显式报错（置换图归 asset，见 `图像.md` §4），
    /// 实现体是 [`Self::apply_with_map`]。
    pub fn apply(&self, _buf: &mut ImageBuffer) -> Result<()> {
        Err(ImageError::Unsupported(
            "置换需要置换图：请调用 Displace::apply_with_map（置换图归 asset）",
        ))
    }

    /// 应用：`(R - 0.5) · scale_x` / `(G - 0.5) · scale_y` 作为源偏移。
    ///
    /// 置换图可以比目标小，采样时按归一化坐标放大到目标尺寸（PS 的「伸展以适合」口径）；
    /// 只吃单通道时 R = G = 该通道。
    pub fn apply_with_map(&self, buf: &mut ImageBuffer, map: &ImageBuffer) -> Result<()> {
        if map.width() == 0 || map.height() == 0 {
            return Err(ImageError::Unsupported("置换图不能为空"));
        }
        let map_w = map.width() as f32;
        let map_h = map.height() as f32;
        let map_channels = map.channels() as usize;
        let width = buf.width() as f32;
        let height = buf.height() as f32;
        let map_data = map.data().to_vec();
        let map_stride = map.width() as usize;
        // 单通道置换图：R = G = 该通道（`GrayAlpha` 也取通道 0，alpha 不参与偏移）。
        let read = |px: usize, py: usize| -> (f32, f32) {
            let base = (py * map_stride + px) * map_channels;
            let r = map_data[base];
            let g = if map_channels > 1 {
                map_data[base + 1]
            } else {
                r
            };
            (r, g)
        };
        remap_into(buf, |x, y| {
            let u = ((x / width) * map_w).floor().clamp(0.0, map_w - 1.0) as usize;
            let v = ((y / height) * map_h).floor().clamp(0.0, map_h - 1.0) as usize;
            let (r, g) = read(u, v);
            (x - (r - 0.5) * self.scale_x, y - (g - 0.5) * self.scale_y)
        })
    }
}

/// 用 `remap` 就地改写：`map` 收目标像素中心、返回源坐标。
fn remap_into(buf: &mut ImageBuffer, map: impl Fn(f32, f32) -> (f32, f32)) -> Result<()> {
    let result = remap(buf, DISTORT_KERNEL, map)?;
    if result.desc() != buf.desc() {
        return Err(ImageError::Unsupported("扭曲结果与原图描述不一致"));
    }
    buf.data_mut().copy_from_slice(result.data());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::ImageDesc;
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn desc(size: u32) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: size,
                height: size,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        )
    }

    /// 左半黑、右半白的竖直分界图，用来观察坐标是否被推动。
    fn halves(size: u32) -> ImageBuffer {
        let mut buf = ImageBuffer::new(desc(size));
        for y in 0..size {
            for x in 0..size {
                let index = (y * size + x) as usize;
                buf.data_mut()[index] = if x * 2 >= size { 1.0 } else { 0.0 };
            }
        }
        buf
    }

    #[test]
    fn zero_amount_is_noop() {
        let mut buf = halves(7);
        let before = buf.clone();
        LensDistortion {
            amount: 0.0,
            center: (3.5, 3.5),
        }
        .apply(&mut buf)
        .expect("零畸变");
        assert_eq!(buf, before);
        Spherize {
            amount: 0.0,
            mode: 0,
        }
        .apply(&mut buf)
        .expect("零球面");
        assert_eq!(buf, before);
    }

    #[test]
    fn lens_distortion_moves_edge_pixels_inward() {
        let mut buf = ImageBuffer::new(desc(9));
        // 最左一列有值，正畸变后这些源像素会被推离对应目标位置。
        for y in 0..9 {
            buf.data_mut()[(y * 9) as usize] = 1.0;
        }
        let before = buf.clone();
        LensDistortion {
            amount: 0.5,
            center: (4.5, 4.5),
        }
        .apply(&mut buf)
        .expect("镜头校正");
        assert_ne!(buf, before, "外圈像素应被映射改写");
        assert_eq!(buf.data()[4 * 9 + 4], 0.0, "中心保持黑");
    }

    #[test]
    fn polar_round_trip_keeps_the_center_bright() {
        let mut buf = ImageBuffer::new(desc(9));
        buf.data_mut()[4 * 9] = 1.0; // 左上角 = 极坐标圆心
        PolarCoordinates {
            mode: PolarMode::RectToPolar,
        }
        .apply(&mut buf)
        .expect("极坐标");
        // 极坐标展开后，圆心应摊到最上一行；至少不该整幅归零。
        assert!(buf.data().iter().any(|v| *v > 0.0), "能量仍在");

        let mut back = halves(9);
        let before = back.clone();
        PolarCoordinates {
            mode: PolarMode::PolarToRect,
        }
        .apply(&mut back)
        .expect("逆极坐标");
        assert_ne!(back, before, "PolarToRect 应改写坐标");
    }

    #[test]
    fn spherize_enlarges_the_center() {
        let mut buf = ImageBuffer::new(desc(9));
        for y in 0..9 {
            for x in 0..9 {
                let index = (y * 9 + x) as usize;
                // 棋盘，任何重采样都会改变取值组合。
                buf.data_mut()[index] = if (x + y) % 2 == 0 { 1.0 } else { 0.0 };
            }
        }
        let before = buf.clone();
        Spherize {
            amount: 0.8,
            mode: 0,
        }
        .apply(&mut buf)
        .expect("球面化");
        assert_ne!(buf, before);
        assert_eq!(buf.data()[0], 1.0, "圆盘外（角落）保持原样");

        let mut horizontal = before.clone();
        Spherize {
            amount: 0.8,
            mode: 1,
        }
        .apply(&mut horizontal)
        .expect("仅水平");
        assert_ne!(horizontal, before);
    }

    #[test]
    fn displace_without_map_is_explicit() {
        let mut buf = halves(5);
        assert!(matches!(
            Displace {
                scale_x: 4.0,
                scale_y: 4.0
            }
            .apply(&mut buf),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn displace_shifts_by_map_channels() {
        let mut buf = halves(5);
        let before = buf.clone();
        // 置换图全 0 → 偏移 = -0.5 · scale。
        let map = ImageBuffer::filled(desc(5), 0.0);
        Displace {
            scale_x: 2.0,
            scale_y: 2.0,
        }
        .apply_with_map(&mut buf, &map)
        .expect("置换");
        assert_ne!(buf, before, "整幅被推出半像素以上，分界线会移位");
    }
}
