// 代码风格鸿蒙化
// USD 未涉及：路径直接填充只画 2D 像素缓冲，不碰 USD 场景。
//! 直接落笔：把一条路径抗锯齿填到一块帧缓冲上（不走显示树，给面板底板 / 覆盖层这类小块用）。
//!
//! 做法：[`crate::extent::of_path`] 取精确包围盒（贝塞尔极值，非控制点包络）→ 只在包围盒外扩 1 px
//! 的小缓冲里 [`crate::raster::rasterize_paths`] → `geom23_image::composite::composite_over_at`
//! 贴回目标帧缓冲；不整幅分配中间图，也不碰目标其它像素。

use geom23_contracts::base::{Color4, Extent2D};
use geom23_contracts::curve::PathDesc;
use geom23_image::buffer::ImageBuffer;
use geom23_image::composite::composite_over_at;

use crate::error::{Result, SceneError};
use crate::extent;
use crate::raster::{StyledPath, rasterize_paths};
use crate::transform::translation;

/// 抗锯齿填一条闭合路径到 `target`（`fill` 为线性未预乘 RGBA，`samples` 为每像素子采样数）。
///
/// - 只填充：`path.stroke` 会被忽略（描边走显示树 / 光栅化的既有口径）；
/// - 按 [`crate::extent::of_path`] 的包围盒外扩 1 px 建小缓冲，坐标平移进去再光栅化贴回；
/// - 包围盒为空（退化路径）或目标为空直接返回 `Ok(())`；包围盒非法 / 栅格化 / 贴回失败上抛错误。
pub fn fill_path(
    target: &mut ImageBuffer,
    path: &PathDesc,
    fill: Color4,
    samples: u32,
) -> Result<()> {
    if target.width() == 0 || target.height() == 0 {
        return Ok(());
    }
    let bounds = extent::of_path(path);
    if !(bounds.x.is_finite() && bounds.y.is_finite())
        || !(bounds.width.is_finite() && bounds.height.is_finite())
    {
        return Err(SceneError::Invalid("路径包围盒含非有限数值"));
    }
    if !(bounds.width > 0.0 && bounds.height > 0.0) {
        return Ok(());
    }

    // 只在包围盒外扩 1 px 的小缓冲里光栅化，再贴回目标。
    let x0 = bounds.x.floor() as i32 - 1;
    let y0 = bounds.y.floor() as i32 - 1;
    let x1 = (bounds.x + bounds.width).ceil() as i32 + 1;
    let y1 = (bounds.y + bounds.height).ceil() as i32 + 1;
    let extent = Extent2D {
        width: (x1 - x0).max(1) as u32,
        height: (y1 - y0).max(1) as u32,
    };
    let shift = translation(-f64::from(x0), -f64::from(y0));
    let mut desc = path.clone();
    desc.stroke = None;
    let styled = [StyledPath::new(desc, fill)];
    let patch = rasterize_paths(&styled, extent, &shift, samples.max(1))?;
    composite_over_at(target, &patch, x0, y0)
        .map_err(|error| SceneError::Lower(format!("路径填充贴回失败：{error}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;
    use geom23_contracts::curve::{FillRule, Segment};

    fn black_target(width: u32, height: u32) -> ImageBuffer {
        crate::composite::blank(
            Extent2D { width, height },
            Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        )
    }

    /// 轴对齐矩形路径（四条直线段，NonZero 填充）。
    fn rect_desc(x: f64, y: f64, width: f64, height: f64) -> PathDesc {
        let p = |px: f64, py: f64| Point2D { x: px, y: py };
        PathDesc {
            segments: vec![
                Segment::Line {
                    a: p(x, y),
                    b: p(x + width, y),
                },
                Segment::Line {
                    a: p(x + width, y),
                    b: p(x + width, y + height),
                },
                Segment::Line {
                    a: p(x + width, y + height),
                    b: p(x, y + height),
                },
                Segment::Line {
                    a: p(x, y + height),
                    b: p(x, y),
                },
            ],
            closed: true,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    #[test]
    fn fill_path_paints_inside_and_leaves_outside_untouched() {
        let mut target = black_target(64, 48);
        let fill = Color4 {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 0.5,
        };
        fill_path(&mut target, &rect_desc(8.0, 8.0, 32.0, 24.0), fill, 4).expect("填充应成功");
        // 矩形内部：50% 红压到黑底上。
        let inside = target.pixel(24, 20).expect("内部像素");
        assert!((inside[0] - 0.5).abs() < 1e-3, "内部应混入 50% 红：{inside:?}");
        assert!((inside[3] - 1.0).abs() < 1e-6, "不透明底上 alpha 仍为 1");
        // 矩形外：保持纯黑。
        let outside = target.pixel(60, 40).expect("外部像素");
        assert!(outside[0].abs() < 1e-6, "矩形外不应上色：{outside:?}");
    }

    #[test]
    fn degenerate_path_is_noop_and_non_finite_errors() {
        let mut target = black_target(16, 16);
        let fill = Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        // 零面积路径：按无操作处理。
        let empty = rect_desc(2.0, 2.0, 0.0, 4.0);
        fill_path(&mut target, &empty, fill, 2).expect("零面积路径不应报错");
        assert!(target.pixel(2, 2).expect("像素")[0].abs() < 1e-6);
        // 非有限坐标：显式报错。
        let bad = rect_desc(f64::NAN, 0.0, 4.0, 4.0);
        assert!(fill_path(&mut target, &bad, fill, 2).is_err());
    }
}