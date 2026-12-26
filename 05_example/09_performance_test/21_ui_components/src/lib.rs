// 代码风格鸿蒙化
// USD 涉及：3D 页签经引擎展示层渲染 `01_animation` 的 USD 场景模型（本文件不碰 USD 类型）。
//! `21_ui_components` 案例的**库目标**：只暴露状态（[`config::Catalog`]）与声明式页面（[`layout::build`]），
//! 窗口 / 帧循环 / 界面排版落笔 / 3D 与 2D 视口槽位渲染 / 输入分发全在引擎 `geom23_studio`。
//!
//! 文件分工：
//! - `config/`：数据与交互配置（状态 `Catalog`、组件树数据、ArkUI 用法代码模板、观测值）；
//! - `style/`：样式表（尺寸 / 间距 / 字号 / 取色；颜色引用引擎 Ant Design token）；
//! - `layout/`：声明式页面（顶栏页签、侧栏组件树、内容区组件块、视口配置条、组件演示）。
//!
//! 参数和返回：见各模块。
//! 用在：05_example/09_performance_test/21_ui_components（自身）。

#![allow(non_snake_case)]

#[path = "config/mod.rs"]
pub mod config;
#[path = "layout/mod.rs"]
pub mod layout;
#[path = "style/mod.rs"]
pub mod style;

pub use layout::build;