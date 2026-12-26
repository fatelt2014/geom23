// 代码风格鸿蒙化
// USD 未涉及：案例库入口只列出对外公开的模块，不碰 USD 场景。
//! 是什么：`02_viz`（最复杂 viz 案例）的**库入口**——只列出对外公开的模块：
//!   - [`cases`]：案例 1 到 6 的声明与总声明函数 `declaration`（`main.rs` 只引用它）；
//!   - [`composite`]：综合图与六个坐标区小图的声明、主题、`declaration`（4 个视图与导出文件名）；
//!   - [`data`]：全部数据函数（只产出数值）；
//!   - `tests`：视图 / 综合图 / 第 5、6 个坐标区 / 大数据量 / 主题 / 数据点数检查（仅 `cfg(test)` 编译）。
//!
//! 窗口 / 缩放 / 平移 / 图例显隐 / 读数 / 光栅化 / 导出全在引擎 `geom23_studio::charts`
//! （`03_engine/00_studio/src/05_charts/`），案例侧只写声明。

pub mod cases;
pub mod composite;
pub mod data;

#[cfg(test)]
mod tests;
