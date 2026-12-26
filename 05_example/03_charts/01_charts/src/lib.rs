// 代码风格鸿蒙化
// USD 未涉及：数据绘图案例的库入口只列出对外公开的模块，不碰 USD 场景。
//! 是什么：`01_charts` 案例的**库入口**——只列出对外公开的模块：
//!   - [`cases`]：案例清单与总声明函数 `declaration`（`main.rs` 只引用它）；
//!   - [`minimal_cases`]：最小案例（一条正弦曲线，只导出一张图）；
//!   - [`composite_cases`]：综合案例（2×3 综合图，六个面板）；
//!   - [`data`]：两个案例的数据（只产出数值）；
//!   - `tests`：所有案例的测试（仅 `cfg(test)` 编译）。
//!
//! 窗口 / 输入 / 光栅化 / 读数 / 导出全在引擎 `geom23_studio::charts`
//! （`03_engine/00_studio/src/05_charts/`），案例侧只写声明。

pub mod cases;
pub mod composite_cases;
pub mod data;
pub mod minimal_cases;

#[cfg(test)]
mod tests;
