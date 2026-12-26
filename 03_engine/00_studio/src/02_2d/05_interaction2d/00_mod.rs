// 代码风格鸿蒙化
// USD 未涉及：二维交互层（命中 / 选中把手 / 撤销重做 / 空间索引），只认二维图形与画布值。
//! 二维交互与编辑层（迁自 V2 `02_engine/2d`：`hit` / `handle` / `history` / `spatial`）。
//!
//! # 分工
//!
//! | 文件 | 是什么 |
//! | --- | --- |
//! | `01_style.rs`（[`style`]） | 把手样式表（蓝框色 / 线宽 / 把手边长 / 拾取容差 / 拖动阈值） |
//! | [`handle`] | 8 个拉伸把手 + 框内移动：锚点、拾取、拖动折算（`geom23_geom2d::handle` 再导出） |
//! | `02_hit.rs`（[`hit`]） | 图形命中测试（描边带 / 已填充内部）与最外包围框（按时间码动画外扩） |
//! | `03_selection.rs`（[`selection`]） | 选中态 [`Selection`]：按下 → 拖动 → 松开改图形几何；蓝框 + 8 把手落笔到 [`ImageBuffer`] |
//! | `04_history.rs`（[`history`]） | 画布快照式撤销 / 重做栈 [`History`]（每次编辑前压入 `Canvas`） |
//! | `05_multi.rs`（[`multi`]） | 多选 [`SelectionSet`]、框选 [`marquee_hits`] 与编组 [`GroupTable`] |
//! | [`spatial`] | 均匀网格空间索引 [`SpatialGrid`] 与绘制批次 [`DrawBatch`]（`geom23_geom2d::spatial` 再导出） |
//!
//! 坐标系：`handle` / `hit` / `selection` 用**设计稿世界坐标**（画布坐标，Y 向下）；
//! 落笔时经 `Backdrop::view()` 的仿射把世界包围框投影到输出像素，`geom23_editor::overlay`
//! 负责折算选中框 / 把手 / 参考线的屏幕矩形，本侧只按矩形落像素。

/// 二维选中把手（`geom23_geom2d::handle` 原样再导出；调用方传 `.to_point()` 折引擎 `Vec2`）。
pub mod handle {
    pub use geom23_geom2d::handle::{anchors, inside, pick, resize, Handle, Resize, MIN_SCALE};
}
#[path = "04_history.rs"]
pub mod history;
#[path = "02_hit.rs"]
pub mod hit;
#[path = "05_multi.rs"]
pub mod multi;
#[path = "03_selection.rs"]
pub mod selection;

/// 二维均匀网格空间索引与绘制批次（`geom23_geom2d::spatial` 原样再导出）。
pub mod spatial {
    pub use geom23_geom2d::spatial::{DrawBatch, SpatialGrid};
}
#[path = "01_style.rs"]
pub mod style;
pub use handle::{Handle, Resize};
pub use history::History;
pub use hit::shape_bounds;
pub use multi::{marquee_hits, rect_from_points, GroupTable, ItemId, SelectionSet};
pub use selection::Selection;
pub use spatial::{DrawBatch, SpatialGrid};
