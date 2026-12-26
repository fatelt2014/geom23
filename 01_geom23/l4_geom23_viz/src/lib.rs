//! `geom23_viz`：科学数据可视化层（产品线 `l4_`，依据 VTK，设计见 `科学数据可视化.md`）。
//!
//! # 定位
//!
//! 把三维数据变成显示内容所需的**描述**：数据集的统一模型、处理流程（数据源 → 过滤器 → 映射 → 角色，
//! 按需重算）、查找表与颜色条、显示网格（多边形 + 逐点颜色）、角色外观、以及把角色放进
//! `geom23_scene3d` 的 3D 场景。**不负责**网格与数值算法（`geom23_mesh` / `geom23_num`）、
//! 绘制与上屏（`geom23_render`）、面板与控件（`geom23_ui`）、文件读写与业务语义（L5）。
//!
//! 案例口径（`05_example/03_charts/02_viz`「模型按数值着色」）：
//! 一份带高度的球面 `PolyData` → `PolyDataMapper::with_scalar("height")` → `Actor`
//! （面 / 线框 / 点）→ `scene::add_actor` 放进 `Scene3d`；颜色条由
//! `LookupTable::color_bar("height", range, steps)` 给出，颜色与 VTK 默认色相表一致。
//!
//! # 目录（对应 `科学数据可视化.md` §4 的七个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 本层错误 | [`error`] |
//! | `02_dataset` | 数据集：`Image` / `Structured` / `Unstructured` / `PolyData` | [`dataset`] |
//! | `03_filter` | 过滤器配置与执行（VTK 名） | [`filter`] |
//! | `04_lut` | 查找表：颜色表、数值范围、颜色条图例 | [`lut`] |
//! | `05_mapper` | 多边形映射：数据集 → 显示网格 + 逐点颜色 | [`mapper`] |
//! | `06_actor` | 角色：位置、缩放、可见性、表示方式 | [`actor`] |
//! | `07_pipeline` | 处理流程：数据源 → 过滤器 → 映射 → 角色，按版本号按需重算 | [`pipeline`] |
//! | `08_scene` | 把角色放进 3D 场景（`geom23_scene3d` 节点） | [`scene`] |
//!
//! # 落地状态（对应 `科学数据可视化.md` §17 的期次）
//!
//! | 期 | 能力 | 状态 | 落点 |
//! | --- | --- | --- | --- |
//! | 一 | 数据集（四类 + 校验 + 包围盒） | 已通 | [`dataset`] |
//! | 一 | 处理流程：连接、按版本号按需重算、重算计数 | 已通 | [`pipeline`] |
//! | 二 | 多边形映射：数据集 → 显示网格（外表面 / 逐单元展开），表面 / 线框 / 点三种表示 | 已通 | [`mapper`]、[`actor`] |
//! | 二 | 角色放入 3D 场景（Xform + 网格节点，带 `primvars:displayColor`） | 已通 | [`scene`] |
//! | 三 | 查找表：VTK 色相表（蓝 → 青 → 绿 → 黄 → 红）、灰度表、范围 / 翻转 / NaN、颜色条 | 已通 | [`lut`] |
//! | 四 | 过滤器：`vtkGeometryFilter`、`vtkExtractEdges`、`vtkImageReslice`（轴向切片） | 已通 | [`filter`] |
//! | 四 | 过滤器：截取 / 盒裁剪 / 多边形裁剪 / 子网格 | 骨架 | [`filter`]（返回 `Unsupported`） |
//! | 四 | 切片 / 裁剪的交互工具与命令 | 未开工 | 归 `geom23_ui_scene` / `geom23_editor` |
//! | 五 | 等值 / 简化 / 平滑 / 法线 / 梯度 / 流线、体绘制、字形 | 骨架 / 未开工 | [`filter`] 配置骨架；体绘制映射未开工 |
//!
//! 已知边界：`geom23_num` 尚未建包，数值重算（等值、梯度、流线）不做；
//! 规则网格外表面要求三个轴都 ≥ 2 个点；体绘制、字形、流线映射未开工，不静默降级。
//!
//! ```text
//! // 后续给上层用的约定（十行提醒）
//! 1  数据进 dataset；显示网格、颜色、角色都只描述不画图
//! 2  流程一律走 pipeline：改了配置 / 数据只标版本，update 时只有下游重算
//! 3  颜色一律走 LookupTable：默认色相表蓝→青→绿→黄→红，range=None 取数据范围
//! 4  超出范围夹到首尾颜色，NaN 用 nan_color，invert 翻转顺序
//! 5  映射的 scalar 指定属性名；点属性逐点着色，单元属性摊到组成点（共用点取先出现的单元）
//! 6  表示方式在 Actor：Surface 画面、Wireframe 画边、Points 画点；网格仍只有一份
//! 7  scene::add_actor 只往 Scene3d 挂节点（Xform + Mesh），绘制归 geom23_render
//! 8  未接通的过滤器 / 映射返回 Unsupported，不静默降级
//! 9  规则网格取外表面要求三个轴都 ≥ 2 个点；图像切片按轴名 + 平面坐标给
//! 10 本层不提供二维图表比例尺（归 geom23_plot::scale），产品线之间互不依赖
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "02_dataset/01_dataset.rs"]
pub mod dataset;

#[path = "03_filter/01_filter.rs"]
pub mod filter;

#[path = "04_lut/01_lut.rs"]
pub mod lut;

#[path = "05_mapper/01_mapper.rs"]
pub mod mapper;

#[path = "06_actor/01_actor.rs"]
pub mod actor;

#[path = "07_pipeline/01_pipeline.rs"]
pub mod pipeline;

#[path = "08_scene/01_scene.rs"]
pub mod scene;

pub use actor::{Actor, Representation};
pub use dataset::{Array, AttributeData, Cell, CellRecord, DataSet, Values};
pub use error::{VizError, VizResult};
pub use filter::FilterSpec;
pub use lut::{ColorBar, LookupTable, TableId};
pub use mapper::{DisplayMesh, PolyDataMapper, ScalarSource};
pub use pipeline::{NodeId, NodeRole, Pipeline, UpdateReport};
pub use scene::{add_actor, remove_actor, ActorNodes};
