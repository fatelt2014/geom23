# geom23_studio API

模块 74 个 / 函数 645 个 / 类型 132 个 / 常量 163 个 / 再导出 74 个；✅️完成 1014 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](../01_geom23_SDK_API/00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`geom23_studio`](#geom23_studio) | 15 | 15 | 0 | 0 | 0 | 0 | 15 |
| [`geom23_studio::error`](#geom23_studioerror) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`geom23_studio::app`](#geom23_studioapp) | 9 | 9 | 0 | 2 | 7 | 0 | 0 |
| [`geom23_studio::studio`](#geom23_studiostudio) | 24 | 24 | 0 | 2 | 21 | 0 | 1 |
| [`geom23_studio::perf`](#geom23_studioperf) | 13 | 13 | 0 | 1 | 1 | 7 | 4 |
| [`geom23_studio::perf::format`](#geom23_studioperfformat) | 4 | 4 | 0 | 0 | 4 | 0 | 0 |
| [`geom23_studio::perf::stats`](#geom23_studioperfstats) | 30 | 30 | 0 | 2 | 27 | 0 | 1 |
| [`geom23_studio::perf::rows`](#geom23_studioperfrows) | 9 | 9 | 0 | 3 | 6 | 0 | 0 |
| [`geom23_studio::perf::panel`](#geom23_studioperfpanel) | 22 | 22 | 0 | 2 | 13 | 7 | 0 |
| [`geom23_studio::showcase`](#geom23_studioshowcase) | 5 | 5 | 0 | 3 | 2 | 0 | 0 |
| [`geom23_studio::export_panel`](#geom23_studioexport_panel) | 12 | 12 | 0 | 1 | 7 | 4 | 0 |
| [`geom23_studio::color_bar`](#geom23_studiocolor_bar) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`geom23_studio::style`](#geom23_studiostyle) | 22 | 22 | 0 | 5 | 13 | 3 | 1 |
| [`geom23_studio::shape`](#geom23_studioshape) | 16 | 16 | 0 | 5 | 10 | 0 | 1 |
| [`geom23_studio::canvas`](#geom23_studiocanvas) | 21 | 21 | 0 | 2 | 18 | 1 | 0 |
| [`geom23_studio::backdrop`](#geom23_studiobackdrop) | 24 | 24 | 0 | 2 | 17 | 5 | 0 |
| [`geom23_studio::interaction2d::handle`](#geom23_studiointeraction2dhandle) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::interaction2d::spatial`](#geom23_studiointeraction2dspatial) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::interaction2d`](#geom23_studiointeraction2d) | 6 | 6 | 0 | 0 | 0 | 0 | 6 |
| [`geom23_studio::interaction2d::style`](#geom23_studiointeraction2dstyle) | 6 | 6 | 0 | 0 | 0 | 6 | 0 |
| [`geom23_studio::interaction2d::hit`](#geom23_studiointeraction2dhit) | 4 | 4 | 0 | 0 | 4 | 0 | 0 |
| [`geom23_studio::interaction2d::selection`](#geom23_studiointeraction2dselection) | 22 | 22 | 0 | 1 | 21 | 0 | 0 |
| [`geom23_studio::interaction2d::history`](#geom23_studiointeraction2dhistory) | 12 | 12 | 0 | 1 | 11 | 0 | 0 |
| [`geom23_studio::interaction2d::multi`](#geom23_studiointeraction2dmulti) | 32 | 32 | 0 | 4 | 28 | 0 | 0 |
| [`geom23_studio::stage`](#geom23_studiostage) | 9 | 9 | 0 | 0 | 2 | 0 | 7 |
| [`geom23_studio::stage::types`](#geom23_studiostagetypes) | 53 | 53 | 0 | 11 | 40 | 2 | 0 |
| [`geom23_studio::stage::sdr`](#geom23_studiostagesdr) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::stage::builder`](#geom23_studiostagebuilder) | 23 | 23 | 0 | 8 | 15 | 0 | 0 |
| [`geom23_studio::stage::model`](#geom23_studiostagemodel) | 57 | 57 | 0 | 6 | 51 | 0 | 0 |
| [`geom23_studio::stage::view`](#geom23_studiostageview) | 23 | 23 | 0 | 1 | 21 | 0 | 1 |
| [`geom23_studio::stage::usd`](#geom23_studiostageusd) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`geom23_studio::stage::import`](#geom23_studiostageimport) | 5 | 5 | 0 | 1 | 2 | 2 | 0 |
| [`geom23_studio::renderer`](#geom23_studiorenderer) | 36 | 36 | 0 | 7 | 22 | 0 | 7 |
| [`geom23_studio::renderer::parameter`](#geom23_studiorendererparameter) | 85 | 85 | 0 | 2 | 15 | 68 | 0 |
| [`geom23_studio::renderer::antialias`](#geom23_studiorendererantialias) | 57 | 57 | 0 | 4 | 19 | 34 | 0 |
| [`geom23_studio::renderer::texture`](#geom23_studiorenderertexture) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`geom23_studio::renderer::rows`](#geom23_studiorendererrows) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`geom23_studio::renderer::raytrace`](#geom23_studiorendererraytrace) | 14 | 14 | 0 | 1 | 12 | 0 | 1 |
| [`geom23_studio::renderer::raytrace::pack`](#geom23_studiorendererraytracepack) | 11 | 11 | 0 | 1 | 5 | 5 | 0 |
| [`geom23_studio::renderer::raytrace::accumulate`](#geom23_studiorendererraytraceaccumulate) | 2 | 2 | 0 | 1 | 1 | 0 | 0 |
| [`geom23_studio::renderer::raytrace::resolve`](#geom23_studiorendererraytraceresolve) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`geom23_studio::renderer::raytrace::denoise`](#geom23_studiorendererraytracedenoise) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`geom23_studio::renderer::raster`](#geom23_studiorendererraster) | 10 | 10 | 0 | 1 | 9 | 0 | 0 |
| [`geom23_studio::renderer::raster::bloom`](#geom23_studiorendererrasterbloom) | 4 | 4 | 0 | 0 | 2 | 2 | 0 |
| [`geom23_studio::renderer::viewport`](#geom23_studiorendererviewport) | 9 | 9 | 0 | 1 | 7 | 1 | 0 |
| [`geom23_studio::renderer::chain`](#geom23_studiorendererchain) | 2 | 2 | 0 | 0 | 1 | 0 | 1 |
| [`geom23_studio::renderer::chain::kind`](#geom23_studiorendererchainkind) | 11 | 11 | 0 | 1 | 9 | 1 | 0 |
| [`geom23_studio::renderer::aa::taa`](#geom23_studiorendereraataa) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::renderer::aa`](#geom23_studiorendereraa) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::renderer::aa::msaa`](#geom23_studiorendereraamsaa) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`geom23_studio::renderer::aa::ssaa`](#geom23_studiorendereraassaa) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::renderer::aa::fxaa`](#geom23_studiorendereraafxaa) | 2 | 2 | 0 | 0 | 1 | 0 | 1 |
| [`geom23_studio::renderer::aa::policy`](#geom23_studiorendereraapolicy) | 9 | 9 | 0 | 2 | 4 | 3 | 0 |
| [`geom23_studio::renderer::gpu`](#geom23_studiorenderergpu) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`geom23_studio::interaction3d`](#geom23_studiointeraction3d) | 7 | 7 | 0 | 1 | 1 | 0 | 5 |
| [`geom23_studio::interaction3d::nav`](#geom23_studiointeraction3dnav) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`geom23_studio::interaction3d::paint`](#geom23_studiointeraction3dpaint) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::interaction3d::pick`](#geom23_studiointeraction3dpick) | 6 | 6 | 0 | 1 | 4 | 0 | 1 |
| [`geom23_studio::interaction3d::gizmo`](#geom23_studiointeraction3dgizmo) | 32 | 32 | 0 | 3 | 26 | 2 | 1 |
| [`geom23_studio::interaction3d::lamp`](#geom23_studiointeraction3dlamp) | 24 | 24 | 0 | 3 | 20 | 1 | 0 |
| [`geom23_studio::interaction3d::blender_gizmo`](#geom23_studiointeraction3dblender_gizmo) | 15 | 15 | 0 | 4 | 9 | 2 | 0 |
| [`geom23_studio::model_editor`](#geom23_studiomodel_editor) | 2 | 2 | 0 | 0 | 0 | 0 | 2 |
| [`geom23_studio::model_editor::state`](#geom23_studiomodel_editorstate) | 12 | 12 | 0 | 4 | 8 | 0 | 0 |
| [`geom23_studio::model_editor::panel`](#geom23_studiomodel_editorpanel) | 14 | 14 | 0 | 5 | 8 | 1 | 0 |
| [`geom23_studio::model_editor::editor`](#geom23_studiomodel_editoreditor) | 26 | 26 | 0 | 1 | 25 | 0 | 0 |
| [`geom23_studio::ui::antd`](#geom23_studiouiantd) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::ui::clipboard`](#geom23_studiouiclipboard) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`geom23_studio::ui`](#geom23_studioui) | 6 | 6 | 0 | 0 | 0 | 0 | 6 |
| [`geom23_studio::ui::catalog`](#geom23_studiouicatalog) | 9 | 9 | 0 | 1 | 3 | 5 | 0 |
| [`geom23_studio::ui::tree_data`](#geom23_studiouitree_data) | 1 | 1 | 0 | 0 | 0 | 1 | 0 |
| [`geom23_studio::ui::decl`](#geom23_studiouidecl) | 48 | 48 | 0 | 10 | 38 | 0 | 0 |
| [`geom23_studio::ui::surface`](#geom23_studiouisurface) | 20 | 20 | 0 | 4 | 15 | 0 | 1 |
| [`geom23_studio::charts`](#geom23_studiocharts) | 2 | 2 | 0 | 0 | 0 | 0 | 2 |
| [`geom23_studio::charts::decl`](#geom23_studiochartsdecl) | 25 | 25 | 0 | 7 | 18 | 0 | 0 |

## `geom23_studio`

文件：`src/lib.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 15）

```rust
pub use app::{App, Frame};
```
✅️完成

```rust
pub use backdrop::{Backdrop, Layer};
```
✅️完成

```rust
pub use canvas::{draw, Canvas, InfiniteCanvas};
```
✅️完成

```rust
pub use charts::{ChartCase, ChartShow, ChartView};
```
✅️完成

```rust
pub use color_bar::ColorBarSpec;
```
✅️完成

```rust
pub use error::StudioError;
```
✅️完成

```rust
pub use interaction2d::{ DrawBatch, GroupTable, Handle, History, ItemId, Selection, SelectionSet, SpatialGrid, };
```
✅️完成

```rust
pub use interaction3d::{ Axis, EntityPick, GizmoMode, LampHandles, LampShape, LightHandles, Painter, Selection3d, ViewCamera, };
```
✅️完成

```rust
pub use model_editor::{EditOperator, EditTool, EditorMode, ElementMode, ModelEditor};
```
✅️完成

```rust
pub use renderer::{Chain, Choice, RenderStats, Renderer};
```
✅️完成

```rust
pub use shape::{Geometry, Samples, Shape, ShapeEdit, Shapes};
```
✅️完成

```rust
pub use showcase::{Show, Showcase};
```
✅️完成

```rust
pub use studio::{Studio, UiLayer};
```
✅️完成

```rust
pub use style::{FillRule, Grid, LineCap, LineJoin, Paint, Rgba, Stroke, Vec2};
```
✅️完成

```rust
pub use geom23_scene2d::cache::CompositionCache;
```
✅️完成 · 合成缓存：隔离组帧缓存（`Backdrop::render` 逐帧复用它，类型随 SDK 的 `geom23_scene2d::cache`）。

## `geom23_studio::error`

文件：`src/01_common/00_error.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct StudioError(String)
```
✅️完成 · 引擎错误（建画面 / 动画采样 / 合成 / 开窗 / 上屏 / 落盘）。  各 SDK 层（`SceneError` / `Geom2dError` / `ContractError`…）的 Display 文本在边界处带上 「哪一步失败」的上下文折进这里，案例侧只认这一个错误类型。

```rust
StudioError::new(message: impl Into<String>) -> Self
```
✅️完成 · 一句话说明哪里失败。

```rust
StudioError::message(&self) -> &str
```
✅️完成 · 原始说明。

## `geom23_studio::app`

文件：`src/01_common/01_app.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 7 / 常量 0 / 再导出 0）

```rust
trait App
```
✅️完成 · 案例的壳（V2 `geom23_runtime::app::App` 同形）：持一台 `Studio`，一帧一句 `studio.tick(frame)`。

```rust
App::frame(&mut self, frame: &mut Frame) -> Result<(), StudioError>
```
✅️完成 · 一帧：`frame` 带本帧的帧序号 / 墙钟秒 / 舞台帧号 / 客户区像素尺寸；要退出就 `frame.request_close()`。  # Errors  壳内自定义逻辑失败时返回 [`StudioError`]；引擎的 `boot` 立刻停帧循环并把错误交回 `main`。

```rust
struct Frame
```
✅️完成 · 一帧的上下文（由引擎每帧填写，只读；唯一的写操作是 `request_close`）。

```rust
Frame::index(&self) -> u64
```
✅️完成 · 本帧的帧序号（从 1 起）。

```rust
Frame::seconds(&self) -> f64
```
✅️完成 · 本帧的墙钟秒（自开窗起）。

```rust
Frame::stage_frame(&self) -> f64
```
✅️完成 · 本帧的舞台帧号（回放按时间范围循环后的帧号）。

```rust
Frame::content_size(&self) -> (u32, u32)
```
✅️完成 · 本帧客户区像素尺寸 `(宽, 高)`。

```rust
Frame::request_close(&mut self)
```
✅️完成 · 请求关闭窗口（等价点右上角 ×；帧循环在本帧结束后退出）。

```rust
Frame::close_requested(&self) -> bool
```
✅️完成 · 是否已请求关闭。

## `geom23_studio::studio`

文件：`src/01_common/02_studio.rs` · 共 24 条（✅️完成 24 / ❌️骨架 0；类型 2 / 函数 21 / 常量 0 / 再导出 1）

```rust
enum UiLayer
```
成员：`Panel`, `Popup`, `Top`
✅️完成 · UI 覆盖层内部层级（V2 `geom23_overlay::UiLayer` 同形：自下而上 Panel → Popup → Top）。

```rust
UiLayer::name(self) -> &'static str
```
✅️完成 · 层名。

```rust
struct Studio
```
✅️完成 · 引擎门面：声明式启动器 + 运行时宿主。  `Studio::new(标题)` 起是**声明**（画幅 / 性能面板 / 画面构造函数）；`boot(壳构造器)` 开窗并进入帧循环， 之后同一类型就是壳里持有的**运行时**（`tick` 驱动一帧）。

```rust
Studio::new(title: &str) -> Self
```
✅️完成 · 建启动器：窗口标题 + 默认画幅 1280×720（`.size(..)` 可改）。

```rust
Studio::ui<S: 'static>(mut self, state: S, show: crate::showcase::Show<S>) -> Self
```
✅️完成 · 声明控件目录式界面：`state` 是案例业务状态，[`crate::showcase::Show`] 交声明函数与观测函数； 整窗界面、3D / 2D 视口槽位与点击 / 悬停 / 滚轮全由 [`crate::showcase::Showcase`] 驱动。 与 `.canvas(..)` / `.stage(..)` / `.with_perf_panel(..)` 不能同时声明。

```rust
Studio::size(mut self, width: u32, height: u32) -> Self
```
✅️完成 · 初始窗口客户区画幅（逻辑点 vp；高的 DPI 下客户区像素 = vp × 像素密度）。

```rust
Studio::with_perf_panel(mut self, panel: perf::Panel, layer: UiLayer) -> Self
```
✅️完成 · 声明性能面板（类别 + 所属 UI 覆盖层层级）：二维案例配 `D2`、三维案例（`.stage`）配 `D3`； 配对不符（二维 + `D3` / 三维 + `D2`）与 `Panel` 以外的层级在 `boot` 时显式报错。

```rust
Studio::canvas<F>(mut self, scene: F) -> Self where F: Fn() -> Canvas + 'static,
```
✅️完成 · 声明画面：`canvas::scene`（返回 [`Canvas`] 的声明函数，开窗时调一次）。与 `.stage` 二选一。

```rust
Studio::stage<F>(mut self, build: F) -> Self where F: Fn() -> crate::stage::Model + 'static,
```
✅️完成 · 声明三维舞台：`stage::stage`（返回舞台 [`Model`](crate::stage::Model) 的声明函数，开窗时调一次）。 与 `.canvas` 二选一；三维案例的交互 / 渲染 / 面板由引擎帧循环包办，壳只管写声明链。

```rust
Studio::charts<F>(mut self, declaration: F) -> Self where F: Fn() -> crate::charts::ChartShow + 'static,
```
✅️完成 · 声明数据绘图展示：`charts::declaration`（返回 [`crate::charts::ChartShow`] 的声明函数，开窗时调一次）。  与 `.canvas` / `.stage` / `.ui` 互斥；案例只写声明（案例 / 视图 / `geom23_plot::Chart` 值）， 开窗、输入（`1-9` 切案例、`空格` / `←` `→` 切视图、`E` 导出、鼠标读数）、光栅化与上屏全在引擎 [`charts`](crate::charts) 模块。声明 `.export(目录)` 时开窗后把每个视图导出成 `<目录>/<file>.svg`。

```rust
Studio::model_editor(mut self) -> Self
```
✅️完成 · 打开三维模型编辑器（`03_3d/03_model_editor`）：只对 `.stage(..)` 三维案例生效。  画面左侧叠一块 240 pt 宽的按钮面板（模式 / 元素 / 工具 / 操作），物体模式点选实体后拖三轴把手 移动 / 旋转 / 缩放，编辑模式在选中实体的网格上编辑点 / 线 / 面（Shift + 点击加选 / 反选）。

```rust
Studio::color_bar(mut self, spec: ColorBarSpec) -> Self
```
✅️完成 · 声明右侧颜色条图例（只对 `.stage(..)` 三维案例生效）：视口右侧一块竖直色条， 画「数据名称 + 渐变色块 + 刻度值」；案例从 `geom23_viz::lut::ColorBar` 折算成 [`ColorBarSpec`] 传进来，引擎每帧落笔一次（不透明底板，不会层层叠深）。

```rust
Studio::with_export_panel(mut self, default_name: &str) -> Self
```
✅️完成 · 声明「导出 USD 场景…」按钮面板（Popup 层，只对 `.stage(..)` 三维案例生效）： 视口右上角一块按钮，点中唤起系统「另存为」（`geom23_platform::dialogs`），选好落点就把整份舞台 导出成 `.usda`（贴图随层拷到旁边的 `<层名>.textures/`，`stage::write_usda`）。  参数 `default_name` 是另存为对话框里预填的文件名（如 `"import_model.usda"`）。

```rust
Studio::renderer(mut self, choice: crate::renderer::Choice) -> Self
```
✅️完成 · 声明三维渲染器档位（迁自 V2 `geom23-pipeline::config::Choice`）：`Raster`（光栅化，**默认档**）/ `Raytrace`（CPU 渐进累积路径追踪）/ `Viewport`（V2 内置视口，V3 未迁入，选它开窗时显式报错）。  只对 `.stage(..)` 三维案例生效；不声明等价 `Choice::Raster` × `Chain::Vulkan`。可调参数在 `renderer::parameter`（`03_3d/01_renderer/01_parameter.rs`，全部中文注释）。

```rust
Studio::renderer_choice(&self) -> Option<crate::renderer::Choice>
```
✅️完成 · 声明的三档渲染器（未声明为 `None`，等价默认光栅化档）。

```rust
Studio::chain(mut self, chain: crate::renderer::Chain) -> Self
```
✅️完成 · 声明三维执行链档位：`Vulkan`（**默认档**；内置视口 / 光栅化走 `geom23_gpu` 原生 GPU 管线， 光追与初始化失败按 CPU 基线兜底并在面板如实标注）/ `Cpu` / `GLES`。运行时仍可用 `1/2/3` 热键切链；`GEOM23_CHAIN` 可覆盖本次启动的初始链。

```rust
Studio::renderer_chain(&self) -> Option<crate::renderer::Chain>
```
✅️完成 · 声明的执行链档位（未声明为 `None`，等价默认 Vulkan 链）。

```rust
Studio::export(mut self, path: &str) -> Self
```
✅️完成 · 声明导出路径：三维（`.stage`）为 USD 输出文件（相对路径按仓库根 [`crate::stage::repo_root`] 解析， 开窗后导出一次，可被壳改写）；数据绘图（`.charts`）为 SVG 输出目录（开窗后把每个视图导出成 `<目录>/<file>.svg`，`file` 取 `ChartView::file`，未给则 `案例号_视图号`）。

```rust
Studio::shot(mut self, path: &str) -> Self
```
✅️完成 · 声明首帧出图路径：三维首帧渲染完（面板尚未落笔）落一张纯视口 PNG（相对路径按仓库根解析）。

```rust
Studio::keys<I, S>(mut self, keys: I) -> Self where I: IntoIterator<Item = S>, S: Into<String>,
```
✅️完成 · 声明按键提示（只用于启动时在终端打印一行，键位行为由引擎帧循环固定：Esc / R / 滚轮 / Alt + 左右键拖）。

```rust
Studio::perf_panel(&self) -> Option<(perf::Panel, UiLayer)>
```
✅️完成 · 声明的性能面板配置（未声明为 `None`）。

```rust
Studio::boot<A: App>(self, ctor: impl FnOnce(Studio) -> A) -> Result<(), StudioError>
```
✅️完成 · 启动：开窗 → 落画面 → 用 `ctor` 组装壳 → 跑帧循环直到壳请求关闭（或窗口 × / `GEOM23_FRAMES` 到数）。  # Errors  开窗失败 / 未声明画面 / 壳的 `App::frame` 报错 / 上屏或落盘失败。

```rust
Studio::tick(&mut self, frame: &mut Frame) -> bool
```
✅️完成 · 驱动一帧（壳里唯一的一句 `studio.tick(frame)`）：消息泵 → 输入 → 客户区自适应 → 回放 → 合成 → 上屏。  返回 `true` 表示该关窗（窗口已退出 / 壳按 `Esc` / `GEOM23_FRAMES` 到数）；壳照 V2 写法 `if studio.tick(frame) { frame.request_close(); }`。

```rust
pub use geom23_anim::playback::loop_frame as stage_frame_at;
```
✅️完成 · 墙钟秒 → 舞台帧号：循环回放归 `geom23_anim::playback::loop_frame`（全仓只此一份），这里原样再导出。

## `geom23_studio::perf`

文件：`src/01_common/03_perf/00_mod.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 1 / 函数 1 / 常量 7 / 再导出 4）

```rust
pub use format::{bytes, fps, ms, thousands};
```
✅️完成

```rust
pub use panel::{PanelRect, PanelUi};
```
✅️完成

```rust
pub use rows::{Recorder, Row, Tone};
```
✅️完成

```rust
pub use stats::{Dist, FrameSample, Ledger, Scene, StepRow, DEFAULT_BUDGET_MS, WINDOW};
```
✅️完成

```rust
const TITLE: &str = "性能参数"
```
✅️完成 · 面板抬头（V2 `geom23_perf::TITLE` 同字）。

```rust
const PANEL_MARGIN: f32 = 2.0
```
✅️完成 · 面板距视口左边距 / 上边距（pt）：V2 `common/src/ui/style.rs` 的 `PANEL_MARGIN`（2）。

```rust
const PANEL_WIDTH: f32 = 350.0
```
✅️完成 · 面板宽度（pt）：V2 `common/src/ui/style.rs` 的 `PANEL_WIDTH`（350），全库唯一一档。

```rust
const ROW_FONT: f32 = 12.0
```
✅️完成 · 读数行字号（pt）：V2 `common/src/ui/style.rs` 的 `ROW_FONT`（12）。

```rust
const ROW_GAP: f32 = 0.0
```
✅️完成 · 行间距（pt）：V2 `common/src/ui/style.rs` 的 `ROW_GAP`（0；视觉行盒由 `panel::ROW_HEIGHT` = 24 pt 给）。

```rust
enum Panel
```
成员：`TwoD`, `ThreeD`
✅️完成 · 性能面板类别（`with_perf_panel(perf::D2, UiLayer::Panel)`）。与 V2 `perf::D2` / `perf::D3` 同形。

```rust
Panel::name(self) -> &'static str
```
✅️完成 · 短名（`D2` / `D3`）。

```rust
const D2: Panel = Panel::TwoD
```
✅️完成 · 二维性能面板（`perf::D2`）。

```rust
const D3: Panel = Panel::ThreeD
```
✅️完成 · 三维性能面板（`perf::D3`；V3 引擎暂无 3D 视口，声明它开窗时显式报错）。

## `geom23_studio::perf::format`

文件：`src/01_common/03_perf/01_format.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 4 / 常量 0 / 再导出 0）

```rust
ms(value_ms: f32) -> String
```
✅️完成 · 性能面板的读数排版：毫秒、字节、FPS、千分位整数。  迁自 V2 `02_engine/perf/common/src/format.rs`（逐条同口径，函数名鸿蒙化为 `snake_case`）： - [`ms`]：`<1` ms 印两位小数，其余印 `xx.x` / `xxx.x`（不印 `12.34` 这种假精度）； - [`bytes`]：按 B / KB / MB / GB 自动换算，一位小数； - [`fps`]：一位小数（`"60.0"`），取不到印 `"--"`； - [`thousands`]：千分位逗号（`"1,234,567"`）。 毫秒读数：`0.42` / `12.3` / `123.4`（最小单位 0.1 ms，越小越显两位小数）。

```rust
bytes(value_bytes: u64) -> String
```
✅️完成 · 字节读数：自动升 KB / MB / GB（1024 进制，一位小数）。

```rust
fps(value: Option<f32>) -> String
```
✅️完成 · FPS 读数：一位小数；`None` 印 `"--"`。

```rust
thousands(value: u64) -> String
```
✅️完成 · 千分位整数：`1234567` → `"1,234,567"`。

## `geom23_studio::perf::stats`

文件：`src/01_common/03_perf/02_stats.rs` · 共 30 条（✅️完成 30 / ❌️骨架 0；类型 2 / 函数 27 / 常量 0 / 再导出 1）

```rust
pub use geom23_kernel::ledger::{FrameSample, Scene, StepRow, DEFAULT_BUDGET_MS, WINDOW};
```
✅️完成

```rust
struct Dist
```
成员：`count`, `avg`, `p50`, `p95`, `p99`, `max`
✅️完成 · 分位数分布（面板口径 `f32`：`count` 个样本的 P50 / P95 / P99 / 最大值与均值）。

```rust
Dist::from_samples(samples: &[f32]) -> Option<Self>
```
✅️完成 · 按样本切片算分布（空切片给 `None`）；分位算法归 `geom23_kernel::stats::Dist`。

```rust
struct Ledger
```
✅️完成 · 引擎性能账本：SDK [`sdk::Ledger`] + 建账本时刻（采集启动耗时与单调墙钟）。

```rust
Ledger::new() -> Self
```
✅️完成 · 新账本：预算取 [`DEFAULT_BUDGET_MS`]，从此刻开始计「启动到首帧」。

```rust
Ledger::with_budget_ms(budget_ms: f32) -> Self
```
✅️完成 · 新账本：自定义首帧预算（ms）。

```rust
Ledger::mark_startup(&mut self)
```
✅️完成 · 记下「首帧已出图」：从建账本到现在的墙钟毫秒（只认第一次调用）。

```rust
Ledger::submit(&mut self, sample: FrameSample)
```
✅️完成 · 提交一帧样本：采集进程 CPU / 常驻内存读数与单调墙钟，交 SDK 账本统计。

```rust
Ledger::startup_ms(&self) -> Option<f32>
```
✅️完成 · 启动到首帧（ms）；还没画过首帧给 `None`。

```rust
Ledger::budget_ms(&self) -> f32
```
✅️完成 · 首帧预算（ms）。

```rust
Ledger::set_steps(&mut self, steps: Vec<StepRow>)
```
✅️完成 · 记下最近一帧的渲染步骤。

```rust
Ledger::steps(&self) -> &[StepRow]
```
✅️完成 · 最近一帧的渲染步骤。

```rust
Ledger::set_chain_line(&mut self, line: impl Into<String>)
```
✅️完成 · 记下执行链那一行。

```rust
Ledger::chain_line(&self) -> Option<&str>
```
✅️完成 · 执行链那一行；没设过给 `None`。

```rust
Ledger::set_gpu(&mut self, utilization_pct: Option<f32>, vram_bytes: Option<u64>)
```
✅️完成 · 报 GPU 读数（利用率 %、显存字节）；取不到给 `(None, None)`。

```rust
Ledger::gpu_pct(&self) -> Option<f32>
```
✅️完成 · GPU 利用率（%）。

```rust
Ledger::vram_bytes(&self) -> Option<u64>
```
✅️完成 · 显存占用（字节）。

```rust
Ledger::cpu_pct(&self) -> Option<f32>
```
✅️完成 · 进程 CPU 占用（%，单核满载 = 100%）。

```rust
Ledger::rss_bytes(&self) -> Option<u64>
```
✅️完成 · 进程常驻内存（字节）。

```rust
Ledger::frame_dist(&self) -> Option<Dist>
```
✅️完成 · 帧时间分位（最近 [`WINDOW`] 帧，不含首帧）。

```rust
Ledger::render_dist(&self) -> Option<Dist>
```
✅️完成 · 渲染耗时分位（最近 [`WINDOW`] 帧）。

```rust
Ledger::interaction_dist(&self) -> Option<Dist>
```
✅️完成 · 交互响应分位（最近 [`WINDOW`] 次交互）。

```rust
Ledger::scene_dist(&self, scene: Scene) -> Option<Dist>
```
✅️完成 · 某场景的帧时间分位。

```rust
Ledger::frame_samples(&self) -> usize
```
✅️完成 · 帧时间样本数（滑窗内）。

```rust
Ledger::drops(&self) -> usize
```
✅️完成 · 掉帧数（首帧之后，`frame_ms > budget_ms`）。

```rust
Ledger::hitches(&self) -> usize
```
✅️完成 · 卡顿数（首帧之后，`frame_ms >= 2 × budget_ms`）。

```rust
Ledger::frames(&self) -> usize
```
✅️完成 · 首帧之后的帧数。

```rust
Ledger::fps(&self) -> Option<f32>
```
✅️完成 · FPS：首帧起每帧间隔均值取倒数。

```rust
Ledger::last_alloc_bytes(&self) -> u64
```
✅️完成 · 最近一帧为出图新分配的字节数。

```rust
Ledger::avg_alloc_bytes(&self) -> u64
```
✅️完成 · 分配字节数窗口均值。

## `geom23_studio::perf::rows`

文件：`src/01_common/03_perf/03_rows.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 3 / 函数 6 / 常量 0 / 再导出 0）

```rust
enum Tone
```
成员：`Strong`, `Weak`
✅️完成 · 一行的展示档位（亮度）。

```rust
struct Row
```
成员：`label`, `value`, `tone`
✅️完成 · 面板的一行：固定标签（冒号左边）+ 读数（冒号右边）；`value` 为空时整行只有标签。

```rust
Row::label(label: impl Into<String>) -> Self
```
✅️完成 · 只有固定文字的一行（标题 / 小标题），默认正文档。

```rust
Row::value(mut self, value: impl Into<String>) -> Self
```
✅️完成 · 接上本帧读数。

```rust
Row::weak(mut self) -> Self
```
✅️完成 · 走提示档（白 40%）。

```rust
Row::text(&self) -> String
```
✅️完成 · 整行文字：有读数拼成 `标签：读数`，没有就是标签本身。

```rust
struct Recorder(pub Ledger)
```
✅️完成 · 二维统计账本（[`Ledger`] 的薄壳，方法经 `Deref` 直通）。

```rust
Recorder::new() -> Self
```
✅️完成 · 新账本（从此刻开始计「启动到首帧」）。

```rust
Recorder::panel_rows(&self) -> Vec<Row>
```
✅️完成 · 面板要交的清单（固定顺序；缺数印 `--`，绝不拿 0 冒充实测）。

## `geom23_studio::perf::panel`

文件：`src/01_common/03_perf/04_panel.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 2 / 函数 13 / 常量 7 / 再导出 0）

```rust
const BOARD_RADIUS: f32 = 8.0
```
✅️完成 · 面板圆角（pt）：Ant Design `borderRadiusLG` = 8。

```rust
const BOARD_BORDER: f32 = 1.0
```
✅️完成 · 面板边框线宽（pt）。

```rust
const BOARD_PADDING_X: f32 = 12.0
```
✅️完成 · 板内左右留白（pt）。

```rust
const BOARD_PADDING_Y: f32 = 8.0
```
✅️完成 · 板内上下留白（pt）。

```rust
const ROW_HEIGHT: f32 = 24.0
```
✅️完成 · 一行文本的视觉行盒高（pt）：V2 从 32 收到 24 的那一档。

```rust
const ROW_BASELINE: f32 = 17.0
```
✅️完成 · 行内基线位置（pt，从行盒顶算）：12 pt 字在 24 pt 行盒里视觉居中。

```rust
const SCROLL_LINES_PER_NOTCH: f32 = 3.0
```
✅️完成 · 一次滚轮（一格）滚几行。

```rust
struct PanelRect
```
成员：`x`, `y`, `width`, `height`
✅️完成 · 面板上一块轴对齐矩形（逻辑像素）。

```rust
PanelRect::contains(&self, x: f32, y: f32) -> bool
```
✅️完成 · 点 `(x, y)` 是否落在矩形内（左闭右开）。

```rust
struct PanelUi
```
✅️完成 · 性能面板的落笔器：整形器 + 字形图集 + 滚动状态 + 上一帧板子位置（命中测试用）。  一扇面板一个，由引擎每帧调 [`PanelUi::paint`] 把行清单画到最终帧缓冲上。

```rust
PanelUi::new() -> Result<Self, StudioError>
```
✅️完成 · 建面板落笔器：按候选路径找一份可解析的字体（TrueType / TTC 合集均可；找不到显式报错，不画无字底板充数）。  候选顺序与环境变量 `GEOM23_PANEL_FONT` 的规则归 `geom23_platform::fonts::font_candidates`； `.ttc` 合集（msyh.ttc / simsun.ttc）由 `geom23_text::fontdata::FontData::parse` 取第 0 个面解析。

```rust
PanelUi::with_font(font: FontData) -> Self
```
✅️完成 · 用给定字体建落笔器（测试夹具 / `new` 共用）。  整形器与字形图集各持一份字体字节（`FontData` 是 `Arc` 语义的浅拷贝）。

```rust
PanelUi::set_scale(&mut self, scale: f32)
```
✅️完成 · 设定逻辑 pt → 物理 px 的像素密度（系统 DPI / 96）。  面板仍按 pt 声明版面（宽 350 pt、12 pt 字、24 pt 行高），落笔前统一乘密度换成物理像素： 底板、边框、圆角、文字与行盒都在物理像素上重新排版与栅格化，再 1:1 上屏，避免逻辑画幅被拉伸发虚。

```rust
PanelUi::scale(&self) -> f32
```
✅️完成 · 当前像素密度（逻辑 pt → 物理 px）。

```rust
PanelUi::update_underlay_rows(&mut self, target: &ImageBuffer, rows: &[std::ops::Range<u32>])
```
✅️完成 · 增量刷新面板下方原始视口像素：只把 `rows`（原始像素行号）里落在面板矩形内的行拷进底图。  光追原地写回时画布只更新了这些脏行（其余行还是上一帧面板像素），因此只读这些行即可保持底图最新。

```rust
PanelUi::board(&self) -> PanelRect
```
✅️完成 · 上一帧画出的底板矩形（命中测试 / 验证用）。

```rust
PanelUi::scroll_offset(&self) -> f32
```
✅️完成 · 当前滚动量（px，从内容顶往下滚了多少）。

```rust
PanelUi::content_height(&self) -> f32
```
✅️完成 · 当前内容总高（px，全部折行之后）。

```rust
PanelUi::hits(&self, x: f32, y: f32) -> bool
```
✅️完成 · 指针 `(x, y)`（逻辑像素）是否落在面板底板上（按上一帧画出的板子位置）。

```rust
PanelUi::scroll_by(&mut self, lines: f32) -> bool
```
✅️完成 · 滚轮滚面板：`lines` 与契约 `PointerEvent.wheel_delta.y` 同号（正 = 向上滚 = 看更上面）。 返回面板是否真的滚动了（内容没超过板高时滚不动，调用方据此决定要不要让视口缩放）。

```rust
PanelUi::paint(&mut self, target: &mut ImageBuffer, rows: &[Row])
```
✅️完成 · 把 `rows` 画到 `target`（最终帧缓冲，线性非预乘 RGBA `f32`，逻辑像素 1:1）。  先排版算版面（`geom23_text` 折行）→ 画底板（圆角 + 1 px 边）→ 逐可见行交图集混字形覆盖率。 每帧全量重画（行内读数每帧都在变）。

```rust
PanelUi::paint_into(&mut self, target: &mut ImageBuffer, rows: &[Row], raw_fresh: bool)
```
✅️完成 · 同 [`paint`](Self::paint)，但可说明 `target` 当前是不是刚换上的原始视口帧：  - `raw_fresh = true`：画布是原始视口（新帧 / 首帧）→ 先截取面板矩形底图，再落笔； - `raw_fresh = false`：画布仍是上一帧落好面板的帧 → 先把底图写回抹掉旧面板，再落笔； 底图脏行由 [`update_underlay_rows`](Self::update_underlay_rows) 提前增量刷新。

## `geom23_studio::showcase`

文件：`src/01_common/05_showcase.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 3 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct Show<S: 'static>
```
成员：`build`, `stage`, `canvas`, `mood`, `tab`, `focus`, `run`, `sync`
✅️完成 · 案例交给展示层的全部内容（V2 `geom23_showcase::Show` 同形）：没有实现细节，只有函数指针。

```rust
trait UiHost
```
✅️完成 · 类型擦除的界面运行时（[`Studio`](crate::Studio) 只认这一条 `tick`）。

```rust
UiHost::tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError>
```
✅️完成 · 跑一帧；返回 `true` 表示该关窗（窗口已退出 / Esc / `GEOM23_FRAMES` 到数）。

```rust
struct Showcase<S: 'static>
```
✅️完成 · 一扇「声明式界面 + 3D / 2D 视口」窗口的整帧机器。

```rust
Showcase::new(host: WindowsHost, state: S, show: Show<S>) -> Result<Self, StudioError>
```
✅️完成 · 建展示层：开窗由 [`Studio`](crate::Studio) 传进来；主题取 `show.mood(&state)`，字体 / 环境变量在此读一次。

## `geom23_studio::export_panel`

文件：`src/01_common/06_export_panel.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 1 / 函数 7 / 常量 4 / 再导出 0）

```rust
const PANEL_MARGIN: f32 = 10.0
```
✅️完成 · 面板距视口右边 / 上边（pt）。

```rust
const BUTTON_WIDTH_PT: f32 = 176.0
```
✅️完成 · 按钮宽（pt）。

```rust
const BUTTON_HEIGHT_PT: f32 = 32.0
```
✅️完成 · 按钮高（pt）。

```rust
const BUTTON_LABEL: &str = "导出 USD 场景…"
```
✅️完成 · 按钮文字（与 V2 `ExportPanel` 同字）。

```rust
struct ExportPanel
```
✅️完成 · 导出按钮面板的落笔器：字体 + 整形器 + 字形图集 + 上一帧按钮矩形（逻辑 pt，命中用）。

```rust
ExportPanel::new() -> Result<Self, StudioError>
```
✅️完成 · 建面板落笔器：优先随 SDK 内置的 HarmonyOS Sans SC，其次系统字体候选；都失败显式报错。  # Errors  找不到 / 解析不了任何字体时返回错误（不画无字底板充数）。

```rust
ExportPanel::with_font(font: FontData) -> Self
```
✅️完成 · 用给定字体建落笔器（测试夹具 / `new` 共用）。

```rust
ExportPanel::set_scale(&mut self, scale: f32)
```
✅️完成 · 设定逻辑 pt → 物理 px 的像素密度（DPI / 96）：变了就按新像素字号重建图集并清排版缓存。

```rust
ExportPanel::scale(&self) -> f32
```
✅️完成 · 当前像素密度。

```rust
ExportPanel::rect(&self) -> [f32; 4]
```
✅️完成 · 上一帧落笔的按钮矩形（逻辑 pt）。

```rust
ExportPanel::hits(&self, pos: [f64; 2]) -> bool
```
✅️完成 · 命中测试：逻辑 pt `(x, y)` 是否落在按钮上。

```rust
ExportPanel::paint(&mut self, target: &mut ImageBuffer, logical: (f32, f32))
```
✅️完成 · 落笔整块面板（底板 + 边框 + 居中文字），并记下按钮矩形供下一帧命中。  `logical` 是当前逻辑画幅（pt）；落笔前统一乘像素密度换成物理像素（与性能面板同口径）。

## `geom23_studio::color_bar`

文件：`src/01_common/07_colorbar.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct ColorBarSpec
```
成员：`title`, `colors`, `tick_labels`
✅️完成 · 颜色条声明（案例侧填；颜色自下而上：下标 0 = 最小值处，末位 = 最大值处）。

## `geom23_studio::style`

文件：`src/02_2d/00_style.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 5 / 函数 13 / 常量 3 / 再导出 1）

```rust
pub use geom23_contracts::curve::{CapStyle as LineCap, FillRule, JoinStyle as LineJoin};
```
✅️完成

```rust
struct Vec2
```
成员：`x`, `y`
✅️完成 · 二维点（设计稿坐标；与契约 `Point2D` 同义，多一个 `new` 构造器，声明侧写起来短）。

```rust
Vec2::new(x: f64, y: f64) -> Self
```
✅️完成 · 点 `(x, y)`。

```rust
Vec2::to_point(self) -> Point2D
```
✅️完成 · 转契约点。

```rust
Vec2::distance(self, other: Self) -> f64
```
✅️完成 · 两点距离（公式归 SDK `geom23_math::vec2::distance`）。

```rust
struct Rgba
```
成员：`r`, `g`, `b`, `a`
✅️完成 · 线性、非预乘四通道颜色（`f32`，与契约 `Color4` 同口径）。

```rust
const BLACK: Self = Self { r: 0.0, g: 0.0, b: 0.0, a: 1.0, }
```
✅️完成 · 全黑不透明（V2 案例 `Rgba::BLACK` 同值）。

```rust
const WHITE: Self = Self { r: 1.0, g: 1.0, b: 1.0, a: 1.0, }
```
✅️完成 · 全白不透明（V2 案例 `Rgba::WHITE` 同值）。

```rust
Rgba::new(r: f32, g: f32, b: f32, a: f32) -> Self
```
✅️完成 · 直接给线性非预乘四通道（不折传递函数）。

```rust
Rgba::from_hex(rgb: u32) -> Self
```
✅️完成 · sRGB 十六进制色（`0xRRGGBB`）→ 线性不透明（转发 `geom23_math::color::srgb_hex`）。

```rust
Rgba::to_color4(self) -> Color4
```
✅️完成 · 转契约色（线性非预乘 `Color4`）。

```rust
struct Paint
```
✅️完成 · 画笔：一个纯色（V2 `Paint`：`Paint::from_hex` / `Paint::WHITE` / `Paint::solid`）。

```rust
const WHITE: Self = Self { color: Rgba::WHITE }
```
✅️完成 · 纯白不透明。

```rust
Paint::solid(color: Rgba) -> Self
```
✅️完成 · 纯色画笔（线性非预乘）。

```rust
Paint::from_hex(rgb: u32) -> Self
```
✅️完成 · sRGB 十六进制色画笔（`0xRRGGBB` → 线性）。

```rust
Paint::color(self) -> Rgba
```
✅️完成 · 画笔颜色（线性非预乘）。

```rust
struct Stroke
```
成员：`width`, `cap`, `join`, `miter_limit`
✅️完成 · 描边参数：线宽 + 端帽 + 接头 + 斜接上限（V2 `Stroke::new(..).with_cap(..).with_join(..)` 同形）。

```rust
Stroke::new(width: f64) -> Self
```
✅️完成 · 默认描边：线宽 `width`、平头、斜接、斜接上限 4。

```rust
Stroke::with_cap(mut self, cap: LineCap) -> Self
```
✅️完成 · 换端帽。

```rust
Stroke::with_join(mut self, join: LineJoin) -> Self
```
✅️完成 · 换接头。

```rust
Stroke::with_miter_limit(mut self, miter_limit: f32) -> Self
```
✅️完成 · 换斜接上限。

```rust
struct Grid
```
成员：`step`, `color`
✅️完成 · 无限画布底格：世界间距 + 线色（网格按视图可见范围现算，对齐间距整数倍）。

## `geom23_studio::shape`

文件：`src/02_2d/01_shape.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 5 / 函数 10 / 常量 0 / 再导出 1）

```rust
pub use geom23_geom2d::poly::{FIRST_VERTEX_UP, STAR_INNER_RATIO};
```
✅️完成 · 星形内外半径比与首顶点朝向归 `geom23_geom2d::poly`（全仓只此一份），这里原样再导出， 供案例声明与 `04_backdrop` 的几何落盘共用。

```rust
enum Geometry
```
成员：`Star`, `Rect`, `Circle`, `Polygon`, `Line`
✅️完成 · 图形几何（设计稿坐标）。

```rust
Geometry::center(&self) -> Vec2
```
✅️完成 · 旋转中心（矩形取中心、直线取中点、其余取自身中心）。

```rust
struct Samples
```
成员：`times`, `values`
✅️完成 · 一条时间码采样轨道：帧号 → 数值（USD `timeSamples` 口径：先采样、后插值）。

```rust
struct ShapeEdit
```
成员：`rotate`, `translate_y`
✅️完成 · 图形的时间码采样动画（V2 `ShapeEdit`：`star.edit.rotate_samples(..)` / `translate_y_samples(..)`）。

```rust
ShapeEdit::rotate_samples(&mut self, times: &[f64], degrees: &[f64]) -> &mut Self
```
✅️完成 · 写旋转采样：`times` 帧号、`degrees` 旋转角（度）；两列等长，不等长按短的一列截断。

```rust
ShapeEdit::translate_y_samples(&mut self, times: &[f64], offsets: &[f64]) -> &mut Self
```
✅️完成 · 写纵向位移采样：`times` 帧号、`offsets` 位移（设计稿单位，正向下）。

```rust
struct Shape
```
成员：`geometry`, `stroke`, `paint`, `fill`, `edit`, `transform`
✅️完成 · 一张二维图形（声明值）：几何 + 描边 + 画色 + 填充 + 采样动画。

```rust
Shape::filled(mut self, paint: Paint, rule: FillRule) -> Self
```
✅️完成 · 加填充（`paint` + 填充规则），消费自身便于链式声明： `.filled(Paint::from_hex(0x2255CC), FillRule::NonZero)`。

```rust
Shape::transformed(mut self, transform: Option<AffineTransform>) -> Self
```
✅️完成 · 设通用仿射（`None` 清回单位阵）；落图与命中 / 包围框共用。

```rust
struct Shapes
```
✅️完成 · 二维图形生成器（V2 `Shapes` 同名同参，方法名按 V3 风格蛇形）。

```rust
Shapes::star(&self, center: Vec2, radius: f64, stroke: Stroke, paint: Paint) -> Shape
```
✅️完成 · 五角星（首尖朝上、内半径 = 外半径 × [`STAR_INNER_RATIO`]）。

```rust
Shapes::rect( &self, x: f64, y: f64, width: f64, height: f64, corner_radius: f64, stroke: Stroke, paint: Paint, ) -> Shape
```
✅️完成

```rust
Shapes::circle(&self, center: Vec2, radius: f64, stroke: Stroke, paint: Paint) -> Shape
```
✅️完成 · 圆。

```rust
Shapes::polygon( &self, center: Vec2, radius: f64, sides: usize, corner_radius: f64, stroke: Stroke, paint: Paint, ) -> Shape
```
✅️完成 · 圆角正多边形（`sides` 边、外接圆半径 `radius`、圆角 `corner_radius`、首顶点朝上）。

```rust
Shapes::line(&self, from: Vec2, to: Vec2, stroke: Stroke, paint: Paint) -> Shape
```
✅️完成 · 直线（`from` → `to`）。

## `geom23_studio::canvas`

文件：`src/02_2d/02_canvas.rs` · 共 21 条（✅️完成 21 / ❌️骨架 0；类型 2 / 函数 18 / 常量 1 / 再导出 0）

```rust
const FPS: f64 = 24.0
```
✅️完成 · 舞台时间码的默认帧率（与 V2 同口径 24 fps：120 帧 = 5 秒一圈）。

```rust
struct InfiniteCanvas
```
✅️完成 · 无限画布组件（V2 `InfiniteCanvas` 同形）：`InfiniteCanvas::new().with_grid(间距, 线色)`。  网格由引擎按当前视图可见范围现算（对齐间距整数倍的世界坐标细线），平移 / 缩放时自动延伸； 空白处按住左键拖动 = 平移，滚轮 = 以客户区中心为锚缩放。

```rust
InfiniteCanvas::new() -> Self
```
✅️完成 · 空组件（不画格）。

```rust
InfiniteCanvas::with_grid(mut self, step: f64, color: Rgba) -> Self
```
✅️完成 · 带底格：世界间距 `step`（设计稿单位）+ 线色 `color`（线性非预乘）。

```rust
InfiniteCanvas::grid(&self) -> Option<Grid>
```
✅️完成 · 底格配置。

```rust
struct Canvas
```
✅️完成 · 一张**画**的声明值：设计稿画幅 / 底色 / 无限画布 / 图层清单 / 时间轴。  图层号越小越靠下（0 底）；同层按 [`draw`] 调用顺序叠放。画幅只是设计稿登记， 实际输出尺寸由窗口客户区决定（内容外接盒等比适配进画幅）。

```rust
Canvas::new(width: u32, height: u32) -> Self
```
✅️完成 · 建一张空画：设计稿 `width × height`、黑底、无图层、时间范围 `0..=0`（静态画）。

```rust
Canvas::clear(&mut self, color: Rgba)
```
✅️完成 · 底色（`Canvas::new` 默认黑底）。

```rust
Canvas::attach_infinite(&mut self, infinite: InfiniteCanvas)
```
✅️完成 · 挂上无限画布组件（声明「这里有格、间距、线色」这一句，网格与视图都在引擎里）。

```rust
Canvas::time_code(&self, frame: f64) -> f64
```
✅️完成 · 帧号 → 舞台时间码：24 fps 口径下时间码就是帧号本身（采样表 `rotate_samples(&times, ..)` 用同一把尺）。

```rust
Canvas::time_range(&mut self, start: f64, end: f64)
```
✅️完成 · 一圈写成舞台的时间范围（帧号）：回放按它循环；回放由壳按墙钟走，画面只声明范围。

```rust
Canvas::width(&self) -> u32
```
✅️完成 · 设计稿画幅（宽）。

```rust
Canvas::height(&self) -> u32
```
✅️完成 · 设计稿画幅（高）。

```rust
Canvas::background(&self) -> Rgba
```
✅️完成 · 底色。

```rust
Canvas::grid(&self) -> Option<Grid>
```
✅️完成 · 无限画布底格（`None` = 未挂无限画布）。

```rust
Canvas::shape(&self, layer: u8, index: usize) -> Option<&Shape>
```
✅️完成 · 取某层某张图形（`02_2d/05_interaction2d` 选中态按层号 + 下标回写用）。

```rust
Canvas::shape_mut(&mut self, layer: u8, index: usize, shape: Shape) -> bool
```
✅️完成 · 改写某层某张图形（选中把手拖动改几何后回写画布）；越界返回 `false`。

```rust
Canvas::layers(&self) -> &BTreeMap<u8, Vec<Shape>>
```
✅️完成 · 图层清单（层号 → 该层图形，按层号升序）。

```rust
Canvas::fps(&self) -> f64
```
✅️完成 · 舞台帧率（fps）。

```rust
Canvas::time_range_value(&self) -> (f64, f64)
```
✅️完成 · 舞台时间范围（帧号，`(起点, 终点)`）。

```rust
draw(canvas: &mut Canvas, shape: &Shape, layer: u8)
```
✅️完成 · 绘制函数（V2 `draw(&mut canvas, &图形, 图层号)` 同名同义）：把 [`Shape`] 记到画布的指定图层上。  图层号越小越靠下、越大越靠上；同层按调用顺序叠放；带采样的图形每帧按当前舞台帧号求值。

## `geom23_studio::backdrop`

文件：`src/02_2d/03_backdrop.rs` · 共 24 条（✅️完成 24 / ❌️骨架 0；类型 2 / 函数 17 / 常量 5 / 再导出 0）

```rust
const MOTION_MARGIN: f64 = 80.0
```
✅️完成 · 内容外接盒外扩的设计稿余量：兜住描边半宽（最大 4）与动画摆动（旋转最远到半径 70、纵向位移 ±18）。

```rust
const SCREEN_PADDING: f64 = 24.0
```
✅️完成 · 视图适配时输出画幅四周留的像素边距。

```rust
const MIN_ZOOM_RATIO: f64 = 0.25
```
✅️完成 · 缩放下限（相对基准视图的倍率）。

```rust
const MAX_ZOOM_RATIO: f64 = 16.0
```
✅️完成 · 缩放上限（相对基准视图的倍率）。

```rust
const GRID_LAYER_NAME: &str = "网格（无限画布底格）"
```
✅️完成 · 网格底格层的登记名。

```rust
struct Layer
```
成员：`number`, `name`, `node`
✅️完成 · 图层登记：层号（网格底格为 `None`）、名字、对应的编组节点号。  `geom23_scene2d::Node` 没有名称字段，图层名在这里并列登记（见协作看板）。

```rust
struct Backdrop
```
✅️完成 · 一幅落成 V3 显示树的画面：树 + 视图 + 图层登记 + 动画轨道 + 输出尺寸。

```rust
Backdrop::compile(canvas: &Canvas, width: u32, height: u32) -> Result<Self, StudioError>
```
✅️完成 · 把声明式 [`Canvas`] 落成 `width × height` 像素输出的显示树（停在第 0 帧）。  根下**直接**挂各图层隔离编组（网格层在最底，其后按层号升序）：不套穿透视口组， `composite_cached` 才能对每个图层组走缓存；视图变换逐个写在各图层编组上。

```rust
Backdrop::scene(&self) -> &Scene
```
✅️完成 · 显示树（交 `composite` / `composite_cached` 合成，或给上层挂载同一份画面）。

```rust
Backdrop::view(&self) -> AffineTransform
```
✅️完成 · 当前视图变换（`p' = p · 当前视图`，设计稿坐标 → 输出像素）。

```rust
Backdrop::base_view(&self) -> AffineTransform
```
✅️完成 · 基准视图（内容适配进输出画幅，交互前的视图）。

```rust
Backdrop::layers(&self) -> &[Layer]
```
✅️完成 · 图层登记（第 0 条是网格底格层（若挂了无限画布），其后是各矢量图层，按层号升序）。

```rust
Backdrop::size(&self) -> (u32, u32)
```
✅️完成 · 输出像素尺寸 `(宽, 高)`。

```rust
Backdrop::frame(&self) -> f64
```
✅️完成 · 当前停在第几帧（舞台帧号）。

```rust
Backdrop::fps(&self) -> f64
```
✅️完成 · 舞台帧率（fps）。

```rust
Backdrop::time_range(&self) -> (f64, f64)
```
✅️完成 · 舞台时间范围（帧号，`(起点, 终点)`）。

```rust
Backdrop::background(&self) -> Color4
```
✅️完成 · 底色（线性非预乘）。

```rust
Backdrop::set_frame(&mut self, frame: f64) -> Result<(), StudioError>
```
✅️完成 · 采样到第 `frame` 帧：各动画曲线按 `frame / fps` 秒求值，写进节点 `transform`。

```rust
Backdrop::set_view(&mut self, view: AffineTransform) -> Result<(), StudioError>
```
✅️完成 · 换视图：把当前视图写到每个图层编组自己的 `transform`（`node_mut` 推进该组版本， 缓存按键含节点自身版本 → 自然失效；不碰兄弟节点也不整树 `touch`）→ 网格按新可见范围重算。

```rust
Backdrop::pan_by(&mut self, dx: f64, dy: f64) -> Result<(), StudioError>
```
✅️完成 · 按输出像素平移视图 `(dx, dy)`（拖动平移）。

```rust
Backdrop::zoom_at(&mut self, anchor: Vec2, factor: f64) -> Result<(), StudioError>
```
✅️完成 · 以输出像素点 `anchor` 为锚缩放 `factor` 倍（>1 放大）；超出 [`MIN_ZOOM_RATIO`]..=[`MAX_ZOOM_RATIO`] 的倍率直接忽略。

```rust
Backdrop::reset_view(&mut self) -> Result<(), StudioError>
```
✅️完成 · 视图回到基准（内容适配画幅）。

```rust
Backdrop::render( &mut self, cache: &mut CompositionCache, samples: u32, ) -> Result<ImageBuffer, StudioError>
```
✅️完成 · 合成一帧：`composite_cached` 走隔离组缓存（只改个别图层时其余图层命中缓存）。  `samples` 是每像素子采样数（抗锯齿）：1 = 最快，4 = 与默认出图同口径。

```rust
Backdrop::render_into( &mut self, cache: &mut CompositionCache, samples: u32, canvas: &mut Option<ImageBuffer>, ) -> Result<(), StudioError>
```
✅️完成 · 合成一帧进调用方复用的画布（`canvas` 尺寸不符 / 为空时按输出尺寸重建）。  与 [`Self::render`] 同一口径，只是跨帧复用同一块 `ImageBuffer`：省掉每帧新分配画布 + 首次写入的缺页清零（1280×720 RGBA f32 一块 14.7 MB），背景由 `composite_cached_into` 整幅重写。

## `geom23_studio::interaction2d::handle`

文件：`src/02_2d/05_interaction2d/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_geom2d::handle::{anchors, inside, pick, resize, Handle, Resize, MIN_SCALE};
```
✅️完成

## `geom23_studio::interaction2d::spatial`

文件：`src/02_2d/05_interaction2d/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_geom2d::spatial::{DrawBatch, SpatialGrid};
```
✅️完成

## `geom23_studio::interaction2d`

文件：`src/02_2d/05_interaction2d/00_mod.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 6）

```rust
pub use handle::{Handle, Resize};
```
✅️完成

```rust
pub use history::History;
```
✅️完成

```rust
pub use hit::shape_bounds;
```
✅️完成

```rust
pub use multi::{marquee_hits, rect_from_points, GroupTable, ItemId, SelectionSet};
```
✅️完成

```rust
pub use selection::Selection;
```
✅️完成

```rust
pub use spatial::{DrawBatch, SpatialGrid};
```
✅️完成

## `geom23_studio::interaction2d::style`

文件：`src/02_2d/05_interaction2d/01_style.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 0 / 常量 6 / 再导出 0）

```rust
const COLOR: u32 = geom23_editor::overlay::SELECTION_COLOR
```
✅️完成 · 二维选中把手的样式表（画法与默认值唯一真值已迁 `geom23_editor::overlay`）： 这里只做屏幕像素口径的别名再导出，并保留命中 / 拖动容差的产品参数。 单位：全部是屏幕像素（画布坐标，原点左上、y 向下）；颜色 sRGB `#RRGGBB`。 包围框与把手的颜色（蓝，sRGB `#2D8CFF`）。

```rust
const BOX_WIDTH: f64 = geom23_editor::overlay::SELECTION_BOX_WIDTH
```
✅️完成 · 包围框描边线宽（像素）。

```rust
const GRIP_SIDE: f64 = geom23_editor::overlay::HANDLE_SIDE
```
✅️完成 · 把手方块边长（像素）：四角四边共 8 个，都按这个边长画在框上。

```rust
const PICK_RADIUS: f64 = GRIP_SIDE * 0.5 + 2.0
```
✅️完成 · 拾取容差（像素）：指针离把手中心在 `半边长 + 余量` 之内算按中。

```rust
const DRAG_THRESHOLD: f64 = 2.0
```
✅️完成 · 拖动阈值（像素）：按下后指针移动超过这个距离才算真正拖动，单纯点击不会把图形挪偏。

```rust
const PICK_TOLERANCE: f64 = 4.0
```
✅️完成 · 图形表面命中容差（像素）：点在描边半宽 + 该余量内算命中。

## `geom23_studio::interaction2d::hit`

文件：`src/02_2d/05_interaction2d/02_hit.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 4 / 常量 0 / 再导出 0）

```rust
animation_affine(shape: &Shape, frame: f64) -> AffineTransform
```
✅️完成 · 图形的动画仿射（舞台帧号求值，口径与 `04_backdrop::set_frame` 一致）： 绕基准中心旋转 `θ`（度）再纵向平移 `dy`。

```rust
shape_bounds(shape: &Shape, frame: f64) -> Option<Rect2D>
```
✅️完成 · 图形的最外包围框（世界坐标，按 `frame` 帧的动画几何）：路径包围盒外扩 「描边半幅 × 斜接上限 + 框线半幅」；旋转动画取四角外接盒。

```rust
hit_surface(shape: &Shape, frame: f64, pointer: Vec2, tolerance: f64) -> bool
```
✅️完成 · 指针是否命中这张图形「看得见的表面」（描边带 ∪ 已填充内部）；`tolerance` 为世界单位余量。  几何判定归 `geom23_scene2d::hit::hit_surface`（绕数 / 点到线段 / 曲线展平全在 SDK）， 本函数只做「按帧动画仿射逆变换 + 取图形路径 + 折算描边半宽」。

```rust
hit_interior(shape: &Shape, frame: f64, pointer: Vec2) -> bool
```
✅️完成 · 指针是否在这张图形的任一闭合子路径内部（不看是否填充，也不看描边宽度）。

## `geom23_studio::interaction2d::selection`

文件：`src/02_2d/05_interaction2d/03_selection.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 1 / 函数 21 / 常量 0 / 再导出 0）

```rust
struct Selection
```
✅️完成 · 选中态：持一张选中的图形；按指针「按下 → 拖动 → 松开」改它，`draw` 叠蓝色包围框与把手。

```rust
Selection::new(shape: Shape) -> Self
```
✅️完成 · 选中一张图形（按下前，包围框就显示出来）。

```rust
Selection::shape(&self) -> &Shape
```
✅️完成 · 选中的图形（未叠加动画的基准几何）。

```rust
Selection::into_shape(self) -> Shape
```
✅️完成 · 交出选中的图形（结束选中态）。

```rust
Selection::set_frame(&mut self, frame: f64)
```
✅️完成 · 同步舞台帧号：包围框按这一时刻的动画几何求值。

```rust
Selection::frame(&self) -> f64
```
✅️完成 · 当前舞台帧号。

```rust
Selection::set_world_per_pixel(&mut self, world_per_px: f64)
```
✅️完成 · 同步「一像素 = 多少世界单位」（`1 / 当前视图缩放`）。

```rust
Selection::world_per_pixel(&self) -> f64
```
✅️完成 · 当前像素 → 世界换算比。

```rust
Selection::adopt(&mut self, shape: Shape)
```
✅️完成 · 把选中态切到同一图形的更新版本（帧 / 像素折算不变；多选成组拖动回写用）。

```rust
Selection::bounds(&self) -> Option<Rect2D>
```
✅️完成 · 图形的最外包围框（世界坐标，按当前帧的动画几何外扩）。

```rust
Selection::active(&self) -> Option<Handle>
```
✅️完成 · 这一刻正按着哪个把手（没在拖时是 `None`）。

```rust
Selection::handle_at(&self, pointer: Vec2) -> Option<Handle>
```
✅️完成 · 指针压在哪：先比 8 个拉伸把手（像素容差折算世界单位），再判框内（`Move`）。

```rust
Selection::press(&mut self, pointer: Vec2) -> Option<Handle>
```
✅️完成 · 按下：命中把手或框内就抓住它并拍一张起始快照；落在框外返回 `None`。

```rust
Selection::press_move(&mut self, pointer: Vec2) -> bool
```
✅️完成 · 只按「移动」开始拖（刚点选中的图形一律先移动；8 个拉伸把手要下一次按才生效）。

```rust
Selection::drag(&mut self, pointer: Vec2) -> bool
```
✅️完成 · 拖动到 `pointer`（世界坐标）：按按中的把手把起始快照折成新几何，重新写回 `self.shape`。 返回本次是否真的改了图形（没在拖、或还没越过拖动阈值时为 `false`）。

```rust
Selection::release(&mut self)
```
✅️完成 · 松开：结束这次拖动（没在拖时无操作）。

```rust
Selection::draw(&self, target: &mut ImageBuffer, view: &AffineTransform)
```
✅️完成 · 把蓝色包围框与 8 个把手叠到像素目标上（图形本体请先落笔）。  `view` 是当前视图（设计稿世界坐标 → 输出像素，取 `Backdrop::view()`）；框线与把手按屏幕像素画。

```rust
draw_bounds(target: &mut ImageBuffer, frame: Rect2D, view: &AffineTransform)
```
✅️完成 · 把世界矩形 `frame` 经视图投成屏幕像素框，画蓝框 + 8 个把手方块（多选 / 框选复用）。  叠加树与屏幕折算唯一真值是 `geom23_editor::overlay::OverlayTree`； 本函数只把 SDK 给出的矩形逐项落像素。

```rust
draw_guides( target: &mut ImageBuffer, guides: &[geom23_editor::overlay::Guide], view: &AffineTransform, )
```
✅️完成 · 把一组世界坐标参考线（含显隐）叠到像素目标上；绘制口径同 `geom23_editor::overlay`。

```rust
draw_overlay( target: &mut ImageBuffer, tree: &geom23_editor::overlay::OverlayTree, view: &AffineTransform, )
```
✅️完成 · 按 SDK 叠加树给出的有序矩形落像素（参考线在前、包围框在后、把手最上）。

```rust
translate_geometry(geometry: &Geometry, dx: f64, dy: f64) -> Geometry
```
✅️完成 · 平移几何（世界坐标增量）。

```rust
resize_geometry(geometry: &Geometry, resize: Resize) -> Geometry
```
✅️完成 · 缩放置换几何：`p' = anchor + (p − anchor) · (sx, sy)`。  矩形 / 直线逐轴精确；星 / 圆 / 多边形中心逐轴、半径按 `(sx + sy) / 2` 等比折算 （V3 几何是参数化的，不展开成通用路径）。

## `geom23_studio::interaction2d::history`

文件：`src/02_2d/05_interaction2d/04_history.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 1 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct History
```
✅️完成 · 画布编辑历史（快照式撤销 / 重做栈）。

```rust
History::new() -> Self
```
✅️完成 · 默认最多保留 64 步撤销。

```rust
History::with_limit(limit: usize) -> Self
```
✅️完成 · 指定撤销栈容量（至少 1 步）。

```rust
History::record(&mut self, label: impl Into<String>, before: Canvas)
```
✅️完成 · 记录一次编辑的「编辑前快照」；清空重做栈，超出容量丢最老一步。

```rust
History::undo(&mut self, canvas: &mut Canvas) -> Option<String>
```
✅️完成 · 撤销：把 `canvas` 换成撤销栈顶快照，并把原画布压进重做栈；返回被撤销的操作名。

```rust
History::redo(&mut self, canvas: &mut Canvas) -> Option<String>
```
✅️完成 · 重做：把 `canvas` 换成重做栈顶快照并压回撤销栈；返回被重做的操作名。

```rust
History::can_undo(&self) -> bool
```
✅️完成 · 是否可撤销。

```rust
History::can_redo(&self) -> bool
```
✅️完成 · 是否可重做。

```rust
History::undo_depth(&self) -> usize
```
✅️完成 · 撤销栈深度。

```rust
History::redo_depth(&self) -> usize
```
✅️完成 · 重做栈深度。

```rust
History::last_label(&self) -> Option<&str>
```
✅️完成 · 最近一步可撤销操作名（无则 `None`）。

```rust
History::clear(&mut self)
```
✅️完成 · 清空两栈。

## `geom23_studio::interaction2d::multi`

文件：`src/02_2d/05_interaction2d/05_multi.rs` · 共 32 条（✅️完成 32 / ❌️骨架 0；类型 4 / 函数 28 / 常量 0 / 再导出 0）

```rust
struct ItemId
```
成员：`layer`, `index`
✅️完成 · 二维图形定位（层号 + 该层下标）。

```rust
struct Member
```
成员：`id`, `selection`
✅️完成 · 多选集合中的一个成员。

```rust
struct SelectionSet
```
✅️完成 · 二维多选集合：1 个成员时行为与 [`Selection`] 完全一致；多个成员时按并集包围框成组移动 / 拉伸。

```rust
SelectionSet::new() -> Self
```
✅️完成 · 空集合。

```rust
SelectionSet::from_canvas(canvas: &Canvas, ids: &[ItemId], frame: f64, world_per_px: f64) -> Self
```
✅️完成 · 用画布上的若干图形建立选中集合（不存在的定位跳过）。

```rust
SelectionSet::push(&mut self, canvas: &Canvas, id: ItemId, frame: f64, world_per_px: f64) -> bool
```
✅️完成 · 加入一个图形（已含则跳过）；返回是否新加入。

```rust
SelectionSet::len(&self) -> usize
```
✅️完成 · 成员数。

```rust
SelectionSet::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

```rust
SelectionSet::contains(&self, id: ItemId) -> bool
```
✅️完成 · 是否包含某图形。

```rust
SelectionSet::members(&self) -> &[Member]
```
✅️完成 · 全部成员（顺序即加入顺序）。

```rust
SelectionSet::shapes(&self) -> Vec<(ItemId, Shape)>
```
✅️完成 · 每个成员的最新图形（供回写画布）。

```rust
SelectionSet::set_frame(&mut self, frame: f64)
```
✅️完成 · 同步当前帧。

```rust
SelectionSet::set_world_per_pixel(&mut self, world_per_px: f64)
```
✅️完成 · 同步「一像素折多少世界单位」。

```rust
SelectionSet::bounds(&self) -> Option<Rect2D>
```
✅️完成 · 选中集合的并集包围框（世界坐标）。

```rust
SelectionSet::active(&self) -> Option<Handle>
```
✅️完成 · 这一刻正按着哪个把手。

```rust
SelectionSet::handle_at(&self, pointer: Vec2) -> Option<Handle>
```
✅️完成 · 指针压在哪：单个成员交给 [`Selection::handle_at`]；多成员按并集框拾取。

```rust
SelectionSet::press(&mut self, pointer: Vec2) -> Option<Handle>
```
✅️完成 · 按下：命中把手或框内就抓住并拍起始快照。

```rust
SelectionSet::press_move(&mut self, pointer: Vec2) -> bool
```
✅️完成 · 只按「移动」开始拖（刚选中的图形 / 组一律先移动）。

```rust
SelectionSet::drag(&mut self, pointer: Vec2) -> Vec<(ItemId, Shape)>
```
✅️完成 · 拖动到 `pointer`（世界坐标）：返回本次真的改了的成员图形（空 = 没改）。

```rust
SelectionSet::release(&mut self)
```
✅️完成 · 松开：结束这次拖动。

```rust
SelectionSet::draw(&self, target: &mut geom23_image::buffer::ImageBuffer, view: &AffineTransform)
```
✅️完成 · 把选中叠加层叠到像素目标上：单成员交给 [`Selection::draw`]；多成员画并集蓝框 + 8 把手。

```rust
union_rect(a: Rect2D, b: Rect2D) -> Rect2D
```
✅️完成 · 世界矩形并集：公式归 `geom23_math::vec2::union_rect`（全仓一份）。

```rust
rect_from_points(a: Vec2, b: Vec2) -> Rect2D
```
✅️完成 · 两个世界点规范化成矩形（框选橡皮筋）：公式归 `geom23_math::vec2::rect_of`。

```rust
marquee_hits(canvas: &Canvas, frame: f64, rect: Rect2D) -> Vec<ItemId>
```
✅️完成 · 框选：返回包围框中心落在 `rect` 内的全部图形（层号升序、层内下标升序）。

```rust
struct GroupTable
```
✅️完成 · 编组表：把当前多选成员记成一组；之后点击任一成员即可选中整组。

```rust
GroupTable::new() -> Self
```
✅️完成 · 空表。

```rust
GroupTable::group(&mut self, items: &[ItemId]) -> Option<usize>
```
✅️完成 · 把 `items` 编成一组（少于 2 个成员不建组）；若成员已在旧组里会先从旧组移出。 返回新组号；未成组返回 `None`。

```rust
GroupTable::ungroup(&mut self, id: ItemId) -> Option<Vec<ItemId>>
```
✅️完成 · 解散包含 `id` 的组；返回被解散的成员列表（没有组则 `None`）。

```rust
GroupTable::expand(&self, id: ItemId) -> Vec<ItemId>
```
✅️完成 · 点中 `id` 时应当选中的全部成员：属于某组则返回整组，否则只有它自己。

```rust
GroupTable::len(&self) -> usize
```
✅️完成 · 组数。

```rust
GroupTable::is_empty(&self) -> bool
```
✅️完成 · 是否没有组。

```rust
GroupTable::clear(&mut self)
```
✅️完成 · 清空。

## `geom23_studio::stage`

文件：`src/03_3d/00_stage/00_mod.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 7）

```rust
pub use builder::{CameraActor, Edit, LightActor, MaterialBind, MeshActor, Meshes, Stage};
```
✅️完成

```rust
pub use import::{Imported, DEFAULT_EXTENT, TEXTURE_CACHE_DIR};
```
✅️完成

```rust
pub use model::{CameraItem, Entity, LightItem, Material, MaterialTextures, Model};
```
✅️完成

```rust
pub use sdr::ShaderDef;
```
✅️完成

```rust
pub use types::{ Camera, Color, Displacement, Geom, Light, LightKind, ModelKind, Preview, Shaping, Surface, Vec3, };
```
✅️完成

```rust
pub use usd::{to_usda, write_usda};
```
✅️完成

```rust
pub use view::{Orbit, StageRuntime};
```
✅️完成

```rust
repo_root() -> PathBuf
```
✅️完成 · 仓库根：从当前目录逐级往上找同时含 `01_geom23` 与 `05_example` 的目录；找不到就用当前目录 （导出 / 出图 / 读 `defs/` 的相对路径都以它为准，免得从 `05_example` 或仓库根启动落点不一致）。

```rust
resolve_path(path: &str) -> PathBuf
```
✅️完成 · 相对路径按 [`repo_root`] 解析；绝对路径原样返回。

## `geom23_studio::stage::types`

文件：`src/03_3d/00_stage/01_types.rs` · 共 53 条（✅️完成 53 / ❌️骨架 0；类型 11 / 函数 40 / 常量 2 / 再导出 0）

```rust
type Vec3 = Point3D
```
✅️完成 · 三维点（世界坐标，Y 上，单位米）：V3 契约 [`Point3D`] 的引擎别名，不再另造结构。

```rust
struct Color
```
成员：`r`, `g`, `b`
✅️完成 · 线性、非预乘 RGB 颜色（`f32`；`Color::new(r, g, b)` 与 V2 同形）。

```rust
Color::new(r: f32, g: f32, b: f32) -> Self
```
✅️完成 · 线性 RGB（不折传递函数）。

```rust
const BLACK: Self = Self::new(0.0, 0.0, 0.0)
```
✅️完成 · 黑色。

```rust
const WHITE: Self = Self::new(1.0, 1.0, 1.0)
```
✅️完成 · 白色。

```rust
enum Geom
```
成员：`Sphere`, `Cube`, `Plane`
✅️完成 · 几何体声明（`Geom::sphere(半径)` / `Geom::cube(边长)` / `Geom::plane(半边, 格数)`，与 V2 同形）。

```rust
Geom::sphere(radius: f64) -> Self
```
✅️完成 · 球（半径，米）。

```rust
Geom::cube(size: f64) -> Self
```
✅️完成 · 立方体（边长，米）。

```rust
Geom::plane(half_size: f64, cells: u32) -> Self
```
✅️完成 · 地面平面：`half_size` 半边长（米）、`cells` 每边分段数（中心在原点、法线 +Y）。

```rust
enum ModelKind
```
成员：`Gltf`
✅️完成 · 外部模型格式（`stage.import(kind, asset, extent)` 的第一参）。

```rust
ModelKind::name(self) -> &'static str
```
✅️完成 · 格式名（日志 / 错误口径用）。

```rust
struct Camera
```
✅️完成 · 相机声明（`Camera::perspective(视场角°, 近, 远)` 与 V2 同形）。

```rust
Camera::perspective(fov_deg: f64, near: f64, far: f64) -> Self
```
✅️完成 · 透视相机：水平视场角 `fov_deg`（角度制）、近 / 远裁剪面（场景单位）。

```rust
Camera::fov_deg(&self) -> f64
```
✅️完成 · 水平视场角（度）。

```rust
Camera::near(&self) -> f64
```
✅️完成 · 近裁剪面。

```rust
Camera::far(&self) -> f64
```
✅️完成 · 远裁剪面。

```rust
enum LightKind
```
成员：`Distant`, `Sphere`, `Rect`, `Disk`, `Cylinder`, `Dome`
✅️完成 · 灯的种类（UsdLux 六种灯，迁自 V2 `01_sdk/l1_geom23_3d/renderer/01_usd_view/05_light.rs`： `Distant / Sphere / Rect / Disk / Cylinder / Dome`）。

```rust
struct Shaping
```
成员：`cone_angle_deg`, `cone_softness`, `focus`
✅️完成 · 锥形整形（USD `Shaping`：任何灯都能挂，没有独立的「聚光灯」种类；迁自 V2 `Shaping`）。

```rust
Shaping::inner_angle_deg(&self) -> f32
```
✅️完成 · 内锥半角（度）：`cone_angle_deg × (1 − cone_softness)`。

```rust
Shaping::weight(&self, cos_theta: f32) -> f32
```
✅️完成 · 给定发射方向与指向着色点方向的夹角余弦时的锥权重 0..1（内外锥之间 smoothstep）。

```rust
struct Light
```
✅️完成 · 灯声明（UsdLux 六种灯 + 公共输入，迁自 V2 `stage::light::Light` / `05_light.rs`）： `Light::distant(角直径°) / sphere(半径) / rect(宽, 高) / disk(半径) / cylinder(半径, 高) / dome()`， 再 `.color(..)` / `.intensity(..)` / `.shaping(..)` / `.exposure(..)` / `.normalize(..)` / `.diffuse(..)` / `.specular(..)` 收口；色默认白、强度默认 1、曝光 0、归一开、漫反/镜面 1。

```rust
Light::distant(angle_deg: f64) -> Self
```
✅️完成 · 平行光：`angle_deg` 是光源角直径（度；物理太阳 0.53，USD `inputs:angle`）。

```rust
Light::sphere(radius: f64) -> Self
```
✅️完成 · 球光：`radius` 是发光球半径（米，USD `inputs:radius`），不是衰减参考半径。

```rust
Light::rect(width: f64, height: f64) -> Self
```
✅️完成 · 矩形面光：`width` / `height` 是全长（米，USD `inputs:width/height`）。

```rust
Light::disk(radius: f64) -> Self
```
✅️完成 · 圆盘面光：`radius` 是圆盘半径（米，USD `inputs:radius`）。

```rust
Light::cylinder(radius: f64, height: f64) -> Self
```
✅️完成 · 柱面光：`radius` 柱半径、`height` 全长（米，USD `inputs:radius/height`）。

```rust
Light::dome() -> Self
```
✅️完成 · 穹顶灯（环境项）：色默认白、强度默认 1；不需要 `edit.translate / look_at`。

```rust
Light::kind(&self) -> LightKind
```
✅️完成 · 灯的种类。

```rust
Light::is_dome(&self) -> bool
```
✅️完成 · 是否穹顶灯。

```rust
Light::color(mut self, color: Color) -> Self
```
✅️完成 · 换光色（线性）。

```rust
Light::intensity(mut self, intensity: f32) -> Self
```
✅️完成 · 换强度（V2 刻度：约 1 把白漫反射照到半亮，3 上下到全亮）。

```rust
Light::shaping(mut self, shaping: Shaping) -> Self
```
✅️完成 · 挂锥形整形（USD `Shaping`：任何灯都能挂）。

```rust
Light::exposure(mut self, exposure: f32) -> Self
```
✅️完成 · 曝光档位（`2^exposure` 倍）。

```rust
Light::normalize(mut self, normalize: bool) -> Self
```
✅️完成 · 归一化开关（`normalize = true` 时强度按相对档位）。

```rust
Light::diffuse(mut self, diffuse: f32) -> Self
```
✅️完成 · 漫反射权重 0..1（USD `inputs:diffuse`）。

```rust
Light::specular(mut self, specular: f32) -> Self
```
✅️完成 · 镜面权重 0..1（USD `inputs:specular`）。

```rust
Light::radius(&self) -> f64
```
✅️完成 · 形状半径（球 / 圆盘 / 柱面，米）；其它灯型为 0。

```rust
Light::width(&self) -> f64
```
✅️完成 · 矩形面光全宽（米）；其它灯型为 0。

```rust
Light::height(&self) -> f64
```
✅️完成 · 矩形面光全高（米）；其它灯型为 0。

```rust
Light::angle_deg(&self) -> f64
```
✅️完成 · 平行光角直径（度）；其它灯型为 0。

```rust
Light::shaping_value(&self) -> Option<Shaping>
```
✅️完成 · 锥形整形（`None` = 不收缩）。

```rust
Light::color_value(&self) -> Color
```
✅️完成 · 光色（线性）。

```rust
Light::intensity_value(&self) -> f32
```
✅️完成 · 强度（V2 刻度）。

```rust
Light::exposure_value(&self) -> f32
```
✅️完成 · 曝光档位。

```rust
Light::normalize_value(&self) -> bool
```
✅️完成 · 是否归一化。

```rust
Light::diffuse_value(&self) -> f32
```
✅️完成 · 漫反射权重。

```rust
Light::specular_value(&self) -> f32
```
✅️完成 · 镜面权重。

```rust
enum Preview
```
成员：`Pbr`, `Lambert`, `Emissive`
✅️完成 · 内置预览材质（`Preview::pbr / lambert / emissive` 与 V2 同形）。

```rust
Preview::pbr(color: Color, metallic: f32, roughness: f32) -> Self
```
✅️完成 · PBR 预览材质。

```rust
Preview::lambert(color: Color) -> Self
```
✅️完成 · 朗伯预览材质。

```rust
Preview::emissive(color: Color) -> Self
```
✅️完成 · 自发光预览材质。

```rust
enum Surface
```
成员：`Preview`, `Shader`
✅️完成 · 表面写法（`stage.material(名, 表面, None)` 第二参）：内置预览，或着色器产物路径 / 定义 id （V2 `Surface::File / Id` 同义；V3 引擎从 `defs/*.sdr` 读参数，读法见 `02_sdr.rs`）。

```rust
struct Displacement
```
✅️完成 · 位移占位（与 V2 `stage.material(.., Option<Displacement>)` 的签名对齐）。  V3 引擎不支持置换：声明了 `Some(..)` 在 `Stage::build` 时显式报错，不静默忽略。

## `geom23_studio::stage::sdr`

文件：`src/03_3d/00_stage/02_sdr.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_io::sdr_io::{find_def, ShaderDef};
```
✅️完成

## `geom23_studio::stage::builder`

文件：`src/03_3d/00_stage/03_stage.rs` · 共 23 条（✅️完成 23 / ❌️骨架 0；类型 8 / 函数 15 / 常量 0 / 再导出 0）

```rust
struct Stage
```
✅️完成 · 三维舞台构造器（`let stage = Stage::new("Scene");`——不需要 `mut`，内部共享）。

```rust
Stage::new(root: impl Into<String>) -> Self
```
✅️完成 · 新建空舞台：根 prim 名 `root`（导出 USD 时落在 `/<root>`）。

```rust
Stage::root(&self) -> String
```
✅️完成 · 根 prim 名。

```rust
Stage::mesh(&self) -> Meshes
```
✅️完成 · 网格入口（`stage.mesh().generate(名, Geom::sphere(半径))`）。

```rust
Stage::material( &self, name: &str, surface: impl Into<Surface>, displacement: Option<Displacement>, )
```
✅️完成 · 声明一份材质：`surface` 可以是内置 [`Preview`](crate::stage::Preview) 或着色器写法 （产物路径 / 定义 id，参数来自 `defs/*.sdr`）；`displacement` 只为与 V2 签名对齐， 传 `Some(..)` 会在 `build` 时显式报「不支持置换」。

```rust
Stage::light(&self, name: &str, light: Light) -> LightActor
```
✅️完成 · 声明一盏灯（UsdLux 六种：`Light::distant(角直径°) / sphere(半径) / rect(宽, 高) / disk(半径) / cylinder(半径, 高) / dome()`，再 `.color(..).intensity(..).shaping(..)`），位置 / 朝向用 `.edit` 摆。

```rust
Stage::camera(&self, name: &str, camera: Camera) -> CameraActor
```
✅️完成 · 声明相机（`Camera::perspective(视场角°, 近, 远)`；可声明多台，用 [`active_camera`](Self::active_camera) 选活动机位，没选时第一台当活动机位）。

```rust
Stage::active_camera(&self, name: &str)
```
✅️完成 · 选活动相机（`stage.active_camera("Cam")`；名字找不到时 `build` 报错）。

```rust
Stage::time_range(&self, start: f64, end: f64)
```
✅️完成 · 声明舞台时间范围（帧）：`(起, 止)`（`stage.time_range(0.0, 288.0)`）。

```rust
struct Meshes
```
✅️完成 · 网格入口（`stage.mesh()` 的返回值）。

```rust
Meshes::generate(&self, name: &str, geom: Geom) -> MeshActor
```
✅️完成 · 按 [`Geom`] 生成网格（球：`geom23_mesh::sphere::build`，32 段 × 16 环 UV 球；立方体： `geom23_mesh::textured_cube::build`，硬边 UV 立方体；平面：`geom23_mesh::plane::build`， XZ 平面上的 `2 × half_size` 见方网格，法线 +Y），登记到舞台并返回句柄 （`.material.bind(材质名)` / `.edit.translate(x, y, z)`）。  参数非法时不当场崩：记进声明错误表，`Stage::build` 时以 `StudioError` 报出。

```rust
Meshes::from_mesh(&self, name: &str, mesh: Mesh) -> MeshActor
```
✅️完成 · 直接登记一份契约网格（例如 `geom23_viz` 映射出的显示网格）：网格自带 `primvars:displayColor`（`Vertex` 插值，color4f）时，渲染时把它按顶点插值后乘到材质基色上 （材质基色白 = 原样出顶点色）。其余写法与 [`Self::generate`] 同（`.material.bind(..)` / `.edit.`）。

```rust
struct MeshActor
```
成员：`material`, `ops`, `edit`
✅️完成 · 网格句柄：`actor.material.bind("Logo")` + `actor.edit.translate(..)` / `actor.ops.subdivide(..)`。

```rust
struct MeshOps
```
✅️完成 · 网格运算位（`actor.ops.subdivide(格数)`）：面内网格细分，保 UV 与法线。

```rust
MeshOps::subdivide(&self, cells: u32)
```
✅️完成 · 把每面切成 `cells × cells` 格（如 `Geom::cube` 6 面 × `cells²` 格 → 三角数 = 12 × cells²）； `cells ≤ 1` 不变。失败记进声明错误表，`Stage::build` 报出。

```rust
struct MaterialBind
```
✅️完成 · 材质绑定位（`actor.material.bind(名)`）。

```rust
MaterialBind::bind(&self, material: impl Into<String>)
```
✅️完成 · 绑定舞台里已声明的材质名（`build` 时找不到会报错）。

```rust
struct LightActor
```
成员：`edit`
✅️完成 · 灯句柄。

```rust
struct CameraActor
```
成员：`edit`
✅️完成 · 相机句柄。

```rust
struct Edit
```
✅️完成 · 位姿编辑位（网格 / 灯 / 相机共用）：`translate(x, y, z)` / `look_at(目标点)`。

```rust
Edit::translate(&self, x: f64, y: f64, z: f64) -> &Self
```
✅️完成 · 设置世界位置（米；Y 上）。重复调用取最后一次。

```rust
Edit::look_at(&self, target: Vec3) -> &Self
```
✅️完成 · 设置看向的目标点（灯 / 相机用；网格没有朝向，调用无效果）。

```rust
Edit::rotate_y_samples(&self, times: &[f64], degrees: &[f64]) -> &Self
```
✅️完成 · 声明绕 Y 轴旋转关键帧（`rotate_y_samples(&times, &degrees)`）：`times` 是时间码（帧）、 `degrees` 是绕 +Y 轴角度（度，右手定则），两表等长且时间严格递增；只对网格有效 （灯 / 相机调用无效果）。形状不合法时记进声明错误表，`Stage::build` 报出。

## `geom23_studio::stage::model`

文件：`src/03_3d/00_stage/04_model.rs` · 共 57 条（✅️完成 57 / ❌️骨架 0；类型 6 / 函数 51 / 常量 0 / 再导出 0）

```rust
struct MaterialTextures
```
成员：`base_color`, `emissive`, `metallic`, `roughness`, `metal_rough`, `occlusion`, `normal`, `clearcoat`, `clearcoat_roughness`, `opacity`, `opacity_threshold`, `specular_color`, `ior`, `displacement`
✅️完成 · 材质多通道贴图路径（`.sdr` 的全部贴图键；相对仓库根；`None` = 该槽走数值通道）。  打包图口径沿用 V2 `TextureSet`：`metal_rough_map` 的 r = metallic、g = roughness； `clearcoat_map` 的 r = clearcoat、g = clearcoatRoughness；`opacity_map` 的 r = opacity、 g = opacityThreshold。

```rust
MaterialTextures::is_empty(&self) -> bool
```
✅️完成 · 是否一张贴图都没声明。

```rust
struct Material
```
✅️完成 · 一份已解析的材质。

```rust
Material::name(&self) -> &str
```
✅️完成 · 材质名。

```rust
Material::shader_id(&self) -> &str
```
✅️完成 · USD 着色器实现 id（`UsdPreviewSurface` 或定义 id 如 `geom23Glow`）。

```rust
Material::opacity(&self) -> f32
```
✅️完成 · 不透明度（0..=1）。

```rust
Material::base_color_map(&self) -> Option<&str>
```
✅️完成 · 基色贴图路径（相对仓库根；`None` = 纯数值基色）。

```rust
Material::textures(&self) -> &MaterialTextures
```
✅️完成 · 全通道贴图路径表。

```rust
struct Entity
```
✅️完成 · 一个可渲染实体：局部网格 + 世界平移 + 材质参数 + 旋转关键帧。

```rust
Entity::name(&self) -> &str
```
✅️完成 · 实体名（= 网格名）。

```rust
Entity::material(&self) -> &str
```
✅️完成 · 绑定的材质名。

```rust
Entity::translation(&self) -> Vec3
```
✅️完成 · 世界平移。

```rust
Entity::vertex_count(&self) -> usize
```
✅️完成 · 局部网格的顶点数。

```rust
Entity::rotation_deg(&self) -> f64
```
✅️完成 · 当前帧绕 +Y 轴角度（度）。

```rust
struct LightItem
```
✅️完成 · 一盏已解析的灯（UsdLux 六种灯：位置 + 照向点决定位姿，穹顶灯无位置方向）。

```rust
LightItem::name(&self) -> &str
```
✅️完成 · 灯名。

```rust
LightItem::intensity(&self) -> f32
```
✅️完成 · 强度（V2 刻度）。

```rust
LightItem::color(&self) -> Color
```
✅️完成 · 光色（线性）。

```rust
LightItem::is_dome(&self) -> bool
```
✅️完成 · 是否穹顶灯（环境项）。

```rust
LightItem::position(&self) -> Vec3
```
✅️完成 · 光源位置（穹顶灯无名位置，仍返声明值）。

```rust
LightItem::look_at(&self) -> Vec3
```
✅️完成 · 照向点（穹顶灯无目标）。

```rust
LightItem::radius(&self) -> f64
```
✅️完成 · 形状半径（球 / 圆盘 / 柱面，米）；其它灯型为 0。

```rust
LightItem::width(&self) -> f64
```
✅️完成 · 矩形面光全宽（米）；其它灯型为 0。

```rust
LightItem::height(&self) -> f64
```
✅️完成 · 矩形面光全高（米）；其它灯型为 0。

```rust
LightItem::angle_deg(&self) -> f64
```
✅️完成 · 平行光角直径（度）；其它灯型为 0。

```rust
LightItem::shaping(&self) -> Option<Shaping>
```
✅️完成 · 锥形整形（`None` = 不收缩）。

```rust
LightItem::exposure(&self) -> f32
```
✅️完成 · 曝光档位。

```rust
LightItem::normalize(&self) -> bool
```
✅️完成 · 归一化开关。

```rust
LightItem::diffuse(&self) -> f32
```
✅️完成 · 漫反射权重。

```rust
LightItem::specular(&self) -> f32
```
✅️完成 · 镜面权重。

```rust
LightItem::kind(&self) -> LightKind
```
✅️完成 · 灯类型（六种 UsdLux 灯）。

```rust
LightItem::effective_intensity(&self) -> f32
```
✅️完成 · 有效强度（`intensity × 2^exposure`；归一化关闭时再乘 V2 物理换算 1/50000）。

```rust
struct CameraItem
```
✅️完成 · 已解析的相机（透视）。

```rust
CameraItem::name(&self) -> &str
```
✅️完成 · 相机名。

```rust
CameraItem::fov_deg(&self) -> f64
```
✅️完成 · 水平视场角（度）。

```rust
CameraItem::position(&self) -> Vec3
```
✅️完成 · 相机位置。

```rust
struct Model
```
✅️完成 · 建好的三维场景（不可变；动画由 [`apply_frame`](Model::apply_frame) 产生逐帧副本）。

```rust
Model::root(&self) -> &str
```
✅️完成 · 根 prim 名。

```rust
Model::entities(&self) -> &[Entity]
```
✅️完成 · 实体清单（声明顺序）。

```rust
Model::materials(&self) -> &[Material]
```
✅️完成 · 材质清单（声明顺序）。

```rust
Model::lights(&self) -> &[LightItem]
```
✅️完成 · 灯清单（声明顺序；平行光里最亮的在渲染时当主光，穹顶灯折成环境项）。

```rust
Model::camera(&self) -> Option<&CameraItem>
```
✅️完成 · 活动相机。

```rust
Model::cameras(&self) -> &[CameraItem]
```
✅️完成 · 全部已声明相机（声明顺序）。

```rust
Model::time_range(&self) -> Option<(f64, f64)>
```
✅️完成 · 舞台时间范围（帧）；没声明就是 `None`。

```rust
Model::has_animation(&self) -> bool
```
✅️完成 · 有没有实体带旋转关键帧。

```rust
Model::animation_range(&self) -> Option<(f64, f64)>
```
✅️完成 · 动画时间范围（帧）：`time_range` 有声明就用它，否则取全部关键帧时间码的并集范围。

```rust
Model::translate_entity(&mut self, index: usize, dx: f64, dy: f64, dz: f64) -> bool
```
✅️完成 · 三维把手「移动」：给实体世界平移加 `(dx, dy, dz)`；下标越界返回 `false`。

```rust
Model::rotate_entity(&mut self, index: usize, axis: usize, degrees: f64) -> bool
```
✅️完成 · 三维把手「旋转」：绕轴转 `degrees` 度（`axis`: 0 = X、1 = Y、2 = Z；右手定则）。  Y 轴走实体自身的 `rotation_edit_deg`（渲染器原生支持）；X / Z 轴直接转局部网格顶点与自带法线 （V3 实体变换只有 Y 旋转，绕 X / Z 的旋转折进网格几何并升修订号）。

```rust
Model::scale_entity_axis(&mut self, index: usize, axis: usize, factor: f64) -> bool
```
✅️完成 · 三维把手「缩放」：沿局部轴缩放实体网格顶点（`axis`: 0 = X、1 = Y、2 = Z，绕局部原点）；倍率钉在 ≥ 0.01。

```rust
Model::active_camera_index(&self) -> usize
```
✅️完成 · 当前活动相机下标。

```rust
Model::set_active_camera(&mut self, index: usize) -> bool
```
✅️完成 · 切到第 `index` 台相机；越界返回 `false`。

```rust
Model::cycle_camera(&mut self) -> Option<usize>
```
✅️完成 · 切到下一台相机（多机位 rig 循环）；只有一台或没有返回 `None`，否则返回新下标。

```rust
Model::light_count(&self) -> usize
```
✅️完成 · 灯光个数。

```rust
Model::translate_light(&mut self, index: usize, dx: f64, dy: f64, dz: f64) -> bool
```
✅️完成 · 平移第 `index` 盏灯的光源位置（方向由图层面位姿决定；穹顶灯无位置，返回 `false`）。

```rust
Model::set_light_position(&mut self, index: usize, position: Vec3) -> bool
```
✅️完成 · 把第 `index` 盏灯的光源点直接设到世界坐标（穹顶灯忽略，返回 `false`）。

```rust
Model::set_light_travel(&mut self, index: usize, travel: Vec3) -> bool
```
✅️完成 · 把第 `index` 盏灯（非穹顶，且位置 ≠ 照向点）的发射方向转到 `travel`，照向距离保持不变 （灯把手拖动方向箭头时用；零向量或退化灯返回 `false`）。

```rust
Stage::build(&self) -> Result<Model, StudioError>
```
✅️完成 · 把声明折成 [`Model`]：校验（声明错误 / 材质绑定 / 着色器定义 / 灯 / 相机）并解析参数。  错误以 [`StudioError`] 一次报清（多条用 `；` 连起来）。

## `geom23_studio::stage::view`

文件：`src/03_3d/00_stage/05_view.rs` · 共 23 条（✅️完成 23 / ❌️骨架 0；类型 1 / 函数 21 / 常量 0 / 再导出 1）

```rust
pub use geom23_scene3d::orbit::{ Orbit, DOLLY_STEP, MAX_DISTANCE, MIN_DISTANCE, PITCH_LIMIT_DEG, ROTATE_DEG_PER_PT, };
```
✅️完成

```rust
struct StageRuntime
```
✅️完成 · 三维运行态：模型 + 渲染器 + 轨道相机 + 初始机位（复位用）+ 当前动画帧。

```rust
StageRuntime::new(model: Model) -> Result<Self, StudioError>
```
✅️完成 · 建运行态（默认档位 [`Choice::Raster`] × 默认执行链 [`Chain::Vulkan`]、参数 [`Params::default`]）。

```rust
StageRuntime::with_renderer( model: Model, choice: Choice, params: Params, ) -> Result<Self, StudioError>
```
✅️完成 · 建运行态：按档位与参数建渲染器会话（默认执行链 [`Chain::default`]），并由舞台相机反推初始轨道机位。

```rust
StageRuntime::with_renderer_chain( model: Model, choice: Choice, chain: Chain, params: Params, ) -> Result<Self, StudioError>
```
✅️完成 · 建运行态：按「渲染器 × 执行链」与参数建渲染器会话，并由舞台相机反推初始轨道机位。

```rust
StageRuntime::switch_renderer(&mut self, choice: Choice, chain: Chain) -> Result<(), StudioError>
```
✅️完成 · 换「渲染器 × 执行链」（运行时热键 / 环境变量）：按当前参数重建渲染器会话（累积 / 缓存清零）， 轨道机位保持不动。

```rust
StageRuntime::model(&self) -> &Model
```
✅️完成 · 建好的模型。

```rust
StageRuntime::model_mut(&mut self) -> &mut Model
```
✅️完成 · 可变模型（三维把手拖动改实体平移 / 旋转 / 缩放）：改完必须调 [`sync_model`](Self::sync_model)。

```rust
StageRuntime::sync_model(&mut self) -> Result<(), StudioError>
```
✅️完成 · 把手改完模型后同步渲染器：重放当前动画帧（叠加编辑角）并重建渲染器场景（累积清零）。

```rust
StageRuntime::has_animation(&self) -> bool
```
✅️完成 · 舞台有没有旋转关键帧动画。

```rust
StageRuntime::animation_range(&self) -> Option<(f64, f64)>
```
✅️完成 · 动画时间范围（帧）；没动画就是 `None`。

```rust
StageRuntime::frame(&self) -> f64
```
✅️完成 · 当前动画帧。

```rust
StageRuntime::set_frame(&mut self, frame: f64) -> Result<bool, StudioError>
```
✅️完成 · 把舞台摆到 `frame` 帧：按关键帧线性插值改实体绕 Y 轴角度并重建渲染器场景 （累积清零，下一帧从零叠）；帧没变返回 `Ok(false)`，没动画恒 `Ok(false)`。

```rust
StageRuntime::orbit(&self) -> &Orbit
```
✅️完成 · 当前轨道机位。

```rust
StageRuntime::orbit_mut(&mut self) -> &mut Orbit
```
✅️完成 · 可变的轨道机位（`Studio` 的输入处理用）。

```rust
StageRuntime::cycle_camera(&mut self) -> Option<String>
```
✅️完成 · 多相机 rig：切到模型里的下一台相机并把轨道机位摆到它的声明位置；返回新相机名。 只有一台相机（或没有）时返回 `None`（机位不动）。

```rust
StageRuntime::reset_view(&mut self)
```
✅️完成 · 机位复位到当前活动相机声明的初始位置。

```rust
StageRuntime::renderer(&self) -> &Renderer
```
✅️完成 · 渲染器（读档位 / 参数 / 诊断读数）。

```rust
StageRuntime::renderer_mut(&mut self) -> &mut Renderer
```
✅️完成 · 可变的渲染器（换参数用）。

```rust
StageRuntime::renderer_stats(&self) -> RenderStats
```
✅️完成 · 渲染器当前诊断读数。

```rust
StageRuntime::step_render( &mut self, extent: Extent2D, interactive: bool, budget_ms: f64, ) -> Result<RenderUpdate, StudioError>
```
✅️完成 · 按当前机位推进一帧渲染：`extent` 逻辑画幅，`interactive = true` 用交互预览画幅 / 单样本，`budget_ms` 为光追档本帧累积预算（至少叠 1 轮）。  返回的 [`RenderUpdate`] 里 `image = Some(..)` 表示出了新图（画幅见 `stats.extent`）； `None` 表示这一帧没新图（已收敛 / 光栅档视图没变），调用方复用上一帧。

```rust
StageRuntime::step_render_into( &mut self, extent: Extent2D, interactive: bool, budget_ms: f64, canvas: &mut Option<ImageBuffer>, ) -> Result<RenderUpdate, StudioError>
```
✅️完成 · 同 [`step_render`](Self::step_render)，但把渲染结果**原地**写进调用方画布（`canvas`）： 光追档写受影响的脏行；光栅档在画幅匹配时直接复用画布像素缓冲（零拷贝落图）。 画幅不匹配、预览缩小画幅或画布为空时仍按 `update.image` 返回新缓冲，调用方以 `fresh_viewport = update.image.is_some()` 决定是否替换画布与重绘面板底图。

```rust
StageRuntime::render_converged( &mut self, extent: Extent2D, samples: u32, ) -> Result<ImageBuffer, StudioError>
```
✅️完成 · 阻塞渲染到指定每像素样本数（离屏出图 / 单测用）：把目标轮数改成 `ceil(samples / spp)` 一次跑满，出图后恢复原参数。

## `geom23_studio::stage::usd`

文件：`src/03_3d/00_stage/06_usd.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
to_usda(model: &Model) -> Result<String, StudioError>
```
✅️完成 · 把模型写成 `.usda` 文本（不落盘）。

```rust
write_usda(model: &Model, path: &Path) -> Result<(), StudioError>
```
✅️完成 · 把模型导出成 `.usda` 文件（父目录不存在就建）。  **贴图随层落地**（可移植口径，与 V2 `02_import_modle` 一致）：模型引用的贴图（`.sdr` / 导入材质的 全部贴图路径，相对仓库根）原样拷到层旁边的 `<层名>.textures/` 目录（按文件名去重；重名换前缀）， 层里的 `inputs:file` 改写为相对本层的 `@./<层名>.textures/<文件名>@`——整份 `.usda` 连同 `.textures/` 目录一起搬走，别的软件（Blender / usdview）打开后贴图还在。

## `geom23_studio::stage::import`

文件：`src/03_3d/00_stage/07_import.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 2 / 常量 2 / 再导出 0）

```rust
const DEFAULT_EXTENT: f64 = 2.0
```
✅️完成 · 缺省归一化目标（米）：导入件最大边折成 2 m（「桌面级道具」口径，与 V2 `DEFAULT_EXTENT` 同值）。

```rust
const TEXTURE_CACHE_DIR: &str = "geom23_cache/02_import_model/textures"
```
✅️完成 · 导入贴图派生缓存目录（相对仓库根）：导入件的 JPG / PNG 贴图解码后按槽位写成 PNG。

```rust
struct Imported
```
成员：`fit`, `bottom_y`, `parts`
✅️完成 · 一次 `stage.import(..)` 交回的数（案例随后要用的两个数 + 件数）。

```rust
Stage::import(&self, kind: ModelKind, asset: &str, extent: f64) -> Imported
```
✅️完成 · 导入一件模型：`kind` 是模型类型，`asset` 是相对仓库根的资产地址（glTF 指到目录里那个 `.gltf`， 不能指目录本身），`extent` 是归一化目标最大边（米）。  读不到 / 解析失败只打一行警告、场景照开（只是没有网格）。

```rust
Stage::import_default(&self, kind: ModelKind, asset: &str) -> Imported
```
✅️完成 · 同 [`import`](Self::import)，归一化目标用缺省 [`DEFAULT_EXTENT`]（2 m）。

## `geom23_studio::renderer`

文件：`src/03_3d/01_renderer/00_mod.rs` · 共 36 条（✅️完成 36 / ❌️骨架 0；类型 7 / 函数 22 / 常量 0 / 再导出 7）

```rust
pub use aa::policy::AaPlan;
```
✅️完成

```rust
pub use antialias::{AaLevel, AaTech, AntialiasConfig, AntialiasMode};
```
✅️完成

```rust
pub use chain::Chain;
```
✅️完成

```rust
pub use parameter::Params;
```
✅️完成

```rust
pub use raster::RasterCpu;
```
✅️完成

```rust
pub use raytrace::RaytraceCpu;
```
✅️完成

```rust
pub use viewport::ViewportCpu;
```
✅️完成

```rust
enum Choice
```
成员：`Viewport`, `Raster`, `Raytrace`
✅️完成 · 渲染器档位（迁自 V2 `geom23-pipeline::config::Choice`：`Viewport / Raster / Raytrace`）。

```rust
Choice::name(self) -> &'static str
```
✅️完成 · 面板 / 终端用的中文档位名。

```rust
Choice::reasoner_line(self) -> &'static str
```
✅️完成 · 渲染器本身的执行体文案（不含执行链名；链名由 [`Chain::line`] 拼在前面）。

```rust
Choice::chain_line(self) -> String
```
✅️完成 · CPU 执行链上的「执行链」文案（兼容旧调用；等价 `Chain::Cpu.line(self)`）。

```rust
Choice::parse(text: &str) -> Option<Self>
```
✅️完成 · 从字符串解析档位（不区分大小写；中文别名也收）：`raytrace/光追/路径追踪`、`raster/光栅`、`viewport/视口`。

```rust
struct ViewKey
```
成员：`extent`, `origin`, `forward`, `up`, `fov`
✅️完成 · 视图键：画幅 + 相机（位置 / 前向 / 上向 / 视场角，按位比较）；变了就清累积 / 重画一帧。

```rust
ViewKey::new(extent: Extent2D, camera: &PinholeCamera) -> Self
```
✅️完成 · 由画幅与针孔相机构造视图键。

```rust
struct RenderView
```
成员：`extent`, `camera`, `key`
✅️完成 · 一帧的视图：逻辑画幅 + 相机 + 预计算的视图键。

```rust
RenderView::new(extent: Extent2D, camera: PinholeCamera) -> Self
```
✅️完成 · 由画幅与相机构造视图。

```rust
struct StepTime
```
成员：`name`, `ms`
✅️完成 · 渲染器一个步骤的耗时（交 `step_log` / 3D 面板「渲染步骤」行）。

```rust
struct RenderStats
```
成员：`choice`, `chain`, `backend`, `extent`, `preview`, `rounds`, `target_rounds`, `spp`, `samples_total`, `rays`, `covered`, `triangles`, `triangles_drawn`, `fragments`, `converged`, `last_round_ms`, `last_frame_ms`, `denoiser`, `bounces`, `rr_start`, `budget_ms`
✅️完成 · 渲染器诊断读数（3D 性能面板「渲染器」小节的数据源）。

```rust
struct RenderUpdate
```
成员：`changed`, `image`, `steps`, `stats`, `shot_ready`, `dirty_rows`
✅️完成 · 一步 `Renderer::step` 的结果。

```rust
struct Renderer
```
✅️完成 · 渲染器统一入口（V2 `shelf::StageRenderer` 的 V3 版）：**按「渲染器 × 执行链」建后端、每帧推进、回诊断读数**。

```rust
Renderer::new( model: &crate::stage::Model, choice: Choice, params: Params, ) -> Result<Self, StudioError>
```
✅️完成 · 建渲染器会话（CPU 执行链）：折取舞台场景（`Model`）并初始化诊断读数。

```rust
Renderer::with_chain( model: &crate::stage::Model, choice: Choice, chain: Chain, params: Params, ) -> Result<Self, StudioError>
```
✅️完成 · 建渲染器会话：**渲染器 × 执行链** 的全部 9 种组合都可建。  - `CPU` 链：`geom23_soft` CPU 基线（三台渲染器）； - `Vulkan` / `GLES` × 内置视口 / 光栅化：`geom23_gpu` 原生 GPU 场景管线（离屏提交 + 读回）； 链路初始化 / 执行失败时自动回落 CPU 基线，并在面板与日志如实标注； - `Vulkan` / `GLES` × 光线追踪：光追 GPU compute 执行体尚未接入，按 CPU 渐进累积兜底并如实标注。

```rust
Renderer::set_model(&mut self, model: &crate::stage::Model) -> Result<(), StudioError>
```
✅️完成 · 换舞台模型（动画逐帧 / 场景重建）：按当前「渲染器 × 执行链」与参数重建后端会话（累积 / 缓存清零）。  光栅动画帧即使只改变实例变换，也仍走这里的后端失效与视图/TAA 清缓存；逐面静态属性的复用由 `raytrace::pack` 内的模型几何缓存完成，调用方不需要区分“几何重建”和“实例变换”。

```rust
Renderer::switch( &mut self, model: &crate::stage::Model, choice: Choice, chain: Chain, ) -> Result<(), StudioError>
```
✅️完成 · 换「渲染器 × 执行链」：按当前参数重建后端会话（累积 / 缓存清零）。

```rust
Renderer::choice(&self) -> Choice
```
✅️完成 · 档位。

```rust
Renderer::chain(&self) -> Chain
```
✅️完成 · 执行链档位。

```rust
Renderer::chain_line(&self) -> String
```
✅️完成 · 3D 性能面板「执行链」行的完整文案（链名 + 渲染器 + 实际后端说明）。

```rust
Renderer::params(&self) -> &Params
```
✅️完成 · 当前参数。

```rust
Renderer::set_params(&mut self, params: Params)
```
✅️完成 · 换参数（会清累积 / 清上一帧缓存，下一帧按新参数重出）。

```rust
Renderer::stats(&self) -> &RenderStats
```
✅️完成 · 最近一次 `step` 之后的诊断读数。

```rust
Renderer::reset(&mut self)
```
✅️完成 · 清缓存 / 清累积（强制下一帧从头开始）。

```rust
Renderer::panel_rows(&self) -> Vec<Row>
```
✅️完成 · 3D 性能面板「渲染器」小节的行（由当前诊断读数生成）。

```rust
Renderer::step( &mut self, view: &RenderView, interactive: bool, budget_ms: f64, ) -> Result<RenderUpdate, StudioError>
```
✅️完成 · 推进一帧。  - `interactive = true`（相机在动 / 按住拖动）：光追档换缩小预览画幅 + 单样本，求跟手； - `budget_ms`：光追档本帧累积时间预算（至少 1 轮）；光栅档单帧一次画完，不看预算。

```rust
Renderer::step_into( &mut self, view: &RenderView, interactive: bool, budget_ms: f64, canvas: &mut Option<ImageBuffer>, ) -> Result<RenderUpdate, StudioError>
```
✅️完成 · 同 [`step`](Self::step)，但把渲染结果原地写进调用方持有的画布（`canvas`）：光追全画幅 分片累积时只写受影响的行，避免每帧整帧分配 / 拷贝；非光追或预览缩小画幅退回普通出图 （`update.image = Some(..)`，由调用方替换画布）。

```rust
Renderer::step_to( &mut self, view: &RenderView, target_rounds: u32, ) -> Result<RenderUpdate, StudioError>
```
✅️完成 · 一次性跑到指定目标轮数（离屏出图 / 单测用）：不改参数表，诊断读数照常回填。  光追档按全画幅、无限预算跑到 `target_rounds` 轮（未到目标时在上面接着叠，已到就直接复用）； 光栅档忽略 `target_rounds`（单帧画完）。

```rust
render_extent(extent: Extent2D, interactive: bool) -> Extent2D
```
✅️完成 · 交互预览画幅：`interactive` 且 `PREVIEW_DIVISOR > 1` 时按倍数缩小（每维至少 1 像素）。

## `geom23_studio::renderer::parameter`

文件：`src/03_3d/01_renderer/01_parameter.rs` · 共 85 条（✅️完成 85 / ❌️骨架 0；类型 2 / 函数 15 / 常量 68 / 再导出 0）

```rust
const DEFAULT_BOUNCES: u32 = 8
```
✅️完成 · 弹射上限（路径最大深度）默认值。范围 `1..=16`；越大越完整，也越慢。**已接通**。

```rust
const DEFAULT_DIFFUSE_MAX: u32 = 8
```
✅️完成 · 漫反射弹射上限默认值。范围 `0..=8`；`0` = 不走漫反射续径。**已接通**。

```rust
const DEFAULT_SPECULAR_MAX: u32 = 8
```
✅️完成 · 镜面（含清漆/透射）弹射上限默认值。范围 `0..=16`；`0` = 不走镜面续径。**已接通**。

```rust
const DEFAULT_LIGHT_SAMPLES: u32 = 4
```
✅️完成 · 每个着色点的显式灯光采样数默认值。范围 `1..=16`；越大直接光越干净。**已接通**。

```rust
const DEFAULT_SHADOW_TAPS: u32 = 4
```
✅️完成 · 软影 taps 默认值。范围 `1..=16`；每个灯光采样的阴影抖动次数。**已接通**。

```rust
const DEFAULT_RR_START: u32 = 3
```
✅️完成 · 轮盘赌（RR）起始深度默认值。范围 `0..=8`；`0` = 关闭轮盘赌。**已接通**。

```rust
const DEFAULT_RR_MIN: f32 = 0.05
```
✅️完成 · RR 存活率下限默认值。范围 `0.01..=0.5`；小权重路径最少保留的比例。**已接通**。

```rust
const DEFAULT_RR_MAX: f32 = 0.95
```
✅️完成 · RR 存活率上限默认值。范围 `0.5..=1.0`；大权重路径最高保留比例。**已接通**。

```rust
const DEFAULT_FIREFLY: f32 = 8.0
```
✅️完成 · firefly 抑制上限默认值。范围 `0..=32`；`0` = 关闭。只裁 BSDF 续径的高亮尖峰。**已接通**。

```rust
const DEFAULT_CLIP: f32 = 0.0
```
✅️完成 · 贡献裁剪阈值默认值。范围 `0..=1`；按 V2 同语义仅作诊断留档，不参与路径终止。**已接通**。

```rust
const DEFAULT_MIS: bool = true
```
✅️完成 · 是否开启 MIS（多重重要性采样）。**已接通**。

```rust
const DEFAULT_NEE: bool = true
```
✅️完成 · 是否开启显式光源采样（NEE）。**已接通**。

```rust
const DEFAULT_DIFFUSE_ON: bool = true
```
✅️完成 · 是否走漫反射支路。**已接通**。

```rust
const DEFAULT_SPECULAR_ON: bool = true
```
✅️完成 · 是否走镜面支路。**已接通**。

```rust
const DEFAULT_SMOOTH_NORMAL: bool = true
```
✅️完成 · 是否使用平滑法线（顶点点插值/材质法线；关闭则用几何面法线）。**已接通**。

```rust
const DEFAULT_APERTURE: f32 = 0.0
```
✅️完成 · 景深光圈半径默认值（世界单位）。范围 `0..=0.3`；`0` = 针孔相机。**已接通**。

```rust
const DEFAULT_FOCUS_DIST: f32 = 5.0
```
✅️完成 · 景深对焦距离默认值（米）。范围 `1..=30`。**已接通**。

```rust
const DEFAULT_SHUTTER: f32 = 0.0
```
✅️完成 · 快门时间默认值。范围 `0..=1`；`0` = 关闭（与 V2 同语义：贯穿全链保留接口）。**已接通**。

```rust
const DEFAULT_SPP: u32 = 4
```
✅️完成 · 每轮每像素样本数默认值。范围 `SPP_MIN..=SPP_MAX`； 一轮内追 `spp` 个样本取均值，总样本 = `spp × 已完成轮数`。**已接通**（→ `PathTraceSettings::samples_per_pixel`）。

```rust
const DEFAULT_TARGET_ROUNDS: u32 = 1024
```
✅️完成 · 迭代（目标轮数）默认值。范围 `1..=4096`；面板默认 1024 轮（渐进累积：没到目标就一帧帧往上叠）。 **已接通**（CPU 累积器目标轮数）。

```rust
const TARGET_ROUNDS_MIN: u32 = 1
```
✅️完成 · 目标轮数下限（允许的最小值）。

```rust
const TARGET_ROUNDS_MAX: u32 = 4096
```
✅️完成 · 目标轮数上限（防止累积缓冲无限跑）。

```rust
const SPP_MIN: u32 = 1
```
✅️完成 · 每轮样本数下限。

```rust
const SPP_MAX: u32 = 16
```
✅️完成 · 每轮样本数上限。

```rust
const DEFAULT_SHOT_SAMPLES: u32 = 16
```
✅️完成 · 首帧出图（`.shot(..)`）所需的最低累计样本数（每像素）。停下后累积到该值就落第一张终稿 PNG， 之后仍继续往上叠（直到 `target_rounds`）。

```rust
type Row = ( &'static str, &'static str, f32, f32, f32, &'static str, bool, )
```
✅️完成 · 参数行 `(key, 标签, 默认, min, max, 单位, 只读)`。

```rust
const ROWS: &[Row] = …
```
✅️完成 · 面板参数表：顺序 = 面板显示顺序；前两个字段是 `(key, 中文标签)`。  改默认值请优先改上面的 `DEFAULT_*` 常量；改范围/单位直接改本表对应行。

```rust
const GROUPS: &[(&str, usize)] = &[ ("S0.弹射与路径", 9), ("S1.采样", 4), ("S2.法线与相机", 4), ("S3.累积", 3), ("99.诊断读数", 3), ]
```
✅️完成 · 参数分组 `(组名, 组内行数)`；组内行数之和必须等于 [`ROWS`] 的长度。

```rust
const WIRED_KEYS: &[&str] = …
```
✅️完成 · V3 基线（`geom23_soft`）真正接通的参数行（`ROWS` 的 key 子集）。  其余行留在表里是为了与 V2 面板同形、并给 GPU 内核 / SDK 反补后的同一份配置用； 3D 面板只把接通项显示为可调（见 `03_3d/01_renderer/04_rows.rs`）。

```rust
is_wired(key: &str) -> bool
```
✅️完成 · 该参数行在 V3 是否已接通（`WIRED_KEYS` 查表；诊断行算已接通）。

```rust
const CPU_BUDGET_MS: f32 = 2.0
```
✅️完成 · 每帧路径追踪切片预算（毫秒）：默认 2 ms（有限预算下每帧只切一片、约 4 行，其余帧耗留给合成 / 编码 / 上屏， 整帧 <= 10 ms）；可用环境变量 `GEOM23_RT_BUDGET_MS` 覆盖（正有限数才生效）。

```rust
const ROWS_PER_SLICE: u32 = 4
```
✅️完成 · 路径追踪每帧切片行数上限：默认 4 行（每行一条线程，单行约 1.8–2 ms）；用较少线程把单帧 光追耗时框在 ~2 ms，给合成 / 编码 / 上屏留足余量，保证整帧稳定 <= 10 ms。 进度按样本层逐行推进，不影响出图质量。

```rust
const PREVIEW_DIVISOR: u32 = 4
```
✅️完成 · 交互（拖动相机）时把画幅按该倍数缩小做铺底预览（V2 同值 4）；松手后回全画幅从零累积。 设 `1` = 交互也用全画幅（每帧至少 1 轮）。

```rust
const INTERACTIVE_SPP: u32 = 1
```
✅️完成 · 交互预览时每像素样本数（V2 `INTERACTIVE_SPP` 同值 1）。

```rust
const CPU_THREADS_MAX: usize = 32
```
✅️完成 · CPU 累积/解析默认最多使用的线程数（`GEOM23_RT_THREADS` 可覆盖，硬上限见下）。

```rust
const CPU_THREADS_HARD_MAX: usize = 64
```
✅️完成 · CPU 工作线程硬上限（环境变量夹取上限）。

```rust
const CPU_BAND_ROWS: u32 = 4
```
✅️完成 · 分带高度（行）：一条带是一次并行切片单位（透传给 `PathParams::band_rows`）。 取 4 行让 16 核也能摊匀（960×600 画幅 = 150 条带）。

```rust
const GPU_SLICE_PIXELS: usize = 32 * 1024
```
✅️完成 · GPU 档（Vulkan 支持切片时）每帧派发的像素数。`32 * 1024 ≈ 20 ms`；越小单帧越轻、收敛越慢。 （GPU 链未迁入 V3，常量保留给后端同源读取）

```rust
const PREVIEW_FALLBACK_DIVISOR: usize = 8
```
✅️完成 · 1/4 预览超过像素上限时的兜底缩小倍数（退到 1/8）。（V3 暂未启用兜底）

```rust
const PREVIEW_MAX_PIXELS: usize = 200_000
```
✅️完成 · 铺底预览允许的最大像素数；超过就退到 [`PREVIEW_FALLBACK_DIVISOR`]。（V3 暂未启用兜底）

```rust
const ACCUM_GROUP: usize = 8
```
✅️完成 · CPU 累积器的交错格边长（像素）：`x % 8` / `y % 8` 分桶，打散同帧相邻像素。（V3 累积按整轮分层，保留给 GPU 链）

```rust
const ACCUM_RINGS: usize = 8
```
✅️完成 · CPU 累积器的环带数（按画面中心半径分圈，中心/主体先算）。（V3 暂未启用环带）

```rust
const ACCUM_CHUNK: usize = 32
```
✅️完成 · CPU 累积器每个并行任务处理的像素数；越小切分越细、原子开销略增。（V3 按行带切分）

```rust
const RESOLVE_PARALLEL_MIN_PIXELS: usize = 65_536
```
✅️完成 · 解析阶段启用多线程的最小像素数；小画幅单线程更省线程派发开销。

```rust
const ENCODE_THREADS_MAX: usize = 8
```
✅️完成 · 编码阶段最多使用的线程数。

```rust
const ENCODE_ROW_THRESHOLD: usize = 32
```
✅️完成 · 编码阶段单线程阈值：总像素少于 `宽 × 该行数` 时走单线程。

```rust
const WARMING_FALLBACK_MAX_TRIANGLES: u64 = 200_000
```
✅️完成 · GPU 内核后台编译（warming）期间，三角形数不超过该值才用 CPU 顶替出图；超过只出天空占位帧。

```rust
cpu_budget_ms() -> f64
```
✅️完成 · 每帧累积预算（毫秒）：取 [`CPU_BUDGET_MS`]，可用环境变量 `GEOM23_RT_BUDGET_MS` 覆盖（正有限数才生效）。 （预算按样本层行片粒度执行：默认 2 ms 只做 1 片，超预算也会至少做 1 片再停。）

```rust
worker_threads() -> usize
```
✅️完成 · CPU 工作线程数：默认 `可用核数` 夹到 [`CPU_THREADS_MAX`]，`GEOM23_RT_THREADS` 可覆盖（夹到 `1..=[`CPU_THREADS_HARD_MAX`]`）。

```rust
const DEFAULT_DENOISER: &str = "none"
```
✅️完成 · 默认降噪器类型：`"none"` = 直通（不降噪，默认）；`"bilateral"` = 内置双边滤波（`geom23_soft::denoise`）。

```rust
const DEFAULT_DENOISE_RADIUS: u32 = 1
```
✅️完成 · 双边降噪邻域半径（像素）；`0` 不合法（`geom23_soft::denoise` 要求 `>= 1`）。

```rust
const DEFAULT_DENOISE_SIGMA: f32 = 0.25
```
✅️完成 · 双边降噪颜色相对阈值（越大越平滑，越小越保边）。

```rust
const DEFAULT_DENOISE_SIGMA_SPATIAL: f32 = 1.0
```
✅️完成 · 双边降噪空间标准差（像素；`geom23_soft::denoise` 口径）。

```rust
const DEFAULT_DENOISE_ITERATIONS: u32 = 1
```
✅️完成 · 双边降噪迭代次数（`1` = 一次遍历）。

```rust
denoise_params(denoiser: &str) -> Option<DenoiseParams>
```
✅️完成 · 按本文件配置构造 V3 降噪参数（契约 `DenoiseSettings` 口径，供 `geom23_soft::denoise::denoise`）。

```rust
const TEXTURE_SAMPLE_SIZE: usize = 1024
```
✅️完成 · 光追贴图采样级别（贴图边长，像素，正方形）：CPU / Vulkan / GLES 三档共用同一档。  含义：每张通道贴图先双线性重采样到「该值 × 该值」，再用同一套双线性 + repeat 口径采样；CPU 与 GPU 读的是同一份重采样结果，不再出现 GPU 单独压到 192² 的模糊。 建议 256 / 512 / 768 / 1024；越大越清晰，显存与首次上传开销也越高。

```rust
const TEXTURE_SAMPLE_SIZE_MIN: usize = 16
```
✅️完成 · 光追贴图采样边长下限。

```rust
const TEXTURE_SAMPLE_SIZE_MAX: usize = 1024
```
✅️完成 · 光追贴图采样边长上限（GLES 附加表高度与显存约束）。

```rust
const RAY_EPS: f32 = 1.0e-4
```
✅️完成 · 次级射线起点偏移（与求交 `t_min` 同量级，避免自相交）。

```rust
const HIT_TMIN: f32 = 1.0e-4
```
✅️完成 · 主射线求交最近距离 `t_min`。**已接通**（→ `PathTraceSettings::t_min`）。

```rust
const HIT_TMAX: f32 = 1.0e4
```
✅️完成 · 主射线 / 环境遮挡射线求交最远距离 `t_max`。（`geom23_soft` 内部口径）

```rust
const SHADOW_DIR_JITTER: f32 = 0.01
```
✅️完成 · 软影方向抖动幅度（面积光近似，→ `geom23_soft::path` 的 `SHADOW_DIR_JITTER` 同值）。**已接通**。

```rust
const SHADOW_TMAX_MARGIN: f32 = 1.0e-3
```
✅️完成 · 阴影射线 `t_max` 相对光源距离的回退量，避免阴影射线打中灯本身。

```rust
const ENV_CONTRIB_MAX: f32 = 1.0e3
```
✅️完成 · 环境光 NEE 贡献上限（防止极端 pdf 把单样本权重放大）。

```rust
const ENV_PDF_MIN: f32 = 1.0e-4
```
✅️完成 · 环境光 NEE 的 pdf 下限（防除零）。

```rust
const DEPTH_VIEW_SCALE: f32 = 20.0
```
✅️完成 · Depth 调试视图的深度归一化尺度（`t / 该值` 夹到 `0..=1`）。

```rust
const ROUGHNESS_MIN: f32 = 0.04
```
✅️完成 · 材质粗糙度物理下限（GGX 在 `r → 0` 处退化；USD roughness 会被夹到该值）。

```rust
const DEFAULT_ENV_DIFFUSE_WEIGHT: f32 = 1.0
```
✅️完成 · 环境（Dome）漫反射权重默认值（无 USD 输入时）。

```rust
const DEFAULT_ENV_SPECULAR_WEIGHT: f32 = 1.0
```
✅️完成 · 环境（Dome）镜面权重默认值（无 USD 输入时）。

```rust
const BVH_LEAF_MAX: usize = 4
```
✅️完成 · CPU BVH 叶子最大图元数；越小树越深、求交越快。

```rust
const BVH_MAX_DEPTH: u32 = 32
```
✅️完成 · CPU BVH 最大深度。

```rust
const BVH_SAH_BINS: usize = 16
```
✅️完成 · CPU SAH 构建的桶数；越大构建越慢、质量越高。

```rust
const BVH_ORDERED: bool = true
```
✅️完成 · CPU BVH 是否启用有序（ordered）遍历：按子盒入口距离决定先走哪个，查询更快。

```rust
bvh_opts() -> geom23_math::bvh::Opts
```
✅️完成 · 把本节的 `BVH_*` 常量折成共享数学内核的 BVH 构建选项（SAH 分桶 + 有序遍历）。 改这里即改路径追踪场景的 BVH 构建，不在调用点另写一份 `Opts::default()`。

```rust
raster_bvh_opts() -> geom23_math::bvh::Opts
```
✅️完成 · 光栅执行链的 BVH 选项：逐帧动画会重建场景，用构建最快的 LBVH（Morton 排序一次建树）， 阴影射线仍走同一 BVH `any` 早退；路径追踪继续用 SAH 质量优先的 [`bvh_opts`]。

```rust
struct Params
```
成员：`bounces`, `rr_start`, `spp`, `target_rounds`, `seed`, `shot_samples`, `denoiser`, `diffuse_max`, `specular_max`, `light_samples`, `shadow_taps`, `rr_min`, `rr_max`, `firefly`, `clip`, `mis`, `nee`, `diffuse_on`, `specular_on`, `smooth_normal`, `aperture`, `focus_dist`, `shutter`
✅️完成 · 渲染器参数值对象：初值全部取自上面的 `DEFAULT_*`（与面板 `ROWS` 同源）。  全部采样项都经 [`Params::path_params`] 折成 V3 契约 `PathTraceSettings` + `geom23_soft::PathParams`； 每项只在对应字段维护一份真值，不在调用点另存一份。

```rust
Params::with_bounces(mut self, bounces: u32) -> Self
```
✅️完成 · 改弹射上限（夹到 `1..=16`）。

```rust
Params::with_rr_start(mut self, rr_start: u32) -> Self
```
✅️完成 · 改轮盘赌起始深度（夹到 `0..=8`）。

```rust
Params::with_spp(mut self, spp: u32) -> Self
```
✅️完成 · 改每轮每像素样本数（夹到 `SPP_MIN..=SPP_MAX`）。

```rust
Params::with_target_rounds(mut self, target_rounds: u32) -> Self
```
✅️完成 · 改目标轮数（夹到 `TARGET_ROUNDS_MIN..=TARGET_ROUNDS_MAX`）。

```rust
Params::with_seed(mut self, seed: u64) -> Self
```
✅️完成 · 改采样种子基。

```rust
Params::with_denoiser(mut self, denoiser: &'static str) -> Self
```
✅️完成 · 改降噪器（`"none"` / `"bilateral"`）。

```rust
Params::round_samples(&self, interactive: bool) -> u32
```
✅️完成 · 第 `round` 轮（从 0 起）的每像素样本数。

```rust
Params::trace_settings(&self, samples_per_pixel: u32, seed: u64) -> PathTraceSettings
```
✅️完成 · 折成 V3 契约采样设置（唯一真值在 `geom23_contracts::render::PathTraceSettings`）。

```rust
Params::path_params(&self, samples_per_pixel: u32, seed: u64) -> PathParams
```
✅️完成 · 折成 `geom23_soft::params::PathParams`（契约设置 + CPU 行带调度）。

## `geom23_studio::renderer::antialias`

文件：`src/03_3d/01_renderer/02_antialias.rs` · 共 57 条（✅️完成 57 / ❌️骨架 0；类型 4 / 函数 19 / 常量 34 / 再导出 0）

```rust
enum AntialiasMode
```
成员：`Off`, `Ssaa`
✅️完成 · 抗锯齿模式。

```rust
AntialiasMode::parse(text: &str) -> Option<Self>
```
✅️完成 · 解析文本（大小写不敏感）：`off` / `none` / `0` = [`AntialiasMode::Off`]； `ssaa` / `on` / `1` = [`AntialiasMode::Ssaa`]；其余返回 `None`。

```rust
enum AaLevel
```
成员：`Off`, `Low`, `Medium`, `High`, `Ultra`, `Auto`
✅️完成 · 3D 抗锯齿质量档（V2 `23_aa::AaLevel` 同口径）。

```rust
AaLevel::parse(text: &str) -> Option<Self>
```
✅️完成 · 解析档位文本：`off/low/medium/high/ultra/auto`（大小写不敏感）。

```rust
enum AaTech
```
成员：`Auto`, `Ssaa`, `Msaa`, `Taa`, `Fxaa`
✅️完成 · 3D 抗锯齿技术选择（V2 `23_aa::AaTech` 同口径：自动 / 四套独立方案）。

```rust
AaTech::parse(text: &str) -> Option<Self>
```
✅️完成 · 解析技术文本：`auto/ssaa/msaa/taa/fxaa`（大小写不敏感）。

```rust
const ENABLED: bool = true
```
✅️完成 · 抗锯齿总开关：`false` 等价于 [`AntialiasMode::Off`]。

```rust
const MODE: AntialiasMode = AntialiasMode::Ssaa
```
✅️完成 · 默认抗锯齿模式（见 [`AntialiasMode`]，仅用于旧 `GEOM23_AA_MODE=off` 总开关口径）。

```rust
const AA_LEVEL: AaLevel = AaLevel::High
```
✅️完成 · 3D 抗锯齿质量档默认值（`High` = MSAA 4×；`Auto` 默认不叠加 TAA，避免无抖动/无运动矢量时重影与闪屏；本文件可按需改）。

```rust
const AA_TECH: AaTech = AaTech::Auto
```
✅️完成 · 3D 抗锯齿技术默认选择（Auto = 按档位策略表组合；也可强制 msaa/ssaa/taa/fxaa；要时间抗锯齿需显式设 taa）。

```rust
const TAA_HISTORY_HIGH: u32 = 8
```
✅️完成 · TAA 高 / 极高档历史帧数（V2 `23_aa::policy` 同口径）。

```rust
const TAA_HISTORY_ULTRA: u32 = 16
```
✅️完成 · TAA 极高档历史帧数。

```rust
const TAA_CLAMP: f32 = 1.0
```
✅️完成 · TAA 历史邻域夹紧强度（V2 `TaaDesc::clamp` 同口径，`0` = 不夹紧会拖影； 每档按 8/255 颜色级向 3×3 当前帧邻域外扩，压住运动鬼影）。

```rust
const FXAA_EDGE_THRESHOLD: f32 = 0.06
```
✅️完成 · FXAA 边缘对比度阈值（V2 口径 0.06，sRGB 显示空间亮度）。

```rust
const FXAA_SUBPIXEL_QUALITY: f32 = 0.75
```
✅️完成 · FXAA 亚像素上限（0.75，越大越保守、越不糊）。

```rust
const FXAA_SEARCH_STEPS: u32 = 8
```
✅️完成 · FXAA 沿边缘搜索步数（V2 口径 8 步 × 4 轮）。

```rust
const SSAA_SCALE: u32 = 4
```
✅️完成 · 默认超采样倍数（每轴子样本数）：`4` = 边缘每像素 16 个子样本；`1` = 不做超采样。

```rust
const SSAA_SCALE_MIN: u32 = 1
```
✅️完成 · 超采样倍数下限（`1` = 1×，无超采样）。

```rust
const SSAA_SCALE_MAX: u32 = 4
```
✅️完成 · 超采样倍数上限（防止误填过大值导致填充开销爆炸）。

```rust
const APPLY_RASTER: bool = true
```
✅️完成 · 光栅化渲染器（`RasterCpu`）是否应用抗锯齿。

```rust
const APPLY_VIEWPORT: bool = true
```
✅️完成 · 内置视口渲染器（`ViewportCpu`）是否应用抗锯齿。

```rust
const BACKDROP_SAMPLES: u32 = 4
```
✅️完成 · 二维背景 / 画布采样档位（矢量纵向子扫描线数 = 档位 × 4；默认 `4` = 每像素 16 条 + 横向解析覆盖）。 作用于 `10_graphic_2d` 与 `21_ui_components` 的二维视口 / 矢量图形。

```rust
const UI_GLYPH_SAMPLES: u32 = 4
```
✅️完成 · UI 文字字形覆盖率采样档位（每轴子样本数）。

```rust
const UI_SHAPE_SAMPLES: u32 = 4
```
✅️完成 · UI 矢量图形（圆角、图标等）填充采样档位（每轴子样本数）。

```rust
const PANEL_GLYPH_SAMPLES: u32 = 4
```
✅️完成 · 性能面板文字字形覆盖率采样档位（每轴子样本数）。

```rust
const PANEL_BOARD_SAMPLES: u32 = 4
```
✅️完成 · 性能面板圆角底板填充采样档位（每轴子样本数）。

```rust
const SAMPLES_MIN: u32 = 1
```
✅️完成 · 采样档位下限（`1` = 每轴 1 档，矢量纵向子扫描线数 4 条；完全关闭用 3D `MODE=off`）

```rust
const SAMPLES_MAX: u32 = 8
```
✅️完成 · 采样档位上限（防止误填过大值导致 2D / UI 绘制开销爆炸）。

```rust
const DEFAULT: AntialiasConfig = …
```
✅️完成 · 默认参数全集；[`config`] 读取失败或未设环境变量时回落到这里。

```rust
const ENV_MODE: &str = "GEOM23_AA_MODE"
```
✅️完成 · 抗锯齿模式环境变量：`off` / `ssaa`。

```rust
const ENV_LEVEL: &str = "GEOM23_AA_LEVEL"
```
✅️完成 · 3D 质量档环境变量：`off / low / medium / high / ultra / auto`。

```rust
const ENV_TECH: &str = "GEOM23_AA_TECH"
```
✅️完成 · 3D 技术环境变量：`auto / msaa / ssaa / taa / fxaa`。

```rust
const ENV_SCALE: &str = "GEOM23_AA_SCALE"
```
✅️完成 · 超采样倍数环境变量：`1..=4`（每轴子样本数）。

```rust
const ENV_RASTER: &str = "GEOM23_AA_RASTER"
```
✅️完成 · 光栅化渲染器开关环境变量：`0` / `1`。

```rust
const ENV_VIEWPORT: &str = "GEOM23_AA_VIEWPORT"
```
✅️完成 · 内置视口渲染器开关环境变量：`0` / `1`。

```rust
const ENV_BACKDROP_SAMPLES: &str = "GEOM23_AA_BACKDROP_SAMPLES"
```
✅️完成 · 二维背景 / 画布合成采样档位环境变量：`1..=8`。

```rust
const ENV_UI_GLYPH_SAMPLES: &str = "GEOM23_AA_UI_GLYPH_SAMPLES"
```
✅️完成 · UI 文字字形采样档位环境变量：`1..=8`。

```rust
const ENV_UI_SHAPE_SAMPLES: &str = "GEOM23_AA_UI_SHAPE_SAMPLES"
```
✅️完成 · UI 矢量图形采样档位环境变量：`1..=8`。

```rust
const ENV_PANEL_GLYPH_SAMPLES: &str = "GEOM23_AA_PANEL_GLYPH_SAMPLES"
```
✅️完成 · 性能面板文字字形采样档位环境变量：`1..=8`。

```rust
const ENV_PANEL_BOARD_SAMPLES: &str = "GEOM23_AA_PANEL_BOARD_SAMPLES"
```
✅️完成 · 性能面板圆角底板采样档位环境变量：`1..=8`。

```rust
struct AntialiasConfig
```
成员：`mode`, `level`, `tech`, `ssaa_scale`, `apply_raster`, `apply_viewport`, `backdrop_samples`, `ui_glyph_samples`, `ui_shape_samples`, `panel_glyph_samples`, `panel_board_samples`
✅️完成 · 抗锯齿可调参数全集（引擎内唯一真值；由本文件常量 / 环境变量折出）。

```rust
AntialiasConfig::normalized(mut self) -> Self
```
✅️完成 · 夹取非法值：倍数夹到 `SSAA_SCALE_MIN..=SSAA_SCALE_MAX`；关闭模式下倍数归一成 `1`； 其余采样档位夹到 `SAMPLES_MIN..=SAMPLES_MAX`。

```rust
AntialiasConfig::raster_scale(self) -> u32
```
✅️完成 · 对光栅化渲染器实际应使用的每轴子样本数；`1` 表示按 1× 直接画（不超采样）。

```rust
AntialiasConfig::viewport_scale(self) -> u32
```
✅️完成 · 对内置视口渲染器实际应使用的每轴子样本数；`1` 表示按 1× 直接画（不超采样）。

```rust
AntialiasConfig::raster_enabled(self) -> bool
```
✅️完成 · 是否对光栅化渲染器开启超采样（子样本数 > 1）。

```rust
AntialiasConfig::viewport_enabled(self) -> bool
```
✅️完成 · 是否对内置视口渲染器开启超采样（子样本数 > 1）。

```rust
config() -> AntialiasConfig
```
✅️完成 · 当前生效的抗锯齿配置：默认值 + 环境变量覆盖（解析失败 / 越界时回落默认并夹取）。  读取一次后进程内缓存（`OnceLock`），运行时切换环境变量需重启案例进程生效。

```rust
load_config() -> AntialiasConfig
```
✅️完成 · 读取并合并环境变量（公开供单测 / 诊断直接验证，不经过缓存）。

```rust
level() -> AaLevel
```
✅️完成 · 当前 3D 抗锯齿质量档。

```rust
tech() -> AaTech
```
✅️完成 · 当前 3D 抗锯齿技术选择。

```rust
backdrop_samples() -> u32
```
✅️完成 · 二维背景 / 画布合成采样档位（`1` = 无超采样）。

```rust
ui_glyph_samples() -> u32
```
✅️完成 · UI 文字字形采样档位。

```rust
ui_shape_samples() -> u32
```
✅️完成 · UI 矢量图形采样档位。

```rust
panel_glyph_samples() -> u32
```
✅️完成 · 性能面板文字字形采样档位。

```rust
panel_board_samples() -> u32
```
✅️完成 · 性能面板圆角底板采样档位。

```rust
raster_scale() -> u32
```
✅️完成 · 光栅化渲染器当前应使用的超采样倍数（`1` = 关闭）。

```rust
viewport_scale() -> u32
```
✅️完成 · 内置视口渲染器当前应使用的超采样倍数（`1` = 关闭）。

## `geom23_studio::renderer::texture`

文件：`src/03_3d/01_renderer/03_texture.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct TextureBank
```
✅️完成 · 引擎纹理表：舞台材质下标 × 贴图槽 → SDK 纹理采样器句柄。

```rust
TextureBank::from_model(model: &Model) -> Result<Self, StudioError>
```
✅️完成 · 按舞台模型建纹理表：逐材质读 `.sdr` 声明的全部贴图通道并解码登记。

```rust
TextureBank::loaded_count(&self) -> usize
```
✅️完成 · 已登记的贴图张数（槽位计数；打包图在两槽各登记一次）。

```rust
TextureBank::empty() -> Self
```
✅️完成 · 无贴图的空表。

## `geom23_studio::renderer::rows`

文件：`src/03_3d/01_renderer/04_rows.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
panel_rows(stats: &RenderStats) -> Vec<Row>
```
✅️完成 · 渲染器小节的行清单（第一行是弱化小标题「渲染器」）。

```rust
unwired_keys() -> Vec<&'static str>
```
✅️完成 · 未接通的参数行（`ROWS` 里 `!is_wired` 的项）：给「以后接面板滑条」时列清单用。

```rust
weak_tone() -> Tone
```
✅️完成 · 面板档位文字（弱化档给「参数表」「小标题」用）。

## `geom23_studio::renderer::raytrace`

文件：`src/03_3d/01_renderer/05_raytrace/00_mod.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 1 / 函数 12 / 常量 0 / 再导出 1）

```rust
pub use pack::{ compile_scene, compile_scene_with_bvh, compile_scene_with_bvh_and_sampler, update_rigid_scene, RigidAcceleration, AMBIENT, BACKGROUND, LIGHT_GAIN, };
```
✅️完成

```rust
struct RaytraceCpu
```
✅️完成 · 光追 CPU 渲染器会话：场景包 + 纹理采样器 + 渐进累积器 + 参数 + 逐帧增量输出缓冲。

```rust
RaytraceCpu::new(model: &crate::stage::Model, params: Params) -> Result<Self, StudioError>
```
✅️完成 · 建会话：折取舞台场景（网格三角化 + 材质 + 灯）并按材质表解码 `base_color_map` 贴图。

```rust
RaytraceCpu::from_scene(scene: TraceScene, params: Params) -> Self
```
✅️完成 · 直接吃编好的场景包（无贴图采样器）。

```rust
RaytraceCpu::update_model(&mut self, model: &crate::stage::Model) -> Result<(), StudioError>
```
✅️完成 · 换舞台模型（动画逐帧）：拓扑/材质未变时原地刚体更新（顶点、法线、包围盒、BVH refit）， 否则全量重编译；无论哪种都清空累积与增量画布标记（动画帧必须重新收敛）。

```rust
RaytraceCpu::textures(&self) -> &TextureBank
```
✅️完成 · 纹理采样器（已解码的 `base_color_map` 贴图表）。

```rust
RaytraceCpu::scene(&self) -> &TraceScene
```
✅️完成 · 场景包（灯具 / 表面，光栅化链复用）。

```rust
RaytraceCpu::params(&self) -> &Params
```
✅️完成 · 当前参数。

```rust
RaytraceCpu::accumulator(&self) -> &Accumulator
```
✅️完成 · 累积器（读数：轮数 / 射线 / 覆盖像素）。

```rust
RaytraceCpu::last_dirty_rows(&self) -> &[std::ops::Range<u32>]
```
✅️完成 · 最近一帧分片更新到的行范围（原地写回时给调用方增量刷新面板底图用）。

```rust
RaytraceCpu::step( &mut self, view: &RenderView, extent: Extent2D, interactive: bool, budget_ms: f64, ) -> Result<(Option<ImageBuffer>, Vec<StepTime>), StudioError>
```
✅️完成 · 推进一帧：按预算分片推进累积 → 只解析刚追到的行 → 出渐进图。  每帧只做预算内的行片（默认 ~2 ms），返回的图是当前累积均值（未追到的行填背景色）； 已到目标轮数（或本次没有可推进的片）时新图为 `None`（调用方复用上一帧）。

```rust
RaytraceCpu::step_with_target( &mut self, view: &RenderView, extent: Extent2D, interactive: bool, budget_ms: f64, target_rounds: Option<u32>, ) -> Result<(Option<ImageBuffer>, Vec<StepTime>), StudioError>
```
✅️完成 · 同 [`step`](Self::step)，但可临时指定本次目标轮数（`Some(rounds)`，离屏出图 / 单测用； 不改参数表）。

```rust
RaytraceCpu::step_with_target_into( &mut self, view: &RenderView, extent: Extent2D, interactive: bool, budget_ms: f64, target_rounds: Option<u32>, canvas: &mut Option<ImageBuffer>, ) -> Result<(Option<ImageBuffer>, bool, Vec<StepTime>), StudioError>
```
✅️完成 · 同 [`step_with_target`](Self::step_with_target)，但可把增量结果**原地**写进调用方持有的 全画幅画布（`canvas` 已有同画幅缓冲时只写刚追到的行，不整帧分配 / 拷贝 9 MB）。  返回 `(新图, 是否原地写了 canvas, 步骤耗时)`：原地写入时新图为 `None`、第二项为 `true`； 画幅不匹配 / 画布为空 / 预览缩小画幅时退回普通出图（新图 `Some`、第二项 `false`）。

```rust
RaytraceCpu::reset(&mut self)
```
✅️完成 · 清空累积（强制从头开始；换台 / 手动重渲用）。

## `geom23_studio::renderer::raytrace::pack`

文件：`src/03_3d/01_renderer/05_raytrace/01_pack.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 5 / 常量 5 / 再导出 0）

```rust
const LIGHT_GAIN: f32 = 0.3
```
✅️完成 · 阶段光强刻度 → 路径追踪能量刻度（路径追踪把光源辐照度取 π，颜色 1 即把白墙照到 1； V2 的 3.2 光强 × 0.3 ≈ 0.96 到接近全亮）。

```rust
const AMBIENT: f32 = 0.03
```
✅️完成 · 常量环境项（补金属球背光面的可见度）。

```rust
const BACKGROUND: Color = Color::new(0.020, 0.020, 0.024)
```
✅️完成 · 深炭底（线性 sRGB ≈ #2A2A2D）。

```rust
const DOME_AMBIENT_GAIN: f32 = 0.25
```
✅️完成 · 穹顶灯折成常量环境项的系数：`ambient += 穹顶色 × 强度 × LIGHT_GAIN × 该系数`。

```rust
const DOME_BACKGROUND_GAIN: f32 = 0.4
```
✅️完成 · 穹顶灯折成背景色的系数：`background += 穹顶色 × 强度 × LIGHT_GAIN × 该系数`。

```rust
enum RigidAcceleration
```
成员：`VerticesOnly`, `Full`
✅️完成 · 刚体帧增量更新的派生数据策略。

```rust
update_rigid_scene( scene: &mut TraceScene, model: &Model, acceleration: RigidAcceleration, ) -> Result<bool, StudioError>
```
✅️完成 · 动画逐帧的刚体增量更新：缓存拓扑、材质与静态属性都未变时，只把世界顶点和面角法线 旋转/平移到当前帧，并让场景刷新包围盒、紧凑阴影边与 BVH 重拟合。  与 [`compile_scene_with_bvh_and_sampler`] 相比，本路径**不**复制材质、UV、切线，也不重新 三角化/排序建树（LBVH/SAH 都跳过）；这些数据在 [`CachedEntityGeometry`] 里跨帧共享。  返回 `Ok(true)` 表示原地更新并通过 BVH 重拟合，调用方无需重建；返回 `Ok(false)` 表示 缓存失效（网格/材质/实体顺序/三角数量变化等）或 BVH 拓扑不一致，调用方必须走完整编译并 整体替换场景。出错（如材质索引解析失败）仍返回 `Err`，由调用方按原错误口径处理。

```rust
compile_scene(model: &Model) -> Result<TraceScene, StudioError>
```
✅️完成 · 把模型编成路径追踪场景（BVH 取缺省 [`geom23_math::bvh::Opts::default`]）。

```rust
compile_scene_with_bvh( model: &Model, bvh_opts: geom23_math::bvh::Opts, ) -> Result<TraceScene, StudioError>
```
✅️完成 · 同 [`compile_scene`]，但由调用方指定 BVH 构建选项（引擎参数表 `BVH_*` 常量经此接通）。  场景里有置换贴图时内部临时建一份 [`crate::renderer::texture::TextureBank`] 采样； 渲染器已持有 `TextureBank` 时请走 [`compile_scene_with_bvh_and_sampler`] 复用，不重复解码。

```rust
compile_scene_with_bvh_and_sampler( model: &Model, bvh_opts: geom23_math::bvh::Opts, displacement_sampler: Option<&dyn TextureSampler>, ) -> Result<TraceScene, StudioError>
```
✅️完成 · 同 [`compile_scene_with_bvh`]，并显式传入置换贴图采样器（`None` = 场景里不允许有置换贴图）。

```rust
light_list(scene: &TraceScene) -> Vec<(Vector3, Color4)>
```
✅️完成 · 场景灯光能量重标：光照表折成光栅化用的 `(方向→光源, 光色)` 列表（主光在前，附加光在后）。

## `geom23_studio::renderer::raytrace::accumulate`

文件：`src/03_3d/01_renderer/05_raytrace/02_accumulate.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct BudgetOutcome
```
成员：`reset`, `rounds_done`, `slices`, `dirty`
✅️完成 · 一次预算步的结果。

```rust
run_budgeted( accumulator: &mut Accumulator, scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, params: &Params, interactive: bool, budget_ms: f64, target_rounds: Option<u32>, view_changed: bool, sampler: Option<&dyn TextureSampler>, steps: &mut Vec<StepTime>, ) -> Result<BudgetOutcome, StudioError>
```
✅️完成 · 有限预算下每帧固定只做一个行片（固定行数，不做第二片），预算 <= 0 时也至少做 1 片； 非有限预算跑到目标轮数。  `target_rounds` 给了就按它当本次目标轮数（离屏出图 / 单测一次性跑满用，不改参数表）， 没给就取 `params.target_rounds`（夹在 [`TARGET_ROUNDS_MIN`](crate::renderer::parameter::TARGET_ROUNDS_MIN) 与 [`TARGET_ROUNDS_MAX`](crate::renderer::parameter::TARGET_ROUNDS_MAX) 之间）。

## `geom23_studio::renderer::raytrace::resolve`

文件：`src/03_3d/01_renderer/05_raytrace/03_resolve.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
resolve( accumulator: &Accumulator, steps: &mut Vec<StepTime>, ) -> Result<ColorTarget, StudioError>
```
✅️完成 · 解析：累加和 ÷ 轮数 → 均值 `ColorTarget`（没起任何轮数就报错）。

## `geom23_studio::renderer::raytrace::denoise`

文件：`src/03_3d/01_renderer/05_raytrace/04_denoise.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
apply( target: &mut ColorTarget, denoiser: &str, steps: &mut Vec<StepTime>, ) -> Result<bool, StudioError>
```
✅️完成 · 对均值图施加参数表选定的降噪器；真的滤了返回 `true`，直通返回 `false`。

## `geom23_studio::renderer::raster`

文件：`src/03_3d/01_renderer/06_raster/00_mod.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 1 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct RasterCpu
```
✅️完成 · 光栅 CPU 渲染器会话：场景包 + 纹理表 + 最近一帧（视图键没变就直接复用）。

```rust
RasterCpu::new(model: &crate::stage::Model, params: Params) -> Result<Self, StudioError>
```
✅️完成 · 建会话：折取舞台场景（与光追共用一份 `compile_scene`），记一次折取耗时。

```rust
RasterCpu::update_model(&mut self, model: &crate::stage::Model) -> Result<(), StudioError>
```
✅️完成 · 换舞台模型：复用已登记纹理表，只重折场景几何并清缓存（动画逐帧路径不再重复读 PNG）。

```rust
RasterCpu::scene(&self) -> &TraceScene
```
✅️完成 · 场景包。

```rust
RasterCpu::params(&self) -> &Params
```
✅️完成 · 当前参数。

```rust
RasterCpu::outcome(&self) -> RasterOutcome
```
✅️完成 · 最近一次光栅化统计（三角形 / 绘制 / 片元 / 覆盖像素）。

```rust
RasterCpu::build_ms(&self) -> f64
```
✅️完成 · 折取场景耗时（毫秒；建会话时测一次）。

```rust
RasterCpu::step_into_slot( &mut self, view: &RenderView, extent: Extent2D, output: &mut Option<ImageBuffer>, ) -> Result<(bool, Vec<StepTime>), StudioError>
```
✅️完成 · 出一帧并把最终图像写入调用方持有的可复用槽位。  视图键未变化时返回 `(false, 空计时)`，且不修改 `output`（调用方保留上一帧）。 尺寸 / 通道匹配时直接把线性颜色目标复制进 `output` 的像素缓冲，FXAA 也原地执行； 仅首次、分辨率变化或启用 TAA 时重建图像缓冲。返回 `true` 表示槽位已更新。

```rust
RasterCpu::step( &mut self, view: &RenderView, extent: Extent2D, ) -> Result<(Option<ImageBuffer>, Vec<StepTime>), StudioError>
```
✅️完成 · 出一帧：视图键没变就返回 `None`（复用上一帧）；变了就 清屏 → 着色 → 光栅化 → 落图。  该兼容签名每次会新建输出图像；调用方若持有可复用画布，应优先使用 [`Self::step_into_slot`]，以避免稳态每帧 59 MB 级 `Vec` 分配与 page-fault。

```rust
RasterCpu::reset(&mut self)
```
✅️完成 · 清掉缓存的上一帧（强制下一帧重画）。

## `geom23_studio::renderer::raster::bloom`

文件：`src/03_3d/01_renderer/06_raster/05_bloom.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 2 / 常量 2 / 再导出 0）

```rust
const BLOOM_RADIUS: usize = 16
```
✅️完成 · 光晕半径（主画幅像素；与 V2 一致）。

```rust
const BLOOM_STRENGTH: f32 = 0.85
```
✅️完成 · 光晕叠加强度（与 V2 一致）。

```rust
bloom_over(color: &mut ColorTarget, mask: &EmissiveMask, strength: f32)
```
✅️完成 · 把自发光光晕加性叠回 `color`；`mask.cover() != 0` 的像素不叠（V2 `cover` 同口径）。

```rust
bloom_over_buffered( color: &mut ColorTarget, mask: &EmissiveMask, strength: f32, buffers: &mut BloomBuffers, )
```
✅️完成 · 同 [`bloom_over`]，但复用引擎跨帧持有的 Bloom 半幅与模糊临时缓冲。

## `geom23_studio::renderer::viewport`

文件：`src/03_3d/01_renderer/07_viewport/00_mod.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 1 / 函数 7 / 常量 1 / 再导出 0）

```rust
const VIEWPORT_BACKGROUND: Color4 = Color4 { r: 0.11, g: 0.12, b: 0.14, a: 1.0, }
```
✅️完成 · 内置视口默认背景色（线性非预乘 RGB：中性偏冷的灰色；V2 内置视口默认灰底口径）。

```rust
struct ViewportCpu
```
✅️完成 · 内置视口渲染器会话：场景包 + 最近一帧（视图键没变就直接复用）。

```rust
ViewportCpu::new(model: &crate::stage::Model, params: Params) -> Result<Self, StudioError>
```
✅️完成 · 建会话：折取舞台场景（与光追 / 光栅共用 `compile_scene`），记一次折取耗时。

```rust
ViewportCpu::scene(&self) -> &TraceScene
```
✅️完成 · 场景包。

```rust
ViewportCpu::params(&self) -> &Params
```
✅️完成 · 当前参数。

```rust
ViewportCpu::outcome(&self) -> RasterOutcome
```
✅️完成 · 最近一次光栅化统计（三角形 / 绘制 / 片元 / 覆盖像素）。

```rust
ViewportCpu::build_ms(&self) -> f64
```
✅️完成 · 折取场景耗时（毫秒；建会话时测一次）。

```rust
ViewportCpu::step( &mut self, view: &RenderView, extent: Extent2D, ) -> Result<(Option<ImageBuffer>, Vec<StepTime>), StudioError>
```
✅️完成 · 出一帧：视图键没变就返回 `None`（复用上一帧）；变了就 视口清屏 → 光栅化 → 落图。

```rust
ViewportCpu::reset(&mut self)
```
✅️完成 · 清掉缓存的上一帧（强制下一帧重画）。

## `geom23_studio::renderer::chain`

文件：`src/03_3d/01_renderer/08_chain/00_mod.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 1）

```rust
pub use kind::Chain;
```
✅️完成

```rust
prefix_steps(chain: Chain, steps: &mut [StepTime])
```
✅️完成 · 把一条链的步骤名统一加上链前缀（CPU 链保持原样；Vulkan / GLES 链前缀 `Vulkan ` / `GLES `）。  步骤名是 `&'static str`（交 `step_log` 与面板「渲染步骤」），前缀表在 [`kind::prefixed_name`]。

## `geom23_studio::renderer::chain::kind`

文件：`src/03_3d/01_renderer/08_chain/01_kind.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 9 / 常量 1 / 再导出 0）

```rust
enum Chain
```
成员：`Cpu`, `Vulkan`, `Gles`
✅️完成 · 执行链档位：同一台渲染器跑在哪条链上（V2 `BackendId` 的三档口径）。

```rust
const ALL: [Chain; 3] = [Chain::Cpu, Chain::Vulkan, Chain::Gles]
```
✅️完成 · 三档声明顺序（面板轮转 / 单测遍历）：CPU → Vulkan → GLES。

```rust
Chain::name(self) -> &'static str
```
✅️完成 · 链名（终端 / 面板 / 日志共用，全大写缩写）。

```rust
Chain::id(self) -> &'static str
```
✅️完成 · 清单 id（环境变量 / 日志同源）。

```rust
Chain::is_gpu(self) -> bool
```
✅️完成 · 本档是否是原生 GPU 执行链（Vulkan / GLES）。

```rust
Chain::has_native_backend(self) -> bool
```
✅️完成 · 这条链有没有原生执行体（CPU = `geom23_soft`；Vulkan / GLES = `geom23_gpu`）。

```rust
Chain::backend_note(self) -> &'static str
```
✅️完成 · 链上后端说明（面板 / 日志静态文案；运行期实际后端见 `RenderStats::backend`）。

```rust
Chain::line(self, choice: Choice) -> String
```
✅️完成 · 完整「执行链」文案（面板「执行链」行 / 启动日志）：链名 + 渲染器 + 后端说明。

```rust
Chain::parse(text: &str) -> Option<Self>
```
✅️完成 · 从字符串解析执行链：`cpu/1`、`vulkan/vk/2`、`gles/gl/3`（大小写与空白不敏感）。

```rust
Chain::from_vk(vk: u32) -> Option<Self>
```
✅️完成 · 按 `1/2/3` 键切链（虚拟键码）；不是这三颗键返回 `None`。

```rust
prefixed_name(chain: Chain, name: &'static str) -> Option<&'static str>
```
✅️完成 · 步骤名前缀表：把渲染器原步骤名映射成带链前缀的静态名（`None` = 不在表里，保持原名）。

## `geom23_studio::renderer::aa::taa`

文件：`src/03_3d/01_renderer/09_aa/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_image::taa::{halton, halton_jitter, history_mismatch, TaaState};
```
✅️完成

## `geom23_studio::renderer::aa`

文件：`src/03_3d/01_renderer/09_aa/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use policy::{AaCaps, AaPlan, MAX_MSAA_SAMPLES, MAX_SSAA_SCALE};
```
✅️完成

## `geom23_studio::renderer::aa::msaa`

文件：`src/03_3d/01_renderer/09_aa/01_msaa.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
render( scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, color: &mut ColorTarget, depth: &mut DepthTarget, samples: u32, apply: bool, ) -> SoftResult<RasterOutcome>
```
✅️完成 · 按 MSAA 采样数渲染 3D 场景。  `samples`：2 / 4 / 8（2→2×2 边缘子样本，4 / 8→4×4 边缘子样本；当前软光栅上限 4×4）。 `apply == false` 或 `samples <= 1` 时退回 1× 直接光栅化。

```rust
render_pixel_shaded( scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, color: &mut ColorTarget, depth: &mut DepthTarget, samples: u32, apply: bool, sampler: &dyn TextureSampler, mask: Option<&mut EmissiveMask>, ) -> SoftResult<RasterOutcome>
```
✅️完成 · 逐像素着色光栅链的抗锯齿入口。  逐像素着色链一次采样即出最终像素（阴影 / 贴图 / 材质逐像素解析），没有独立的几何 多重采样缓冲：`samples > 1` 时仍按 1× 逐像素光栅化，**轮廓抗锯齿由调用方在落图阶段 以 `04_fxaa` 统一承担**（`06_raster/00_mod.rs` 里 `plan.fxaa || plan.msaa > 1` 的 口径即来源于此，不是 MSAA 与 FXAA 重复叠加）。 `apply == false` 或 `samples <= 1` 退回 1× 逐像素光栅化（调用方也不叠 FXAA）。

## `geom23_studio::renderer::aa::ssaa`

文件：`src/03_3d/01_renderer/09_aa/02_ssaa.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_soft::ssaa::{render_pixel_shaded, render_vertex_shaded};
```
✅️完成 · 3D 抗锯齿方案二：**SSAA（全画幅超采样）**，实现已下沉 SDK [`geom23_soft::ssaa`]。  2× 用盒式（box）平均；3× / 4× 用 tent 加权（中心 4、边 2、角 1）；只用于 3D，2D 与文字不走这里。 引擎侧只保留调用入口，策略表倍率上限见 [`super::MAX_SSAA_SCALE`]。

## `geom23_studio::renderer::aa::fxaa`

文件：`src/03_3d/01_renderer/09_aa/04_fxaa.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 1）

```rust
pub use geom23_image::fxaa::{apply_linear, apply_with_params, FxaaParams};
```
✅️完成

```rust
apply(image: &mut ImageBuffer)
```
✅️完成 · 对图像原地做 FXAA（参数取引擎抗锯齿配置表）。

## `geom23_studio::renderer::aa::policy`

文件：`src/03_3d/01_renderer/09_aa/05_policy.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 4 / 常量 3 / 再导出 0）

```rust
const MAX_SSAA_SCALE: u32 = geom23_soft::ssaa::MAX_SCALE
```
✅️完成 · 软光栅当前支持的最大 SSAA 倍率（唯一口径在 SDK [`geom23_soft::ssaa::MAX_SCALE`]）。

```rust
const MAX_MSAA_SAMPLES: u32 = 8
```
✅️完成 · 软光栅当前支持的最大 MSAA 采样数。

```rust
const LARGE_VIEWPORT_PIXELS: u64 = 2_000_000
```
✅️完成 · 自动档判定「大视口」的像素数阈值（约 1080p）。

```rust
struct AaCaps
```
成员：`msaa_max`, `ssaa_max`, `taa_supported`, `max_texture_dim`, `high_dpi`, `integrated_gpu`, `low_power`, `viewport_pixels`
✅️完成 · 3D 渲染设备 / 视口能力（策略表降档依据）。

```rust
AaCaps::cpu(extent: Extent2D) -> Self
```
✅️完成 · 当前 V3 CPU 软光栅的默认能力（可被未来 GPU 后端替换）。

```rust
struct AaPlan
```
成员：`msaa`, `ssaa`, `taa`, `taa_history`, `fxaa`
✅️完成 · 策略表输出：一帧 3D 画面实际启用的抗锯齿组合。

```rust
AaPlan::is_off(&self) -> bool
```
✅️完成 · 是否全部关闭。

```rust
plan(level: AaLevel, tech: AaTech, caps: AaCaps) -> AaPlan
```
✅️完成 · 按质量档 + 技术选择 + 设备能力折出最终组合。

```rust
current_plan(extent: Extent2D, apply_switch: bool) -> AaPlan
```
✅️完成 · 当前配置 + 视口尺寸对应的 3D 抗锯齿组合。

## `geom23_studio::renderer::gpu`

文件：`src/03_3d/01_renderer/10_gpu/01_scene.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct GpuScene
```
✅️完成 · 一份可直接提交给 `geom23_gpu::presenter::Presenter::drawSceneCapture` 的 GPU 场景。

```rust
GpuScene::from_model( model: &Model, view: &RenderView, flip_y: bool, texture_slots: &[u32], palette_entities: &[bool], ) -> Result<Self, StudioError>
```
✅️完成 · 从舞台模型与当前视图折出 GPU 场景；空网格返回明确错误，不静默出黑屏。  `texture_slots` 与 `model.entities()` 一一对应：`0` = 无贴图（走数值材质，rawMode 位）， `> 0` = `Presenter::setTextures` 表里的 2×2 全通道图集槽位（基色/金属粗糙/法线/自发光等）。  `palette_entities` 与 `model.entities()` 一一对应：`true` = 该实体的图集槽位是**顶点色图集** （`primvars:displayColor` 烘成 Q0 色格，见 `gpu_exec::bake_palette_atlas`），UV 改由顶点号换算 （[`palette_uv`]），不再使用网格自带 UV；`false` = 照旧用网格 UV（贴图 / 默认白）。

```rust
GpuScene::update_view( &mut self, model: &Model, view: &RenderView, flip_y: bool, ) -> Result<(), StudioError>
```
✅️完成 · 相机 / 实体变换变化时只刷新逐实例动态推送常量（MVP / 模型 / 法线 / 眼位）， 不重摊网格顶点与索引（动画立方体 5 万三角每帧重摊的 4~5 ms 省掉）。

```rust
GpuScene::background(&self) -> [f32; 4]
```
✅️完成 · 与 CPU 基线同口径的场景背景色（线性 RGBA）。

```rust
GpuScene::triangle_count(&self) -> u64
```
✅️完成 · 已折入的三角形总数。

```rust
GpuScene::mesh(&self) -> SceneMesh<'_>
```
✅️完成 · 合并后的场景网格视图（顶点位置 / 法线 / UV + 索引），直接交给 `Presenter::drawSceneCapture`。

```rust
GpuScene::instances(&self) -> &[SceneInstance]
```
✅️完成 · 每个可绘制实体一条实例记录（含推送常量、材质与索引区间）。

```rust
GpuScene::lights(&self) -> &LightTable
```
✅️完成 · 折好的 GPU 灯表（UsdLux 六类，Dome 已折进实例环境项）。

## `geom23_studio::interaction3d`

文件：`src/03_3d/02_interaction3d/00_mod.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 5）

```rust
enum CameraGesture
```
成员：`Pan`, `Rotate`
✅️完成 · 活动摄像机导航手势（Alt + 鼠标键；滚轮推拉由 `Orbit::dolly` 直接处理）。

```rust
camera_gesture(button: PointerButton, alt_held: bool) -> Option<CameraGesture>
```
✅️完成 · 判定本次按下是否由活动摄像机接管（全仓一份口径，三维主视口与 Showcase 槽位共用）。  - `Alt + 左键`（或 `Alt + 中键`）→ [`CameraGesture::Pan`]； - `Alt + 右键` → [`CameraGesture::Rotate`]； - 未按 Alt → `None`，由调用方沿用既有兼容口径（点选 / 把手 / 右键平移）。

```rust
pub use blender_gizmo::{GizmoFrame, XformDelta, XformDrag, XformHandle};
```
✅️完成

```rust
pub use gizmo::{Axis, GizmoMode, Selection3d};
```
✅️完成

```rust
pub use lamp::{LampHandles, LampShape, LightHandles};
```
✅️完成

```rust
pub use paint::{Painter, Stroke};
```
✅️完成

```rust
pub use pick::{EntityPick, ViewCamera};
```
✅️完成

## `geom23_studio::interaction3d::nav`

文件：`src/03_3d/02_interaction3d/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
pan(orbit: &mut Orbit, dx_pt: f64, dy_pt: f64, width: f64, height: f64) -> bool
```
✅️完成 · 屏幕拖动 `(dx_pt, dy_pt)` → 平移轨道相机目标点：内容跟手（右拖内容右移、下拖内容下移）。  实现见 [`Orbit::pan`]；`width` / `height` 是视口逻辑画幅（像素），`orbit.fov_deg` 是水平视场角（度）。

## `geom23_studio::interaction3d::paint`

文件：`src/03_3d/02_interaction3d/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_image::overlay::{Painter, Stroke};
```
✅️完成

## `geom23_studio::interaction3d::pick`

文件：`src/03_3d/02_interaction3d/02_pick.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 1）

```rust
struct EntityPick
```
成员：`entity`, `point`, `distance`
✅️完成 · 一次实体命中：命中的实体下标、世界命中点、沿射线的距离。

```rust
pub use geom23_scene3d::pick::ViewCamera;
```
✅️完成

```rust
entity_point(entity: &crate::stage::model::Entity, local: [f64; 3]) -> [f64; 3]
```
✅️完成 · 实体局部点 → 世界点：先绕 +Y 转 `rotation_deg`（右手定则，与渲染器 `rotate_y` 同口径），再加平移。

```rust
rotate_y(vector: [f64; 3], degrees: f64) -> [f64; 3]
```
✅️完成 · 绕 +Y 轴旋转（度，右手定则：+X → −Z）：公式归 `geom23_math::quat3::rotate_y`， 数组折返走 [`crate::stage::types::rotate_y_array`]（与渲染折取共用）。

```rust
entity_bounds(model: &Model, index: usize) -> Option<([f64; 3], [f64; 3])>
```
✅️完成 · 实体世界轴对齐包围盒：`(最小角, 最大角)`；实体无顶点或下标越界返回 `None`。  顶点经实体变换到世界坐标后，包围盒由 `geom23_math::bbox::from_points` 统一求（全仓一份）。

```rust
pick_entity(model: &Model, camera: &ViewCamera, x: f64, y: f64) -> Option<EntityPick>
```
✅️完成 · 点选实体：从相机打一条射线穿过屏幕像素 `(x, y)`，求交全部实体网格三角形，返回最近命中。

## `geom23_studio::interaction3d::gizmo`

文件：`src/03_3d/02_interaction3d/03_gizmo.rs` · 共 32 条（✅️完成 32 / ❌️骨架 0；类型 3 / 函数 26 / 常量 2 / 再导出 1）

```rust
const ARM_PX: f64 = blender_gizmo::ARM_PX
```
✅️完成 · 把手臂长（屏幕像素；再导出供外部标架复用）。

```rust
const PICK_RADIUS_PX: f64 = blender_gizmo::PICK_RADIUS_PX
```
✅️完成 · 把手拾取半径（屏幕像素）。

```rust
enum GizmoMode
```
成员：`Move`, `Rotate`, `Scale`
✅️完成 · 三维把手模式（V2 `handle::Mode` 三档同名）。

```rust
GizmoMode::label(self) -> &'static str
```
✅️完成 · 中文短名（面板 / 标题用）。

```rust
GizmoMode::next(self) -> Self
```
✅️完成 · 循环切到下一个模式：`Move → Rotate → Scale → Move`（`Tab` 循环）。

```rust
pub use geom23_scene3d::gizmo::Axis;
```
✅️完成

```rust
enum TransformOrientation
```
成员：`Global`, `Local`
✅️完成 · 变换坐标系（Blender 的 Global / Local）。

```rust
TransformOrientation::label(self) -> &'static str
```
✅️完成 · 中文短名（面板按钮文字）。

```rust
TransformOrientation::toggle(self) -> Self
```
✅️完成 · 切换全局 / 局部。

```rust
struct Selection3d
```
✅️完成 · 三维选中态 + Blender 风格把手。

```rust
Selection3d::new() -> Self
```
✅️完成 · 空选中态（`Move` 模式、全局坐标）。

```rust
Selection3d::entity(&self) -> Option<usize>
```
✅️完成 · 当前选中实体下标。

```rust
Selection3d::mode(&self) -> GizmoMode
```
✅️完成 · 当前把手模式。

```rust
Selection3d::orientation(&self) -> TransformOrientation
```
✅️完成 · 当前变换坐标系（全局 / 局部）。

```rust
Selection3d::set_orientation(&mut self, orientation: TransformOrientation)
```
✅️完成 · 设变换坐标系（切换时结束进行中的拖动）。

```rust
Selection3d::set_mode(&mut self, mode: GizmoMode)
```
✅️完成 · 设把手模式（模式变了会结束进行中的拖动）。

```rust
Selection3d::cycle_mode(&mut self)
```
✅️完成 · 模式循环切到下一档。

```rust
Selection3d::select(&mut self, entity: Option<usize>)
```
✅️完成 · 选中实体（`None` 清空）。

```rust
Selection3d::clear(&mut self)
```
✅️完成 · 清空选中态。

```rust
Selection3d::is_dragging(&self) -> bool
```
✅️完成 · 是否正在拖把手。

```rust
Selection3d::active_handle(&self) -> Option<XformHandle>
```
✅️完成 · 当前正在拖的把手（用于高亮）。

```rust
Selection3d::hover_handle(&self) -> Option<XformHandle>
```
✅️完成 · 当前悬停的把手（用于高亮）。

```rust
Selection3d::pick_at( &mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2], ) -> Option<usize>
```
✅️完成 · 点选：命中实体就选中它（返回命中的实体下标）；打空清空选中态并返回 `None`。

```rust
Selection3d::gizmo_frame(&self, model: &Model, camera: &ViewCamera) -> Option<GizmoFrame>
```
✅️完成 · 当前选中实体的把手标架（枢轴 = 物体原点，轴 = 全局 / 局部）。

```rust
Selection3d::pick_handle( &self, model: &Model, camera: &ViewCamera, pointer: [f64; 2], ) -> Option<XformHandle>
```
✅️完成 · 指针落在哪个把手上（含轴 / 平面 / 视向把手）。

```rust
Selection3d::pick_axis(&self, model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> Option<Axis>
```
✅️完成 · 指针落在哪根单轴把手上（兼容旧调用；平面 / 视向把手请走 [`Self::pick_handle`]）。

```rust
Selection3d::hover_at(&mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> bool
```
✅️完成 · 更新悬停把手；返回悬停是否变化（供调用方决定是否重画）。

```rust
Selection3d::begin_drag_handle( &mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2], handle: XformHandle, ) -> bool
```
✅️完成 · 在 `pointer` 按下开始拖指定把手；失败返回 `false`。

```rust
Selection3d::begin_drag( &mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2], axis: Axis, ) -> bool
```
✅️完成 · 在 `pointer` 按下开始拖某根单轴把手（兼容旧调用）。

```rust
Selection3d::drag(&mut self, model: &mut Model, pointer: [f64; 2]) -> bool
```
✅️完成 · 拖动到 `pointer`：按初始快照重算实体变换，返回本次是否改了模型。

```rust
Selection3d::end_drag(&mut self)
```
✅️完成 · 松开把手（结束拖动）。

```rust
Selection3d::draw(&self, target: &mut ImageBuffer, camera: &ViewCamera, model: &Model)
```
✅️完成 · 把选中包围盒 + Blender 风格把手叠到渲染结果上（屏幕像素口径）。

## `geom23_studio::interaction3d::lamp`

文件：`src/03_3d/02_interaction3d/04_lamp.rs` · 共 24 条（✅️完成 24 / ❌️骨架 0；类型 3 / 函数 20 / 常量 1 / 再导出 0）

```rust
const LAMP_SIZE_PX: f64 = 14.0
```
✅️完成 · 灯光图标拾取半径（屏幕像素）。

```rust
enum LampShape
```
成员：`Distant`, `Sphere`, `Rect`, `Disk`, `Cylinder`, `Dome`
✅️完成 · 灯型（USD 六种灯 + `Shaping`；与 V2 `LampShape` 同形）。

```rust
struct LampHandles
```
成员：`origin`, `shape`, `size`, `travel`, `selected`, `dim`
✅️完成 · 一盏灯的把手（世界空间折线段 + 配色 / 选中 / 压暗状态）。

```rust
LampHandles::new(origin: Vec3, shape: LampShape, size: f64) -> Self
```
✅️完成 · 新建把手：`origin` 世界位置、`shape` 灯型、`size` 基准世界长度。

```rust
LampHandles::travel(mut self, travel: Vec3) -> Self
```
✅️完成 · 设置球光 `Shaping` 锥 / 跟随灯的发射方向。

```rust
LampHandles::selected(mut self, on: bool) -> Self
```
✅️完成 · 选中态。

```rust
LampHandles::dimmed(mut self, on: bool) -> Self
```
✅️完成 · 面板关灯压暗。

```rust
LampHandles::color(&self) -> [f32; 3]
```
✅️完成 · 把手颜色（线性 RGB）。

```rust
LampHandles::from_light(light: &LightItem, camera: &ViewCamera) -> Self
```
✅️完成 · 按灯模型 + 相机生成把手：基准尺寸按相机深度折成世界长度（屏幕恒定图标）。

```rust
LampHandles::direction_tip(&self) -> Option<Vec3>
```
✅️完成 · 发射方向箭头末端的世界坐标（选中后可拖它转向）：平行光是反向虚线端点， 矩形 / 圆盘 / 柱面是发射锥端，带 Shaping 的球光是 shaping 虚线端；球光无 shaping 与穹顶无箭头。

```rust
LampHandles::build_segments(&self) -> Vec<(Vec3, Vec3)>
```
✅️完成 · 出世界空间线段（只出线：灯是标注，不是实体）。

```rust
struct LightHandles
```
✅️完成 · 三维灯光把手：画六种灯把手 + 拾取 + 拖动光源点 / 转向 + 选中态 / 关灯压暗。

```rust
LightHandles::new() -> Self
```
✅️完成 · 新建（无拖动）。

```rust
LightHandles::is_dragging(&self) -> bool
```
✅️完成 · 是否正在拖灯。

```rust
LightHandles::pick(model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> Option<usize>
```
✅️完成 · 拾取：返回屏幕距离最近且在图标半径内的非穹顶灯下标（六种灯全部可点）。

```rust
LightHandles::selected(&self) -> Option<usize>
```
✅️完成 · 选中态（点击灯图标 / 点空白清除）。

```rust
LightHandles::set_selected(&mut self, index: Option<usize>)
```
✅️完成 · 设置选中灯（`None` = 取消选灯）。

```rust
LightHandles::is_dimmed(&self, index: usize) -> bool
```
✅️完成 · 这盏灯的把手是否压暗（关灯压暗：颜色乘 0.45；灯本身仍参与渲染）。

```rust
LightHandles::set_dimmed(&mut self, index: usize, on: bool)
```
✅️完成 · 设置某盏灯的把手压暗开关。

```rust
LightHandles::toggle_dimmed(&mut self, index: usize) -> bool
```
✅️完成 · 切换某盏灯的把手压暗开关，返回切换后的状态（`true` = 已压暗）。

```rust
LightHandles::begin_drag(&mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> bool
```
✅️完成 · 按下：已选中灯的方向箭头优先（进入转向拖动）；否则压中灯图标进入位置拖动并选中它。

```rust
LightHandles::drag(&mut self, model: &mut Model, camera: &ViewCamera, pointer: [f64; 2]) -> bool
```
✅️完成 · 拖到 `pointer`：位置模式把屏幕射线平面位移加到起始光源点；转向模式把光源点指向屏幕射线 最近点的方向写回模型（照向距离不变）。返回本次是否改变了模型。

```rust
LightHandles::end_drag(&mut self)
```
✅️完成 · 松开：结束拖灯。

```rust
LightHandles::draw(&self, target: &mut ImageBuffer, camera: &ViewCamera, model: &Model)
```
✅️完成 · 落笔：给每盏灯画屏幕像素把手（六种灯按 V2 灯把手外形投影；穹顶灯画三正交圆）。

## `geom23_studio::interaction3d::blender_gizmo`

文件：`src/03_3d/02_interaction3d/05_blender_gizmo.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 4 / 函数 9 / 常量 2 / 再导出 0）

```rust
const ARM_PX: f64 = 72.0 * GIZMO_SCALE
```
✅️完成 · 把手轴长（屏幕像素，Blender `WM_gizmo_set_scale` 的固定屏幕口径 × 放大倍数）。

```rust
const PICK_RADIUS_PX: f64 = 9.0 * GIZMO_SCALE
```
✅️完成 · 把手拾取半径（屏幕像素）。

```rust
enum XformHandle
```
成员：`Axis`, `Plane`, `View`
✅️完成 · 一个可抓取的 Blender 把手。

```rust
XformHandle::label(self) -> &'static str
```
✅️完成 · 把手对应的中文名（日志 / 调试用）。

```rust
struct GizmoFrame
```
成员：`origin`, `axes`, `arm_world`, `view_dir`, `screen_origin`
✅️完成 · 把手的三维标架：世界枢轴 + 三根单位轴 + 固定屏幕臂长换算出的世界臂长。

```rust
GizmoFrame::new(camera: &ViewCamera, origin: [f64; 3], axes: [[f64; 3]; 3]) -> Option<Self>
```
✅️完成 · 由相机、世界枢轴与三根单位轴建标架；枢轴在相机背后或深度退化返回 `None`。

```rust
GizmoFrame::axis_tip_screen(&self, camera: &ViewCamera, axis: usize) -> Option<[f64; 2]>
```
✅️完成 · 第 `i` 根轴的屏幕端点。

```rust
struct XformDelta
```
成员：`translate`, `rotate_axis`, `scale`
✅️完成 · 一次拖动算出的**绝对增量**（相对按下瞬间的初始状态，可直接施加到快照上）。

```rust
XformDelta::is_identity(&self) -> bool
```
✅️完成 · 是否完全没有变化。

```rust
struct XformDrag
```
成员：`mode`, `handle`, `frame`
✅️完成 · 一次 Blender 口径的把手拖动会话。

```rust
XformDrag::begin( camera: &ViewCamera, frame: &GizmoFrame, mode: GizmoMode, handle: XformHandle, pointer: [f64; 2], ) -> Option<Self>
```
✅️完成 · 在 `pointer` 按下开始拖 `handle`；射线与轴 / 平面退化时返回 `None`。

```rust
XformDrag::delta(&self, camera: &ViewCamera, pointer: [f64; 2]) -> Option<XformDelta>
```
✅️完成 · 指针移到 `pointer` 时，算出相对拖动起点的绝对增量；射线退化返回 `None`。

```rust
handles_for_mode(mode: GizmoMode) -> Vec<XformHandle>
```
✅️完成 · 当前模式下所有可抓取的把手（顺序与 Blender 的创建顺序一致，视向把手最后）。

```rust
pick_handle( camera: &ViewCamera, frame: &GizmoFrame, mode: GizmoMode, pointer: [f64; 2], ) -> Option<XformHandle>
```
✅️完成 · 拾取离指针最近的把手（按 Blender `select_bias` 给中心视向把手优先权）。

```rust
draw_gizmo( target: &mut ImageBuffer, camera: &ViewCamera, frame: &GizmoFrame, mode: GizmoMode, active: Option<XformHandle>, hover: Option<XformHandle>, )
```
✅️完成 · 把 Blender 口径把手叠到线性 f32 帧缓冲上（在模型之后、面板之前落笔）。

## `geom23_studio::model_editor`

文件：`src/03_3d/03_model_editor/00_mod.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 2）

```rust
pub use editor::ModelEditor;
```
✅️完成

```rust
pub use state::{EditOperator, EditTool, EditorMode, ElementMode};
```
✅️完成

## `geom23_studio::model_editor::state`

文件：`src/03_3d/03_model_editor/01_state.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 4 / 函数 8 / 常量 0 / 再导出 0）

```rust
enum EditorMode
```
成员：`Object`, `Edit`
✅️完成 · 编辑器模式。

```rust
EditorMode::label(self) -> &'static str
```
✅️完成 · 中文短名（面板按钮文字）。

```rust
enum ElementMode
```
成员：`Vertex`, `Edge`, `Face`
✅️完成 · 编辑模式的元素类型。

```rust
ElementMode::label(self) -> &'static str
```
✅️完成 · 中文短名（面板按钮文字）。

```rust
ElementMode::select_mode(self) -> SelectMode
```
✅️完成 · 对应的 SDK 选择模式。

```rust
enum EditTool
```
成员：`Select`, `Move`, `Rotate`, `Scale`
✅️完成 · 编辑工具的常驻档位（可连续操作，选中高亮）。

```rust
EditTool::label(self) -> &'static str
```
✅️完成 · 中文短名（面板按钮文字）。

```rust
EditTool::gizmo_mode(self) -> Option<GizmoMode>
```
✅️完成 · 对应的三轴把手模式；选择工具没有把手，返回 `None`。

```rust
EditTool::from_gizmo(mode: GizmoMode) -> Self
```
✅️完成 · 三轴把手模式 → 对应的常驻工具（物体模式面板高亮用）。

```rust
EditTool::next(self) -> Self
```
✅️完成 · 下一个常驻工具（`Tab` 循环：选择 → 移动 → 旋转 → 缩放 → 选择）。

```rust
enum EditOperator
```
成员：`Extrude`, `Inset`, `Bevel`, `Subdivide`, `Delete`
✅️完成 · 编辑模式的一键操作（点按钮立即在当前选择上执行）。

```rust
EditOperator::label(self) -> &'static str
```
✅️完成 · 中文短名（面板按钮文字）。

## `geom23_studio::model_editor::panel`

文件：`src/03_3d/03_model_editor/02_panel.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 5 / 函数 8 / 常量 1 / 再导出 0）

```rust
const PANEL_WIDTH_PT: f32 = 240.0
```
✅️完成 · 面板宽（逻辑 pt）：需求写死 240 pt。

```rust
enum PanelAction
```
成员：`SetMode`, `SetElement`, `SetTool`, `RunOperator`, `ToggleOrientation`
✅️完成 · 一次面板点击要做的事。

```rust
struct PanelButton
```
成员：`rect`, `label`, `action`, `active`
✅️完成 · 面板按钮（逻辑 pt 矩形 + 文字 + 动作 + 是否高亮）。

```rust
struct PanelText
```
成员：`pos`, `height`, `text`, `tone`
✅️完成 · 面板上的只读文字行（逻辑 pt 左上角 + 文字）。

```rust
struct PanelState
```
成员：`mode`, `element`, `tool`, `orientation`, `entity`, `vertices`, `faces`, `selected_vertices`, `selected_edges`, `selected_faces`
✅️完成 · 画面板所需的一份只读状态快照（由 [`super::ModelEditor`] 每帧组出来）。

```rust
layout_panel(state: &PanelState) -> (Vec<PanelButton>, Vec<PanelText>)
```
✅️完成 · 按当前状态声明面板版面：按钮清单（有序）+ 只读文字行。

```rust
struct EditorPanel
```
✅️完成 · 左侧按钮面板的落笔器：字体 + 整形器 + 字形图集 + 上一帧按钮矩形（命中用）。

```rust
EditorPanel::new() -> Result<Self, StudioError>
```
✅️完成 · 建面板落笔器：优先随 SDK 内置的 HarmonyOS Sans SC，其次系统字体候选；都失败显式报错。

```rust
EditorPanel::with_font(font: FontData) -> Self
```
✅️完成 · 用给定字体建落笔器（测试夹具 / `new` 共用）。

```rust
EditorPanel::set_scale(&mut self, scale: f32)
```
✅️完成 · 设定逻辑 pt → 物理 px 的像素密度（DPI / 96）：变了就按新像素字号重建图集并清排版缓存。

```rust
EditorPanel::scale(&self) -> f32
```
✅️完成 · 当前像素密度。

```rust
EditorPanel::buttons(&self) -> &[PanelButton]
```
✅️完成 · 上一帧落笔的按钮矩形（逻辑 pt）。

```rust
EditorPanel::action_at(&self, pos: [f64; 2]) -> Option<PanelAction>
```
✅️完成 · 命中测试：逻辑 pt `(x, y)` 落在哪个按钮上。

```rust
EditorPanel::paint(&mut self, target: &mut ImageBuffer, state: &PanelState)
```
✅️完成 · 落笔整块面板（底板 + 边框 + 按钮 + 文字），并记下按钮矩形供下一帧命中。

## `geom23_studio::model_editor::editor`

文件：`src/03_3d/03_model_editor/04_editor.rs` · 共 26 条（✅️完成 26 / ❌️骨架 0；类型 1 / 函数 25 / 常量 0 / 再导出 0）

```rust
struct ModelEditor
```
✅️完成 · 三维模型编辑器（一个 3D 运行时一份）。

```rust
ModelEditor::new() -> Result<Self, StudioError>
```
✅️完成 · 建模型编辑器（按需建面板落笔器：字体缺失显式报错）。

```rust
ModelEditor::mode(&self) -> EditorMode
```
✅️完成 · 当前模式。

```rust
ModelEditor::is_edit_mode(&self) -> bool
```
✅️完成 · 是否在编辑模式。

```rust
ModelEditor::is_dragging(&self) -> bool
```
✅️完成 · 是否正在拖编辑模式的三轴把手。

```rust
ModelEditor::element(&self) -> ElementMode
```
✅️完成 · 当前编辑元素类型。

```rust
ModelEditor::tool(&self) -> EditTool
```
✅️完成 · 当前编辑工具。

```rust
ModelEditor::hits_panel(&self, pos: [f64; 2]) -> bool
```
✅️完成 · 面板是否吃掉这个指针位置：面板贴左占满高度，逻辑 pt `x ∈ [0, 240)`。

```rust
ModelEditor::panel_action_at(&self, pos: [f64; 2]) -> Option<PanelAction>
```
✅️完成 · 面板命中：逻辑 pt 落在上一帧的哪个按钮上。

```rust
ModelEditor::set_scale(&mut self, scale: f32)
```
✅️完成 · 设定 DPI 密度（逻辑 pt → 物理 px），随渲染帧更新。

```rust
ModelEditor::selected_count(&self) -> usize
```
✅️完成 · 当前选中的编辑元素总数（面板信息用）。

```rust
ModelEditor::push_entity_history(&mut self, model: &Model, index: usize)
```
✅️完成 · 记指定实体进撤销栈（物体模式拖把手前由 `Runtime3d` 调用）。

```rust
ModelEditor::undo(&mut self, model: &mut Model) -> bool
```
✅️完成 · 撤销一步（`Ctrl+Z`）；返回是否真的还原了状态。

```rust
ModelEditor::redo(&mut self, model: &mut Model) -> bool
```
✅️完成 · 重做一步（`Ctrl+Shift+Z` / `Ctrl+Y`）；返回是否真的还原了状态。

```rust
ModelEditor::toggle_mode(&mut self, selection: &mut Selection3d, model: &mut Model) -> bool
```
✅️完成 · `Tab`：切换物体 / 编辑模式（Blender 口径）。

```rust
ModelEditor::set_element( &mut self, element: ElementMode, model: &mut Model, selection: &mut Selection3d, ) -> bool
```
✅️完成 · `1/2/3`：编辑模式切换点 / 线 / 面元素。

```rust
ModelEditor::select_all(&mut self, deselect: bool, model: &Model) -> bool
```
✅️完成 · `A`：全选 / `Alt+A` 取消全选当前编辑元素（Blender 口径）。

```rust
ModelEditor::delete_selection(&mut self, model: &mut Model, selection: &mut Selection3d) -> bool
```
✅️完成 · `X` / `Delete`：删除当前选中的点 / 线 / 面。

```rust
ModelEditor::on_panel_action( &mut self, action: PanelAction, model: &mut Model, selection: &mut Selection3d, ) -> bool
```
✅️完成 · 执行面板动作；返回 `true` 表示画面需重渲（改了网格，或叠加层 / 面板状态变了要清掉旧叠加层）。 调用方（`Runtime3d`）看到 `true` 就 `sync_model()` 让渲染器出干净底图、本帧再叠新叠加层。

```rust
ModelEditor::set_tool(&mut self, tool: EditTool, selection: &mut Selection3d) -> bool
```
✅️完成 · 快捷热键（`G` / `T` / `S` / `Tab`）在编辑模式下切工具；返回是否需要重渲（切了工具就返回 `true`）。

```rust
ModelEditor::edit_pointer_down( &mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2], shift: bool, )
```
✅️完成 · 编辑模式左键按下：压中 Blender 把手就开始拖，否则记候选点击（抬起时点选元素）。 Shift + 按下只记带 Shift 的候选点击（加选 / 反选），不碰把手；拖动超过阈值时由调用方按相机平移处理。

```rust
ModelEditor::edit_hover_at(&mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> bool
```
✅️完成 · 编辑模式悬停把手高亮；返回是否变化。

```rust
ModelEditor::edit_drag(&mut self, model: &mut Model, pointer: [f64; 2]) -> bool
```
✅️完成 · 拖动编辑模式把手：按初始快照重算选中顶点；返回本次是否改了网格。

```rust
ModelEditor::edit_pointer_up( &mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2], shift: bool, click: bool, ) -> bool
```
✅️完成 · 编辑模式左键抬起：`click = true` 是正常抬起（结束拖动；没拖过则按点选处理），`false` 是取消 （只清拖动 / 候选点击）；返回是否吃掉了这次抬起。

```rust
ModelEditor::draw_overlay( &mut self, target: &mut ImageBuffer, camera: &ViewCamera, model: &Model, scale: f32, )
```
✅️完成 · 把编辑模式叠加层叠到渲染结果上（物理像素口径：相机按物理画幅建，`scale` 用来把线宽 / 方块换成物理 px）： 全边线框 → 选中边 / 选中面周长橙色加粗 → 顶点方块 → 三轴把手（移动 / 旋转 / 缩放工具）。

```rust
ModelEditor::draw_panel( &mut self, target: &mut ImageBuffer, model: &Model, selection: &Selection3d, scale: f32, )
```
✅️完成 · 落笔左侧 240 pt 按钮面板（信息按当前模式 / 选择集 / 实体统计现取）。

## `geom23_studio::ui::antd`

文件：`src/04_ui/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_ui::antd::*;
```
✅️完成

## `geom23_studio::ui::clipboard`

文件：`src/04_ui/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_platform::clipboard::copy_text;
```
✅️完成

## `geom23_studio::ui`

文件：`src/04_ui/00_mod.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 6）

```rust
pub use clipboard::copy_text;
```
✅️完成

```rust
pub use antd::{AntColor, ThemeColorMode, DARK, LIGHT};
```
✅️完成

```rust
pub use catalog::{ TreeItem, CATEGORIES, COMPONENT_CATALOG, OWN_CATEGORY, OWN_COMPONENTS, RENDER_CONTROLS, };
```
✅️完成

```rust
pub use decl::{ viewport, Button, Code, Column, CopyButton, MultiLineText, NodeHandle, Row, Scroll, Sidebar, Size, TabBar, Text, TextAlign, Viewport2D, Viewport3D, ViewportConfig, ViewportDimension, ViewportPlacement, };
```
✅️完成

```rust
pub use surface::{Rect, Slot, UiMetrics, UiSurface, ViewportImages};
```
✅️完成

```rust
pub use tree_data::TREE;
```
✅️完成

## `geom23_studio::ui::catalog`

文件：`src/04_ui/01_catalog.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 1 / 函数 3 / 常量 5 / 再导出 0）

```rust
const CATEGORIES: &[&str] = &[ "基础组件", "容器组件", "绘制组件", "画布组件", "媒体与安全组件", "高级组件", "原子化服务组件", ]
```
✅️完成 · 组件目录的分类顺序（与 `arkui.md` 章节一致；首项为常用交互控件页）。

```rust
const RENDER_CONTROLS: &[(&str, &str)] = &[ ("ForEach", "循环渲染"), ("LazyForEach", "懒加载循环渲染"), ("Repeat", "重复渲染（V2 状态管理）"), ]
```
✅️完成 · 渲染控制语句清单（非组件，UI 构建语句）。

```rust
const OWN_CATEGORY: &str = "geom23 自研"
```
✅️完成 · geom23 自研组件分类名（不属于 `arkui.md` 的 148 个 ArkUI 组件）。

```rust
const OWN_COMPONENTS: &[(&str, &str, &str)] = &[ (OWN_CATEGORY, "Viewport3D", "3D视口"), (OWN_CATEGORY, "Viewport2D", "2D视口"), ]
```
✅️完成 · geom23 自研组件清单：`(分类, 组件名, 中文名)`。  两个视口组件都声明同一个 [`crate::Viewport`] 槽位组件，按 [`crate::ViewportConfig`] 配置维度（2D / 3D）与摆放方式（自适应视窗 / 固定大小和位置）。 UI 覆盖层只声明视口槽位、不画视口内容；视口像素在独立视口层里渲染，永远在覆盖层下面。

```rust
const COMPONENT_CATALOG: &[(&str, &str, &str)] = …
```
✅️完成 · `arkui.md` 全部组件清单：`(分类, 组件名, 中文名)`，不含渲染控制语句。

```rust
struct TreeItem
```
成员：`text`, `children`, `count`
✅️完成 · 侧边栏树的一项（迁自 V2 `02_engine/ui/src/components/09_own/sidebar.rs`）：`text` 是这一行上屏的原文， `children` 是它的下一级，`count` 是「标题后补不补（下一级条数）」——每一层各管各的。  三个构造函数就是全部写法：`row` 单行、`group` 带下级且统计条数、`groupPlain` 带下级不统计。

```rust
TreeItem::row(text: &'static str) -> Self
```
✅️完成 · 单行：点了回传原文。

```rust
TreeItem::group(text: &'static str, children: &'static [TreeItem]) -> Self
```
✅️完成 · 分组：带下一级，标题后补「（下一级条数）」。

```rust
TreeItem::groupPlain(text: &'static str, children: &'static [TreeItem]) -> Self
```
✅️完成 · 分组：带下一级，标题后**不**补条数。

## `geom23_studio::ui::tree_data`

文件：`src/04_ui/02_tree_data.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 1 / 再导出 0）

```rust
const TREE: &[TreeItem] = …
```
✅️完成 · 左侧组件树全部文案（「全部」+ 7 类 ArkUI 组件 + geom23 自研 + 渲染控制语句）。

## `geom23_studio::ui::decl`

文件：`src/04_ui/03_decl.rs` · 共 48 条（✅️完成 48 / ❌️骨架 0；类型 10 / 函数 38 / 常量 0 / 再导出 0）

```rust
struct Size
```
成员：`w`, `h`
✅️完成 · 视口尺寸（逻辑点）。

```rust
enum ViewportDimension
```
成员：`Scene3D`, `Scene2D`
✅️完成 · 视口维度：三维舞台 / 二维画布。

```rust
ViewportDimension::label(self) -> &'static str
```
✅️完成 · 展示用短名（`3D` / `2D`）。

```rust
ViewportDimension::other(self) -> Self
```
✅️完成 · 另一个维度。

```rust
enum ViewportPlacement
```
成员：`Adaptive`, `Fixed`
✅️完成 · 视口摆放方式。

```rust
struct ViewportConfig
```
成员：`dimension`, `placement`
✅️完成 · 视口组件配置：维度（2D / 3D）× 摆放方式。

```rust
ViewportConfig::new(dimension: ViewportDimension) -> Self
```
✅️完成 · 默认「自适应视窗」的指定维度视口。

```rust
ViewportConfig::scene3d() -> Self
```
✅️完成 · 3D 视口配置（自适应）。

```rust
ViewportConfig::scene2d() -> Self
```
✅️完成 · 2D 视口配置（自适应）。

```rust
enum TextAlign
```
成员：`Start`, `Center`
✅️完成 · 文本水平对齐。

```rust
struct Style
```
成员：`width`, `height`, `width_percent`, `flex_grow`, `padding`, `space`, `font_size`, `font_color`, `bg`, `text_align`, `radius`
✅️完成 · 控件样式（声明值，逻辑点）。

```rust
enum NodeKind
```
成员：`Root`, `Column`, `Row`, `Scroll`, `Text`, `Button`, `Code`, `CopyButton`, `Sidebar`, `TabBar`, `Viewport`
✅️完成 · 控件种类。

```rust
struct Node
```
成员：`kind`, `style`, `children`, `on_click`, `on_hover`, `scroll_id`
✅️完成 · 一个控件节点（扁平 arena 存放，`children` 是 arena 下标）。

```rust
struct Tree
```
成员：`nodes`
✅️完成 · 一整棵声明树（arena）。

```rust
Tree::node(&self, id: usize) -> &Node
```
✅️完成 · 取节点。

```rust
Tree::len(&self) -> usize
```
✅️完成 · 节点总数。

```rust
Tree::is_empty(&self) -> bool
```
✅️完成 · 是否为空树。

```rust
struct NodeHandle
```
✅️完成 · 控件句柄：就地链出样式与回调（声明时拿到，改的是 arena 里同一个节点）。

```rust
NodeHandle::id(self) -> usize
```
✅️完成 · 节点在 arena 里的下标（供布局 / 命中测试用）。

```rust
NodeHandle::width(self, width: f32) -> Self
```
✅️完成 · 固定宽（pt）。

```rust
NodeHandle::height(self, height: f32) -> Self
```
✅️完成 · 固定高（pt）。

```rust
NodeHandle::widthPercent(self, percent: f32) -> Self
```
✅️完成 · 父宽百分比（0..100）。

```rust
NodeHandle::flexGrow(self, weight: f32) -> Self
```
✅️完成 · 吃剩余空间的权重。

```rust
NodeHandle::padding(self, padding: f32) -> Self
```
✅️完成 · 内边距（四边同值，pt）。

```rust
NodeHandle::space(self, space: f32) -> Self
```
✅️完成 · 子项间距（pt）。

```rust
NodeHandle::fontSize(self, size: f32) -> Self
```
✅️完成 · 字号（pt）。

```rust
NodeHandle::fontColor(self, color: AntColor) -> Self
```
✅️完成 · 文字色。

```rust
NodeHandle::backgroundColor(self, color: AntColor) -> Self
```
✅️完成 · 底色。

```rust
NodeHandle::textAlign(self, align: TextAlign) -> Self
```
✅️完成 · 文本对齐。

```rust
NodeHandle::radius(self, radius: f32) -> Self
```
✅️完成 · 圆角（pt）。

```rust
NodeHandle::onClick<S: 'static>(self, handler: impl Fn(&mut S) + 'static) -> Self
```
✅️完成 · 点击回调（`S` 是案例状态类型）。

```rust
NodeHandle::onHover<S: 'static>(self, handler: impl Fn(&mut S, bool) + 'static) -> Self
```
✅️完成 · 悬停回调：`entered = true` 进入、`false` 离开。

```rust
NodeHandle::dimension(self, dimension: ViewportDimension) -> Self
```
✅️完成 · 视口：切维度。

```rust
NodeHandle::adaptive(self) -> Self
```
✅️完成 · 视口：改成自适应摆放。

```rust
NodeHandle::fixed(self, x: f32, y: f32, width: f32, height: f32) -> Self
```
✅️完成 · 视口：改成固定位置与宽高（窗口逻辑点）。

```rust
viewport() -> Size
```
✅️完成 · 本次声明的视口尺寸（逻辑点）——只在 `build` 闭包执行期间有效（迁自 V2 `arkui::viewport()`）。

```rust
Column(body: impl FnOnce()) -> NodeHandle
```
✅️完成 · 纵向布局容器。

```rust
Row(body: impl FnOnce()) -> NodeHandle
```
✅️完成 · 横向布局容器。

```rust
Scroll(body: impl FnOnce()) -> NodeHandle
```
✅️完成 · 滚动容器（内容纵向滚动；滚轮只在指针位于容器内时生效）。

```rust
Text(text: impl Into<String>) -> NodeHandle
```
✅️完成 · 文本（按盒宽自动折行）。

```rust
MultiLineText(text: impl Into<String>) -> NodeHandle
```
✅️完成 · 多行文本（与 [`Text`] 同样按盒宽折行，保留独立构造器名便于案例声明同形）。

```rust
Button(label: impl Into<String>) -> NodeHandle
```
✅️完成 · 按钮。

```rust
Code(code: impl Into<String>) -> NodeHandle
```
✅️完成 · 用法代码块。

```rust
CopyButton(code: impl Into<String>, label: impl Into<String>) -> NodeHandle
```
✅️完成 · 一键复制按钮（回调由案例侧 `.onClick` 挂）。

```rust
Sidebar<S: 'static>( title: impl Into<String>, content: &'static [TreeItem], selected: &str, collapsed: &[&str], on_row: fn(&mut S, &str), on_group: fn(&mut S, &str), ) -> NodeHandle
```
✅️完成 · 左侧组件树。  参数：树顶标题、整棵树（`TreeItem` 静态数组）、当前选中行原文、收起的分组标题、点行回调、点分组回调。

```rust
TabBar<S: 'static>( tabs: &'static [&'static str], selected: usize, on_pick: impl Fn(&mut S, usize) + 'static, ) -> NodeHandle
```
✅️完成 · Ant Design line 型页签栏：页签文案、当前选中下标、点击回调。

```rust
Viewport3D() -> NodeHandle
```
✅️完成 · 三维视口槽位（默认自适应摆放、3D 维度）。

```rust
Viewport2D() -> NodeHandle
```
✅️完成 · 二维视口槽位（默认自适应摆放、2D 维度）。

## `geom23_studio::ui::surface`

文件：`src/04_ui/04_surface.rs` · 共 20 条（✅️完成 20 / ❌️骨架 0；类型 4 / 函数 15 / 常量 0 / 再导出 1）

```rust
pub use geom23_ui::geom::Rect;
```
✅️完成 · 轴对齐矩形（逻辑点，左上原点）：实现归 SDK `geom23_ui::geom::Rect`（全仓一份）。

```rust
struct Slot
```
成员：`node`, `rect`, `clip`, `config`
✅️完成 · 视口槽位：布局阶段记下、展示层据此渲染下游画面（3D / 2D 视口）。

```rust
struct ViewportImages<'a>
```
成员：`scene3d`, `scene2d`
✅️完成 · 一块视口槽位可用的下游画面。

```rust
struct UiMetrics
```
成员：`nodes`, `layout_ms`, `paint_ms`
✅️完成 · 一次排版 / 落笔的统计（顶部读数用）。

```rust
struct UiSurface
```
✅️完成 · 界面落笔面：持声明树、版面结果、滚动量、字体缓存与主题。

```rust
UiSurface::new(theme: ThemeColorMode) -> Result<Self, StudioError>
```
✅️完成 · 建界面面：加载系统字体（`GEOM23_UI_FONT` 可覆盖）。

```rust
UiSurface::set_scale(&mut self, scale: f32)
```
✅️完成 · 设定逻辑 pt → 物理 px 的像素密度（系统 DPI / 96）：版面、命中仍用 pt，落笔按物理像素栅格化。

```rust
UiSurface::theme(&self) -> ThemeColorMode
```
✅️完成 · 当前主题。

```rust
UiSurface::set_theme(&mut self, theme: ThemeColorMode)
```
✅️完成 · 切主题。

```rust
UiSurface::set_window(&mut self, width: f32, height: f32)
```
✅️完成 · 设定本帧窗口逻辑尺寸（pt）。

```rust
UiSurface::build(&mut self, body: impl FnOnce())
```
✅️完成 · 声明一帧界面：执行 `body` 收集整棵树。

```rust
UiSurface::layout(&mut self)
```
✅️完成 · 排版：算每个节点矩形、命中区、滚动区、视口槽位。

```rust
UiSurface::slots(&self) -> &[Slot]
```
✅️完成 · 当前排版得到的视口槽位。

```rust
UiSurface::metrics(&self) -> UiMetrics
```
✅️完成 · 最近一次排版 / 落笔的统计。

```rust
UiSurface::paint(&mut self, target: &mut ImageBuffer, images: ViewportImages<'_>)
```
✅️完成 · 把界面画到 `target`（窗口逻辑点 1:1），视口槽位按提供的下游画面贴入。

```rust
UiSurface::click<S: 'static>(&mut self, state: &mut S, x: f32, y: f32) -> bool
```
✅️完成 · 点击：命中最近落笔的控件并分发回调；返回是否有回调被调到。

```rust
UiSurface::hover<S: 'static>(&mut self, state: &mut S, x: f32, y: f32) -> bool
```
✅️完成 · 指针移动：更新悬停目标并分发 `onHover(entered)`；返回是否有回调被调到。

```rust
UiSurface::set_pointer(&mut self, x: f32, y: f32)
```
✅️完成 · 记录指针位置但不分发回调（用于悬停高亮刷新）。

```rust
UiSurface::wheel(&mut self, x: f32, y: f32, delta: f32) -> bool
```
✅️完成 · 滚轮：指针在滚动区（或侧栏）内就滚它；`delta` 正 = 向上滚 = 看更上面（与 V2 `PointerEvent.wheel_delta.y` 同号）。

```rust
UiSurface::reset_content_scroll(&mut self)
```
✅️完成 · 把内容区的滚动条拉回顶部（切换分类 / 组件详情时由展示层调）。

## `geom23_studio::charts`

文件：`src/05_charts/00_mod.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 2）

```rust
pub use decl::{ ChartCase, ChartShow, ChartView, ChartViewContent, CompositeFigure, CompositePanel, Curve3d, };
```
✅️完成

```rust
pub use geom23_plot::{ Annotation, AxisSide, AxisSpec, Chart, ChartOptions, ChartScene, Color4, DataReadout, Figure, FigureOptions, FigureScene, LineStyle, Marker, PlotError, PlotResult, Point2D, Rect2D, ScaleKind, SeriesBinding, SeriesData, SeriesKind, SeriesSpec, Shape, TextAnchor, TextBaseline, Theme, srgb_hex, };
```
✅️完成

## `geom23_studio::charts::decl`

文件：`src/05_charts/01_decl.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 7 / 函数 18 / 常量 0 / 再导出 0）

```rust
struct ChartShow
```
成员：`cases`
✅️完成 · 数据绘图展示声明：一个窗口里按顺序编号（1..）的全部案例。

```rust
ChartShow::new() -> Self
```
✅️完成 · 空声明（再 `.case(..)` 追加）。

```rust
ChartShow::case(mut self, case: ChartCase) -> Self
```
✅️完成 · 追加一个案例（顺序即编号 `1..`）。

```rust
struct ChartCase
```
成员：`name`, `views`
✅️完成 · 一个案例：名字 + 至少一个视图（同一案例的多视图按顺序轮换）。

```rust
ChartCase::new(name: impl Into<String>) -> Self
```
✅️完成 · 起一个案例（再 `.view(..)` 追加视图）。

```rust
ChartCase::view(mut self, view: ChartView) -> Self
```
✅️完成 · 追加一个视图（顺序即 `空格` 轮换顺序）。

```rust
struct Curve3d
```
成员：`points`, `color`, `title`, `axis_labels`
✅️完成 · 三维曲线声明（综合图的三维面板）：数据空间点列 `[x, y, z]`（z 向上），窗口里可鼠标拖动旋转。

```rust
Curve3d::new(points: Vec<[f64; 3]>, color: Color4, title: impl Into<String>) -> Self
```
✅️完成 · 起一条三维曲线：点列 + 颜色 + 面板标题（轴名默认 `["x", "y", "z"]`）。

```rust
Curve3d::axis_labels( mut self, x: impl Into<String>, y: impl Into<String>, z: impl Into<String>, ) -> Self
```
✅️完成 · 设三个轴名。

```rust
enum CompositePanel
```
成员：`Chart`, `Curve3d`
✅️完成 · 综合图里的一个面板（2×3 网格里的一个格子）。

```rust
CompositePanel::chart(chart: Chart) -> Self
```
✅️完成 · 二维图表面板（默认参与鼠标读数）。

```rust
CompositePanel::chart_without_readout(chart: Chart) -> Self
```
✅️完成 · 二维图表面板（不参与鼠标读数）。

```rust
CompositePanel::curve3d(curve: Curve3d) -> Self
```
✅️完成 · 三维曲线面板。

```rust
struct CompositeFigure
```
成员：`name`, `width`, `height`, `rows`, `columns`, `gap`, `background`, `panels`
✅️完成 · 综合图（多面板）声明：`rows × columns` 网格（行优先排面板），导出按 `width × height` 设计画幅。

```rust
CompositeFigure::new( name: impl Into<String>, width: f64, height: f64, rows: usize, columns: usize, ) -> Self
```
✅️完成 · 起一张综合图：图名 + 设计画幅（导出 SVG / PNG 的像素尺寸）+ 行列数；默认间距 12、白底、无面板。

```rust
CompositeFigure::gap(mut self, gap: f64) -> Self
```
✅️完成 · 设面板间距（像素）。

```rust
CompositeFigure::background(mut self, background: Color4) -> Self
```
✅️完成 · 设背景色。

```rust
CompositeFigure::panel(mut self, panel: CompositePanel) -> Self
```
✅️完成 · 追加一个面板（顺序为行优先：第 1 行从左到右，再第 2 行……）。

```rust
enum ChartViewContent
```
成员：`Chart`, `Composite`
✅️完成 · 视图内容：一张图表，或一张综合图（多面板 + 3D）。

```rust
struct ChartView
```
成员：`name`, `content`, `file`, `readout`
✅️完成 · 一个视图：视图名 + 视图内容（单图 / 综合图）+ 导出文件名 + 读数开关。

```rust
ChartView::new(name: impl Into<String>, chart: Chart) -> Self
```
✅️完成 · 声明一个单图视图：视图名 + 图表。

```rust
ChartView::composite(name: impl Into<String>, figure: CompositeFigure) -> Self
```
✅️完成 · 声明一个综合图视图：视图名 + 多面板综合图（读数按各面板 `readout` 开关）。

```rust
ChartView::file(mut self, file: impl Into<String>) -> Self
```
✅️完成 · 指定导出文件名主干（不含扩展名）。

```rust
ChartView::readout(mut self) -> Self
```
✅️完成 · 打开鼠标读数（单图视图：悬停显示最近数据点）。

```rust
ChartView::chart(&self) -> Option<&Chart>
```
✅️完成 · 单图视图的图表（综合图视图为 `None`）。

