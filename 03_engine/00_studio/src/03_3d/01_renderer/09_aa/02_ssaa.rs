// 代码风格鸿蒙化
// USD 未涉及：SSAA 只作用于软光栅目标，不读写 USD。
//! 3D 抗锯齿方案二：**SSAA（全画幅超采样）**，实现已下沉 SDK [`geom23_soft::ssaa`]。
//!
//! 2× 用盒式（box）平均；3× / 4× 用 tent 加权（中心 4、边 2、角 1）；只用于 3D，2D 与文字不走这里。
//! 引擎侧只保留调用入口，策略表倍率上限见 [`super::MAX_SSAA_SCALE`]。

pub use geom23_soft::ssaa::{render_pixel_shaded, render_vertex_shaded};
