// 代码风格鸿蒙化
// USD 未涉及：声明式控件树（纯内存结构，不碰 USD 场景）
//! 是什么：V3 引擎的 ArkUI 风格声明层（迁自 V2 `02_engine/ui/src/arkui.rs` 与 `components/09_own/`）——
//! 线程局部的构建栈：`Column(|| { Text(".."); })` 收集成 [`Tree`]，[`NodeHandle`] 就地链出样式与回调。
//! 参数和返回：各构造器返回 [`NodeHandle`]；回调以 `Box<dyn Any>` 存类型擦除闭包（`Fn(&mut S)` / `Fn(&mut S, bool)` /
//! 侧栏 `Fn(&mut S, &str)` / 页签 `Fn(&mut S, usize)`），由 `04_surface.rs` 命中测试时分发。
//! 一般用法：`Column(|| { Text("标题").fontSize(20.0); Button("点我").onClick(|s: &mut Catalog| s.n += 1); });`
//! 边界：只有平台无关的声明值与回调；布局 / 落笔 / 命中在 `04_surface.rs`，不认识的 S 类型原样不回调。

#![allow(non_snake_case)]

use std::any::Any;
use std::cell::RefCell;

use super::antd::{AntColor, FONT_SIZE};
use super::catalog::TreeItem;

/// 视口尺寸（逻辑点）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// 宽（pt）。
    pub w: f32,
    /// 高（pt）。
    pub h: f32,
}

/// 视口维度：三维舞台 / 二维画布。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewportDimension {
    /// 三维视口。
    #[default]
    Scene3D,
    /// 二维视口。
    Scene2D,
}

impl ViewportDimension {
    /// 展示用短名（`3D` / `2D`）。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Scene3D => "3D",
            Self::Scene2D => "2D",
        }
    }

    /// 另一个维度。
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Scene3D => Self::Scene2D,
            Self::Scene2D => Self::Scene3D,
        }
    }
}

/// 视口摆放方式。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ViewportPlacement {
    /// 自适应视窗：视口矩形 = 布局盒，随窗口尺寸与流式布局每帧重算。
    #[default]
    Adaptive,
    /// 固定大小和位置：窗口左上角起的逻辑点 `(x, y, width, height)`，不随窗口尺寸变化。
    Fixed {
        /// 距窗口左边（pt）。
        x: f32,
        /// 距窗口上边（pt）。
        y: f32,
        /// 宽（pt）。
        width: f32,
        /// 高（pt）。
        height: f32,
    },
}

/// 视口组件配置：维度（2D / 3D）× 摆放方式。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewportConfig {
    /// 渲染维度。
    pub dimension: ViewportDimension,
    /// 摆放方式。
    pub placement: ViewportPlacement,
}

impl ViewportConfig {
    /// 默认「自适应视窗」的指定维度视口。
    #[must_use]
    pub const fn new(dimension: ViewportDimension) -> Self {
        Self {
            dimension,
            placement: ViewportPlacement::Adaptive,
        }
    }

    /// 3D 视口配置（自适应）。
    #[must_use]
    pub const fn scene3d() -> Self {
        Self::new(ViewportDimension::Scene3D)
    }

    /// 2D 视口配置（自适应）。
    #[must_use]
    pub const fn scene2d() -> Self {
        Self::new(ViewportDimension::Scene2D)
    }
}

/// 文本水平对齐。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    /// 靠左。
    #[default]
    Start,
    /// 居中。
    Center,
}

/// 控件样式（声明值，逻辑点）。
#[derive(Clone, Debug)]
pub struct Style {
    /// 固定宽（pt）。
    pub width: Option<f32>,
    /// 固定高（pt）。
    pub height: Option<f32>,
    /// 父宽百分比（0..100）。
    pub width_percent: Option<f32>,
    /// 纵向 / 横向吃剩余空间的权重（0 = 不吃）。
    pub flex_grow: f32,
    /// 内边距（四边同值，pt）。
    pub padding: f32,
    /// 子项间距（pt）。
    pub space: f32,
    /// 字号（pt）。
    pub font_size: f32,
    /// 文字色（None = 主题一级文本色）。
    pub font_color: Option<AntColor>,
    /// 底色。
    pub bg: Option<AntColor>,
    /// 文本对齐。
    pub text_align: TextAlign,
    /// 圆角（pt）。
    pub radius: f32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            width_percent: None,
            flex_grow: 0.0,
            padding: 0.0,
            space: 0.0,
            font_size: FONT_SIZE,
            font_color: None,
            bg: None,
            text_align: TextAlign::Start,
            radius: 0.0,
        }
    }
}

/// 控件种类。
pub enum NodeKind {
    /// 根容器（整窗纵向列）。
    Root,
    /// 纵向布局。
    Column,
    /// 横向布局。
    Row,
    /// 滚动容器（一个 Scroll 一个滚动段，`scroll_id` 从 0 递增）。
    Scroll,
    /// 文本（按盒宽自动折行）。
    Text(String),
    /// 按钮（可点）。
    Button(String),
    /// 用法代码块。
    Code(String),
    /// 一键复制按钮（回调由案例侧挂）。
    CopyButton {
        /// 要复制的代码。
        code: String,
        /// 按钮文案。
        label: String,
    },
    /// 左侧组件树（分组可收起、行可点）。
    Sidebar {
        /// 树顶标题。
        title: String,
        /// 整棵树的数据（静态数组）。
        tree: &'static [TreeItem],
        /// 当前选中行原文。
        selected: String,
        /// 收起的分组标题。
        collapsed: Vec<String>,
        /// 点单行：`Box<dyn Fn(&mut S, &str)>`。
        on_row: Option<Box<dyn Any>>,
        /// 点分组标题：`Box<dyn Fn(&mut S, &str)>`。
        on_group: Option<Box<dyn Any>>,
    },
    /// Ant Design line 型页签栏。
    TabBar {
        /// 页签文案。
        tabs: &'static [&'static str],
        /// 当前选中下标。
        selected: usize,
        /// 点页签：`Box<dyn Fn(&mut S, usize)>`。
        on_pick: Option<Box<dyn Any>>,
    },
    /// 视口槽位（只声明配置；画面由展示层填）。
    Viewport(ViewportConfig),
}

/// 一个控件节点（扁平 arena 存放，`children` 是 arena 下标）。
pub struct Node {
    /// 控件种类。
    pub kind: NodeKind,
    /// 样式值。
    pub style: Style,
    /// 子节点（arena 下标，按声明顺序）。
    pub children: Vec<usize>,
    /// 点击回调：`Box<dyn Fn(&mut S)>`。
    pub on_click: Option<Box<dyn Any>>,
    /// 悬停回调：`Box<dyn Fn(&mut S, bool)>`。
    pub on_hover: Option<Box<dyn Any>>,
    /// Scroll 段号（非 Scroll 为 `usize::MAX`）。
    pub scroll_id: usize,
}

/// 一整棵声明树（arena）。
pub struct Tree {
    /// 全部节点；下标 0 是根。
    pub nodes: Vec<Node>,
}

impl Tree {
    /// 取节点。
    #[must_use]
    pub fn node(&self, id: usize) -> &Node {
        &self.nodes[id]
    }

    /// 节点总数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// 是否为空树。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// 点击回调的装箱形态：Box<dyn Fn(&mut S)> 再套 Box<dyn Any> 存进节点。
type ClickFn<S> = Box<dyn Fn(&mut S)>;
type HoverFn<S> = Box<dyn Fn(&mut S, bool)>;
type RowFn<S> = Box<dyn Fn(&mut S, &str)>;
type PickFn<S> = Box<dyn Fn(&mut S, usize)>;

/// 控件句柄：就地链出样式与回调（声明时拿到，改的是 arena 里同一个节点）。
#[derive(Clone, Copy, Debug)]
pub struct NodeHandle {
    id: usize,
}

impl NodeHandle {
    /// 节点在 arena 里的下标（供布局 / 命中测试用）。
    #[must_use]
    pub const fn id(self) -> usize {
        self.id
    }

    /// 固定宽（pt）。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn width(self, width: f32) -> Self {
        with_node(self.id, |node| node.style.width = Some(width));
        self
    }

    /// 固定高（pt）。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn height(self, height: f32) -> Self {
        with_node(self.id, |node| node.style.height = Some(height));
        self
    }

    /// 父宽百分比（0..100）。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn widthPercent(self, percent: f32) -> Self {
        with_node(self.id, |node| node.style.width_percent = Some(percent));
        self
    }

    /// 吃剩余空间的权重。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn flexGrow(self, weight: f32) -> Self {
        with_node(self.id, |node| node.style.flex_grow = weight);
        self
    }

    /// 内边距（四边同值，pt）。
    #[must_use]
    pub fn padding(self, padding: f32) -> Self {
        with_node(self.id, |node| node.style.padding = padding);
        self
    }

    /// 子项间距（pt）。
    #[must_use]
    pub fn space(self, space: f32) -> Self {
        with_node(self.id, |node| node.style.space = space);
        self
    }

    /// 字号（pt）。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn fontSize(self, size: f32) -> Self {
        with_node(self.id, |node| node.style.font_size = size);
        self
    }

    /// 文字色。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn fontColor(self, color: AntColor) -> Self {
        with_node(self.id, |node| node.style.font_color = Some(color));
        self
    }

    /// 底色。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn backgroundColor(self, color: AntColor) -> Self {
        with_node(self.id, |node| node.style.bg = Some(color));
        self
    }

    /// 文本对齐。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn textAlign(self, align: TextAlign) -> Self {
        with_node(self.id, |node| node.style.text_align = align);
        self
    }

    /// 圆角（pt）。
    #[must_use]
    pub fn radius(self, radius: f32) -> Self {
        with_node(self.id, |node| node.style.radius = radius);
        self
    }

    /// 点击回调（`S` 是案例状态类型）。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn onClick<S: 'static>(self, handler: impl Fn(&mut S) + 'static) -> Self {
        let boxed: ClickFn<S> = Box::new(handler);
        let any: Box<dyn Any> = Box::new(boxed);
        with_node(self.id, |node| node.on_click = Some(any));
        self
    }

    /// 悬停回调：`entered = true` 进入、`false` 离开。
    #[must_use]
    #[allow(non_snake_case)]
    pub fn onHover<S: 'static>(self, handler: impl Fn(&mut S, bool) + 'static) -> Self {
        let boxed: HoverFn<S> = Box::new(handler);
        let any: Box<dyn Any> = Box::new(boxed);
        with_node(self.id, |node| node.on_hover = Some(any));
        self
    }

    /// 视口：切维度。
    #[must_use]
    pub fn dimension(self, dimension: ViewportDimension) -> Self {
        with_node(self.id, |node| {
            if let NodeKind::Viewport(config) = &mut node.kind {
                config.dimension = dimension;
            }
        });
        self
    }

    /// 视口：改成自适应摆放。
    #[must_use]
    pub fn adaptive(self) -> Self {
        with_node(self.id, |node| {
            if let NodeKind::Viewport(config) = &mut node.kind {
                config.placement = ViewportPlacement::Adaptive;
            }
        });
        self
    }

    /// 视口：改成固定位置与宽高（窗口逻辑点）。
    #[must_use]
    pub fn fixed(self, x: f32, y: f32, width: f32, height: f32) -> Self {
        with_node(self.id, |node| {
            if let NodeKind::Viewport(config) = &mut node.kind {
                config.placement = ViewportPlacement::Fixed {
                    x,
                    y,
                    width,
                    height,
                };
            }
        });
        self
    }
}

struct BuildState {
    nodes: Vec<Node>,
    stack: Vec<usize>,
    next_scroll_id: usize,
    frame_w: f32,
    frame_h: f32,
}

impl BuildState {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            stack: Vec::new(),
            next_scroll_id: 0,
            frame_w: 0.0,
            frame_h: 0.0,
        }
    }
}

thread_local! {
    static BUILD: RefCell<BuildState> = RefCell::new(BuildState::new());
}

fn with_node(id: usize, f: impl FnOnce(&mut Node)) {
    BUILD.with(|state| {
        if let Some(node) = state.borrow_mut().nodes.get_mut(id) {
            f(node);
        }
    });
}

/// 本次声明的视口尺寸（逻辑点）——只在 `build` 闭包执行期间有效（迁自 V2 `arkui::viewport()`）。
#[must_use]
pub fn viewport() -> Size {
    BUILD.with(|state| {
        let state = state.borrow();
        Size {
            w: state.frame_w,
            h: state.frame_h,
        }
    })
}

/// 开始一次声明：清空 arena，建根节点，设定画幅。
pub(crate) fn begin_frame(width: f32, height: f32) {
    BUILD.with(|state| {
        let mut state = state.borrow_mut();
        state.nodes.clear();
        state.stack.clear();
        state.next_scroll_id = 0;
        state.frame_w = width;
        state.frame_h = height;
        let id = push_raw(&mut state, NodeKind::Root);
        state.stack.push(id);
    });
}

/// 结束本次声明：取出整棵树。
pub(crate) fn finish_frame() -> Tree {
    BUILD.with(|state| {
        let mut state = state.borrow_mut();
        let nodes = std::mem::take(&mut state.nodes);
        state.stack.clear();
        Tree { nodes }
    })
}

/// 往当前容器里登记一个节点。
fn push_raw(state: &mut BuildState, kind: NodeKind) -> usize {
    let scroll_id = match kind {
        NodeKind::Scroll => {
            let id = state.next_scroll_id;
            state.next_scroll_id += 1;
            id
        }
        _ => usize::MAX,
    };
    let id = state.nodes.len();
    state.nodes.push(Node {
        kind,
        style: Style::default(),
        children: Vec::new(),
        on_click: None,
        on_hover: None,
        scroll_id,
    });
    if let Some(parent) = state.stack.last().copied() {
        state.nodes[parent].children.push(id);
    }
    id
}

/// 声明一个叶子节点并返回句柄。
fn push(kind: NodeKind) -> NodeHandle {
    let id = BUILD.with(|state| push_raw(&mut state.borrow_mut(), kind));
    NodeHandle { id }
}

/// 声明一个容器：先登记容器节点，再执行 `body` 收集子节点。
fn container(kind: NodeKind, body: impl FnOnce()) -> NodeHandle {
    let id = BUILD.with(|state| push_raw(&mut state.borrow_mut(), kind));
    BUILD.with(|state| state.borrow_mut().stack.push(id));
    body();
    BUILD.with(|state| {
        state.borrow_mut().stack.pop();
    });
    NodeHandle { id }
}

/// 纵向布局容器。
pub fn Column(body: impl FnOnce()) -> NodeHandle {
    container(NodeKind::Column, body)
}

/// 横向布局容器。
pub fn Row(body: impl FnOnce()) -> NodeHandle {
    container(NodeKind::Row, body)
}

/// 滚动容器（内容纵向滚动；滚轮只在指针位于容器内时生效）。
pub fn Scroll(body: impl FnOnce()) -> NodeHandle {
    container(NodeKind::Scroll, body)
}

/// 文本（按盒宽自动折行）。
pub fn Text(text: impl Into<String>) -> NodeHandle {
    push(NodeKind::Text(text.into()))
}

/// 多行文本（与 [`Text`] 同样按盒宽折行，保留独立构造器名便于案例声明同形）。
pub fn MultiLineText(text: impl Into<String>) -> NodeHandle {
    push(NodeKind::Text(text.into()))
}

/// 按钮。
pub fn Button(label: impl Into<String>) -> NodeHandle {
    push(NodeKind::Button(label.into()))
}

/// 用法代码块。
pub fn Code(code: impl Into<String>) -> NodeHandle {
    push(NodeKind::Code(code.into()))
}

/// 一键复制按钮（回调由案例侧 `.onClick` 挂）。
pub fn CopyButton(code: impl Into<String>, label: impl Into<String>) -> NodeHandle {
    push(NodeKind::CopyButton {
        code: code.into(),
        label: label.into(),
    })
}

/// 左侧组件树。
///
/// 参数：树顶标题、整棵树（`TreeItem` 静态数组）、当前选中行原文、收起的分组标题、点行回调、点分组回调。
pub fn Sidebar<S: 'static>(
    title: impl Into<String>,
    content: &'static [TreeItem],
    selected: &str,
    collapsed: &[&str],
    on_row: fn(&mut S, &str),
    on_group: fn(&mut S, &str),
) -> NodeHandle {
    let row: RowFn<S> = Box::new(on_row);
    let group: RowFn<S> = Box::new(on_group);
    push(NodeKind::Sidebar {
        title: title.into(),
        tree: content,
        selected: selected.to_owned(),
        collapsed: collapsed.iter().map(|s| (*s).to_owned()).collect(),
        on_row: Some(Box::new(row)),
        on_group: Some(Box::new(group)),
    })
}

/// Ant Design line 型页签栏：页签文案、当前选中下标、点击回调。
pub fn TabBar<S: 'static>(
    tabs: &'static [&'static str],
    selected: usize,
    on_pick: impl Fn(&mut S, usize) + 'static,
) -> NodeHandle {
    let boxed: PickFn<S> = Box::new(on_pick);
    push(NodeKind::TabBar {
        tabs,
        selected,
        on_pick: Some(Box::new(boxed)),
    })
}

/// 三维视口槽位（默认自适应摆放、3D 维度）。
pub fn Viewport3D() -> NodeHandle {
    push(NodeKind::Viewport(ViewportConfig::scene3d()))
}

/// 二维视口槽位（默认自适应摆放、2D 维度）。
pub fn Viewport2D() -> NodeHandle {
    push(NodeKind::Viewport(ViewportConfig::scene2d()))
}

/// 分发点击：节点上有 `Fn(&mut S)` 回调就调一次并返回 `true`。
pub(crate) fn call_click<S: 'static>(node: &Node, state: &mut S) -> bool {
    if let Some(any) = &node.on_click {
        if let Some(handler) = any.downcast_ref::<Box<dyn Fn(&mut S)>>() {
            handler(state);
            return true;
        }
    }
    false
}

/// 分发悬停：节点上有 `Fn(&mut S, bool)` 回调就调一次并返回 `true`。
pub(crate) fn call_hover<S: 'static>(node: &Node, state: &mut S, entered: bool) -> bool {
    if let Some(any) = &node.on_hover {
        if let Some(handler) = any.downcast_ref::<Box<dyn Fn(&mut S, bool)>>() {
            handler(state, entered);
            return true;
        }
    }
    false
}

/// 分发侧栏行点击（`on_row`）。
pub(crate) fn call_sidebar_row<S: 'static>(node: &Node, state: &mut S, label: &str) -> bool {
    if let NodeKind::Sidebar {
        on_row: Some(any), ..
    } = &node.kind
    {
        if let Some(handler) = any.downcast_ref::<Box<dyn Fn(&mut S, &str)>>() {
            handler(state, label);
            return true;
        }
    }
    false
}

/// 分发侧栏分组标题点击（`on_group`）。
pub(crate) fn call_sidebar_group<S: 'static>(node: &Node, state: &mut S, label: &str) -> bool {
    if let NodeKind::Sidebar {
        on_group: Some(any),
        ..
    } = &node.kind
    {
        if let Some(handler) = any.downcast_ref::<Box<dyn Fn(&mut S, &str)>>() {
            handler(state, label);
            return true;
        }
    }
    false
}

/// 分发页签点击（`on_pick`）。
pub(crate) fn call_tab<S: 'static>(node: &Node, state: &mut S, index: usize) -> bool {
    if let NodeKind::TabBar {
        on_pick: Some(any), ..
    } = &node.kind
    {
        if let Some(handler) = any.downcast_ref::<Box<dyn Fn(&mut S, usize)>>() {
            handler(state, index);
            return true;
        }
    }
    false
}
