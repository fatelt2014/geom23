// USD 符合性待核：未过契约 §21 三闸
//! 是什么：字体与字形缓存。
//! 参数和返回：Font；FontCache（字形图集 + LRU）。
//! 一般用法：同一字体只加载一次，字形按需光栅化。
//! 用在案例：暂无

pub mod outline;
pub mod shape;