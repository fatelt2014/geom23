//! `geom23_plot`：图表层（产品线 `l4_`，自带比例尺求值 [`ScaleEvaluator`]，图表口径以 ECharts 为准）。
//!
//! # 定位
//!
//! 把「数据 → 一张图表」做成可断言的描述：轴域与刻度、系列声明与数据绑定、画布布局、
//! 像素坐标的图元（[`Shape`]）、鼠标读数（[`DataReadout`]）、多子图（[`FigureScene`]）与 SVG 导出。
//! **不负责**统计（`l1_geom23_num`，尚未建包）、栅格化与上屏（绘制归 `l4_geom23_2d`，本层只出
//! [`ChartScene`] 描述与 SVG 文本，不画像素；SVG 序列化由 `geom23_svg` 完成）、
//! 数据容器（契约 `data_table`）、界面（`l2_geom23_ui`）。本层不依赖任何 `l4_*` 产品线 crate。
//!
//! # 用法
//!
//! ```rust
//! use geom23_plot::{
//!     AxisSpec, Chart, ChartOptions, SeriesBinding, SeriesData, SeriesKind, SeriesSpec,
//! };
//!
//! fn demo() -> geom23_plot::PlotResult<()> {
//!     let data = SeriesData::from_xy(&[0.0, 1.0, 2.0], &[12.0, 20.0, 15.0])?;
//!     let spec = SeriesSpec::new("销量", SeriesKind::Bar, 0, 1)?;
//!     let chart = Chart::build(
//!         ChartOptions::new(640.0, 400.0).title("月度销量"),
//!         AxisSpec::band().categories(vec!["一月".into(), "二月".into(), "三月".into()]),
//!         AxisSpec::linear().title("件"),
//!         vec![SeriesBinding::new(spec, data)],
//!     )?;
//!     let scene = chart.render()?;
//!     assert!(scene.shape_count() > 0);
//!     // 鼠标读数：指针落在某个数据点锚点附近
//!     let anchor = scene.anchors[0].position;
//!     let readout = chart.read_at(&scene, (anchor.x + 1.0, anchor.y), 8.0);
//!     assert!(readout.is_some());
//!     // 矢量导出
//!     assert!(scene.to_svg().contains("<svg "));
//!     Ok(())
//! }
//! ```
//!
//! # 目录
//!
//! | 文件 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base/01_error.rs` | 本层错误 | [`error`] |
//! | `00_base/02_theme.rs` | 画布选项、边距、主题与调色板（ECharts 默认 / [`Theme::matlab`]）、sRGB 取色 | [`theme`] |
//! | `00_base/03_scale.rs` | 比例尺求值（`ScaleMap` 实现，五档：线性 / 对数 / 时间 / 分带 / 点） | [`scale`] |
//! | `01_axis/01_ticks.rs` | 好看刻度（自动域 / 固定域 / 对数）与标签格式化 | [`ticks`] |
//! | `01_axis/02_axis.rs` | 轴声明与解析（域、刻度、比例尺求值、正反映射） | [`axis`] |
//! | `02_series/01_series.rs` | 系列种类、系列声明与样式 | [`series`] |
//! | `02_series/02_data.rs` | 系列数据点集、与 `data_table` 的绑定 | [`data`] |
//! | `03_chart/01_chart.rs` | 图表装配、出图入口、鼠标读数 | [`chart`] |
//! | `03_chart/02_scene.rs` | 出图描述：图元、数据锚点、图例条目、图表场景、平移（`LineStyle` / `TextAnchor` / `TextBaseline` 直接再导出 `geom23_svg::write` 的唯一写出模型） | [`scene`] |
//! | `03_chart/03_layout.rs` | 标题 / 图例 / 边距布局（内部） | — |
//! | `03_chart/04_render.rs` | 由图表生成像素坐标图元与锚点（内部） | — |
//! | `04_figure/01_figure.rs` | 多子图网格排版（每行 N 个、自动换行、总背景） | [`figure`] |
//! | `05_export/01_svg.rs` | SVG 矢量导出适配（图元 → `geom23_svg::write::Element`，序列化归 `geom23_svg`） | [`svg`] |
//!
//! # 落地状态
//!
//! | 能力 | 状态 | 卡在哪一层 |
//! | --- | --- | --- |
//! | 刻度：自动域 1/2/5 × 10ⁿ、固定域域内刻度、对数刻度、分带 / 点格子刻度、标签格式化 | 已通 | — |
//! | 轴：自动 / 指定数据域、自动域对齐刻度端点、固定域保持原样、对数域校验、退化域撑开、正反映射 | 已通 | — |
//! | 系列声明（折线 / 散点 / 柱 / 面积）与样式（颜色 / 线宽 / 点半径） | 已通 | — |
//! | 数据绑定：点集、两列、契约 `data_table` 数值列 | 已通 | — |
//! | 图表装配 + 布局（标题 / 图例换行 / 自适应边距 / 网格 / 轴标签）、指定尺寸重排 | 已通 | — |
//! | 出图描述：面积多边形、柱（多系列并排）、折线、散点、文字（像素坐标）+ 数据锚点 | 已通 | — |
//! | 鼠标读数：`Chart::read_at`（最近数据点）、`ChartScene::value_at`（像素 → 数据值） | 已通 | — |
//! | 多子图：`Figure::grid` 网格排版 + `ChartScene::translated` 平移 | 已通 | — |
//! | SVG 矢量导出：`Chart::to_svg` / `ChartScene::to_svg` / `FigureScene::to_svg` | 已通 | — |
//! | 像素栅格化（PNG）与上屏 | 未开工 | 归 `l4_geom23_2d`（本层只出 [`ChartScene`] 描述与 SVG 文本，不画） |
//!
//! ```text
//! // 后续给上层用的约定（十行提醒）
//! 1  刻度只由数据域和目标条数决定，调用方不自己算步长
//! 2  标签小数位由步长决定，不让每根刻度各写各的
//! 3  比例尺求值一律走本层 scale::ScaleEvaluator，调用方不自己算
//! 4  系列只声明「用哪两列、什么形状」，数据在 SeriesData
//! 5  自动域对齐到刻度端点；显式指定的域保持原样，刻度只取域内值
//! 6  柱 / 面积系列的 Y 自动域并入 0（线性轴时；对数轴不并）
//! 7  本层产物是可断言的 ChartScene（像素坐标图元 + 锚点），不画像素
//! 8  鼠标读数只认锚点（柱顶中心 / 圆心 / 顶点），返回值就是数据表里的原值
//! 9  多子图用 Figure::grid；子图按格子大小重排，不拉伸已有场景
//! 10 SVG 导出经 geom23_svg::write 只写文本不落盘；落盘由调用方走 fs::FileSystem
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "00_base/02_theme.rs"]
pub mod theme;

#[path = "00_base/03_scale.rs"]
pub mod scale;

#[path = "01_axis/01_ticks.rs"]
pub mod ticks;

#[path = "01_axis/02_axis.rs"]
pub mod axis;

#[path = "02_series/01_series.rs"]
pub mod series;

#[path = "02_series/02_data.rs"]
pub mod data;

#[path = "03_chart/01_chart.rs"]
pub mod chart;

#[path = "03_chart/02_scene.rs"]
pub mod scene;

#[path = "03_chart/03_layout.rs"]
mod layout;

#[path = "03_chart/04_render.rs"]
mod render;

#[path = "04_figure/01_figure.rs"]
pub mod figure;

#[path = "05_export/01_svg.rs"]
pub mod svg;

pub use axis::{Axis, AxisSpec};
pub use chart::{Annotation, Chart, DataReadout};
pub use data::{SeriesBinding, SeriesData};
pub use error::{PlotError, PlotResult};
pub use figure::{Figure, FigureOptions, FigureScene};
pub use geom23_contracts::base::{Color4, Point2D, Rect2D};
pub use geom23_contracts::viz::ScaleKind;
pub use scale::ScaleEvaluator;
pub use scene::{ChartScene, DataAnchor, LegendEntry, LineStyle, Shape, TextAnchor, TextBaseline};
pub use series::{AxisSide, Marker, SeriesKind, SeriesSpec};
pub use svg::to_svg;
pub use theme::{srgb_hex, ChartOptions, Margin, Theme};
pub use ticks::{format_tick, log_ticks, nice_ticks, nice_ticks_within, TickSet};
