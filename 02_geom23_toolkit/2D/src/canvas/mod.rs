// USD 符合性待核：未过契约 §21 三闸
//! 是什么：二维画布：逻辑尺寸、DPI 与像素尺寸。
//! 参数和返回：Canvas::new(size, dpi)；resize；pixel_size()；viewport()。
//! 一般用法：逻辑点按 pt 算，像素尺寸由 dpi 推出。
//! 用在案例：暂无

pub mod dirty;
pub mod nav;
pub mod surface;
pub mod tile;
pub mod viewport;