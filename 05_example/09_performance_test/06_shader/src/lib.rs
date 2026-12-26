// 代码风格鸿蒙化
// 程序化三维案例的可复用半边：只有舞台声明与着色器名字，没有窗口 / 帧循环 / 渲染实现。
//! 是什么：`06_shader` 案例的**库目标**——只把「舞台声明」（[`stage::build_stage`]，返回引擎
//!   `geom23_studio::stage::Model`）与「着色器名字声明」（[`shader`]）交出来；窗口 / 帧循环 / 路径追踪
//!   视口 / 相机导航 / 性能面板 / USD 导出全在引擎 `geom23_studio` 里（案例 `main.rs` + `shell.rs`
//!   只是声明式启动与一句 tick）。
//! 参数和返回：见 [`stage::build_stage`]。
//! 用在：05_example/09_performance_test/06_shader（自身）。

pub mod shader;
pub mod stage;
