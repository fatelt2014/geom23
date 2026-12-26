//! 渐变档位（`2D图形生成器.md` 五「线性渐变 / 径向渐变」）。
//!
//! # 口径
//!
//! - 档位就是「归一化位置 + 颜色」二元组，**唯一真值在 `geom23_math::color`**：本库与
//!   product（`geom23_generator_2d` 的 `05_style::paint`）、`geom23_svg` 的
//!   `06_paint::gradient` 都再导出，不再各持一份。
//! - 位置夹到 `0..=1`、按 `offset` **稳定升序**、至少两档；非有限位置一律 `Invalid`。
//! - 档间混色只用契约 [`Color4::mix`] 一份定义（本库不写四通道插值公式）。
//! - 本模块只管「档位 → 颜色」；几何投影（线性轴投影、径向距离 / 半径）属样式层，
//!   留在 product 的 `Paint::project`（它持渐变几何，本库不碰样式）。

use geom23_contracts::base::Color4;

use crate::error::{Geom2dError, Result};

/// 一个渐变档位（唯一类型在 `geom23_math::color::GradientStop`，本库只再导出）。
pub use geom23_math::color::GradientStop;

/// 档位整理：夹到 `0..=1`、按 `offset` 稳定升序、至少两档。
pub fn normalize_stops(stops: &mut [GradientStop]) -> Result<()> {
    if stops.len() < 2 {
        return Err(Geom2dError::Invalid("渐变至少两个档位"));
    }
    for stop in stops.iter_mut() {
        if !stop.offset.is_finite() {
            return Err(Geom2dError::Invalid("渐变档位位置不是有限数"));
        }
        stop.offset = stop.offset.clamp(0.0, 1.0);
    }
    stops.sort_by(|a, b| {
        a.offset
            .partial_cmp(&b.offset)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    check_stops(stops)
}

/// 档位自检：至少两档、每档颜色分量有限。
pub fn check_stops(stops: &[GradientStop]) -> Result<()> {
    if stops.len() < 2 {
        return Err(Geom2dError::Invalid("渐变至少两个档位"));
    }
    for stop in stops {
        check_color(stop.color)?;
    }
    Ok(())
}

/// 在归一化位置 `t` 取颜色：`t` 夹到 `0..=1`，落在档间按线性混色。
pub fn sample_stops(stops: &[GradientStop], t: f64) -> Result<Color4> {
    check_stops(stops)?;
    if !t.is_finite() {
        return Err(Geom2dError::Invalid("渐变采样位置不是有限数"));
    }
    Ok(geom23_math::color::sample_gradient(stops, t))
}

fn check_color(color: Color4) -> Result<()> {
    let finite =
        color.r.is_finite() && color.g.is_finite() && color.b.is_finite() && color.a.is_finite();
    if !finite {
        return Err(Geom2dError::Invalid("颜色分量不是有限数"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Color4 = Color4 {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    const WHITE: Color4 = Color4 {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    #[test]
    fn stops_are_clamped_sorted_and_interpolated() {
        let mut stops = vec![
            GradientStop::new(0.9, WHITE),
            GradientStop::new(-3.0, BLACK),
            GradientStop::new(f64::NAN, BLACK),
            GradientStop::new(
                0.45,
                Color4 {
                    r: 0.5,
                    g: 0.5,
                    b: 0.5,
                    a: 1.0,
                },
            ),
        ];
        normalize_stops(&mut stops).expect("整理");
        assert_eq!(stops[0].offset, 0.0, "负位移夹到 0，NaN 落到 0");
        assert!(stops
            .windows(2)
            .all(|pair| pair[0].offset <= pair[1].offset));
        let quarter = sample_stops(&stops[1..], 0.225).expect("档间");
        assert!((quarter.r - 0.25).abs() < 1e-6);
        assert_eq!(sample_stops(&stops, -1.0).expect("夹住").r, 0.0);
        assert_eq!(sample_stops(&stops, 2.0).expect("夹住").r, 1.0);
    }

    #[test]
    fn one_stop_and_non_finite_are_rejected() {
        assert!(matches!(
            normalize_stops(&mut [GradientStop::new(0.0, BLACK)]),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            sample_stops(
                &[GradientStop::new(0.0, BLACK), GradientStop::new(1.0, WHITE)],
                f64::NAN
            ),
            Err(Geom2dError::Invalid(_))
        ));
        let bad = Color4 {
            r: f32::NAN,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        assert!(matches!(
            check_stops(&[GradientStop::new(0.0, bad), GradientStop::new(1.0, WHITE)]),
            Err(Geom2dError::Invalid(_))
        ));
    }

    #[test]
    fn duplicate_offsets_take_the_stable_side() {
        let stops = [
            GradientStop::new(0.5, BLACK),
            GradientStop::new(0.5, WHITE),
            GradientStop::new(1.0, BLACK),
        ];
        // 同位移段跨度为 0：混色系数取 0，取前档颜色（不掷 0/0）。
        let color = sample_stops(&stops, 0.5).expect("同位移");
        assert_eq!(color, BLACK);
    }
}
