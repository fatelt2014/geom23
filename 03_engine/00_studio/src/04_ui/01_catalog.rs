// 代码风格鸿蒙化
// USD 未涉及：ArkUI 组件目录（清单与 PascalCase 构造函数由同一张表生成）
//! 是什么：把 V2 `00_doc/知识库/arkui.md` 组件清单落成（V3 引擎 ``ui`` 模块，纯数据）
//!   `geom23_ui` 根路径的同名函数与可遍历的纯数据表 [`COMPONENT_CATALOG`]。
//! 参数和返回：每个组件函数返回 [`NodeHandle`]，可链式设置属性与 `.on_click`；
//!   `COMPONENT_CATALOG` 为 `(分类, 组件名, 中文名)` 三元组，供案例批量展示。
//! 一般用法：`use geom23_ui::{Checkbox, Gauge, XComponent};`。
//! 边界：这里只有平台无关的 ArkUI 风格声明；后端（ArkUI / 自研光栅）负责把
//!   `Widget::Component` 画成真实控件或语义占位，案例侧不认识后端类型。
#![allow(non_snake_case)]

/// 组件目录的分类顺序（与 `arkui.md` 章节一致；首项为常用交互控件页）。
pub const CATEGORIES: &[&str] = &[
    "基础组件",
    "容器组件",
    "绘制组件",
    "画布组件",
    "媒体与安全组件",
    "高级组件",
    "原子化服务组件",
];

/// 渲染控制语句清单（非组件，UI 构建语句）。
pub const RENDER_CONTROLS: &[(&str, &str)] = &[
    ("ForEach", "循环渲染"),
    ("LazyForEach", "懒加载循环渲染"),
    ("Repeat", "重复渲染（V2 状态管理）"),
];

/// geom23 自研组件分类名（不属于 `arkui.md` 的 148 个 ArkUI 组件）。
pub const OWN_CATEGORY: &str = "geom23 自研";

/// geom23 自研组件清单：`(分类, 组件名, 中文名)`。
///
/// 两个视口组件都声明同一个 [`crate::Viewport`] 槽位组件，按 [`crate::ViewportConfig`]
/// 配置维度（2D / 3D）与摆放方式（自适应视窗 / 固定大小和位置）。
/// UI 覆盖层只声明视口槽位、不画视口内容；视口像素在独立视口层里渲染，永远在覆盖层下面。
pub const OWN_COMPONENTS: &[(&str, &str, &str)] = &[
    (OWN_CATEGORY, "Viewport3D", "3D视口"),
    (OWN_CATEGORY, "Viewport2D", "2D视口"),
];

/// `arkui.md` 全部组件清单：`(分类, 组件名, 中文名)`，不含渲染控制语句。
pub const COMPONENT_CATALOG: &[(&str, &str, &str)] = &[
    ("基础组件", "Button", "按钮"),
    ("基础组件", "Image", "图片"),
    ("基础组件", "Slider", "滑动条"),
    ("基础组件", "Text", "文本"),
    ("容器组件", "Column", "纵向布局"),
    ("容器组件", "Panel", "面板"),
    ("容器组件", "Row", "横向布局"),
    ("容器组件", "Scroll", "滚动容器"),
    ("基础组件", "Blank", "空白占位"),
    ("基础组件", "CalendarPicker", "日历选择器"),
    ("基础组件", "Checkbox", "复选框"),
    ("基础组件", "CheckboxGroup", "复选框组"),
    ("基础组件", "Component3D", "3D 模型组件"),
    ("基础组件", "ContainerSpan", "文本内嵌容器片段"),
    ("基础组件", "DataPanel", "数据面板（统计图表）"),
    ("基础组件", "DatePicker", "日期选择器"),
    ("基础组件", "Divider", "分割线"),
    ("基础组件", "Gauge", "仪表盘"),
    ("基础组件", "ImageAnimator", "帧动画图片"),
    ("基础组件", "ImageSpan", "文本内嵌图片片段"),
    ("基础组件", "LoadingProgress", "加载指示器"),
    ("基础组件", "Marquee", "跑马灯"),
    ("基础组件", "Menu", "菜单"),
    ("基础组件", "MenuItem", "菜单项"),
    ("基础组件", "MenuItemGroup", "菜单项分组"),
    ("基础组件", "NavDestination", "导航目的页"),
    ("基础组件", "Navigation", "导航容器（路由栈）"),
    ("基础组件", "NavRouter", "导航路由器"),
    ("基础组件", "NodeContainer", "自定义节点容器"),
    ("基础组件", "PatternLock", "图案密码锁"),
    ("基础组件", "Progress", "进度条"),
    ("基础组件", "QRCode", "二维码"),
    ("基础组件", "Radio", "单选框"),
    ("基础组件", "Rating", "评分条"),
    ("基础组件", "RichEditor", "富文本编辑器"),
    ("基础组件", "RichText", "富文本显示"),
    ("基础组件", "ScrollBar", "滚动条"),
    ("基础组件", "Search", "搜索框"),
    ("基础组件", "Select", "下拉选择器"),
    ("基础组件", "Span", "文本片段"),
    ("基础组件", "Stepper", "步骤器"),
    ("基础组件", "StepperItem", "步骤项"),
    ("基础组件", "SymbolGlyph", "系统符号图标"),
    ("基础组件", "SymbolSpan", "文本内嵌符号片段"),
    ("基础组件", "TextArea", "多行文本输入"),
    ("基础组件", "TextClock", "文本时钟"),
    ("基础组件", "TextInput", "单行文本输入"),
    ("基础组件", "TextPicker", "文本选择器"),
    ("基础组件", "TextTimer", "文本计时器"),
    ("基础组件", "TimePicker", "时间选择器"),
    ("基础组件", "Toggle", "开关"),
    ("基础组件", "ToolbarItem", "工具栏项"),
    ("基础组件", "XComponent", "原生表面承载组件"),
    ("基础组件", "ArcScrollBar", "弧形滚动条（穿戴）"),
    ("容器组件", "AlphabetIndexer", "字母索引条"),
    ("容器组件", "ArcAlphabetIndexer", "弧形字母索引条"),
    ("容器组件", "ArcList", "弧形列表"),
    ("容器组件", "ArcListItem", "弧形列表项"),
    ("容器组件", "ArcSwiper", "弧形轮播"),
    ("容器组件", "Badge", "角标"),
    ("容器组件", "ColumnSplit", "纵向分栏"),
    ("容器组件", "ContainerReader", "容器内容读取器"),
    ("容器组件", "DynamicLayout", "动态布局容器"),
    (
        "容器组件",
        "EmbeddedComponent",
        "嵌入式组件（嵌入其他 Ability）",
    ),
    ("容器组件", "Flex", "弹性布局"),
    ("容器组件", "FlowItem", "瀑布流项"),
    ("容器组件", "FolderStack", "折叠屏堆叠容器"),
    ("容器组件", "FormLink", "卡片交互链接"),
    ("容器组件", "Grid", "网格"),
    ("容器组件", "GridItem", "网格项"),
    ("容器组件", "GridContainer", "栅格容器"),
    ("容器组件", "GridRow", "栅格行"),
    ("容器组件", "GridCol", "栅格列"),
    ("容器组件", "Hyperlink", "超链接"),
    ("容器组件", "LazyColumnLayout", "懒加载纵向布局"),
    ("容器组件", "LazyVGridLayout", "懒加载纵向网格"),
    ("容器组件", "LazyVWaterFlowLayout", "懒加载纵向瀑布流"),
    ("容器组件", "List", "列表"),
    ("容器组件", "ListItem", "列表项"),
    ("容器组件", "ListItemGroup", "列表项分组"),
    ("容器组件", "Navigator", "页面导航容器"),
    ("容器组件", "Refresh", "下拉刷新"),
    ("容器组件", "RelativeContainer", "相对布局"),
    ("容器组件", "RowSplit", "横向分栏"),
    ("容器组件", "SideBarContainer", "侧边栏容器"),
    ("容器组件", "Stack", "堆叠容器"),
    ("容器组件", "Swiper", "轮播容器"),
    ("容器组件", "Tabs", "页签"),
    ("容器组件", "TabContent", "页签内容"),
    ("容器组件", "WaterFlow", "瀑布流容器"),
    ("容器组件", "WithEnv", "环境变量监听容器"),
    ("容器组件", "WithTheme", "主题作用域容器"),
    ("容器组件", "ContentSlot", "Native C-API 子节点占位容器"),
    ("绘制组件", "Shape", "绘制形状基类"),
    ("绘制组件", "Circle", "圆形"),
    ("绘制组件", "Ellipse", "椭圆"),
    ("绘制组件", "Line", "直线"),
    ("绘制组件", "Path", "路径"),
    ("绘制组件", "Polygon", "多边形"),
    ("绘制组件", "Polyline", "折线"),
    ("绘制组件", "Rect", "矩形"),
    ("画布组件", "Canvas", "画布"),
    ("画布组件", "OffscreenCanvas", "离屏画布"),
    ("媒体与安全组件", "Video", "视频"),
    ("媒体与安全组件", "PasteButton", "粘贴按钮（安全控件）"),
    ("媒体与安全组件", "SaveButton", "保存按钮（安全控件）"),
    ("高级组件", "ArcButton", "弧形按钮"),
    ("高级组件", "ArcSlider", "弧形滑块"),
    ("高级组件", "Chip", "标签片"),
    ("高级组件", "ChipGroup", "标签片组"),
    ("高级组件", "ComposeListItem", "组合列表项"),
    ("高级组件", "ComposeTitleBar", "组合标题栏"),
    ("高级组件", "Counter", "计数器"),
    ("高级组件", "CounterV2", "计数器（V2 状态管理）"),
    ("高级组件", "Dialog", "对话框"),
    ("高级组件", "DialogV2", "对话框（V2）"),
    ("高级组件", "DownloadFileButton", "下载文件按钮"),
    ("高级组件", "EditableTitleBar", "可编辑标题栏"),
    ("高级组件", "ExceptionPrompt", "异常提示"),
    ("高级组件", "Filter", "筛选器"),
    ("高级组件", "FoldSplitContainer", "折叠屏分栏容器"),
    ("高级组件", "FullScreenLaunchComponent", "全屏拉起组件"),
    ("高级组件", "GridObjectSortComponent", "网格对象排序组件"),
    ("高级组件", "MultiNavigation", "多导航容器"),
    ("高级组件", "Popup", "气泡弹窗"),
    ("高级组件", "PopupV2", "气泡弹窗（V2）"),
    ("高级组件", "ProgressButton", "进度按钮"),
    ("高级组件", "ProgressButtonV2", "进度按钮（V2）"),
    ("高级组件", "SegmentButton", "分段按钮"),
    ("高级组件", "SegmentButtonV2", "分段按钮（V2）"),
    ("高级组件", "SelectTitleBar", "选择标题栏"),
    ("高级组件", "SelectionMenu", "选择菜单"),
    ("高级组件", "SplitLayout", "分栏布局"),
    ("高级组件", "SubHeader", "二级标题栏"),
    ("高级组件", "SubHeaderV2", "二级标题栏（V2）"),
    ("高级组件", "SwipeRefresher", "滑动刷新组件"),
    ("高级组件", "TabTitleBar", "页签标题栏"),
    ("高级组件", "ToolBar", "工具栏"),
    ("高级组件", "ToolBarV2", "工具栏（V2）"),
    ("高级组件", "TreeView", "树形视图"),
    ("高级组件", "FormMenu", "表单菜单"),
    (
        "原子化服务组件",
        "AtomicServiceNavigation",
        "原子化服务导航",
    ),
    ("原子化服务组件", "AtomicServiceSearch", "原子化服务搜索"),
    ("原子化服务组件", "AtomicServiceTabs", "原子化服务页签"),
    ("原子化服务组件", "AtomicServiceWeb", "原子化服务 Web"),
    (
        "原子化服务组件",
        "HalfScreenLaunchComponent",
        "半屏拉起组件",
    ),
    ("原子化服务组件", "InterstitialDialogAction", "插页弹窗"),
    ("原子化服务组件", "NavPushPathHelper", "导航路径推送辅助"),
];

/// 侧边栏树的一项（迁自 V2 `02_engine/ui/src/components/09_own/sidebar.rs`）：`text` 是这一行上屏的原文，
/// `children` 是它的下一级，`count` 是「标题后补不补（下一级条数）」——每一层各管各的。
///
/// 三个构造函数就是全部写法：`row` 单行、`group` 带下级且统计条数、`groupPlain` 带下级不统计。
#[derive(Clone, Copy, Debug)]
pub struct TreeItem {
    /// 这一行上屏的原文（原样显示，不做任何改写）。
    pub text: &'static str,
    /// 下一级（空 = 单行）。
    pub children: &'static [TreeItem],
    /// 标题后是否补「（下一级条数）」。
    pub count: bool,
}

impl TreeItem {
    /// 单行：点了回传原文。
    #[must_use]
    pub const fn row(text: &'static str) -> Self {
        Self {
            text,
            children: &[],
            count: false,
        }
    }

    /// 分组：带下一级，标题后补「（下一级条数）」。
    #[must_use]
    pub const fn group(text: &'static str, children: &'static [TreeItem]) -> Self {
        Self {
            text,
            children,
            count: true,
        }
    }

    /// 分组：带下一级，标题后**不**补条数。
    #[must_use]
    pub const fn groupPlain(text: &'static str, children: &'static [TreeItem]) -> Self {
        Self {
            text,
            children,
            count: false,
        }
    }
}
