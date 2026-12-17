// USD 符合性待核：未过契约 §21 三闸
//! 是什么：二维矩形 Rect(f32) 与 RectI(i32)，支持并、交、包含、膨胀。
//! 参数和返回：Rect { x, y, w, h }；intersect（无交返回空）、union、contains、inflate。
//! 一般用法：脏区合并、裁剪、命中测试都用它；宽高允许为 0 但不为负。
//! 用在案例：暂无
//! 公式：交：x = max(x0, x1)，w = min(x0+w0, x1+w1) − x（负则取 0）；并：min/max 逐轴取；半开区间 [x, x+w)
//! 符号：x0、y0、w0、h0 第一个矩形；x1、y1、w1、h1 第二个矩形
//! 核心思想：矩形统一按半开区间处理（右/下边界不含）；交集算出负宽高即视为空并清零，保证下游永远拿不到负尺寸

use super::vec::Vec2;

/// 浮点矩形：左上角 + 宽高。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// 整数矩形：左上角 + 宽高。用于 scissor / 视口 / 九宫格切片。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_min_max(min: Vec2, max: Vec2) -> Self {
        Self {
            x: min.x,
            y: min.y,
            w: max.x - min.x,
            h: max.y - min.y,
        }
    }

    /// 以 `center` 为中心、尺寸为 `size`。
    pub fn from_size(center: Vec2, size: Vec2) -> Self {
        Self {
            x: center.x - size.x * 0.5,
            y: center.y - size.y * 0.5,
            w: size.x,
            h: size.y,
        }
    }

    pub fn min(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }

    pub fn max(&self) -> Vec2 {
        Vec2::new(self.x + self.w, self.y + self.h)
    }

    pub fn center(&self) -> Vec2 {
        Vec2::new(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(self.w, self.h)
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    pub fn contains_point(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }

    pub fn contains_rect(&self, other: &Self) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.x + other.w <= self.x + self.w
            && other.y + other.h <= self.y + self.h
    }

    pub fn intersects(&self, other: &Self) -> bool {
        !self.intersect(other).is_empty()
    }

    /// 交集。无交集时返回空矩形（`w` 或 `h` 为 0，不为负）。
    pub fn intersect(&self, other: &Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::ZERO;
        }
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    /// 并集（能包住两者的最小矩形）。空矩形视为「不存在」，直接返回另一方。
    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let min = self.min().min(other.min());
        let max = self.max().max(other.max());
        Self::from_min_max(min, max)
    }

    /// 内缩（负值为外扩）。缩到负尺寸时夹成 0。
    pub fn inset(&self, d: f32) -> Self {
        Self {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - d * 2.0).max(0.0),
            h: (self.h - d * 2.0).max(0.0),
        }
    }

    pub fn offset(&self, d: Vec2) -> Self {
        Self {
            x: self.x + d.x,
            y: self.y + d.y,
            w: self.w,
            h: self.h,
        }
    }

    /// 转整数矩形：左上向下取整、右下向上取整，保证覆盖原矩形。
    pub fn to_rect_i(&self) -> RectI {
        if self.is_empty() {
            return RectI::ZERO;
        }
        let x0 = self.x.floor();
        let y0 = self.y.floor();
        let x1 = (self.x + self.w).ceil();
        let y1 = (self.y + self.h).ceil();
        RectI {
            x: x0 as i32,
            y: y0 as i32,
            w: (x1 - x0) as i32,
            h: (y1 - y0) as i32,
        }
    }

    pub fn to_array(self) -> [f32; 4] {
        [self.x, self.y, self.w, self.h]
    }
}

impl RectI {
    pub const ZERO: Self = Self {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };

    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_min_max(min: (i32, i32), max: (i32, i32)) -> Self {
        Self {
            x: min.0,
            y: min.1,
            w: max.0 - min.0,
            h: max.1 - min.1,
        }
    }

    pub fn min(&self) -> (i32, i32) {
        (self.x, self.y)
    }

    pub fn max(&self) -> (i32, i32) {
        (self.x + self.w, self.y + self.h)
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// 交集。无交集时返回空矩形。
    pub fn intersect(&self, other: &Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::ZERO;
        }
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0),
            h: (y1 - y0).max(0),
        }
    }

    pub fn to_rect(&self) -> Rect {
        Rect {
            x: self.x as f32,
            y: self.y as f32,
            w: self.w as f32,
            h: self.h as f32,
        }
    }

    pub fn to_array(self) -> [i32; 4] {
        [self.x, self.y, self.w, self.h]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_max_and_center() {
        let r = Rect::new(1.0, 2.0, 4.0, 6.0);
        assert_eq!(r.min(), Vec2::new(1.0, 2.0));
        assert_eq!(r.max(), Vec2::new(5.0, 8.0));
        assert_eq!(r.center(), Vec2::new(3.0, 5.0));
        assert_eq!(r.size(), Vec2::new(4.0, 6.0));
    }

    #[test]
    fn containment_is_half_open() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(r.contains_point(Vec2::new(0.0, 0.0)));
        assert!(!r.contains_point(Vec2::new(10.0, 5.0)));
        assert!(r.contains_rect(&Rect::new(1.0, 1.0, 2.0, 2.0)));
        assert!(!r.contains_rect(&Rect::new(9.0, 9.0, 2.0, 2.0)));
    }

    #[test]
    fn intersect_never_returns_negative_size() {
        let a = Rect::new(0.0, 0.0, 2.0, 2.0);
        let b = Rect::new(5.0, 5.0, 2.0, 2.0);
        let i = a.intersect(&b);
        assert!(i.is_empty());
        assert_eq!(i.w, 0.0);

        let c = Rect::new(1.0, 1.0, 2.0, 2.0);
        let i = a.intersect(&c);
        assert_eq!(i, Rect::new(1.0, 1.0, 1.0, 1.0));
        assert!(a.intersects(&c));
    }

    #[test]
    fn union_ignores_empty() {
        let a = Rect::new(0.0, 0.0, 2.0, 2.0);
        assert_eq!(a.union(&Rect::ZERO), a);
        assert_eq!(Rect::ZERO.union(&a), a);

        let b = Rect::new(5.0, 5.0, 1.0, 1.0);
        assert_eq!(a.union(&b), Rect::new(0.0, 0.0, 6.0, 6.0));
    }

    #[test]
    fn inset_clamps_to_zero() {
        let r = Rect::new(0.0, 0.0, 4.0, 4.0);
        assert_eq!(r.inset(1.0), Rect::new(1.0, 1.0, 2.0, 2.0));
        assert_eq!(r.inset(10.0).w, 0.0);
    }

    #[test]
    fn float_to_int_expands_to_cover() {
        let r = Rect::new(1.2, 2.7, 3.4, 1.1);
        let ri = r.to_rect_i();
        assert_eq!(ri, RectI::new(1, 2, 4, 2));
        // 原矩形必须完全落在整数矩形内。
        assert!(ri.to_rect().contains_rect(&r));
    }

    #[test]
    fn rect_i_intersection() {
        let a = RectI::new(0, 0, 10, 10);
        let b = RectI::new(5, 5, 10, 10);
        assert_eq!(a.intersect(&b), RectI::new(5, 5, 5, 5));
        assert!(a.intersect(&RectI::new(20, 20, 1, 1)).is_empty());
        assert!(a.contains(0, 0));
        assert!(!a.contains(10, 0));
    }
}