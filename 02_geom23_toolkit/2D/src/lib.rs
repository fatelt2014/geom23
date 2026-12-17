// USD 符合性待核：未过契约 §21 三闸
//! 是什么：二维工具包：路径、填充、描边、光栅、文字排版、图像编解码、PDF。
//! 参数和返回：无导出函数；对外是 path、fill、raster、canvas、image、pdf 等模块。
//! 一般用法：画布与图像相关功能都从这里取，不自己写像素循环。
//! 用在案例：暂无

pub mod animation;
pub mod canvas;
pub mod clip;
pub mod fill;
pub mod filter;
pub mod flatten;
pub mod font;
pub mod handle;
pub mod image;
pub mod layer;
pub mod paint;
pub mod path;
pub mod pdf;
pub mod raster;
pub mod stroke;
pub mod svg;
pub mod tessellate;
pub mod text;
pub mod tool;