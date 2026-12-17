// USD 符合性待核：未过契约 §21 三闸
//! 是什么：内存布局模块：在没有 bytemuck 的前提下安全地把结构体当字节。
//! 参数和返回：无导出函数；转发 align、bytes、pod。
//! 一般用法：送 GPU 的顶点与常量缓冲结构一律实现 Pod 再取字节视图。
//! 用在案例：暂无

pub mod align;
pub mod bytes;
pub mod pod;