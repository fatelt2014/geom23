// 代码风格鸿蒙化
//! 声明式样式：点、颜色、画笔、描边、网格。全部是纯值类型，不碰窗口与像素。
//!
//! 颜色口径（V3 契约）：[`Rgba`] 是**线性、非预乘**四通道（`f32`），与 `geom23_contracts::base::Color4`
//! 同口径；[`Rgba::from_hex`] / [`Paint::from_hex`] 收 sRGB 十六进制色（`0xRRGGBB`），内部经
//! `geom23_image::transfer::srgb_to_linear` 转线性——声明侧只写色值，不自己折传递函数。

use geom23_contracts::base::{Color4, Point2D};
use geom23_contracts::curve::{CapStyle, JoinStyle};

pub use geom23_contracts::curve::{CapStyle as LineCap, FillRule, JoinStyle as LineJoin};

/// 二维点（设计稿坐标；与契约 `Point2D` 同义，多一个 `new` 构造器，声明侧写起来短）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    /// 横坐标（设计稿单位，正向右）。
    pub x: f64,
    /// 纵坐标（设计稿单位，正向下）。
    pub y: f64,
}

impl Vec2 {
    /// 点 `(x, y)`。
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// 转契约点。
    #[must_use]
    pub const fn to_point(self) -> Point2D {
        Point2D {
            x: self.x,
            y: self.y,
        }
    }

    /// 两点距离（公式归 SDK `geom23_math::vec2::distance`）。
    #[must_use]
    pub fn distance(self, other: Self) -> f64 {
        geom23_math::vec2::distance(self.to_point(), other.to_point())
    }
}

/// 线性、非预乘四通道颜色（`f32`，与契约 `Color4` 同口径）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    /// 红（线性）。
    pub r: f32,
    /// 绿（线性）。
    pub g: f32,
    /// 蓝（线性）。
    pub b: f32,
    /// 不透明度（0 全透明，1 全不透明，非预乘）。
    pub a: f32,
}

impl Rgba {
    /// 全黑不透明（V2 案例 `Rgba::BLACK` 同值）。
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    /// 全白不透明（V2 案例 `Rgba::WHITE` 同值）。
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    /// 直接给线性非预乘四通道（不折传递函数）。
    #[must_use]
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// sRGB 十六进制色（`0xRRGGBB`）→ 线性不透明（转发 `geom23_math::color::srgb_hex`）。
    #[must_use]
    pub fn from_hex(rgb: u32) -> Self {
        let color = geom23_math::color::srgb_hex(rgb);
        Self {
            r: color.r,
            g: color.g,
            b: color.b,
            a: color.a,
        }
    }

    /// 转契约色（线性非预乘 `Color4`）。
    #[must_use]
    pub const fn to_color4(self) -> Color4 {
        Color4 {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
}

/// 画笔：一个纯色（V2 `Paint`：`Paint::from_hex` / `Paint::WHITE` / `Paint::solid`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    color: Rgba,
}

impl Paint {
    /// 纯白不透明。
    pub const WHITE: Self = Self { color: Rgba::WHITE };

    /// 纯色画笔（线性非预乘）。
    #[must_use]
    pub const fn solid(color: Rgba) -> Self {
        Self { color }
    }

    /// sRGB 十六进制色画笔（`0xRRGGBB` → 线性）。
    #[must_use]
    pub fn from_hex(rgb: u32) -> Self {
        Self {
            color: Rgba::from_hex(rgb),
        }
    }

    /// 画笔颜色（线性非预乘）。
    #[must_use]
    pub const fn color(self) -> Rgba {
        self.color
    }
}

/// 描边参数：线宽 + 端帽 + 接头 + 斜接上限（V2 `Stroke::new(..).with_cap(..).with_join(..)` 同形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// 线宽（设计稿单位）。
    pub width: f64,
    /// 端帽（平头 / 圆头 / 方头）。
    pub cap: LineCap,
    /// 接头（斜接 / 圆接 / 斜切）。
    pub join: LineJoin,
    /// 斜接上限（线宽倍数，V2 同口径 4）。
    pub miter_limit: f32,
}

impl Stroke {
    /// 默认描边：线宽 `width`、平头、斜接、斜接上限 4。
    #[must_use]
    pub const fn new(width: f64) -> Self {
        Self {
            width,
            cap: CapStyle::Butt,
            join: JoinStyle::Miter,
            miter_limit: 4.0,
        }
    }

    /// 换端帽。
    #[must_use]
    pub const fn with_cap(mut self, cap: LineCap) -> Self {
        self.cap = cap;
        self
    }

    /// 换接头。
    #[must_use]
    pub const fn with_join(mut self, join: LineJoin) -> Self {
        self.join = join;
        self
    }

    /// 换斜接上限。
    #[must_use]
    pub const fn with_miter_limit(mut self, miter_limit: f32) -> Self {
        self.miter_limit = miter_limit;
        self
    }
}

/// 无限画布底格：世界间距 + 线色（网格按视图可见范围现算，对齐间距整数倍）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// 网格间距（设计稿单位）。
    pub step: f64,
    /// 线色（线性非预乘；10% 白细线即 `Rgba::new(1.0, 1.0, 1.0, 0.10)`）。
    pub color: Rgba,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colors_are_converted_to_linear() {
        // 0xFFD24A（金）：sRGB 255 → 线性 1.0；0xD2 → 略低于 1；alpha 恒 1。
        let gold = Paint::from_hex(0xFF_D2_4A).color();
        assert!((gold.r - 1.0).abs() < 1e-6, "r = {}", gold.r);
        assert!(gold.g > 0.6 && gold.g < 0.7, "g = {}", gold.g);
        assert!((gold.a - 1.0).abs() < 1e-6);
        assert_eq!(Paint::WHITE.color(), Rgba::WHITE);
    }

    #[test]
    fn stroke_builder_keeps_defaults_and_overrides_one_field() {
        let stroke = Stroke::new(6.0)
            .with_cap(LineCap::Round)
            .with_join(LineJoin::Bevel);
        assert!((stroke.width - 6.0).abs() < 1e-12);
        assert_eq!(stroke.cap, LineCap::Round);
        assert_eq!(stroke.join, LineJoin::Bevel);
        assert!((stroke.miter_limit - 4.0).abs() < 1e-6);
    }

    #[test]
    fn vec2_distance_forwards_sdk_euclidean_distance() {
        let a = Vec2::new(0.0, 0.0);
        let b = Vec2::new(3.0, 4.0);
        assert!((a.distance(b) - 5.0).abs() < 1e-12);
        assert_eq!(a.distance(a), 0.0);
    }
}
