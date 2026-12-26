//! 组件通用属性（`ui.md` §6.1）：宽高、边距、背景、边框、圆角、透明度、位置、缩放、旋转、裁剪。
//!
//! 属性只管「画成什么样、占多大」，排布参数（主轴对齐、弹性权重）在
//! [`crate::flow::LayoutSpec`]，两者分开，避免一个结构体既管视觉又管排布。

use geom23_contracts::base::Color4;

use crate::geom::{Insets, Size, SizeConstraint};

/// 边框。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    /// 线宽，逻辑单位。
    pub width: f32,
    /// 颜色，线性非预乘（`00_doc/00_契约.md` §2.3）。
    pub color: Color4,
}

impl Border {
    /// 构造。
    pub const fn new(width: f32, color: Color4) -> Self {
        Self { width, color }
    }
}

impl Default for Border {
    fn default() -> Self {
        Self::new(1.0, Color4::default())
    }
}

/// 组件通用属性：ArkUI 里每个组件都有的那一组 `.width()` / `.padding()` / `.borderRadius()`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommonAttrs {
    /// 显式宽；`None` 表示「由内容与约束决定」。
    pub width: Option<f32>,
    /// 显式高；`None` 同上。
    pub height: Option<f32>,
    /// 外边距。
    pub margin: Insets,
    /// 内边距。
    pub padding: Insets,
    /// 背景色；`None` 表示不画背景。
    pub background: Option<Color4>,
    /// 边框；`None` 表示不画。
    pub border: Option<Border>,
    /// 圆角半径，逻辑单位。
    pub radius: f32,
    /// 不透明度 `0..=1`。
    pub opacity: f32,
    /// 相对父给位置的偏移 `(dx, dy)`，逻辑单位。
    pub offset: (f32, f32),
    /// 缩放倍数，`1.0` 为原尺寸。
    pub scale: f32,
    /// 旋转角，角度制、绕组件中心（`00_doc/00_契约.md` §2.2 用度）。
    pub rotate_deg: f32,
    /// 是否按自身包围盒裁剪子组件。
    pub clip: bool,
    /// 是否可见；不可见也不参与命中。
    pub visible: bool,
    /// 语义身份（容器用）：`Layout` 的 `Header` / `Sider` / `Content` / `Footer`、
    /// `Tabs` 的内容区、`Modal` 的底部操作条这类「有语义、但仍是原生 `Row`/`Column`/`Stack`」的
    /// 节点在这里标名字，导出、命中、绘制分派读同一字段。
    ///
    /// 叶子不用本字段——叶子走 [`crate::tree::NodeKind::Custom`]（例如 `ant:button`）。
    /// 为什么不放宽 `Custom` 带子节点：那会改 `is_container`，波及布局与绘制分派。
    pub role: Option<&'static str>,
}

impl Default for CommonAttrs {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            margin: Insets::ZERO,
            padding: Insets::ZERO,
            background: None,
            border: None,
            radius: 0.0,
            opacity: 1.0,
            offset: (0.0, 0.0),
            scale: 1.0,
            rotate_deg: 0.0,
            clip: false,
            visible: true,
            role: None,
        }
    }
}

impl CommonAttrs {
    /// 设显式宽高（`None` 表示交给内容与约束）。
    pub fn with_size(mut self, width: Option<f32>, height: Option<f32>) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// 设内边距。
    pub fn with_padding(mut self, padding: Insets) -> Self {
        self.padding = padding;
        self
    }

    /// 设外边距。
    pub fn with_margin(mut self, margin: Insets) -> Self {
        self.margin = margin;
        self
    }

    /// 设背景色。
    pub fn with_background(mut self, color: Color4) -> Self {
        self.background = Some(color);
        self
    }

    /// 设边框。
    pub fn with_border(mut self, border: Border) -> Self {
        self.border = Some(border);
        self
    }

    /// 设圆角。
    pub fn with_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// 设不透明度。
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    /// 设裁剪。
    pub fn with_clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// 设可见性（`false` 即不出指令、不参与命中）。
    ///
    /// 组件有「不显示」态（`Badge` 计数 0、`Skeleton` 非加载、`Loading` 停转）时用本方法，
    /// 不要在调用侧写字面量 `CommonAttrs { visible: false, ..attrs }`——那会把其余属性
    /// 静默重置为默认值。
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// 设相对父给位置的偏移。
    pub fn with_offset(mut self, offset: (f32, f32)) -> Self {
        self.offset = offset;
        self
    }

    /// 设缩放倍数（`1.0` 原尺寸）。
    pub fn with_scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// 设旋转角（角度制，绕组件中心）。
    pub fn with_rotate_deg(mut self, rotate_deg: f32) -> Self {
        self.rotate_deg = rotate_deg;
        self
    }

    /// 设语义身份（容器用；叶子走 `NodeKind::Custom`）。
    ///
    /// 例子：`Layout` 的页头写 `with_role("ant:layout-header")`，渲染与拾取都不必再猜
    /// 「这个 `Row` 到底是页头还是随便一排」。
    pub fn with_role(mut self, role: &'static str) -> Self {
        self.role = Some(role);
        self
    }

    /// 最终尺寸：显式宽高优先，其余走约束（`ui.md` §7「先测量、后排布」的第二半）。
    pub fn resolve(&self, intrinsic: Size, constraint: SizeConstraint) -> Size {
        let width = self.width.unwrap_or(intrinsic.width);
        let height = self.height.unwrap_or(intrinsic.height);
        constraint.constrain(Size::new(width, height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_attrs_are_visible_and_opaque() {
        let attrs = CommonAttrs::default();
        assert_eq!(attrs.opacity, 1.0);
        assert!(attrs.visible);
        assert!(attrs.background.is_none());
    }

    #[test]
    fn explicit_size_wins_over_intrinsic() {
        let attrs = CommonAttrs::default().with_size(Some(200.0), None);
        let resolved = attrs.resolve(
            Size::new(40.0, 10.0),
            SizeConstraint::loose(Size::new(300.0, 300.0)),
        );
        assert_eq!(resolved, Size::new(200.0, 10.0));
    }

    /// 基线：把每个字段都设成非默认值，用来验证 setter 只动自己那一个。
    fn all_set() -> CommonAttrs {
        CommonAttrs::default()
            .with_size(Some(10.0), Some(20.0))
            .with_padding(Insets::ZERO)
            .with_margin(Insets::ZERO)
            .with_background(Color4::default())
            .with_border(Border::default())
            .with_radius(3.0)
            .with_opacity(0.5)
            .with_clip(true)
            .with_visible(false)
            .with_offset((1.0, 2.0))
            .with_scale(2.0)
            .with_rotate_deg(30.0)
            .with_role("ant:test-box")
    }

    #[test]
    fn visible_setter_only_touches_visibility() {
        let attrs = all_set();
        let flipped = attrs.with_visible(true);
        assert!(flipped.visible);
        assert_eq!(
            CommonAttrs {
                visible: false,
                ..flipped
            },
            attrs,
            "除 visible 外一个字段都不许变"
        );
    }

    #[test]
    fn offset_setter_only_touches_offset() {
        let attrs = all_set();
        let moved = attrs.with_offset((5.0, -6.0));
        assert_eq!(moved.offset, (5.0, -6.0));
        assert_eq!(
            CommonAttrs {
                offset: (1.0, 2.0),
                ..moved
            },
            attrs
        );
    }

    #[test]
    fn scale_setter_only_touches_scale() {
        let attrs = all_set();
        let scaled = attrs.with_scale(3.0);
        assert_eq!(scaled.scale, 3.0);
        assert_eq!(
            CommonAttrs {
                scale: 2.0,
                ..scaled
            },
            attrs
        );
    }

    #[test]
    fn rotate_setter_only_touches_rotation() {
        let attrs = all_set();
        let turned = attrs.with_rotate_deg(90.0);
        assert_eq!(turned.rotate_deg, 90.0);
        assert_eq!(
            CommonAttrs {
                rotate_deg: 30.0,
                ..turned
            },
            attrs
        );
    }

    #[test]
    fn role_setter_only_touches_role() {
        let attrs = all_set();
        let unlabelled = CommonAttrs::default();
        assert_eq!(unlabelled.role, None, "默认不标身份");
        let renamed = attrs.with_role("ant:layout-header");
        assert_eq!(renamed.role, Some("ant:layout-header"));
        assert_eq!(
            CommonAttrs {
                role: Some("ant:test-box"),
                ..renamed
            },
            attrs,
            "除 role 外一个字段都不许变"
        );
    }

    #[test]
    fn chained_setters_keep_every_earlier_field() {
        let attrs = CommonAttrs::default()
            .with_background(Color4::default())
            .with_radius(6.0)
            .with_visible(false)
            .with_offset((4.0, 0.0))
            .with_scale(1.5)
            .with_rotate_deg(15.0)
            .with_clip(true);
        assert!(attrs.background.is_some(), "链式调用不许丢前一步");
        assert_eq!(attrs.radius, 6.0);
        assert!(!attrs.visible);
        assert_eq!(attrs.offset, (4.0, 0.0));
        assert_eq!(attrs.scale, 1.5);
        assert_eq!(attrs.rotate_deg, 15.0);
        assert!(attrs.clip);
    }
}
