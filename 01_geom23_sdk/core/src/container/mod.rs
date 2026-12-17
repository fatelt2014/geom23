// USD 符合性待核：未过契约 §21 三闸
//! 是什么：容器模块入口：只放图形与帧循环高频需要、标准库没有的结构。
//! 参数和返回：无导出函数；转发 arena、pool、ring、small_vec 四个子模块。
//! 一般用法：use geom23_core::container::Pool; 这样直接取子模块的类型。
//! 用在案例：暂无

pub mod arena;
pub mod pool;
pub mod ring;
pub mod small_vec;