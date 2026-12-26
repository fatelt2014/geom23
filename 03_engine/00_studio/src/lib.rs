// 代码风格鸿蒙化
// USD 涉及：三维舞台模块（`stage`）的 `usd` 子模块把舞台导出成 `.usda`（`Stage::create / UsdMesh / material / light / camera` 契约）；二维路径不碰 USD。
//! `geom23_studio`：geom23 的**引擎**（product 侧，`03_engine/00_studio`）——二维 / 三维案例的声明式外壳。
//!
//! # 分工（案例侧只写声明，实现全在这里）
//!
//! | 层 | 模块 | 是什么 |
//! | --- | --- | --- |
//! | 样式 | [`style`] | [`Vec2`] / [`Rgba`] / [`Paint`] / [`Stroke`] / [`Grid`]（颜色线性非预乘；`from_hex` 收 sRGB 色值） |
//! | 图形 | [`shape`] | [`Shapes`] 生成器（`star / rect / circle / polygon / line`）→ [`Shape`]（几何 + 描边 + 画色 + 填充 + [`ShapeEdit`] 时间码采样） |
//! | 画布 | [`canvas`] | [`Canvas`] 一张画的**声明值**（设计稿画幅 / 底色 / [`InfiniteCanvas`] 无限画布 / 图层清单 / 时间轴）+ [`draw`] 绘制函数（层号小的在下） |
//! | 数据绘图 | [`charts`] | [`ChartShow`] / [`ChartCase`] / [`ChartView`] 声明（每视图一张 `geom23_plot::Chart`）→ 运行时按客户区 `render_sized` + 光栅化（`scene2d::paint` 形状 / `stroke::outline` 描边 / `geom23_text` + `GlyphAtlas` 文字）→ 底部状态条 + 读数叠加 + 上屏；`.charts(声明)` 启动，`.export(目录)` 导出各视图 SVG |
//! | 实现层 | `backdrop`（crate 内） | [`Backdrop`]：把 [`Canvas`] 落成 `geom23_scene2d::Scene`（根下各图层隔离组 + 网格层（当前视图变换挂每个图层编组））、按帧采样动画、`composite_cached` 合成、视图缩放平移 |
//! | 壳 | [`app`] | [`App`]（一帧一句 `frame`）+ [`Frame`]（帧序号 / 墙钟 / 舞台帧号 / 客户区尺寸 / 关闭请求） |
//! | 面板 | [`perf`] | 性能面板（迁自 V2 `02_engine/perf`）：账本 [`perf::Ledger`] / 清单 [`perf::Recorder::panel_rows`] / 落笔 [`perf::PanelUi`]（`geom23_ui` 组件树 Column + Scroll + Text → 测量 → 排布 → 录制 DrawOp 驱动底板 / 裁剪 / 文字） |
//! | 上屏 | `present_bridge`（crate 内） | [`PresenterImpl`](geom23_render::presenter::PresenterImpl) + `FrameBufferSource` 零拷贝乒乓 + `HostDisplayEncoder` → `WindowsHost::present` |
//! | 舞台 | [`stage`] | 三维声明（迁自 V2 `06_shader` 口径，坐标按 V3 契约 Y 上）：[`stage::Stage`] 声明网格（球 / 立方体 / 平面）/ 外部模型导入 [`stage::Stage::import`]（glTF 2.0，`07_import.rs`）/ 材质 / 灯 / 相机 → [`stage::Model`] → [`stage::StageRuntime`]（轨道相机 [`stage::Orbit`] + 渲染器推进）→ [`stage::write_usda`] 导出 USD（贴图随层拷到 `<层名>.textures/`）；`*.sdr` 着色器定义读取 |
//! | 渲染器 | [`renderer`] | 三维出图后端（迁自 V2 `03_product/renderer`，按 V3 契约落到 `geom23_soft`）：[`renderer::Renderer`] 支持 **3 渲染器 × 3 执行链 = 9 组合**——渲染器 [`renderer::Choice`]（光线追踪 / 光栅化 / 内置视口）与执行链 [`renderer::Chain`]（CPU / Vulkan / GLES）；① [`renderer::raytrace`] 渐进累积路径追踪：场景折取 → 按预算累积 → 解析 → 降噪；② [`renderer::raster`] 软光栅：天空清屏 → 逐像素材质/贴图与阴影 → 遮挡剔除与近平面裁剪 → 光栅化 → 光晕 → 落图；③ [`renderer::viewport`] 内置视口：灰色清屏 → 直接光 → 落图；[`renderer::chain`]：三链档位与步骤名前缀；`renderer::gpu_exec`：Vulkan / GLES 原生 `geom23_gpu` 离屏场景管线（内置视口 / 光栅化；失败回落 CPU 并如实标注；光追 GPU compute 待接）；可调参数全在 [`renderer::parameter`] |
//! | 启动 | [`Studio`] | 二维：`new → .size → .with_perf_panel(D2) → .canvas(声明) → .boot(壳构造器)`；三维：`new → .size → .with_perf_panel(D3) → [.with_export_panel(默认文件名)] → .renderer(档位) → .stage(声明) → .export(..) → .shot(..) → .keys([..]) → .boot(壳构造器)`（`with_export_panel` 在视口右上角挂「导出 USD 场景…」按钮，点中经 `geom23_platform::dialogs` 另存为再 `stage::write_usda`）。`tick` 里：Windows 真窗口消息泵 → 输入 → 客户区自适应 → （二维回放 / 三维相机采样）→ （合成 / 渲染器按预算出图）→ 面板落笔 → sRGB 上屏 → 记账 |
//!
//! # 依赖
//!
//! 只依赖 `01_geom23` SDK：`geom23_contracts` / `geom23_geom2d` / `geom23_scene2d` / `geom23_image` /
//! `geom23_anim` / `geom23_platform` / `geom23_text` / `geom23_mesh` / `geom23_soft` / `geom23_usd` /
//! `geom23_plot`（数据绘图展示的图表声明与 SVG 导出）。
//! 案例（`05_example/*`）只依赖本 crate，不直接吃 SDK。
//!
//! # 环境变量（运行口径，与 V2 同名）
//!
//! - `GEOM23_FRAMES=N`：画满 N 帧自动关窗（不设就等价点右上角 × 退出）；
//! - `GEOM23_SNAPSHOT=<路径>`：退出时把最后一帧编码成 PNG 写到该路径（含性能面板，验证窗口出图用）；
//! - `GEOM23_STEP_LOG=1`：逐帧向 stderr 打原始步骤耗时行（交 `03_engine/00_studio/04_tools/05_step_log` 聚合）；
//! - `GEOM23_PANEL_DUMP=N`：画到第 N 帧时把面板行清单逐行打终端（`[panel] …`）；
//! - `GEOM23_PANEL_FONT=<ttf 路径>`：性能面板字体（默认 `Deng.ttf → simhei.ttf → simkai.ttf → simfang.ttf`）。
//!
//! # V3 未接线的缺口（十行提醒，见 `00_doc/AI协作/01_协作看板.md`）
//!
//! ```text
//! 1  性能面板：账本 / 清单 / 落笔已迁进本引擎 `perf` 模块（D2 配二维、D3 配三维）；V2 D3 壳（`perf/src/3d.rs` 的相机 / 材质 / 开关行清单）未迁，D3 暂与 D2 同行清单
//! 2  性能面板：账本 / 清单 / 落笔在 `perf`；面板组件树与滚动容器已接 `geom23_ui`（Column + Scroll + Text，`geom23_ui::measure / place / record` 产 DrawOp，Engine 按指令栅格化底板与文字）；D3 专用行清单（相机 / 材质 / 开关）仍未迁，D3 暂与 D2 同行清单
//! 3  帧调度：`Runtime2d` / `Runtime3d` / `Showcase` 均由 `FrameDriver::serial` 或顺序帧循环驱动（2D / 3D 走 FrameDriver 八段）
//! 4  上屏：`present_bridge` 已接 `geom23_render::presenter::PresenterImpl`（代次校验 / 位深编码一次 / `reconfigure` / 零拷贝换帧），显示写入方 `HostDisplayEncoder` → `WindowsHost::present`（CPU 拉伸）；原生 Vulkan / Metal / GLES 交换链后端仍未迁
//! 5  `geom23_scene2d::Node` 没有名称字段：图层名只在 `Backdrop::layers()` 并列登记
//! 6  三维视口走渲染器模块 `renderer`（迁自 V2 `03_product/renderer`）：三渲染器（光线追踪 / 光栅化 / 内置视口）× 三执行链（CPU / Vulkan / GLES）已全部接入 3D 案例并可运行时切换（`Q/W/E` + `1/2/3`，`GEOM23_RENDERER` / `GEOM23_CHAIN`）；Vulkan / GLES × 内置视口 / 光栅化已接 `geom23_gpu` 原生离屏场景管线（失败回落 CPU 并在面板「链上后端」如实标注）；光追的 Vulkan / GLES compute 执行体未接（按 CPU 渐进累积兜底）；编辑器叠加仍由引擎软件层负责；`PointerEvent` 无按键字段 → 右键平移未接
//! 7  渲染器参数表 `renderer::parameter` 的多数 V2 可调项（分瓣上限 / NEE 开关 / 景深 / 快门 / 降噪器可调）V3 基线未接通，接通清单见 `parameter::WIRED_KEYS`
//! ```

#![warn(missing_docs)]

#[path = "01_common/01_app.rs"]
pub mod app;
#[path = "02_2d/03_backdrop.rs"]
pub mod backdrop;
#[path = "02_2d/02_canvas.rs"]
pub mod canvas;
#[path = "05_charts/00_mod.rs"]
pub mod charts;
#[path = "01_common/00_error.rs"]
mod error;
#[path = "01_common/07_colorbar.rs"]
pub mod color_bar;
#[path = "01_common/06_export_panel.rs"]
pub mod export_panel;
#[path = "01_common/03_perf/00_mod.rs"]
pub mod perf;
#[path = "03_3d/01_renderer/00_mod.rs"]
pub mod renderer;
#[path = "02_2d/01_shape.rs"]
pub mod shape;
#[path = "03_3d/00_stage/00_mod.rs"]
pub mod stage;
#[path = "01_common/02_studio.rs"]
pub mod studio;
#[path = "01_common/04_present.rs"]
mod present_bridge;
#[path = "02_2d/00_style.rs"]
pub mod style;
#[path = "04_ui/00_mod.rs"]
pub mod ui;
#[path = "01_common/05_showcase.rs"]
pub mod showcase;
#[path = "02_2d/05_interaction2d/00_mod.rs"]
pub mod interaction2d;
#[path = "03_3d/02_interaction3d/00_mod.rs"]
pub mod interaction3d;
#[path = "03_3d/03_model_editor/00_mod.rs"]
pub mod model_editor;

pub use app::{App, Frame};
pub use backdrop::{Backdrop, Layer};
pub use canvas::{draw, Canvas, InfiniteCanvas};
pub use charts::{ChartCase, ChartShow, ChartView};
pub use color_bar::ColorBarSpec;
pub use error::StudioError;
pub use interaction2d::{
    DrawBatch, GroupTable, Handle, History, ItemId, Selection, SelectionSet, SpatialGrid,
};
pub use interaction3d::{
    Axis, EntityPick, GizmoMode, LampHandles, LampShape, LightHandles, Painter, Selection3d,
    ViewCamera,
};
pub use model_editor::{EditOperator, EditTool, EditorMode, ElementMode, ModelEditor};
pub use renderer::{Chain, Choice, RenderStats, Renderer};
pub use shape::{Geometry, Samples, Shape, ShapeEdit, Shapes};
pub use showcase::{Show, Showcase};
pub use studio::{Studio, UiLayer};
pub use style::{FillRule, Grid, LineCap, LineJoin, Paint, Rgba, Stroke, Vec2};

/// 合成缓存：隔离组帧缓存（`Backdrop::render` 逐帧复用它，类型随 SDK 的 `geom23_scene2d::cache`）。
pub use geom23_scene2d::cache::CompositionCache;
