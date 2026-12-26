//! 图层树契约（Provisional，`00_doc/00_契约.md` §6 内核边界）。
//!
//! 要点：结构封闭、内容开放；UI 与文档共用一棵合成树。
//! `LayerStyle` 是唯一的样式入口，图层内容只负责「画什么」与「命中什么」。

use crate::base::Rect2D;
use crate::frame::FrameCtx;
use crate::hit::{Hit, RayOrPoint};
use crate::space::AffineTransform;

/// 混合模式，用 USD 风格 token 表达，算子实现在 render，不进契约。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlendMode(pub &'static str);

impl BlendMode {
    /// 常规覆盖。
    pub const NORMAL: Self = Self("normal");
    /// 相加。
    pub const PLUS: Self = Self("plus");
    /// 相乘。
    pub const MULTIPLY: Self = Self("multiply");
}

/// 蒙版引用，由实现方分配。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaskRef(pub u64);

/// 图层样式（§6 `LayerStyle`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerStyle {
    /// 是否可见。
    pub visible: bool,
    /// 不透明度 0..1。
    pub opacity: f32,
    /// 混合模式。
    pub blend: BlendMode,
    /// 图层变换，行向量左乘（§2.2）。
    pub transform: AffineTransform,
    /// 裁剪矩形，`None` 为不裁。
    ///
    /// **坐标系是这一层自己的局部坐标**（与同结构的 `transform` 同空间），不是父层空间，
    /// 也不是屏幕空间。
    ///
    /// 组上的语义：把全部后代按各自 `transform` 汇入组空间、对整棵子树的合成结果做一次
    /// 矩形裁剪（等价 CSS `overflow: hidden` 的 scissor），**不是**把同一矩形透传给每个子节点。
    /// 命中判定也要先把这个点变到组局部坐标、再用同一矩形拒绝，才能「看得见的点得到」。
    pub clip: Option<Rect2D>,
    /// 蒙版。
    pub mask: Option<MaskRef>,
    /// 是否隔离合成（隔离后不与下层混合）。
    pub isolated: bool,
    /// 图层局部时间，秒（§2.5）。
    pub time: f64,
}

/// 图层内容的刷新诉求。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerPoll {
    /// 无变化，可跳过。
    Clean,
    /// 需要重绘。
    Repaint,
    /// 需要重新布局。
    Relayout,
}

/// 本层出图视图：本层变换 + 本层裁剪，逐次出图给一份只读快照。
///
/// 两个字段的坐标系都是**这一层自己的局部坐标**（与 [`LayerStyle`] 的
/// `transform` / `clip` 同空间）：合成端把祖先链折进合成栈，本层只需按这一份
/// 视图压栈求交，不再自己去翻图层树。
///
/// 只读、可 `Copy`、不含指针，因此能安全地进逐工作体的渲染闭包。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerPaint {
    /// 本层变换，行向量左乘（§2.2）。
    pub transform: AffineTransform,
    /// 本层裁剪，`None` 为不裁；组上是「对整棵子树合成结果裁一次」。
    pub clip: Option<Rect2D>,
}

impl LayerPaint {
    /// 单位变换、不裁：没有祖先变换时的基线。
    pub const IDENTITY: Self = Self {
        transform: AffineTransform::IDENTITY,
        clip: None,
    };
}

impl Default for LayerPaint {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl From<&LayerStyle> for LayerPaint {
    /// 样式里的 `transform` / `clip` 就是本层视图；其余样式项（透明度、混合、
    /// 蒙版、隔离）由合成端按 [`LayerStyle`] 处理，不进这份视图。
    fn from(style: &LayerStyle) -> Self {
        Self {
            transform: style.transform,
            clip: style.clip,
        }
    }
}

/// 图层内容：结构封闭、内容开放的另一半。
pub trait LayerContent {
    /// 种类标签，用于分派与插件注册。
    fn tag(&self) -> &'static str;

    /// 内容包围盒，图层坐标。
    fn bounds(&self) -> Rect2D;

    /// 本帧刷新诉求。
    fn poll(&mut self) -> LayerPoll;

    /// 出图：DisplayList 结构不进契约，故直接对帧上下文产出。
    fn render(&mut self, frame: &mut FrameCtx);

    /// 带本层变换与裁剪的出图。
    ///
    /// 默认实现按单位变换、不裁转发 [`render`](Self::render)——只认 `render` 的
    /// 老内容不需要改；真要在自己坐标系里画的实现覆盖这个方法，用 `paint`
    /// 压栈，而不是去读父层的 `LayerStyle`。
    fn render_with(&mut self, frame: &mut FrameCtx, _paint: &LayerPaint) {
        self.render(frame);
    }

    /// 命中。
    fn hit(&self, at: RayOrPoint) -> Option<Hit>;
}

/// 一个组节点：子节点 + 组样式。
///
/// 单独成结构体后 `LayerNode` 两个变体都是指针宽度，不会因为 `LayerStyle`
/// 内联而撑大整个枚举。
pub struct LayerGroup {
    /// 子节点。
    pub children: Vec<LayerNode>,
    /// 组样式。
    pub style: LayerStyle,
}

/// 图层树节点。
///
/// 不派生 `Debug`：`Leaf` 内部是不透明的 `dyn LayerContent`，调试输出由
/// 图层宿主按 `tag` 提供。
pub enum LayerNode {
    /// 组：可以有子节点与样式。
    Group(Box<LayerGroup>),
    /// 叶：一份内容。
    Leaf(Box<dyn LayerContent>),
}

/// 根策略。
///
/// 口径（2026-12-25 裁定）：`Shared` 一遍合成、`Isolated` 每根一遍；
/// 合成只排顺序并驱动 [`LayerContent`]，混合算子实现归 render / soft。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootPolicy {
    /// 一棵共享根：UI 覆盖层与视口层同树合成。
    Shared,
    /// 各自隔离：两条根分别合成后再叠加。
    Isolated,
}

/// 图层宿主：挂载、卸载、改样式，不关心内容。
pub trait LayerHost {
    /// 挂载子树，返回节点号。
    fn mount(&mut self, parent: Option<u64>, node: LayerNode) -> u64;

    /// 卸载子树。
    fn unmount(&mut self, node: u64);

    /// 改样式。
    fn restyle(&mut self, node: u64, style: LayerStyle);
}

#[cfg(test)]
mod tests {
    use super::{BlendMode, LayerContent, LayerPaint, LayerPoll, LayerStyle};
    use crate::base::Rect2D;
    use crate::frame::{DirtySet, FrameCtx};
    use crate::hit::RayOrPoint;
    use crate::space::AffineTransform;

    fn empty_frame() -> FrameCtx {
        FrameCtx {
            frame_index: 0,
            time: 0.0,
            delta_time: 0.0,
            dirty: DirtySet::empty(),
            ticket: None,
        }
    }

    /// 只实现 `render` 的内容：默认 `render_with` 必须原样转发到它。
    struct OnlyRender {
        painted: u32,
    }

    impl LayerContent for OnlyRender {
        fn tag(&self) -> &'static str {
            "only-render"
        }

        fn bounds(&self) -> Rect2D {
            Rect2D::default()
        }

        fn poll(&mut self) -> LayerPoll {
            LayerPoll::Clean
        }

        fn render(&mut self, _frame: &mut FrameCtx) {
            self.painted += 1;
        }

        fn hit(&self, _at: RayOrPoint) -> Option<crate::hit::Hit> {
            None
        }
    }

    #[test]
    fn layer_paint_defaults_to_identity_without_clip() {
        let paint = LayerPaint::default();
        assert_eq!(paint, LayerPaint::IDENTITY);
        assert_eq!(paint.transform, AffineTransform::IDENTITY);
        assert!(paint.clip.is_none());
    }

    #[test]
    fn layer_paint_carries_the_layer_transform_and_clip() {
        let style = LayerStyle {
            visible: true,
            opacity: 1.0,
            blend: BlendMode::NORMAL,
            transform: AffineTransform::from_rows([
                [2.0, 0.0, 0.0, 0.0],
                [0.0, 2.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [10.0, 20.0, 0.0, 1.0],
            ]),
            clip: Some(Rect2D {
                x: 1.0,
                y: 2.0,
                width: 30.0,
                height: 40.0,
            }),
            mask: None,
            isolated: false,
            time: 0.0,
        };

        let paint = LayerPaint::from(&style);
        assert_eq!(paint.transform, style.transform);
        assert_eq!(paint.clip, style.clip);
    }

    #[test]
    fn render_with_defaults_to_render() {
        let mut content = OnlyRender { painted: 0 };
        let mut frame = empty_frame();
        content.render_with(&mut frame, &LayerPaint::default());
        assert_eq!(content.painted, 1, "默认 render_with 必须转发 render 一次");
    }
}
