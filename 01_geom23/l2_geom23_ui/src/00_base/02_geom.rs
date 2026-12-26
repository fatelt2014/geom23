//! 界面层内部几何量：逻辑单位、2D 画布口径（原点左上、Y 向下，`00_doc/00_契约.md` §2.6）。
//!
//! 这里只放「量」，不放算法：逻辑单位 → 像素由 platform 按 `SurfaceLease::dpi` 换算，
//! 行向量左乘的仿射运算在 `geom23_math`（契约 `space::AffineTransform` 只存不算）。

use geom23_contracts::base::Rect2D;

/// 一个尺寸，逻辑单位。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// 宽。
    pub width: f32,
    /// 高。
    pub height: f32,
}

impl Size {
    /// 零尺寸。
    pub const ZERO: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    /// 由宽高构造。
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    /// 任一维不为正即为空（与 ArkUI 的 `isEmpty` 同口径）。
    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
}

/// 轴对齐矩形（逻辑点，左上原点、Y 向下）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// 左边 x。
    pub x: f32,
    /// 上边 y。
    pub y: f32,
    /// 宽。
    pub w: f32,
    /// 高。
    pub h: f32,
}

impl Rect {
    /// 建矩形。
    #[must_use]
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// 点是否落在矩形里（左闭右开）。
    #[must_use]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    /// 两矩形的交（空则宽 / 高为 0）；交叠计算转发 `geom23_math::vec2::intersect_rect`。
    #[must_use]
    pub fn intersect(&self, other: &Self) -> Self {
        let to_f64 = |rect: &Self| Rect2D {
            x: f64::from(rect.x),
            y: f64::from(rect.y),
            width: f64::from(rect.w),
            height: f64::from(rect.h),
        };
        match geom23_math::vec2::intersect_rect(to_f64(self), to_f64(other)) {
            Some(rect) => Self {
                x: rect.x as f32,
                y: rect.y as f32,
                w: rect.width as f32,
                h: rect.height as f32,
            },
            None => Self {
                x: self.x.max(other.x),
                y: self.y.max(other.y),
                w: 0.0,
                h: 0.0,
            },
        }
    }

    /// 右下角 x（`x + w`）。
    #[must_use]
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    /// 右下角 y（`y + h`）。
    #[must_use]
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

/// 父给的尺寸限制（ArkUI 的约束盒：父给可用范围，子决定实际大小，`ui.md` §7）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeConstraint {
    /// 最小尺寸。
    pub min: Size,
    /// 最大尺寸；无界时取 `f32::INFINITY`。
    pub max: Size,
}

impl SizeConstraint {
    /// 无限制。
    pub const UNBOUNDED: Self = Self {
        min: Size::ZERO,
        max: Size::new(f32::INFINITY, f32::INFINITY),
    };

    /// 紧约束：最小等于最大（父已把尺寸定死，例如 `width(100%)` 的格子）。
    pub const fn tight(size: Size) -> Self {
        Self {
            min: size,
            max: size,
        }
    }

    /// 松约束：最小为零、上限给定（`Row` / `Column` 量一个子组件时用它）。
    pub const fn loose(max: Size) -> Self {
        Self {
            min: Size::ZERO,
            max,
        }
    }

    /// 把测量结果夹到 `[min, max]`；`max < min` 时以 `min` 为准（ArkUI 同）。
    pub fn constrain(&self, size: Size) -> Size {
        let clamp = |value: f32, low: f32, high: f32| {
            if high < low {
                low
            } else {
                value.max(low).min(high)
            }
        };
        Size::new(
            clamp(size.width, self.min.width, self.max.width),
            clamp(size.height, self.min.height, self.max.height),
        )
    }

    /// 去掉四边内缩后剩下的可用上限（容器的子组件按它量）。
    pub fn shrink(&self, insets: Insets) -> Self {
        let shrink = |value: f32, by: f32| (value - by).max(0.0);
        Self {
            min: Size::ZERO,
            max: Size::new(
                shrink(self.max.width, insets.horizontal()),
                shrink(self.max.height, insets.vertical()),
            ),
        }
    }
}

impl Default for SizeConstraint {
    fn default() -> Self {
        Self::UNBOUNDED
    }
}

/// 四边内缩量，`padding` 与 `margin` 共用，逻辑单位。
///
/// 一名词一处定义（2026-12-25 裁定）：直接再导出契约
/// [`geom23_contracts::window::Insets`]（f32），本层不再私写一份；
/// 布局常用的 `all` / `horizontal` / `vertical` 由 [`InsetsLayoutExt`] 补齐。
pub use geom23_contracts::window::Insets;

/// 布局计算常用的内缩量构造与合计。
///
/// 契约 `window::Insets` 只带 `ZERO`，且契约类型不能在本层添加固有 impl，
/// 故布局方法收在扩展 trait；使用方需 `use crate::geom::InsetsLayoutExt`。
pub trait InsetsLayoutExt {
    /// 四边同值。
    fn all(value: f32) -> Self;

    /// 水平合计（左 + 右）。
    fn horizontal(&self) -> f32;

    /// 垂直合计（上 + 下）。
    fn vertical(&self) -> f32;
}

impl InsetsLayoutExt for Insets {
    fn all(value: f32) -> Self {
        Self {
            left: value,
            top: value,
            right: value,
            bottom: value,
        }
    }

    fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

/// 主轴方向（`Row` 横、`Column` 竖，`ui.md` §7）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// 横向。
    Horizontal,
    /// 纵向。
    Vertical,
}

impl Axis {
    /// 换另一根轴。
    pub const fn cross(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }

    /// 取 `Size` 上沿本轴的 extent。
    pub fn main_of(self, size: Size) -> f32 {
        match self {
            Self::Horizontal => size.width,
            Self::Vertical => size.height,
        }
    }

    /// 取 `Size` 上沿交叉轴的 extent。
    pub fn cross_of(self, size: Size) -> f32 {
        self.cross().main_of(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constraint_clamps_and_prefers_min_when_inverted() {
        let loose = SizeConstraint::loose(Size::new(100.0, 50.0));
        assert_eq!(
            loose.constrain(Size::new(20.0, 80.0)),
            Size::new(20.0, 50.0)
        );

        let tight = SizeConstraint::tight(Size::new(30.0, 30.0));
        assert_eq!(tight.constrain(Size::new(99.0, 1.0)), Size::new(30.0, 30.0));

        // max < min：按 min 兜底，不返回负数或 panic
        let inverted = SizeConstraint {
            min: Size::new(10.0, 10.0),
            max: Size::new(5.0, 5.0),
        };
        assert_eq!(
            inverted.constrain(Size::new(1.0, 1.0)),
            Size::new(10.0, 10.0)
        );
    }

    #[test]
    fn shrink_removes_padding_and_floors_at_zero() {
        let base = SizeConstraint::loose(Size::new(100.0, 40.0));
        let inner = base.shrink(Insets::all(8.0));
        assert_eq!(inner.max, Size::new(84.0, 24.0));

        let tighter = SizeConstraint::loose(Size::new(10.0, 10.0)).shrink(Insets::all(20.0));
        assert_eq!(tighter.max, Size::ZERO);
    }

    #[test]
    fn axis_reads_main_and_cross() {
        let size = Size::new(120.0, 30.0);
        assert_eq!(Axis::Horizontal.main_of(size), 120.0);
        assert_eq!(Axis::Horizontal.cross_of(size), 30.0);
        assert_eq!(Axis::Vertical.cross(), Axis::Horizontal);
    }

    #[test]
    fn rect_contains_and_intersects() {
        let rect = Rect::new(10.0, 20.0, 100.0, 40.0);
        assert!(rect.contains(10.0, 20.0));
        assert!(!rect.contains(110.0, 20.0));
        let hit = rect.intersect(&Rect::new(50.0, 0.0, 100.0, 50.0));
        assert_eq!(hit, Rect::new(50.0, 20.0, 60.0, 30.0));
        let miss = rect.intersect(&Rect::new(200.0, 200.0, 10.0, 10.0));
        assert_eq!((miss.w, miss.h), (0.0, 0.0));
    }
}
