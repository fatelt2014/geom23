// 代码风格鸿蒙化
// 三维模型编辑器案例的可复用半边：只有舞台声明，没有窗口 / 帧循环 / 渲染 / 编辑实现。
//! 是什么：`01_model_editor` 案例的**库目标**——只把「舞台声明」（[`stage::build_stage`]，返回引擎
//!   `geom23_studio::stage::Model`）交出来；窗口 / 帧循环 / 光栅化视口 / 左侧 240 pt 按钮面板 /
//!   物体模式三轴把手 / 编辑模式点线面编辑全在引擎 `geom23_studio::model_editor`（`03_engine/00_studio`）。
//! 参数和返回：见 [`stage::build_stage`]。
//! 用在：05_example/02_3D/01_model_editor（自身）。

pub mod stage;