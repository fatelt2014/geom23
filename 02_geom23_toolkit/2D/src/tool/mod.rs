// USD 符合性待核：未过契约 §21 三闸
//! 是什么：绘制工具入口（几何侧）。
//! 参数和返回：ToolOutput；trait ToolGeometry 的 on_down/on_move/on_up。
//! 一般用法：工具只产出几何，不直接改文档。
//! 用在案例：暂无

pub mod eraser;
pub mod pencil;
pub mod pen;
pub mod shape;