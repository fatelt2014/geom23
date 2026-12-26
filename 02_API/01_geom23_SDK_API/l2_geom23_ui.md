# l2_geom23_ui API

模块 32 个 / 函数 286 个 / 类型 72 个 / 常量 36 个 / 再导出 2 个；✅️完成 396 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l2_geom23_ui::error`](#l2_geom23_uierror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l2_geom23_ui::geom`](#l2_geom23_uigeom) | 25 | 25 | 0 | 5 | 17 | 2 | 1 |
| [`l2_geom23_ui::id`](#l2_geom23_uiid) | 7 | 7 | 0 | 2 | 5 | 0 | 0 |
| [`l2_geom23_ui::attr`](#l2_geom23_uiattr) | 17 | 17 | 0 | 2 | 15 | 0 | 0 |
| [`l2_geom23_ui::lifecycle`](#l2_geom23_uilifecycle) | 16 | 16 | 0 | 3 | 13 | 0 | 0 |
| [`l2_geom23_ui::tree`](#l2_geom23_uitree) | 31 | 31 | 0 | 4 | 27 | 0 | 0 |
| [`l2_geom23_ui::state`](#l2_geom23_uistate) | 34 | 34 | 0 | 7 | 27 | 0 | 0 |
| [`l2_geom23_ui::dirty`](#l2_geom23_uidirty) | 9 | 9 | 0 | 1 | 8 | 0 | 0 |
| [`l2_geom23_ui::storage`](#l2_geom23_uistorage) | 13 | 13 | 0 | 2 | 11 | 0 | 0 |
| [`l2_geom23_ui::flow`](#l2_geom23_uiflow) | 9 | 9 | 0 | 5 | 3 | 1 | 0 |
| [`l2_geom23_ui::measure`](#l2_geom23_uimeasure) | 15 | 15 | 0 | 3 | 11 | 1 | 0 |
| [`l2_geom23_ui::place`](#l2_geom23_uiplace) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l2_geom23_ui::dispatch`](#l2_geom23_uidispatch) | 10 | 10 | 0 | 3 | 7 | 0 | 0 |
| [`l2_geom23_ui::focus`](#l2_geom23_uifocus) | 12 | 12 | 0 | 1 | 11 | 0 | 0 |
| [`l2_geom23_ui::recognize`](#l2_geom23_uirecognize) | 20 | 20 | 0 | 7 | 13 | 0 | 0 |
| [`l2_geom23_ui::arbitrate`](#l2_geom23_uiarbitrate) | 11 | 11 | 0 | 3 | 8 | 0 | 0 |
| [`l2_geom23_ui::op`](#l2_geom23_uiop) | 5 | 5 | 0 | 3 | 2 | 0 | 0 |
| [`l2_geom23_ui::display_list`](#l2_geom23_uidisplay_list) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l2_geom23_ui::record`](#l2_geom23_uirecord) | 15 | 15 | 0 | 2 | 12 | 1 | 0 |
| [`l2_geom23_ui::image_source`](#l2_geom23_uiimage_source) | 13 | 13 | 0 | 1 | 12 | 0 | 0 |
| [`l2_geom23_ui::transition`](#l2_geom23_uitransition) | 10 | 10 | 0 | 2 | 7 | 1 | 0 |
| [`l2_geom23_ui::tween`](#l2_geom23_uitween) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l2_geom23_ui::lazy`](#l2_geom23_uilazy) | 7 | 7 | 0 | 1 | 6 | 0 | 0 |
| [`l2_geom23_ui::text`](#l2_geom23_uitext) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l2_geom23_ui::button`](#l2_geom23_uibutton) | 6 | 6 | 0 | 1 | 4 | 1 | 0 |
| [`l2_geom23_ui::image`](#l2_geom23_uiimage) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l2_geom23_ui::text_input`](#l2_geom23_uitext_input) | 7 | 7 | 0 | 1 | 5 | 1 | 0 |
| [`l2_geom23_ui::scroll`](#l2_geom23_uiscroll) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l2_geom23_ui::list`](#l2_geom23_uilist) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l2_geom23_ui::grid`](#l2_geom23_uigrid) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l2_geom23_ui::stage`](#l2_geom23_uistage) | 6 | 6 | 0 | 0 | 1 | 4 | 1 |
| [`l2_geom23_ui::antd`](#l2_geom23_uiantd) | 54 | 54 | 0 | 3 | 27 | 24 | 0 |

## `l2_geom23_ui::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum UiError
```
成员：`MissingNode`, `NotAContainer`, `Unsupported`
✅️完成 · 界面层内部错误。

```rust
type UiResult<T> = core::result::Result<T, UiError>
```
✅️完成 · 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 实现库对外用独立别名，crate 内才简写成 `Result`）。

## `l2_geom23_ui::geom`

文件：`src/00_base/02_geom.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 5 / 函数 17 / 常量 2 / 再导出 1）

```rust
struct Size
```
成员：`width`, `height`
✅️完成 · 一个尺寸，逻辑单位。

```rust
const ZERO: Self = Self { width: 0.0, height: 0.0, }
```
✅️完成 · 零尺寸。

```rust
Size::new(width: f32, height: f32) -> Self
```
✅️完成 · 由宽高构造。

```rust
Size::is_empty(&self) -> bool
```
✅️完成 · 任一维不为正即为空（与 ArkUI 的 `isEmpty` 同口径）。

```rust
struct Rect
```
成员：`x`, `y`, `w`, `h`
✅️完成 · 轴对齐矩形（逻辑点，左上原点、Y 向下）。

```rust
Rect::new(x: f32, y: f32, w: f32, h: f32) -> Self
```
✅️完成 · 建矩形。

```rust
Rect::contains(&self, px: f32, py: f32) -> bool
```
✅️完成 · 点是否落在矩形里（左闭右开）。

```rust
Rect::intersect(&self, other: &Self) -> Self
```
✅️完成 · 两矩形的交（空则宽 / 高为 0）；交叠计算转发 `geom23_math::vec2::intersect_rect`。

```rust
Rect::right(&self) -> f32
```
✅️完成 · 右下角 x（`x + w`）。

```rust
Rect::bottom(&self) -> f32
```
✅️完成 · 右下角 y（`y + h`）。

```rust
struct SizeConstraint
```
成员：`min`, `max`
✅️完成 · 父给的尺寸限制（ArkUI 的约束盒：父给可用范围，子决定实际大小，`ui.md` §7）。

```rust
const UNBOUNDED: Self = Self { min: Size::ZERO, max: Size::new(f32::INFINITY, f32::INFINITY), }
```
✅️完成 · 无限制。

```rust
SizeConstraint::tight(size: Size) -> Self
```
✅️完成 · 紧约束：最小等于最大（父已把尺寸定死，例如 `width(100%)` 的格子）。

```rust
SizeConstraint::loose(max: Size) -> Self
```
✅️完成 · 松约束：最小为零、上限给定（`Row` / `Column` 量一个子组件时用它）。

```rust
SizeConstraint::constrain(&self, size: Size) -> Size
```
✅️完成 · 把测量结果夹到 `[min, max]`；`max < min` 时以 `min` 为准（ArkUI 同）。

```rust
SizeConstraint::shrink(&self, insets: Insets) -> Self
```
✅️完成 · 去掉四边内缩后剩下的可用上限（容器的子组件按它量）。

```rust
pub use geom23_contracts::window::Insets;
```
✅️完成 · 四边内缩量，`padding` 与 `margin` 共用，逻辑单位。  一名词一处定义（2026-12-25 裁定）：直接再导出契约 [`geom23_contracts::window::Insets`]（f32），本层不再私写一份； 布局常用的 `all` / `horizontal` / `vertical` 由 [`InsetsLayoutExt`] 补齐。

```rust
trait InsetsLayoutExt
```
✅️完成 · 布局计算常用的内缩量构造与合计。  契约 `window::Insets` 只带 `ZERO`，且契约类型不能在本层添加固有 impl， 故布局方法收在扩展 trait；使用方需 `use crate::geom::InsetsLayoutExt`。

```rust
InsetsLayoutExt::all(value: f32) -> Self
```
✅️完成 · 四边同值。

```rust
InsetsLayoutExt::horizontal(&self) -> f32
```
✅️完成 · 水平合计（左 + 右）。

```rust
InsetsLayoutExt::vertical(&self) -> f32
```
✅️完成 · 垂直合计（上 + 下）。

```rust
enum Axis
```
成员：`Horizontal`, `Vertical`
✅️完成 · 主轴方向（`Row` 横、`Column` 竖，`ui.md` §7）。

```rust
Axis::cross(self) -> Self
```
✅️完成 · 换另一根轴。

```rust
Axis::main_of(self, size: Size) -> f32
```
✅️完成 · 取 `Size` 上沿本轴的 extent。

```rust
Axis::cross_of(self, size: Size) -> f32
```
✅️完成 · 取 `Size` 上沿交叉轴的 extent。

## `l2_geom23_ui::id`

文件：`src/01_component/01_id.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 2 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct NodeId(u64)
```
✅️完成 · 组件节点号（`ui.md` §5 `component` 的标识部分）。  节点号在树内唯一、删除后不复用：绘制列表、刷新位图、命中结果都用它对齐身份， 复用会让「上一帧的待刷新集合」误伤新节点。 组件节点号。

```rust
NodeId::new(raw: u64) -> Self
```
✅️完成 · 由裸值构造。只在存档回放与测试里直接用，树内一律由 [`IdGen`] 分配。

```rust
NodeId::raw(self) -> u64
```
✅️完成 · 裸值，用于位图下标（[`crate::dirty::RefreshSet`]）。

```rust
struct IdGen
```
✅️完成 · 节点号分配器：单调递增，不回收。

```rust
IdGen::new() -> Self
```
✅️完成 · 空分配器。

```rust
IdGen::next_id(&mut self) -> NodeId
```
✅️完成 · 取下一个号。

```rust
IdGen::allocated(&self) -> u64
```
✅️完成 · 已分配的个数。

## `l2_geom23_ui::attr`

文件：`src/01_component/02_attr.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 2 / 函数 15 / 常量 0 / 再导出 0）

```rust
struct Border
```
成员：`width`, `color`
✅️完成 · 边框。

```rust
Border::new(width: f32, color: Color4) -> Self
```
✅️完成 · 构造。

```rust
struct CommonAttrs
```
成员：`width`, `height`, `margin`, `padding`, `background`, `border`, `radius`, `opacity`, `offset`, `scale`, `rotate_deg`, `clip`, `visible`, `role`
✅️完成 · 组件通用属性：ArkUI 里每个组件都有的那一组 `.width()` / `.padding()` / `.borderRadius()`。

```rust
CommonAttrs::with_size(mut self, width: Option<f32>, height: Option<f32>) -> Self
```
✅️完成 · 设显式宽高（`None` 表示交给内容与约束）。

```rust
CommonAttrs::with_padding(mut self, padding: Insets) -> Self
```
✅️完成 · 设内边距。

```rust
CommonAttrs::with_margin(mut self, margin: Insets) -> Self
```
✅️完成 · 设外边距。

```rust
CommonAttrs::with_background(mut self, color: Color4) -> Self
```
✅️完成 · 设背景色。

```rust
CommonAttrs::with_border(mut self, border: Border) -> Self
```
✅️完成 · 设边框。

```rust
CommonAttrs::with_radius(mut self, radius: f32) -> Self
```
✅️完成 · 设圆角。

```rust
CommonAttrs::with_opacity(mut self, opacity: f32) -> Self
```
✅️完成 · 设不透明度。

```rust
CommonAttrs::with_clip(mut self, clip: bool) -> Self
```
✅️完成 · 设裁剪。

```rust
CommonAttrs::with_visible(mut self, visible: bool) -> Self
```
✅️完成 · 设可见性（`false` 即不出指令、不参与命中）。  组件有「不显示」态（`Badge` 计数 0、`Skeleton` 非加载、`Loading` 停转）时用本方法， 不要在调用侧写字面量 `CommonAttrs { visible: false, ..attrs }`——那会把其余属性 静默重置为默认值。

```rust
CommonAttrs::with_offset(mut self, offset: (f32, f32)) -> Self
```
✅️完成 · 设相对父给位置的偏移。

```rust
CommonAttrs::with_scale(mut self, scale: f32) -> Self
```
✅️完成 · 设缩放倍数（`1.0` 原尺寸）。

```rust
CommonAttrs::with_rotate_deg(mut self, rotate_deg: f32) -> Self
```
✅️完成 · 设旋转角（角度制，绕组件中心）。

```rust
CommonAttrs::with_role(mut self, role: &'static str) -> Self
```
✅️完成 · 设语义身份（容器用；叶子走 `NodeKind::Custom`）。  例子：`Layout` 的页头写 `with_role("ant:layout-header")`，渲染与拾取都不必再猜 「这个 `Row` 到底是页头还是随便一排」。

```rust
CommonAttrs::resolve(&self, intrinsic: Size, constraint: SizeConstraint) -> Size
```
✅️完成 · 最终尺寸：显式宽高优先，其余走约束（`ui.md` §7「先测量、后排布」的第二半）。

## `l2_geom23_ui::lifecycle`

文件：`src/01_component/03_lifecycle.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 3 / 函数 13 / 常量 0 / 再导出 0）

```rust
enum LifecycleEvent
```
成员：`Appear`, `Disappear`, `Foreground`, `Background`
✅️完成 · 生命周期事件。

```rust
LifecycleEvent::arkui_name(self) -> &'static str
```
✅️完成 · 对应的 ArkUI 回调名，用于文档与并排验收时逐条对照（`ui.md` §15-2）。

```rust
LifecycleEvent::is_entering(self) -> bool
```
✅️完成 · 是否「上屏前」的事件（`Appear` / `Foreground`），派发方可以据此决定要不要先排布。

```rust
trait Lifecycle
```
✅️完成 · 组件侧接生命周期回调。  默认空实现：只关心其中一两个事件的组件不必写全部四个。

```rust
Lifecycle::on_lifecycle(&mut self, _event: LifecycleEvent)
```
✅️完成 · 收到一条生命周期事件；默认不做事，只关心部分事件的组件覆写这里。

```rust
struct LifecycleDispatcher
```
✅️完成 · 生命周期派发器：按组件树挂载关系把事件送到各组件的 [`Lifecycle`] 回调。  回调按节点号登记；`sync` 负责根据树集合变化派发 `Appear` / `Disappear`， `dispatch` 负责前后台等全局事件。派发顺序稳定：挂载按前序（父先子后）， 卸载按逆序（子先父后）。

```rust
LifecycleDispatcher::new() -> Self
```
✅️完成 · 新建空派发器。

```rust
LifecycleDispatcher::attach(&mut self, node: NodeId, handler: Box<dyn Lifecycle>)
```
✅️完成 · 为组件登记生命周期回调；重复登记会替换旧回调。  节点是否已挂载由下一次 [`Self::sync`] 与组件树对账决定。

```rust
LifecycleDispatcher::detach(&mut self, node: NodeId) -> bool
```
✅️完成 · 移除某组件的回调（不再收到后续事件）。

```rust
LifecycleDispatcher::contains(&self, node: NodeId) -> bool
```
✅️完成 · 是否登记了该组件的回调。

```rust
LifecycleDispatcher::handler_count(&self) -> usize
```
✅️完成 · 已登记回调数。

```rust
LifecycleDispatcher::live_count(&self) -> usize
```
✅️完成 · 已与组件树对账的存活节点数。

```rust
LifecycleDispatcher::sync(&mut self, tree: &ComponentTree) -> Vec<(NodeId, LifecycleEvent)>
```
✅️完成 · 与组件树对账并派发挂载 / 卸载事件。  返回本次实际派发的事件清单（按派发顺序）：先按旧存活顺序的逆序给出 `Disappear`，再按当前树前序给出 `Appear`。没有登记回调的节点只更新存活表， 不产生事件；已摘掉节点的回调在派发 `Disappear` 后回收。

```rust
LifecycleDispatcher::dispatch(&mut self, tree: &ComponentTree, event: LifecycleEvent) -> usize
```
✅️完成 · 向当前树里的存活节点派发一条全局事件（如前后台切换），返回送达的回调数。  按树前序派发；只送给登记过回调且已存活的节点（[`Self::sync`] 前存活表为空）。

```rust
LifecycleDispatcher::foreground(&mut self, tree: &ComponentTree) -> usize
```
✅️完成 · 向当前存活组件派发 `Foreground`（`onPageShow`）。

```rust
LifecycleDispatcher::background(&mut self, tree: &ComponentTree) -> usize
```
✅️完成 · 向当前存活组件派发 `Background`（`onPageHide`）。

## `l2_geom23_ui::tree`

文件：`src/01_component/04_tree.rs` · 共 31 条（✅️完成 31 / ❌️骨架 0；类型 4 / 函数 27 / 常量 0 / 再导出 0）

```rust
enum NodeKind
```
成员：`Column`, `Row`, `Stack`, `Flex`, `Grid`, `List`, `Scroll`, `Text`, `Button`, `Image`, `TextInput`, `Custom`
✅️完成 · 组件种类，名称与嵌套规则照 ArkUI（`ui.md` §6.1）。

```rust
NodeKind::is_container(self) -> bool
```
✅️完成 · 是否容器：能挂子组件。

```rust
NodeKind::is_leaf(self) -> bool
```
✅️完成 · 是否叶子：自带内容、不挂子组件。

```rust
NodeKind::has_text(self) -> bool
```
✅️完成 · 是否文字类（文字、按钮、输入框都排一段文字）。

```rust
NodeKind::tag(self) -> &'static str
```
✅️完成 · 标签，用于绘制分派、命中与调试输出（与 `LayerContent::tag` 同口径）。

```rust
NodeKind::axis(self) -> Option<Axis>
```
✅️完成 · 排布主轴；`Stack` / `Flex` / `Grid` 这类没有单一主轴的返回 `None`。

```rust
struct TextRun
```
成员：`text`, `style`, `color`
✅️完成 · 一段文字与它的样式：文字尺寸由 `geom23_text` 排，本层只带样式 （`00_doc/00_契约.md` §6 `text::TextStyle`）。  文字色也在这里（裁定 2026-12-25）：`color` 是**文字自己的**颜色，`None` 表示沿用主题 `ColorRole::TextPrimary`。主按钮白字、链接强调色、次级文字都靠它落到指令上——颜色属状态， 必须在树上；不让调用方另存一张 `NodeId → Color4` 表（那会与树、导出、命中脱节）。

```rust
TextRun::new(text: impl Into<String>, style: TextStyle) -> Self
```
✅️完成 · 构造（不带颜色，按主题 `TextPrimary` 上色）。

```rust
TextRun::with_color(mut self, color: Color4) -> Self
```
✅️完成 · 指定文字色。

```rust
struct UiNode
```
成员：`id`, `kind`, `attrs`, `layout`, `text`, `image`, `parent`, `children`
✅️完成 · 一个组件节点。

```rust
UiNode::tag(&self) -> &'static str
```
✅️完成 · 组件种类标签。

```rust
UiNode::background(&self) -> Option<Color4>
```
✅️完成 · 背景色（没有就是 `None`，绘制阶段不画）。

```rust
UiNode::border(&self) -> Option<Border>
```
✅️完成 · 边框（没有就是 `None`）。

```rust
struct ComponentTree
```
✅️完成 · 组件树。  一个文档 / 页面一棵树；多窗口就是多棵树，互不共享节点号（各自一个 [`IdGen`]）。

```rust
ComponentTree::new() -> Self
```
✅️完成 · 空树。

```rust
ComponentTree::insert(&mut self, parent: Option<NodeId>, kind: NodeKind) -> Result<NodeId>
```
✅️完成 · 挂一个只有默认属性的组件。

```rust
ComponentTree::insert_with( &mut self, parent: Option<NodeId>, kind: NodeKind, attrs: CommonAttrs, layout: LayoutSpec, text: Option<TextRun>, ) -> Result<NodeId>
```
✅️完成 · 挂一个带属性、排布参数与文字的组件。

```rust
ComponentTree::node(&self, id: NodeId) -> Option<&UiNode>
```
✅️完成 · 取节点。

```rust
ComponentTree::node_mut(&mut self, id: NodeId) -> Option<&mut UiNode>
```
✅️完成 · 取节点（可变）。

```rust
ComponentTree::contains(&self, id: NodeId) -> bool
```
✅️完成 · 节点是否还在树上。

```rust
ComponentTree::update_attrs(&mut self, id: NodeId, apply: impl FnOnce(&mut CommonAttrs)) -> bool
```
✅️完成 · 改视觉属性；节点不存在返回 `false`。

```rust
ComponentTree::update_layout(&mut self, id: NodeId, apply: impl FnOnce(&mut LayoutSpec)) -> bool
```
✅️完成 · 改排布参数；节点不存在返回 `false`。

```rust
ComponentTree::update_text(&mut self, id: NodeId, run: Option<TextRun>) -> bool
```
✅️完成 · 改文字内容；节点不存在返回 `false`。

```rust
ComponentTree::update_image(&mut self, id: NodeId, image: Option<ImageRef>) -> bool
```
✅️完成 · 改图片句柄；节点不存在返回 `false`。

```rust
ComponentTree::remove(&mut self, id: NodeId) -> bool
```
✅️完成 · 删除一个节点连同整棵子树；节点不存在返回 `false`。

```rust
ComponentTree::len(&self) -> usize
```
✅️完成 · 存活节点数。

```rust
ComponentTree::is_empty(&self) -> bool
```
✅️完成 · 是否空树。

```rust
ComponentTree::roots(&self) -> &[NodeId]
```
✅️完成 · 根节点，声明顺序。

```rust
ComponentTree::children(&self, id: NodeId) -> Option<&[NodeId]>
```
✅️完成 · 子节点，声明顺序。

```rust
ComponentTree::parent(&self, id: NodeId) -> Option<NodeId>
```
✅️完成 · 父节点。

```rust
ComponentTree::walk(&self, root: NodeId, visit: &mut impl FnMut(&UiNode))
```
✅️完成 · 前序遍历（先父后子，子按声明顺序）。绘制顺序与焦点链都按它。

## `l2_geom23_ui::state`

文件：`src/02_state/01_state.rs` · 共 34 条（✅️完成 34 / ❌️骨架 0；类型 7 / 函数 27 / 常量 0 / 再导出 0）

```rust
struct State<T>
```
✅️完成 · `@State`：页面内状态，本组件内修改，关联界面自动刷新。

```rust
State::new(value: T) -> Self
```
✅️完成 · 由初值构造。

```rust
State::get(&self) -> &T
```
✅️完成 · 只读访问。

```rust
State::set(&mut self, value: T) -> bool
```
✅️完成 · 改写；值真的变了才返回 `true` 并累加 revision。

```rust
State::revision(&self) -> u64
```
✅️完成 · 变化次数。

```rust
struct Prop<T>
```
✅️完成 · `@Prop`：父传子，子组件内可本地修改，但不同步回父。

```rust
Prop::new(value: T) -> Self
```
✅️完成 · 由父给的值构造。

```rust
Prop::get(&self) -> &T
```
✅️完成 · 只读访问。

```rust
Prop::set(&mut self, value: T)
```
✅️完成 · 本地修改；父组件下一帧传新值时会被覆盖（单向传值的定义）。

```rust
Prop::into_inner(self) -> T
```
✅️完成 · 取出所有权，转交下一层。

```rust
struct Link<T>
```
✅️完成 · `@Link`：父子共享同一份数据，任一方向改动都算一次变更。  一次 `new` 之后用 [`Link::bind`] 给子组件，父子拿到的是同一个单元。

```rust
Link::new(value: T) -> Self
```
✅️完成 · 由初值构造。

```rust
Link::get(&self) -> T
```
✅️完成 · 读一份拷贝（`RefCell` 不能把借用借出去）。

```rust
Link::set(&self, value: T) -> bool
```
✅️完成 · 改写；值真的变了才返回 `true`。

```rust
Link::revision(&self) -> u64
```
✅️完成 · 变化次数，父子两边读到的是同一个计数。

```rust
Link::bind(&self) -> Self
```
✅️完成 · 给子组件的句柄：同一个共享单元，不是拷贝。

```rust
struct Provide<T>
```
✅️完成 · `@Provide`：祖先提供的数据，后代不必层层传递。

```rust
Provide::new(value: T) -> Self
```
✅️完成 · 由祖先构造。

```rust
Provide::get(&self) -> &T
```
✅️完成 · 只读访问。

```rust
Provide::consume(&self) -> Consume<T>
```
✅️完成 · 给后代一份 [`Consume`] 句柄。

```rust
struct Consume<T>
```
✅️完成 · `@Consume`：后代使用祖先提供的数据。

```rust
Consume::get(&self) -> &T
```
✅️完成 · 只读访问。

```rust
struct Observed<T>
```
✅️完成 · `@Observed`：对象内部字段变化也能触发刷新。

```rust
Observed::new(value: T) -> Self
```
✅️完成 · 由初值构造。

```rust
Observed::get(&self) -> &T
```
✅️完成 · 只读访问。

```rust
Observed::set(&mut self, value: T) -> bool
```
✅️完成 · 整体改写。

```rust
Observed::touch(&mut self)
```
✅️完成 · 字段被就地改动后由调用方上报一次：本层无法拦截字段写， 与 ArkUI `@Observed` 只观察一层属性的口径一致。

```rust
Observed::revision(&self) -> u64
```
✅️完成 · 变化次数。

```rust
struct ObjectLink<T>
```
✅️完成 · `@ObjectLink`：引用一个 [`Observed`] 对象。

```rust
ObjectLink::new(observed: Observed<T>) -> Self
```
✅️完成 · 接一个被观察对象。

```rust
ObjectLink::get(&self) -> T
```
✅️完成 · 读一份拷贝。

```rust
ObjectLink::set(&self, value: T) -> bool
```
✅️完成 · 整体改写；值真的变了才返回 `true`。

```rust
ObjectLink::touch(&self)
```
✅️完成 · 字段就地改动后上报一次。

```rust
ObjectLink::revision(&self) -> u64
```
✅️完成 · 变化次数。

## `l2_geom23_ui::dirty`

文件：`src/02_state/02_dirty.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 1 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct RefreshSet
```
✅️完成 · 待刷新组件集合。

```rust
RefreshSet::new() -> Self
```
✅️完成 · 空集合。

```rust
RefreshSet::mark(&mut self, id: NodeId) -> bool
```
✅️完成 · 记一个待刷新组件；本次新标脏返回 `true`（同帧重复标脏只算一次）。

```rust
RefreshSet::contains(&self, id: NodeId) -> bool
```
✅️完成 · 是否在待刷新集合里。

```rust
RefreshSet::len(&self) -> usize
```
✅️完成 · 去重后的组件数。

```rust
RefreshSet::is_empty(&self) -> bool
```
✅️完成 · 是否没有待刷新组件。

```rust
RefreshSet::clear(&mut self)
```
✅️完成 · 清空。

```rust
RefreshSet::take(&mut self) -> Vec<NodeId>
```
✅️完成 · 取出并清空，按节点号升序（刷新顺序稳定，便于逐帧 diff 测试）。

```rust
RefreshSet::mark_frame(&self, frame: &mut DirtySet, bit: u8)
```
✅️完成 · 把「UI 有刷新」记到帧脏集合的某一位上，交给 kernel 决定本帧要跑哪些阶段。

## `l2_geom23_ui::storage`

文件：`src/02_state/03_storage.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 2 / 函数 11 / 常量 0 / 再导出 0）

```rust
enum StoredValue
```
成员：`Bool`, `Int`, `Float`, `Text`
✅️完成 · 一条应用级数据的值。

```rust
StoredValue::as_bool(&self) -> Option<bool>
```
✅️完成 · 取布尔值。

```rust
StoredValue::as_f64(&self) -> Option<f64>
```
✅️完成 · 取浮点值（整数也按浮点读）。

```rust
StoredValue::as_str(&self) -> Option<&str>
```
✅️完成 · 取文本值。

```rust
struct AppStorage
```
✅️完成 · 应用级共享表。

```rust
AppStorage::new() -> Self
```
✅️完成 · 空表。

```rust
AppStorage::get(&self, key: &str) -> Option<&StoredValue>
```
✅️完成 · 读一条。

```rust
AppStorage::set(&mut self, key: &str, value: StoredValue) -> bool
```
✅️完成 · 写一条；值真的变了才返回 `true` 并累加 revision。

```rust
AppStorage::remove(&mut self, key: &str) -> bool
```
✅️完成 · 删一条；键不存在返回 `false`。

```rust
AppStorage::keys(&self) -> impl Iterator<Item = &str>
```
✅️完成 · 所有键，字典序（`BTreeMap` 的顺序，跨帧稳定）。

```rust
AppStorage::revision(&self) -> u64
```
✅️完成 · 变化次数。

```rust
AppStorage::len(&self) -> usize
```
✅️完成 · 条数。

```rust
AppStorage::is_empty(&self) -> bool
```
✅️完成 · 是否空表。

## `l2_geom23_ui::flow`

文件：`src/03_layout/01_flow.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 5 / 函数 3 / 常量 1 / 再导出 0）

```rust
enum MainAxisAlign
```
成员：`Start`, `Center`, `End`, `SpaceBetween`, `SpaceAround`, `SpaceEvenly`
✅️完成 · 主轴对齐（ArkUI `justifyContent`）。

```rust
enum CrossAxisAlign
```
成员：`Start`, `Center`, `End`, `Stretch`
✅️完成 · 交叉轴对齐（ArkUI `alignItems` / `alignSelf`）。

```rust
struct FlexWeight(pub f32)
```
✅️完成 · 弹性分配权重（ArkUI `layoutWeight`）。  `NONE` 表示按内容尺寸、不参与剩余空间分配。

```rust
const NONE: Self = Self(0.0)
```
✅️完成 · 不参与弹性分配。

```rust
FlexWeight::new(weight: f32) -> Self
```
✅️完成 · 由权重值构造；负值按 0 处理（与 ArkUI 一致）。

```rust
FlexWeight::is_none(self) -> bool
```
✅️完成 · 是否按内容尺寸。

```rust
enum WrapMode
```
成员：`NoWrap`, `Wrap`
✅️完成 · 主轴换行（ArkUI `wrap`）。

```rust
struct LayoutSpec
```
成员：`main_align`, `cross_align`, `self_align`, `weight`, `wrap`, `spacing`, `columns`, `scroll_axis`, `scroll_offset`
✅️完成 · 一个组件的排布参数（`ui.md` §7）：容器看对齐与间距，子组件看权重与自身对齐。  与 [`crate::attr::CommonAttrs`] 分开：那边管视觉与内边距，这边管「在一行 / 一列里怎么摆」。

```rust
LayoutSpec::align_for_child(&self, child: &Self) -> CrossAxisAlign
```
✅️完成 · 子组件该用的交叉轴对齐（自己的 `self_align` 优先）。

## `l2_geom23_ui::measure`

文件：`src/03_layout/02_measure.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 3 / 函数 11 / 常量 1 / 再导出 0）

```rust
const FALLBACK_LINE_HEIGHT: f32 = 1.4
```
✅️完成 · 行高兜底倍率：样式的 `line_height` 为 0 时按「字号 × 本值」折算。

```rust
trait Measure
```
✅️完成 · 测量入口（`ui.md` §7）：按父给的限制算自身大小。

```rust
Measure::measure(&mut self, constraint: &SizeConstraint) -> Size
```
✅️完成 · 测量自身。

```rust
struct SizeCache
```
✅️完成 · 尺寸缓存，按节点号下标。  骨架期的失效粒度是「整枝」：约束变了就 [`SizeCache::invalidate`] 那一枝， 与 `ui.md` §7「只测量发生变化的分支」一致。

```rust
SizeCache::new() -> Self
```
✅️完成 · 空缓存。

```rust
SizeCache::get(&self, id: NodeId) -> Option<Size>
```
✅️完成 · 取某节点的测量结果。

```rust
SizeCache::set(&mut self, id: NodeId, size: Size)
```
✅️完成 · 记某节点的测量结果。

```rust
SizeCache::len(&self) -> usize
```
✅️完成 · 已缓存节点数。

```rust
SizeCache::is_empty(&self) -> bool
```
✅️完成 · 是否没有任何缓存。

```rust
SizeCache::clear(&mut self)
```
✅️完成 · 全清。

```rust
SizeCache::invalidate(&mut self, tree: &ComponentTree, root: NodeId)
```
✅️完成 · 作废一整枝（含 `root`）：父改尺寸、字体换了、文字改了都走它。

```rust
struct NodeMeasurer<'a>
```
✅️完成 · 以某棵子树为根的单点测量器：把「树 + 根 + 度量入口 + 缓存」包成 [`Measure`]。

```rust
NodeMeasurer::new( tree: &'a ComponentTree, root: NodeId, text: &'a dyn TextMeasure, cache: &'a mut SizeCache, ) -> Self
```
✅️完成 · 构造。

```rust
measure_node( tree: &ComponentTree, id: NodeId, constraint: SizeConstraint, text: &dyn TextMeasure, cache: &mut SizeCache, ) -> Size
```
✅️完成 · 量一个节点（命中缓存就直接夹约束返回）。  图片没有像素来源时按零固有尺寸兜底（显式宽高仍由 [`CommonAttrs::resolve`] 生效）； 需要按图片句柄取固有尺寸请用 [`measure_node_with_images`]。

```rust
measure_node_with_images( tree: &ComponentTree, id: NodeId, constraint: SizeConstraint, text: &dyn TextMeasure, cache: &mut SizeCache, images: &ImageStore, ) -> Size
```
✅️完成 · 带图片像素表的单点测量：`NodeKind::Image` 节点按句柄查 [`ImageStore`] 的宽高作固有尺寸。

## `l2_geom23_ui::place`

文件：`src/03_layout/03_place.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct Placement
```
成员：`id`, `rect`
✅️完成 · 一个组件的最终位置（逻辑单位、Y 向下，`00_doc/00_契约.md` §2.6）。

```rust
Placement::contains(&self, point: Point2D) -> bool
```
✅️完成 · 点是否落在本组件内（左闭右开，与 ArkUI 的命中口径一致）。

```rust
Placement::area(&self) -> f64
```
✅️完成 · 包围盒面积，用于命中时挑最上层的最小节点。

```rust
place_tree( tree: &ComponentTree, root: NodeId, origin: Point2D, size: Size, cache: &SizeCache, ) -> Vec<Placement>
```
✅️完成 · 排布一棵子树，返回前序位置表。  `origin` 是子树左上角在窗口客户区里的位置，`size` 是它在测量阶段定下的尺寸。

## `l2_geom23_ui::dispatch`

文件：`src/04_event/01_dispatch.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 3 / 函数 7 / 常量 0 / 再导出 0）

```rust
enum Dispatch
```
成员：`Handled`, `Unhandled`, `Missed`
✅️完成 · 下发结果。

```rust
trait UiHandler
```
✅️完成 · 组件侧接事件。  返回 `true` 表示已处理，冒泡到此为止；返回 `false` 继续向父组件传。

```rust
UiHandler::pointer(&mut self, node: NodeId, event: &PointerEvent) -> bool
```
✅️完成 · 指针事件。

```rust
UiHandler::key(&mut self, node: NodeId, event: &KeyEvent) -> bool
```
✅️完成 · 按键事件。

```rust
struct Dispatcher
```
✅️完成 · 事件分发器：记住当前悬停组件，负责「子优先 + 向上冒泡」。

```rust
Dispatcher::new() -> Self
```
✅️完成 · 新建。

```rust
Dispatcher::hover(&self) -> Option<NodeId>
```
✅️完成 · 当前悬停组件（鼠标 `Move` 落在谁身上）。

```rust
Dispatcher::pointer( &mut self, tree: &ComponentTree, target: Option<NodeId>, event: &PointerEvent, handler: &mut dyn UiHandler, ) -> Dispatch
```
✅️完成 · 指针事件下发：从命中组件开始逐级向父，直到有人处理。

```rust
Dispatcher::key( &mut self, tree: &ComponentTree, focus: Option<NodeId>, event: &KeyEvent, handler: &mut dyn UiHandler, ) -> Dispatch
```
✅️完成 · 键盘事件下发：从焦点组件开始逐级向父（焦点在子，快捷键常在祖先）。

```rust
hit_topmost( placements: &[crate::place::Placement], point: geom23_contracts::base::Point2D, ) -> Option<NodeId>
```
✅️完成 · 按位置找最上层命中的组件：位置表是前序（子在后、更靠上）， 所以从后往前找第一个包含该点的最小节点。

## `l2_geom23_ui::focus`

文件：`src/04_event/02_focus.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 1 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct FocusChain
```
✅️完成 · 声明序焦点链。

```rust
FocusChain::build(tree: &ComponentTree, root: NodeId) -> Self
```
✅️完成 · 按声明顺序收集可聚焦组件（前序）。

```rust
FocusChain::current(&self) -> Option<NodeId>
```
✅️完成 · 当前焦点组件。

```rust
FocusChain::order(&self) -> &[NodeId]
```
✅️完成 · 焦点链顺序（声明序）。

```rust
FocusChain::len(&self) -> usize
```
✅️完成 · 链上组件数。

```rust
FocusChain::is_empty(&self) -> bool
```
✅️完成 · 是否没有可聚焦组件。

```rust
FocusChain::focus(&mut self, id: NodeId) -> bool
```
✅️完成 · 直接聚焦某个组件；不在链上返回 `false`。

```rust
FocusChain::focus_next(&mut self) -> Option<NodeId>
```
✅️完成 · 下一个（Tab）；没有焦点时聚焦第一个。到头回绕。

```rust
FocusChain::focus_prev(&mut self) -> Option<NodeId>
```
✅️完成 · 上一个（Shift+Tab）；没有焦点时聚焦最后一个。到头回绕。

```rust
FocusChain::blur(&mut self)
```
✅️完成 · 失焦。

```rust
FocusChain::requests_keyboard(&self, tree: &ComponentTree) -> bool
```
✅️完成 · 当前焦点是不是输入框：是就该请求软键盘（五期接 `ime`）。

```rust
is_focusable(kind: NodeKind) -> bool
```
✅️完成 · 默认是否可聚焦（ArkUI 口径：输入框与按钮默认可聚焦）。

## `l2_geom23_ui::recognize`

文件：`src/05_gesture/01_recognize.rs` · 共 20 条（✅️完成 20 / ❌️骨架 0；类型 7 / 函数 13 / 常量 0 / 再导出 0）

```rust
struct GestureSample
```
成员：`pos`, `time`, `pointer_count`
✅️完成 · 一次采样：位置、时间、同时按下的手指数。

```rust
GestureSample::new(pos: Point2D, time: f64, pointer_count: u32) -> Self
```
✅️完成 · 构造。

```rust
enum GestureState
```
成员：`Possible`, `Recognized`, `Failed`, `Ended`
✅️完成 · 识别状态。

```rust
enum GestureKind
```
成员：`Tap`, `LongPress`, `Pan`, `Swipe`, `Pinch`
✅️完成 · 手势种类与参数。

```rust
GestureKind::is_supported(self) -> bool
```
✅️完成 · 骨架期是否已接通。

```rust
trait Recognizer
```
✅️完成 · 识别器。

```rust
Recognizer::kind(&self) -> GestureKind
```
✅️完成 · 自己的种类与参数。

```rust
Recognizer::state(&self) -> GestureState
```
✅️完成 · 当前状态。

```rust
Recognizer::down(&mut self, sample: &GestureSample)
```
✅️完成 · 一次按下。

```rust
Recognizer::moved(&mut self, sample: &GestureSample) -> GestureState
```
✅️完成 · 一次移动。

```rust
Recognizer::up(&mut self, sample: &GestureSample) -> GestureState
```
✅️完成 · 一次抬起。

```rust
struct TapRecognizer
```
✅️完成 · 点击识别：按下 → 抬起且位移没超过容差，就算一次点击。

```rust
TapRecognizer::new(count: u32) -> Self
```
✅️完成 · 按要求的连击次数构造；容差默认 8 逻辑单位（ArkUI 的手指点按抖动范围）。

```rust
TapRecognizer::with_tolerance(mut self, tolerance: f32) -> Self
```
✅️完成 · 改容差。

```rust
TapRecognizer::hits(&self) -> u32
```
✅️完成 · 已累计的点击数。

```rust
struct LongPressRecognizer
```
✅️完成 · 长按识别：按住超过 `hold` 秒就算成立。

```rust
LongPressRecognizer::new(hold: f64) -> Self
```
✅️完成 · 按最短按住时长（秒）构造；容差默认 8 逻辑单位。

```rust
LongPressRecognizer::with_tolerance(mut self, tolerance: f32) -> Self
```
✅️完成 · 改容差。

```rust
struct PanRecognizer
```
✅️完成 · 拖动识别：位移超过阈值开始跟手，抬起结束。

```rust
PanRecognizer::new(threshold: f32) -> Self
```
✅️完成 · 按位移阈值（逻辑单位）构造。

## `l2_geom23_ui::arbitrate`

文件：`src/05_gesture/02_arbitrate.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 3 / 函数 8 / 常量 0 / 再导出 0）

```rust
enum GestureRelation
```
成员：`Simultaneous`, `Serial`, `Exclusive`
✅️完成 · 多个手势之间的关系。

```rust
struct Reported
```
成员：`index`, `state`
✅️完成 · 一次仲裁回报：第几个识别器、处于什么状态。

```rust
struct GestureGroup
```
✅️完成 · 一组手势。

```rust
GestureGroup::new(relation: GestureRelation, recognizers: Vec<Box<dyn Recognizer>>) -> Self
```
✅️完成 · 由关系与识别器构造。

```rust
GestureGroup::relation(&self) -> GestureRelation
```
✅️完成 · 组内关系。

```rust
GestureGroup::len(&self) -> usize
```
✅️完成 · 识别器个数。

```rust
GestureGroup::is_empty(&self) -> bool
```
✅️完成 · 是否没有识别器。

```rust
GestureGroup::down(&mut self, sample: &GestureSample)
```
✅️完成 · 按下：每个识别器都要拿到起点，一个不落。

```rust
GestureGroup::moved(&mut self, sample: &GestureSample) -> Vec<Reported>
```
✅️完成 · 移动：按关系喂采样；互斥 / 串行在有人成立后就停。

```rust
GestureGroup::up(&mut self, sample: &GestureSample) -> Vec<Reported>
```
✅️完成 · 抬起：同 [`Self::moved`]。

```rust
GestureGroup::recognized(&self) -> Option<usize>
```
✅️完成 · 已成立的识别器下标（互斥裁决的结果）。

## `l2_geom23_ui::op`

文件：`src/06_draw/01_op.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 3 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct ImageRef(pub u64)
```
✅️完成 · 图片句柄：树的节点与绘制指令只传编号，像素来源与固有尺寸由 [`crate::image_source::ImageStore`] 按句柄保管；编解码与采样归 `geom23_image`。

```rust
enum EffectKind
```
成员：`Shadow`, `Blur`
✅️完成 · 效果描述：阴影、模糊等只写参数，像素计算交给 render 与 image。

```rust
enum DrawOp
```
成员：`Rect`, `RoundRect`, `Border`, `Text`, `Image`, `Path`, `Clip`, `Effect`
✅️完成 · 一条绘制指令。

```rust
DrawOp::bounds(&self) -> Rect2D
```
✅️完成 · 本条的包围盒（文字取行盒区域，不在这里算字形外框）。

```rust
DrawOp::origin(&self) -> Point2D
```
✅️完成 · 本条的左上角（调试与逐条对比用）。

## `l2_geom23_ui::display_list`

文件：`src/06_draw/02_list.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct DisplayList
```
✅️完成 · 一帧的绘制列表。

```rust
DisplayList::new() -> Self
```
✅️完成 · 空列表。

```rust
DisplayList::push(&mut self, op: DrawOp)
```
✅️完成 · 追加一条。

```rust
DisplayList::ops(&self) -> &[DrawOp]
```
✅️完成 · 全部条目，顺序即绘制顺序。

```rust
DisplayList::len(&self) -> usize
```
✅️完成 · 条目数。

```rust
DisplayList::is_empty(&self) -> bool
```
✅️完成 · 是否空列表。

```rust
DisplayList::clear(&mut self)
```
✅️完成 · 清空（每帧重建前调用）。

```rust
DisplayList::bounds(&self) -> Option<Rect2D>
```
✅️完成 · 整体包围盒；空列表返回 `None`。

## `l2_geom23_ui::record`

文件：`src/06_draw/03_record.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 2 / 函数 12 / 常量 1 / 再导出 0）

```rust
const FALLBACK_SURFACE: Color4 = Color4 { r: 0.12, g: 0.12, b: 0.14, a: 1.0, }
```
✅️完成 · 主题里查不到颜色时用的兜底：暗色面板底色（与 `ColorScheme::Dark` 的意图一致，数值由应用侧覆盖）。

```rust
struct Recorder<'a>
```
✅️完成 · 录制器。

```rust
Recorder::new(theme: &'a Theme) -> Self
```
✅️完成 · 由主题构造（`ui.md` §12：主题数值只由应用侧给，UI 只管用）。

```rust
Recorder::color(&self, role: ColorRole) -> Color4
```
✅️完成 · 取一个颜色令牌；主题里没有这个令牌就退回兜底色。  查色与「缺角色」的判定只有契约 `Theme::color_or` 一处，本层只给兜底常量。

```rust
Recorder::scheme(&self) -> ColorScheme
```
✅️完成 · 当前方案。

```rust
Recorder::record_node(&self, node: &crate::tree::UiNode, rect: Rect2D) -> Vec<DrawOp>
```
✅️完成 · 单节点录制：与 [`Recorder::record`] 同一顺序（裁剪 → 底 → 框 → 图 → 字）。  给「自己决定谁来画某个节点」的消费方用：product 壳对 `ant:*` 叶子走自己的绘制分派， 对原生节点回落到这里，两边顺序与配方都不另写一份。 不可见或透明度为 0 直接给空表。

```rust
Recorder::record(&self, tree: &ComponentTree, placements: &[Placement]) -> DisplayList
```
✅️完成 · 按位置表录制：位置表是前序（父在子前），因此绘制顺序天然正确。

```rust
content_box(node: &crate::tree::UiNode, rect: Rect2D) -> Rect2D
```
✅️完成 · 内容盒：抠掉内边距（缩没了就退化成零尺寸，不给负数）。  文字与图像落在内容盒里，底色与边框占整个盒——这是全仓唯一一份口径， product 的 `ant:*` 绘制分派也转发这里，不再自己写一遍（2026-12-26 收口）。

```rust
struct UiLayer
```
✅️完成 · 挂进合成树的一层 UI 内容（`00_doc/00_契约.md` §6 `layer::LayerContent`）。  绘制列表由 [`Recorder::record`] 生成后经 [`UiLayer::refresh`] 交进来； `render` 阶段本层只对齐帧号并把「有新列表」这一事实传出去，真正的像素归 `geom23_render`。

```rust
UiLayer::new(root: NodeId, size: Size) -> Self
```
✅️完成 · 由根节点与内容区尺寸构造。

```rust
UiLayer::refresh(&mut self, list: DisplayList, placements: Vec<Placement>)
```
✅️完成 · 换一份绘制列表与位置表（一帧一次）。

```rust
UiLayer::root(&self) -> NodeId
```
✅️完成 · 根节点。

```rust
UiLayer::list(&self) -> &DisplayList
```
✅️完成 · 当前绘制列表。

```rust
UiLayer::placements(&self) -> &[Placement]
```
✅️完成 · 当前位置表。

```rust
UiLayer::frames(&self) -> u64
```
✅️完成 · 已渲染帧数。

## `l2_geom23_ui::image_source`

文件：`src/06_draw/04_image_source.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 1 / 函数 12 / 常量 0 / 再导出 0）

```rust
struct ImageStore
```
✅️完成 · 图片句柄 → 像素缓冲表。  句柄在该表内唯一；[`ImageStore::add`] 自动分配从 1 开始的空闲编号， [`ImageStore::insert`] 可写入调用方指定的句柄。缓冲由表持有，取出像素走 [`ImageStore::pixels`] / [`ImageStore::get`]，不在树上复制。

```rust
ImageStore::new() -> Self
```
✅️完成 · 空表。

```rust
ImageStore::add(&mut self, image: ImageBuffer) -> ImageRef
```
✅️完成 · 登记一张图片并分配新句柄（从 1 起跳过已占用编号）。

```rust
ImageStore::insert(&mut self, reference: ImageRef, image: ImageBuffer) -> Option<ImageBuffer>
```
✅️完成 · 按指定句柄登记图片；返回同句柄被覆盖的旧缓冲。

```rust
ImageStore::get(&self, reference: ImageRef) -> Option<&ImageBuffer>
```
✅️完成 · 取句柄对应的像素缓冲。

```rust
ImageStore::pixels(&self, reference: ImageRef) -> Option<&[f32]>
```
✅️完成 · 取句柄对应的像素数据（行主序、线性非预乘、通道交错）。

```rust
ImageStore::extent(&self, reference: ImageRef) -> Option<Extent2D>
```
✅️完成 · 取句柄对应的像素尺寸。

```rust
ImageStore::intrinsic_size(&self, reference: ImageRef) -> Option<Size>
```
✅️完成 · 取句柄对应的固有尺寸（布局测量用，逻辑单位与像素 1:1）。

```rust
ImageStore::contains(&self, reference: ImageRef) -> bool
```
✅️完成 · 是否登记过该句柄。

```rust
ImageStore::remove(&mut self, reference: ImageRef) -> Option<ImageBuffer>
```
✅️完成 · 移除并返回句柄对应的缓冲。

```rust
ImageStore::len(&self) -> usize
```
✅️完成 · 已登记图片数。

```rust
ImageStore::is_empty(&self) -> bool
```
✅️完成 · 是否为空表。

```rust
ImageStore::clear(&mut self)
```
✅️完成 · 清空全部图片。

## `l2_geom23_ui::transition`

文件：`src/07_animation/01_transition.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 2 / 函数 7 / 常量 1 / 再导出 0）

```rust
enum TransitionKind
```
成员：`Appear`, `Disappear`, `Move`, `Size`, `Opacity`, `Color`
✅️完成 · 过渡种类。

```rust
struct Transition
```
成员：`kind`, `duration`, `easing`, `enabled`
✅️完成 · 一条过渡参数。

```rust
const DEFAULT_DURATION: f64 = 0.2
```
✅️完成 · 默认时长，秒（ArkUI 常规动画量级，数值由应用侧可覆盖）。

```rust
Transition::new(kind: TransitionKind) -> Self
```
✅️完成 · 按种类给默认参数。

```rust
Transition::disabled(kind: TransitionKind) -> Self
```
✅️完成 · 关闭某一项的过渡（立即生效）。

```rust
Transition::displaced() -> Self
```
✅️完成 · 位移动画：组件增删或位置改变时的默认项（`ui.md` §10）。

```rust
Transition::with_duration(mut self, duration: f64) -> Self
```
✅️完成 · 改时长。

```rust
Transition::with_easing(mut self, easing: Easing) -> Self
```
✅️完成 · 改曲线。

```rust
Transition::eased(&self, t: f64) -> f64
```
✅️完成 · 把线性进度 `t ∈ [0, 1]` 映射成缓动后的进度。

```rust
Transition::is_instant(&self) -> bool
```
✅️完成 · 是否立即生效（关闭或零时长）。

## `l2_geom23_ui::tween`

文件：`src/07_animation/02_tween.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct Tween
```
成员：`from`, `to`, `start`, `transition`
✅️完成 · 一条标量补间。

```rust
Tween::new(from: f32, to: f32, start: f64, transition: Transition) -> Self
```
✅️完成 · 构造。

```rust
Tween::progress(&self, now: f64) -> f64
```
✅️完成 · 线性进度 `0..=1`；关闭或零时长时直接返回 1。

```rust
Tween::value_at(&self, now: f64) -> f32
```
✅️完成 · 当前值。

```rust
Tween::is_done(&self, now: f64) -> bool
```
✅️完成 · 是否已经结束（容 1e-9 的浮点误差：`1.2 - 1.0` 在 f64 里不等于 `0.2`）。

## `l2_geom23_ui::lazy`

文件：`src/08_list/01_lazy.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct LazyList
```
成员：`total`, `item_extent`, `viewport`, `overscan`, `scroll`
✅️完成 · 等高的懒加载列表参数。  等高是骨架期的口径（ArkUI `List` 的最常见形态）；不等高要靠测量缓存逐项累加， 二期随 `List` 一起做。

```rust
LazyList::new(total: usize, item_extent: f32, viewport: f32) -> Self
```
✅️完成 · 构造：预挂载默认多留一屏。

```rust
LazyList::with_scroll(mut self, scroll: f32) -> Self
```
✅️完成 · 改滚动偏移。

```rust
LazyList::content_extent(&self) -> f32
```
✅️完成 · 内容总长度（滚动条量程）。

```rust
LazyList::offset_of(&self, index: usize) -> f32
```
✅️完成 · 某项的主轴起点。

```rust
LazyList::visible_range(&self, scroll: f32) -> Range<usize>
```
✅️完成 · 应当挂载的区间：可见项加上下各一段预挂载。

```rust
LazyList::attached_count(&self, scroll: f32) -> usize
```
✅️完成 · 当前挂载项数（验收口径：`ui.md` §15-4）。

## `l2_geom23_ui::text`

文件：`src/09_widget/01_text.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct Text
```
成员：`content`, `style`, `attrs`, `layout`
✅️完成 · 文字组件。

```rust
Text::new(content: impl Into<String>, style: TextStyle) -> Self
```
✅️完成 · 构造：只给内容与样式，属性与排布参数取默认。

```rust
Text::with_attrs(mut self, attrs: CommonAttrs) -> Self
```
✅️完成 · 换通用属性。

```rust
Text::with_layout(mut self, layout: LayoutSpec) -> Self
```
✅️完成 · 换排布参数。

```rust
Text::build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId>
```
✅️完成 · 挂到树上。

## `l2_geom23_ui::button`

文件：`src/09_widget/02_button.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 4 / 常量 1 / 再导出 0）

```rust
const DEFAULT_PADDING: f32 = 8.0
```
✅️完成 · 按钮默认内边距，逻辑单位。

```rust
struct Button
```
成员：`label`, `style`, `attrs`, `layout`
✅️完成 · 按钮组件。

```rust
Button::new(label: impl Into<String>, style: TextStyle) -> Self
```
✅️完成 · 构造：内边距 [`DEFAULT_PADDING`]，其余取默认。

```rust
Button::with_attrs(mut self, attrs: CommonAttrs) -> Self
```
✅️完成 · 换通用属性（会覆盖默认内边距）。

```rust
Button::with_layout(mut self, layout: LayoutSpec) -> Self
```
✅️完成 · 换排布参数。

```rust
Button::build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId>
```
✅️完成 · 挂到树上。

## `l2_geom23_ui::image`

文件：`src/09_widget/03_image.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct Image
```
成员：`source`, `attrs`, `layout`
✅️完成 · 图片组件。

```rust
Image::new(source: ImageRef) -> Self
```
✅️完成 · 构造。

```rust
Image::with_attrs(mut self, attrs: CommonAttrs) -> Self
```
✅️完成 · 换通用属性。

```rust
Image::with_layout(mut self, layout: LayoutSpec) -> Self
```
✅️完成 · 换排布参数。

```rust
Image::build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId>
```
✅️完成 · 挂到树上。

## `l2_geom23_ui::text_input`

文件：`src/09_widget/04_text_input.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 5 / 常量 1 / 再导出 0）

```rust
const DEFAULT_PADDING: f32 = 6.0
```
✅️完成 · 输入框默认内边距，逻辑单位。

```rust
struct TextInput
```
成员：`value`, `placeholder`, `style`, `attrs`, `layout`
✅️完成 · 输入框组件。

```rust
TextInput::new(placeholder: impl Into<String>, style: TextStyle) -> Self
```
✅️完成 · 构造：值默认为空。

```rust
TextInput::with_value(mut self, value: impl Into<String>) -> Self
```
✅️完成 · 设当前值。

```rust
TextInput::with_attrs(mut self, attrs: CommonAttrs) -> Self
```
✅️完成 · 换通用属性。

```rust
TextInput::display_text(&self) -> &str
```
✅️完成 · 要显示的文字：有值显示值，没值显示占位符。

```rust
TextInput::build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId>
```
✅️完成 · 挂到树上。

## `l2_geom23_ui::scroll`

文件：`src/09_widget/05_scroll.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct Scroll
```
成员：`axis`, `offset`, `attrs`, `layout`
✅️完成 · 滚动容器。

```rust
Scroll::new() -> Self
```
✅️完成 · 构造：默认纵向、偏移 0、开裁剪。

```rust
Scroll::with_axis(mut self, axis: Axis) -> Self
```
✅️完成 · 设轴向。

```rust
Scroll::with_offset(mut self, offset: f32) -> Self
```
✅️完成 · 设滚动偏移。

```rust
Scroll::with_attrs(mut self, attrs: CommonAttrs) -> Self
```
✅️完成 · 换通用属性。

```rust
Scroll::build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId>
```
✅️完成 · 挂到树上（子组件由调用方按需继续挂）。  滚动轴与偏移写入节点 `layout`，排布阶段据此把子组件沿轴平移。

## `l2_geom23_ui::list`

文件：`src/09_widget/06_list.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct List
```
成员：`lazy`, `attrs`, `layout`
✅️完成 · 列表组件。

```rust
List::new(lazy: LazyList) -> Self
```
✅️完成 · 构造。

```rust
List::with_attrs(mut self, attrs: CommonAttrs) -> Self
```
✅️完成 · 换通用属性。

```rust
List::build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId>
```
✅️完成 · 挂到树上，返回列表节点。

```rust
List::attach_visible( &self, tree: &mut ComponentTree, parent: NodeId, make_item: &mut dyn FnMut(&mut ComponentTree, NodeId, usize) -> Result<NodeId>, ) -> Result<Vec<NodeId>>
```
✅️完成 · 按当前滚动偏移挂出可见区间的条目，返回它们的节点号。  `make_item` 负责给第 `index` 条建节点（文案、图片、点击回调都由它决定）， 本文件不猜条目长什么样——`ui.md` §11 只规定「建哪几条」。

## `l2_geom23_ui::grid`

文件：`src/09_widget/07_grid.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct Grid
```
成员：`attrs`, `layout`
✅️完成 · 网格组件。

```rust
Grid::new(columns: u32) -> Self
```
✅️完成 · 按列数构造。

```rust
Grid::with_attrs(mut self, attrs: CommonAttrs) -> Self
```
✅️完成 · 换通用属性。

```rust
Grid::build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId>
```
✅️完成 · 挂到树上。

## `l2_geom23_ui::stage`

文件：`src/10_frame/01_stage.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 1 / 常量 4 / 再导出 1）

```rust
pub use geom23_contracts::frame::{StageRegistrar, StageTick, StageWork};
```
✅️完成

```rust
const LAYOUT_STAGE: StageKind = StageKind::Layout
```
✅️完成 · 布局阶段（测 + 摆）。

```rust
const COMPOSITE_STAGE: StageKind = StageKind::Composite
```
✅️完成 · 录制阶段（组件树 → 绘制列表，合成前的准备）。

```rust
const LAYOUT_WORK: &str = "ui.layout"
```
✅️完成 · 布局 work 名。

```rust
const COMPOSITE_WORK: &str = "ui.composite"
```
✅️完成 · 录制 work 名。

```rust
register( registrar: &mut dyn StageRegistrar, layout: StageWork, composite: StageWork, ) -> Result<[&'static str; 2]>
```
✅️完成 · 把 UI 的布局 / 录制两段 work 登记进调度器（契约 `frame::StageRegistrar`）；返回登记的名字， 顺序即执行阶段顺序。  同名已存在时的口径由登记方定义（内核是 `DuplicateWork` 错误），本层只负责上抛。 阶段先后由契约 `StageKind` 的顺序保证，故 `deps` 留空——同阶段内若有新增 work 再填。  # Errors  登记方报错时原样返回（如撞名）。

## `l2_geom23_ui::antd`

文件：`src/11_theme/01_antd.rs` · 共 54 条（✅️完成 54 / ❌️骨架 0；类型 3 / 函数 27 / 常量 24 / 再导出 0）

```rust
struct AntColor
```
成员：`r`, `g`, `b`, `a`
✅️完成 · sRGB 8 位颜色（r/g/b/a；`to_color4` 转线性预乘前的直通色）。

```rust
AntColor::hex(hex: u32) -> Self
```
✅️完成 · `#RRGGBB` 不透明色。

```rust
AntColor::rgba(r: u8, g: u8, b: u8, a: u8) -> Self
```
✅️完成 · `rgba(r, g, b, a)`（分量按 sRGB 0..255 给）。

```rust
AntColor::with_alpha(self, a: u8) -> Self
```
✅️完成 · 换成同色不同透明度。

```rust
AntColor::to_color4(self) -> Color4
```
✅️完成 · sRGB → 线性直通 `Color4`（落笔用）。

```rust
struct Palette
```
成员：`color_primary`, `color_primary_hover`, `color_primary_active`, `color_primary_bg`, `color_error`, `color_success`, `color_warning`, `color_text`, `color_text_secondary`, `color_text_tertiary`, `color_text_quaternary`, `color_text_light_solid`, `color_bg_layout`, `color_bg_container`, `color_bg_elevated`, `color_bg_secondary`, `color_border`, `color_border_secondary`, `color_split`, `color_bg_text_hover`, `color_fill_alter`, `color_fill`
✅️完成 · Ant Design 调色板（字段名与 V2 `geom23_ui_sdk::antd::Palette` 逐字一致，只留界面用的子集）。

```rust
const LIGHT: Palette = …
```
✅️完成 · 浅色主题（`defaultAlgorithm`，bgBase=#fff、textBase=#000）。

```rust
const DARK: Palette = …
```
✅️完成 · 深色主题（`darkAlgorithm`，bgBase=#000、textBase=#fff）。

```rust
palette(dark: bool) -> &'static Palette
```
✅️完成 · 按深浅模式取调色板（`true` = 深色）。

```rust
enum ThemeColorMode
```
成员：`Light`, `Dark`
✅️完成 · 应用深浅色模式（默认深色 / 暗黑模式；`Light` 为白天模式）。

```rust
ThemeColorMode::from_env() -> Self
```
✅️完成 · 从环境变量读取初始模式：`GEOM23_UI_THEME=light|dark`，或 `GEOM23_UI_LIGHT=1` / `GEOM23_UI_DARK=1`；默认深色。

```rust
ThemeColorMode::palette(self) -> &'static Palette
```
✅️完成 · 当前模式的调色板。

```rust
ThemeColorMode::dark(self) -> bool
```
✅️完成 · 是否深色。

```rust
ThemeColorMode::toggle(self) -> Self
```
✅️完成 · 切换深浅。

```rust
ThemeColorMode::label(self) -> &'static str
```
✅️完成 · 中文短名（`浅色` / `深色`）。

```rust
const FONT_SIZES: [f32; 6] = [12.0, 14.0, 16.0, 20.0, 24.0, 30.0]
```
✅️完成 · 字号阶梯（antd 前六档）：12 / 14 / 16 / 20 / 24 / 30。

```rust
const FONT_SIZE_SM: f32 = 12.0
```
✅️完成 · `fontSizeSM`：12。

```rust
const FONT_SIZE: f32 = 14.0
```
✅️完成 · `fontSize`：14（正文）。

```rust
const FONT_SIZE_LG: f32 = 16.0
```
✅️完成 · `fontSizeLG`：16。

```rust
const FONT_SIZE_XL: f32 = 20.0
```
✅️完成 · `fontSizeXL`：20。

```rust
const LINE_HEIGHT: f32 = 22.0
```
✅️完成 · 正文行高（antd `lineHeight` = 22）。

```rust
const RADIUS: f32 = 6.0
```
✅️完成 · 圆角：6（按钮 / 输入框）。

```rust
const RADIUS_LG: f32 = 8.0
```
✅️完成 · 大圆角：8（卡片 / 面板）。

```rust
const RADIUS_SM: f32 = 4.0
```
✅️完成 · 小圆角：4。

```rust
const PADDING_SM: f32 = 12.0
```
✅️完成 · 间距档：12。

```rust
const MARGIN: f32 = 16.0
```
✅️完成 · 间距档：16。

```rust
const SIZE_XXS: f32 = 4.0
```
✅️完成 · 间距档：4。

```rust
const SIZE_XS: f32 = 8.0
```
✅️完成 · 间距档：8。

```rust
const CONTROL_HEIGHT: f32 = 32.0
```
✅️完成 · 控件标准高：32。

```rust
const LINE_WIDTH: f32 = 1.0
```
✅️完成 · 线宽：1。

```rust
const BUTTON_PADDING_INLINE: f32 = 15.0
```
✅️完成 · 按钮左右内边距：15。

```rust
const BUTTON_PADDING_BLOCK: f32 = 9.0
```
✅️完成 · 按钮上下内边距：9。

```rust
const MENU_ITEM_HEIGHT: f32 = 40.0
```
✅️完成 · 菜单项高度：40。

```rust
const MENU_GROUP_HEIGHT: f32 = 38.0
```
✅️完成 · 菜单分组标题行高：38（`padding 8px 16px` + 行高 22）。

```rust
const TABS_HEIGHT: f32 = 46.0
```
✅️完成 · 页签高度：46。

```rust
const TABS_GUTTER: f32 = 32.0
```
✅️完成 · 页签项间距：32。

```rust
const TABS_INK_BAR: f32 = 2.0
```
✅️完成 · 页签激活墨条高：2。

```rust
brand(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorPrimary`。

```rust
font_primary(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorText`。

```rust
font_secondary(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorTextSecondary`。

```rust
font_tertiary(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorTextTertiary`。

```rust
background_primary(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorBgContainer`。

```rust
background_secondary(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorBgSecondary`（二级底板）。

```rust
background_layout(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorBgLayout`（窗口底）。

```rust
border(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorBorder`。

```rust
border_secondary(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorBorderSecondary`。

```rust
primary_bg(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorPrimaryBg`。

```rust
error(mode: ThemeColorMode) -> AntColor
```
✅️完成 · `colorError`。

```rust
tree_bg(mode: ThemeColorMode) -> AntColor
```
✅️完成 · 目录树底色（`colorBgContainer`）。

```rust
tree_active_bg(mode: ThemeColorMode) -> AntColor
```
✅️完成 · 目录树选中底（`colorPrimaryBg`）。

```rust
tree_hover_bg(mode: ThemeColorMode) -> AntColor
```
✅️完成 · 目录树悬停底（`colorBgSecondary`）。

```rust
tree_guide(mode: ThemeColorMode) -> AntColor
```
✅️完成 · 目录树层级引导线（`colorBorderSecondary`）。

```rust
tree_chevron(mode: ThemeColorMode) -> AntColor
```
✅️完成 · 目录树展开箭头（`colorTextTertiary`）。

```rust
transparent() -> AntColor
```
✅️完成 · 全透明色。

