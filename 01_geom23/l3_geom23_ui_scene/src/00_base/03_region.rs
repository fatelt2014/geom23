//! 视图区域从哪来、怎么从父区域抠出来。
//!
//! 客户区里的一块视口有四种来路：铺满客户区（全屏 2D 画布、浮在最上的覆盖层）、
//! 跟随父区域（嵌在 UI 覆盖层里的视口）、**父区域内缩**（视口放在面板里、四周留边）、
//! 固定矩形（工具栏旁边的小预览）。这里只表达「相对谁 + 内缩多少」，
//! 真正的矩形在布局时按当帧的客户区算出来。

use geom23_contracts::base::Rect2D;

/// 四边内缩量，逻辑单位；负值外扩。
///
/// 一名词一处定义（2026-12-25 裁定）：直接再导出契约 [`geom23_contracts::window::Insets`]
/// （f32），本层不再私写一份。视图区域的几何矩形 [`Rect2D`] 是 f64，
/// f32 内缩量在 [`InsetsGeomExt::apply`] 中精确拓宽后参与运算。
pub use geom23_contracts::window::Insets;

/// 视图区域专用的构造与矩形运算。
///
/// 契约 `window::Insets` 目前只提供 `ZERO` 常量；契约类型不允许在本层加固有方法，
/// 故把 `new` / `uniform` / `apply` 收在本扩展 trait 里，调用面与旧实现一致。
pub trait InsetsGeomExt {
    /// 显式四边（f32 逻辑单位）。
    fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self;

    /// 四边同值。
    fn uniform(value: f32) -> Self;

    /// 作用到 f64 矩形上：宽高不小于 0，内缩过头就退化成空矩形。
    fn apply(&self, rect: Rect2D) -> Rect2D;
}

impl InsetsGeomExt for Insets {
    fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    fn uniform(value: f32) -> Self {
        Self::new(value, value, value, value)
    }

    fn apply(&self, rect: Rect2D) -> Rect2D {
        // f32 → f64 是无损拓宽；内缩量来自 UI 布局，与 f32 布局口径一致。
        let left = f64::from(self.left);
        let top = f64::from(self.top);
        let right = f64::from(self.right);
        let bottom = f64::from(self.bottom);
        Rect2D {
            x: rect.x + left,
            y: rect.y + top,
            width: (rect.width - left - right).max(0.0),
            height: (rect.height - top - bottom).max(0.0),
        }
    }
}

/// 视图区域的来源。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RegionSource {
    /// 跟随客户区。UI 覆盖层、全屏画布用它。
    #[default]
    Viewport,
    /// 跟随父区域。嵌进 UI 覆盖层里的视口用它。
    ///
    /// 父区域骨架期一律取客户区（嵌入层级未接），见 `工作进度.md` 的缺口表。
    Parent,
    /// 父区域内缩若干边距，视口放进面板时用它。
    ParentInset(Insets),
    /// 固定矩形，逻辑单位。
    Fixed(Rect2D),
}

impl RegionSource {
    /// 铺满客户区。
    pub const VIEWPORT: Self = Self::Viewport;
    /// 跟随父区域。
    pub const PARENT: Self = Self::Parent;

    /// 固定矩形。
    pub const fn fixed(rect: Rect2D) -> Self {
        Self::Fixed(rect)
    }

    /// 父区域内缩。
    pub const fn inset(insets: Insets) -> Self {
        Self::ParentInset(insets)
    }

    /// 是否写死了矩形（固定区域的视口不随窗口改尺寸）。
    pub const fn is_fixed(&self) -> bool {
        matches!(self, Self::Fixed(_))
    }

    /// 按当帧的客户区与父区域算出实际矩形。
    pub fn resolve(&self, viewport: Rect2D, parent: Rect2D) -> Rect2D {
        match self {
            Self::Viewport => viewport,
            Self::Parent => parent,
            Self::ParentInset(insets) => insets.apply(parent),
            Self::Fixed(rect) => *rect,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn default_follows_viewport() {
        assert_eq!(RegionSource::default(), RegionSource::Viewport);
        let viewport = rect(0.0, 0.0, 1920.0, 1080.0);
        let parent = rect(10.0, 10.0, 200.0, 100.0);
        assert_eq!(RegionSource::VIEWPORT.resolve(viewport, parent), viewport);
        assert_eq!(RegionSource::PARENT.resolve(viewport, parent), parent);
    }

    #[test]
    fn fixed_region_ignores_both() {
        let fixed = rect(4.0, 4.0, 300.0, 200.0);
        let source = RegionSource::fixed(fixed);
        assert!(source.is_fixed());
        assert_eq!(
            source.resolve(rect(0.0, 0.0, 800.0, 600.0), rect(1.0, 2.0, 3.0, 4.0)),
            fixed
        );
    }

    #[test]
    fn insets_shrink_the_parent() {
        let parent = rect(100.0, 50.0, 400.0, 300.0);
        let source = RegionSource::inset(Insets::new(10.0, 20.0, 30.0, 40.0));
        let resolved = source.resolve(rect(0.0, 0.0, 800.0, 600.0), parent);
        assert_eq!(
            (resolved.x, resolved.y, resolved.width, resolved.height),
            (110.0, 70.0, 360.0, 240.0)
        );
        // 内缩过头退化成空矩形，不给负尺寸
        let collapsed = RegionSource::inset(Insets::uniform(500.0)).resolve(parent, parent);
        assert_eq!((collapsed.width, collapsed.height), (0.0, 0.0));
    }

    #[test]
    fn insets_zero_equals_parent() {
        assert_eq!(
            Insets::ZERO.apply(rect(1.0, 2.0, 3.0, 4.0)),
            rect(1.0, 2.0, 3.0, 4.0)
        );
        let parent = rect(5.0, 6.0, 70.0, 80.0);
        assert_eq!(
            RegionSource::inset(Insets::ZERO).resolve(rect(0.0, 0.0, 1.0, 1.0), parent),
            RegionSource::PARENT.resolve(rect(0.0, 0.0, 1.0, 1.0), parent)
        );
    }

    #[test]
    fn parent_smaller_than_viewport_narrows_the_region() {
        // 裁定口径（`ui场景.md` §4.7）：父盒小于客户区时，`ParentInset` 必须按父盒收窄，
        // 不能落回客户区——视口嵌进 UI 面板盒子时区域就得小一圈。
        let viewport = rect(0.0, 0.0, 800.0, 600.0);
        let parent = rect(120.0, 80.0, 300.0, 200.0);
        let resolved = RegionSource::inset(Insets::uniform(4.0)).resolve(viewport, parent);
        assert_eq!(
            (resolved.x, resolved.y, resolved.width, resolved.height),
            (124.0, 84.0, 292.0, 192.0)
        );
        assert!(resolved.width < viewport.width && resolved.height < viewport.height);
        // 客户区兜底只在没有父盒时成立：给了父盒就不再等于客户区。
        assert_ne!(
            RegionSource::PARENT.resolve(viewport, parent),
            RegionSource::VIEWPORT.resolve(viewport, parent)
        );
    }
}
