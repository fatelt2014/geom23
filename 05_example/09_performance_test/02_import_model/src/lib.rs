// 代码风格鸿蒙化
// 外部模型导入案例的可复用半边：只有舞台声明，没有窗口 / 帧循环 / 渲染实现。
//! 是什么：`02_import_model` 案例的**库目标**——只把「舞台声明」（[`stage::build_stage_default`]
//!   / [`stage::build_stage`]，返回引擎 `geom23_studio::stage::Model`）交出来；窗口 / 帧循环 /
//!   轨道相机 / 渲染 / 性能面板 / 导出按钮面板 / USD 导出全在引擎 `geom23_studio` 里
//!   （案例 `main.rs` + `shell.rs` 只是声明式启动与一句 tick；`07_assets/` 是 glTF 模型资产）。
//! 参数和返回：见 [`stage::build_stage_default`]。
//! 用在：05_example/09_performance_test/02_import_model（自身）。

pub mod stage;
