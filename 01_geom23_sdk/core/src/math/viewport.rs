// USD 符合性待核：未过契约 §21 三闸
//! 是什么：视口与坐标换算：裁剪区、NDC 与屏幕互转、Y 轴翻转。
//! 参数和返回：Viewport { x, y, width, height, min_depth, max_depth }；ndc_to_screen、screen_to_ndc。
//! 一般用法：把鼠标位置换成 NDC、把命中点换回像素时用，Y 翻转只在这里做。
//! 用在案例：暂无

use super::rect::{Rect, RectI};
use super::vec::{Vec2, Vec3};

/// 渲染视口。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub min_depth: f32,
    pub max_depth: f32,
}

impl Viewport {
    /// 从左上角 (0, 0) 开始的整窗视口。
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
            min_depth: 0.0,
            max_depth: 1.0,
        }
    }

    /// 与 [`Viewport::new`] 相同，名字用于强调「铺满整个渲染目标」。
    pub fn full(width: u32, height: u32) -> Self {
        Self::new(width, height)
    }

    pub fn aspect(&self) -> f32 {
        if self.height == 0 {
            1.0
        } else {
            self.width as f32 / self.height as f32
        }
    }

    pub fn scissor(&self) -> RectI {
        RectI {
            x: self.x as i32,
            y: self.y as i32,
            w: self.width as i32,
            h: self.height as i32,
        }
    }

    pub fn to_rect_f(&self) -> Rect {
        Rect {
            x: self.x as f32,
            y: self.y as f32,
            w: self.width as f32,
            h: self.height as f32,
        }
    }

    /// NDC（x/y ∈ [-1, 1]、Y 向上）→ 像素坐标（左上原点、Y 向下）。
    ///
    /// z 分量按 `min_depth..max_depth` 线性映射后原样返回。
    pub fn ndc_to_pixel(&self, ndc: Vec3) -> Vec3 {
        let px = self.x as f32 + (ndc.x * 0.5 + 0.5) * self.width as f32;
        let py = self.y as f32 + (1.0 - (ndc.y * 0.5 + 0.5)) * self.height as f32;
        let pz = self.min_depth + ndc.z * (self.max_depth - self.min_depth);
        Vec3::new(px, py, pz)
    }

    /// 像素坐标（左上原点、Y 向下）→ NDC（Y 向上）。`z` 需调用方给定。
    pub fn pixel_to_ndc(&self, pixel: Vec2, z: f32) -> Vec3 {
        if self.width == 0 || self.height == 0 {
            return Vec3::new(0.0, 0.0, z);
        }
        let nx = (pixel.x - self.x as f32) / self.width as f32 * 2.0 - 1.0;
        let ny = 1.0 - (pixel.y - self.y as f32) / self.height as f32 * 2.0;
        Vec3::new(nx, ny, z)
    }

    /// 是否包含某个像素点（半开区间：右下边界不算）。
    pub fn contains_pixel(&self, x: u32, y: u32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::scalar::approx_eq_abs;

    #[test]
    fn ndc_corners_map_to_pixel_corners() {
        let vp = Viewport::new(800, 600);

        // NDC 左下 (-1, -1) → 像素左下 (0, 600)。
        let p = vp.ndc_to_pixel(Vec3::new(-1.0, -1.0, 0.0));
        assert!(approx_eq_abs(p.x, 0.0) && approx_eq_abs(p.y, 600.0));

        // NDC 右上 (1, 1) → 像素右上 (800, 0)。
        let p = vp.ndc_to_pixel(Vec3::new(1.0, 1.0, 0.0));
        assert!(approx_eq_abs(p.x, 800.0) && approx_eq_abs(p.y, 0.0));

        // 中心。
        let p = vp.ndc_to_pixel(Vec3::ZERO);
        assert!(approx_eq_abs(p.x, 400.0) && approx_eq_abs(p.y, 300.0));
    }

    #[test]
    fn pixel_to_ndc_is_inverse() {
        let vp = Viewport {
            x: 10,
            y: 20,
            width: 640,
            height: 480,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let ndc = Vec3::new(0.3, -0.6, 0.25);
        let px = vp.ndc_to_pixel(ndc);
        let back = vp.pixel_to_ndc(Vec2::new(px.x, px.y), ndc.z);
        assert!(approx_eq_abs(back.x, ndc.x), "x {} vs {}", back.x, ndc.x);
        assert!(approx_eq_abs(back.y, ndc.y), "y {} vs {}", back.y, ndc.y);
    }

    #[test]
    fn depth_range_maps() {
        let vp = Viewport {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        assert!(approx_eq_abs(vp.ndc_to_pixel(Vec3::ZERO).z, 0.0));
        assert!(approx_eq_abs(vp.ndc_to_pixel(Vec3::new(0.0, 0.0, 0.5)).z, 0.5));
    }

    #[test]
    fn degenerate_size_does_not_divide_by_zero() {
        let vp = Viewport::new(0, 0);
        assert_eq!(vp.aspect(), 1.0);
        let ndc = vp.pixel_to_ndc(Vec2::new(5.0, 5.0), 0.0);
        assert!(ndc.is_finite());
        assert!(vp.ndc_to_pixel(Vec3::ZERO).is_finite());
    }

    #[test]
    fn scissor_matches_viewport() {
        let vp = Viewport {
            x: 4,
            y: 8,
            width: 100,
            height: 50,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        assert_eq!(vp.scissor(), RectI::new(4, 8, 100, 50));
        assert!(vp.contains_pixel(4, 8));
        assert!(!vp.contains_pixel(104, 8));
    }
}