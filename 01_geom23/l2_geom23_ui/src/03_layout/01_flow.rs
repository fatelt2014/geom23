//! 主轴 / 交叉轴口径（`ui.md` §7）：对齐、弹性权重、换行、子间距。
//!
//! 名字与语义照 ArkUI：`justifyContent` → [`MainAxisAlign`]，
//! `alignItems` / `alignSelf` → [`CrossAxisAlign`]，`layoutWeight` → [`FlexWeight`]，
//! `wrap` → [`WrapMode`]。数值怎么用由 [`crate::place`] 决定，这里只有口径。

use crate::geom::Axis;

/// 主轴对齐（ArkUI `justifyContent`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MainAxisAlign {
    /// 靠主轴起点（默认）。
    #[default]
    Start,
    /// 居中。
    Center,
    /// 靠主轴终点。
    End,
    /// 两端对齐，子之间均分剩余空间。
    SpaceBetween,
    /// 每个子两侧各留半份，首尾留半份。
    SpaceAround,
    /// 子之间与首尾都均分。
    SpaceEvenly,
}

/// 交叉轴对齐（ArkUI `alignItems` / `alignSelf`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CrossAxisAlign {
    /// 靠交叉轴起点（默认）。
    #[default]
    Start,
    /// 居中。
    Center,
    /// 靠交叉轴终点。
    End,
    /// 拉满交叉轴。
    Stretch,
}

/// 弹性分配权重（ArkUI `layoutWeight`）。
///
/// `NONE` 表示按内容尺寸、不参与剩余空间分配。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlexWeight(pub f32);

impl FlexWeight {
    /// 不参与弹性分配。
    pub const NONE: Self = Self(0.0);

    /// 由权重值构造；负值按 0 处理（与 ArkUI 一致）。
    pub const fn new(weight: f32) -> Self {
        Self(if weight > 0.0 { weight } else { 0.0 })
    }

    /// 是否按内容尺寸。
    pub fn is_none(self) -> bool {
        self.0 <= 0.0
    }
}

/// 主轴换行（ArkUI `wrap`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapMode {
    /// 不换行（默认）。
    #[default]
    NoWrap,
    /// 超出主轴就换行。
    Wrap,
}

/// 一个组件的排布参数（`ui.md` §7）：容器看对齐与间距，子组件看权重与自身对齐。
///
/// 与 [`crate::attr::CommonAttrs`] 分开：那边管视觉与内边距，这边管「在一行 / 一列里怎么摆」。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutSpec {
    /// 本容器的主轴对齐。
    pub main_align: MainAxisAlign,
    /// 本容器的交叉轴对齐。
    pub cross_align: CrossAxisAlign,
    /// 作为子组件时的自身交叉轴对齐，`None` 表示跟随父的 `cross_align`。
    pub self_align: Option<CrossAxisAlign>,
    /// 作为子组件时的弹性权重。
    pub weight: FlexWeight,
    /// 主轴换行。
    pub wrap: WrapMode,
    /// 子组件之间的间距，逻辑单位。
    pub spacing: f32,
    /// `Grid` 的列数；其它容器忽略。
    pub columns: u32,
    /// 滚动容器（`Scroll`）的滚动轴；其它容器忽略。
    pub scroll_axis: Axis,
    /// 滚动容器（`Scroll`）的当前偏移，逻辑单位（只影响子组件位置，不改内容测量高）。
    pub scroll_offset: f32,
}

impl Default for LayoutSpec {
    fn default() -> Self {
        Self {
            main_align: MainAxisAlign::Start,
            cross_align: CrossAxisAlign::Start,
            self_align: None,
            weight: FlexWeight::NONE,
            wrap: WrapMode::NoWrap,
            spacing: 0.0,
            columns: 1,
            scroll_axis: Axis::Vertical,
            scroll_offset: 0.0,
        }
    }
}

impl LayoutSpec {
    /// 子组件该用的交叉轴对齐（自己的 `self_align` 优先）。
    pub fn align_for_child(&self, child: &Self) -> CrossAxisAlign {
        child.self_align.unwrap_or(self.cross_align)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_weight_falls_back_to_content_size() {
        assert!(FlexWeight::new(-2.0).is_none());
        assert!(!FlexWeight::new(1.5).is_none());
        assert_eq!(FlexWeight::default(), FlexWeight::NONE);
    }

    #[test]
    fn self_align_overrides_parent_cross_align() {
        let parent = LayoutSpec {
            cross_align: CrossAxisAlign::Center,
            ..LayoutSpec::default()
        };
        let mut child = LayoutSpec::default();
        assert_eq!(parent.align_for_child(&child), CrossAxisAlign::Center);
        child.self_align = Some(CrossAxisAlign::End);
        assert_eq!(parent.align_for_child(&child), CrossAxisAlign::End);
    }
}
