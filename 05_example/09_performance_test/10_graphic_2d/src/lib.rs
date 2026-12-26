// 代码风格鸿蒙化
// 程序化二维案例的可复用半边：只有画面声明，没有窗口 / 帧循环。
//! 是什么：`10_graphic_2d` 案例的**库目标**——只把「画面声明」交出来（[`canvas::scene`]，返回引擎
//!   `geom23_studio::Canvas`），供后续 21_ui_components 的「2D」页签挂载同一份画面，不另抄一份图形清单。
//!   窗口 / 帧循环 / 合成 / 上屏全在引擎 `geom23_studio` 里（案例 `main.rs` + `shell.rs` 只是声明式启动与一句 tick）。
//! 参数和返回：见 [`canvas::scene`]。
//! 用在：05_example/09_performance_test/10_graphic_2d（自身）、后续 21_ui_components（2D 页签）。

pub mod canvas;
