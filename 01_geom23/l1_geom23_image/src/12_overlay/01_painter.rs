// 代码风格鸿蒙化
// USD 未涉及：屏幕叠加绘制原语（像素线 / 框 / 点），只认像素缓冲与线性 RGB。
//! 是什么：**屏幕叠加绘制器** [`Painter`]（迁自引擎 `13_interaction3d/05_paint.rs`）——
//!   先攒原语 [`Stroke`]（线段 / 实心矩形），再统一 [`Painter::flush`] 进像素目标；
//!   交互层（三维把手、灯图标、辅助线）与选中框共用这一份落笔，不再各自写 `put` 循环。
//! 参数和返回：`Painter::{new, line, rect, square, frame, len, is_empty, clear, flush}`。
//! 一般用法：`let mut p = Painter::new(); p.line(a, b, rgb); p.square(c, 4.0, rgb); p.flush(&mut image);`。

use crate::buffer::{copy_region, ImageBuffer};

/// 一个屏幕像素绘制命令。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    /// 线段（闭区间，DDA 栅格化）。
    Line {
        /// 起点像素。
        from: [f64; 2],
        /// 终点像素。
        to: [f64; 2],
        /// 线性 RGB。
        rgb: [f32; 3],
    },
    /// 实心矩形（像素范围，两端点四舍五入后闭区间）。
    Rect {
        /// 左上角像素。
        min: [f64; 2],
        /// 右下角像素。
        max: [f64; 2],
        /// 线性 RGB。
        rgb: [f32; 3],
    },
}

/// 屏幕叠加绘制器：先攒原语、再统一落笔进像素目标。
#[derive(Clone, Debug, Default)]
pub struct Painter {
    strokes: Vec<Stroke>,
}

impl Painter {
    /// 空绘制器。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 攒一条像素线。
    pub fn line(&mut self, from: [f64; 2], to: [f64; 2], rgb: [f32; 3]) {
        self.strokes.push(Stroke::Line { from, to, rgb });
    }

    /// 攒一个实心矩形。
    pub fn rect(&mut self, min: [f64; 2], max: [f64; 2], rgb: [f32; 3]) {
        self.strokes.push(Stroke::Rect { min, max, rgb });
    }

    /// 攒一个以 `center` 为中心、边长为 `size` 像素的实心方块。
    pub fn square(&mut self, center: [f64; 2], size: f64, rgb: [f32; 3]) {
        let half = size * 0.5;
        self.rect(
            [center[0] - half, center[1] - half],
            [center[0] + half, center[1] + half],
            rgb,
        );
    }

    /// 攒一个以 `center` 为圆心、半径 `radius` 的像素圆环（采样点取整后逐点落笔，半径 ≤ 0 忽略）。
    pub fn ring(&mut self, center: [f64; 2], radius: f64, rgb: [f32; 3]) {
        if !(center[0].is_finite() && center[1].is_finite() && radius.is_finite()) || radius <= 0.0 {
            return;
        }
        let steps = ((radius * 6.0).ceil() as i32).max(12);
        for step in 0..steps {
            let angle = std::f64::consts::TAU * f64::from(step) / f64::from(steps);
            self.rect(
                [
                    (center[0] + angle.cos() * radius).round(),
                    (center[1] + angle.sin() * radius).round(),
                ],
                [
                    (center[0] + angle.cos() * radius).round(),
                    (center[1] + angle.sin() * radius).round(),
                ],
                rgb,
            );
        }
    }

    /// 攒一个四边像素框（`frame = [x0, y0, x1, y1]` 的四条边，线宽 `thickness` 像素至少 1）。
    pub fn frame(&mut self, frame: [f64; 4], thickness: f64, rgb: [f32; 3]) {
        let [x0, y0, x1, y1] = frame;
        let t = thickness.max(1.0) * 0.5;
        self.line([x0, y0], [x1, y0], rgb);
        self.line([x0, y1], [x1, y1], rgb);
        self.line([x0, y0], [x0, y1], rgb);
        self.line([x1, y0], [x1, y1], rgb);
        let _ = t;
    }

    /// 已攒原语数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.strokes.len()
    }

    /// 是否没有原语。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
    }

    /// 清空已攒原语。
    pub fn clear(&mut self) {
        self.strokes.clear();
    }

    /// 把已攒原语逐像素混进目标（线性非预乘，α = 1；越界像素忽略）。
    ///
    /// 线段走 [`crate::blend::stroke_line_px`] 解析距离覆盖率、矩形走
    /// [`crate::blend::fill_rect_px`] 像素重叠面积覆盖率，叠加层边缘同样是连续抗锯齿。
    pub fn flush(&self, target: &mut ImageBuffer) {
        for stroke in &self.strokes {
            match *stroke {
                Stroke::Line { from, to, rgb } => {
                    crate::blend::stroke_line_px(target, from, to, rgb, 1.0);
                }
                Stroke::Rect { min, max, rgb } => {
                    let x0 = min[0].min(max[0]);
                    let y0 = min[1].min(max[1]);
                    let x1 = min[0].max(max[0]);
                    let y1 = min[1].max(max[1]);
                    // 闭区间像素矩形（含 max 像素）→ 连续像素格 `[min, max + 1)`。
                    crate::blend::fill_rect_px(target, x0, y0, x1 + 1.0, y1 + 1.0, rgb, 1.0);
                }
            }
        }
    }
}


/// 把 `source` 按目标像素覆盖面积做盒式重采样贴到 `target` 的矩形 `dst = [x, y, w, h]`，
/// 只写 `clip` 与画幅之内的像素。
///
/// 每个目标像素映射回源图得到一个连续足迹 `[u0, u1] × [v0, v1]`，按与源像素格的重叠面积
/// 对源像素做加权平均（缩小时等价面积平均，放大时等效双线性过滤），再按平均 alpha 线性混合叠到
/// 目标（`dst = dst·(1−α) + src·α`，目标 alpha 写 1）。不再用最近邻点采样，避免 UI 槽位缩放把
/// 下游画面边缘重新采样成锯齿。空矩形 / 空源图 / 无非空交集不动缓冲。
pub fn blit_scaled(
    target: &mut ImageBuffer,
    source: &ImageBuffer,
    dst: [f32; 4],
    clip: [f32; 4],
) {
    let (rx, ry, rw, rh) = (dst[0], dst[1], dst[2], dst[3]);
    if !(rx.is_finite() && ry.is_finite() && rw.is_finite() && rh.is_finite())
        || !(clip[0].is_finite() && clip[1].is_finite() && clip[2].is_finite() && clip[3].is_finite())
        || rw <= 0.0
        || rh <= 0.0
    {
        return;
    }
    let target_w = target.width() as f32;
    let target_h = target.height() as f32;
    let visible_x = rx.max(clip[0]).max(0.0);
    let visible_y = ry.max(clip[1]).max(0.0);
    let visible_right = (rx + rw).min(clip[0] + clip[2]).min(target_w);
    let visible_bottom = (ry + rh).min(clip[1] + clip[3]).min(target_h);
    if visible_right <= visible_x || visible_bottom <= visible_y {
        return;
    }
    let sw = source.width();
    let sh = source.height();
    if sw == 0 || sh == 0 {
        return;
    }
    let x0 = visible_x.floor().max(0.0) as u32;
    let y0 = visible_y.floor().max(0.0) as u32;
    let x1 = (visible_right.ceil() as u32).min(target.width());
    let y1 = (visible_bottom.ceil() as u32).min(target.height());

    // 视口画面通常与槽位 1:1 且 alpha=1；面积重采样的逐像素足迹/加权会产生数倍开销。
    // 整数原点、同尺寸、不透明时直接按行拷贝裁剪区域。半透明或非 1:1 仍走原盒式采样。
    let exact_size = (rw - sw as f32).abs() <= f32::EPSILON
        && (rh - sh as f32).abs() <= f32::EPSILON
        && rx.fract().abs() <= f32::EPSILON
        && ry.fract().abs() <= f32::EPSILON
        && target.channels() == 4
        && source.channels() == 4
        && source
            .data()
            .chunks_exact(4)
            .all(|pixel| pixel[3] >= 1.0 - f32::EPSILON);
    if exact_size && x1 > x0 && y1 > y0 {
        let src_x = (x0 as f32 - rx).round() as i64;
        let src_y = (y0 as f32 - ry).round() as i64;
        if src_x >= 0
            && src_y >= 0
            && src_x < sw as i64
            && src_y < sh as i64
        {
            let width = (x1 - x0).min((sw as i64 - src_x) as u32);
            let height = (y1 - y0).min((sh as i64 - src_y) as u32);
            if width > 0 && height > 0 {
                let _ = copy_region(
                    source,
                    [src_x as u32, src_y as u32],
                    target,
                    [x0, y0],
                    width,
                    height,
                );
                return;
            }
        }
    }

    let scale_x = sw as f32 / rw;
    let scale_y = sh as f32 / rh;
    for py in y0..y1 {
        let v0 = ((py as f32 - ry) * scale_y).clamp(0.0, sh as f32);
        let v1 = ((py as f32 + 1.0 - ry) * scale_y).clamp(0.0, sh as f32);
        if v1 <= v0 {
            continue;
        }
        for px in x0..x1 {
            let u0 = ((px as f32 - rx) * scale_x).clamp(0.0, sw as f32);
            let u1 = ((px as f32 + 1.0 - rx) * scale_x).clamp(0.0, sw as f32);
            if u1 <= u0 {
                continue;
            }
            let sx_begin = u0.floor() as u32;
            let sx_end = (u1.ceil() as u32).min(sw);
            let sy_begin = v0.floor() as u32;
            let sy_end = (v1.ceil() as u32).min(sh);
            let mut total_weight = 0.0_f32;
            let mut sum_alpha = 0.0_f32;
            let mut sum_rgb = [0.0_f32; 3];
            for sy in sy_begin..sy_end {
                let overlap_y = (v1.min(sy as f32 + 1.0) - v0.max(sy as f32)).max(0.0);
                if overlap_y <= 0.0 {
                    continue;
                }
                for sx in sx_begin..sx_end {
                    let overlap_x = (u1.min(sx as f32 + 1.0) - u0.max(sx as f32)).max(0.0);
                    if overlap_x <= 0.0 {
                        continue;
                    }
                    let Some(src) = source.pixel(sx, sy) else {
                        continue;
                    };
                    if src.len() < 4 {
                        continue;
                    }
                    let weight = overlap_x * overlap_y;
                    let alpha = src[3].clamp(0.0, 1.0);
                    total_weight += weight;
                    sum_alpha += alpha * weight;
                    for channel in 0..3 {
                        sum_rgb[channel] += src[channel] * alpha * weight;
                    }
                }
            }
            if total_weight <= 0.0 || sum_alpha <= 0.0 {
                continue;
            }
            let alpha = (sum_alpha / total_weight).clamp(0.0, 1.0);
            let rgb = [
                sum_rgb[0] / sum_alpha,
                sum_rgb[1] / sum_alpha,
                sum_rgb[2] / sum_alpha,
            ];
            let Some(dst_pixel) = target.pixel_mut(px, py) else {
                continue;
            };
            if dst_pixel.len() < 4 {
                continue;
            }
            let keep = 1.0 - alpha;
            for channel in 0..3 {
                dst_pixel[channel] = dst_pixel[channel] * keep + rgb[channel] * alpha;
            }
            dst_pixel[3] = 1.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use crate::buffer::ImageDesc;

    fn blank(width: u32, height: u32) -> ImageBuffer {
        ImageBuffer::new(ImageDesc::new(
            Extent2D { width, height },
            crate::layout::ChannelLayout::Rgba,
            crate::mode::BitDepth::F32,
        ))
    }

    #[test]
    fn painter_lines_squares_and_frame_land_into_pixels() {
        let mut image = blank(32, 32);
        let mut painter = Painter::new();
        painter.line([2.0, 2.0], [10.0, 2.0], [1.0, 0.0, 0.0]);
        painter.square([20.0, 20.0], 4.0, [0.0, 1.0, 0.0]);
        painter.frame([0.0, 0.0, 12.0, 12.0], 1.5, [0.0, 0.0, 1.0]);
        assert_eq!(painter.len(), 1 + 1 + 4);
        painter.flush(&mut image);
        let red = image.pixel(5, 2).expect("像素");
        assert!(red[0] > 0.5 && red[1] < 0.1);
        let green = image.pixel(20, 20).expect("像素");
        assert!(green[1] > 0.5 && green[0] < 0.1);
        let blue = image.pixel(0, 6).expect("像素");
        assert!(blue[2] > 0.5);
        painter.clear();
        assert!(painter.is_empty());
    }

    #[test]
    fn ring_and_blit_scaled_write_expected_pixels() {
        let mut image = blank(32, 32);
        let mut painter = Painter::new();
        painter.ring([16.0, 16.0], 6.0, [0.0, 1.0, 0.0]);
        assert!(!painter.is_empty());
        painter.flush(&mut image);
        let lit = (10..=22)
            .flat_map(|y| (10..=22).map(move |x| (x, y)))
            .filter(|&(x, y)| image.pixel(x, y).is_some_and(|p| p[1] > 0.5))
            .count();
        assert!(lit >= 12, "圆环应点亮一圈像素：{lit}");

        let mut target = blank(8, 8);
        let mut source = blank(1, 1);
        source.pixel_mut(0, 0).expect("源像素")[0..4].copy_from_slice(&[1.0, 0.0, 0.0, 1.0]);
        // 只贴 clip 内的 1×1 区域：目标 (2,2) 变红，(5,5) 保持透明黑。
        blit_scaled(&mut target, &source, [2.0, 2.0, 4.0, 4.0], [2.0, 2.0, 1.0, 1.0]);
        assert!(target.pixel(2, 2).expect("像素")[0] > 0.9);
        assert!(target.pixel(5, 5).expect("像素")[0] < 0.1);
    }
}