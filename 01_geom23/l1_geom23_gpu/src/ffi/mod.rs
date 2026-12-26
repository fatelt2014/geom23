// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：FFI 子层入口：手写声明加运行期加载。
//! 参数和返回：无导出函数；转发 vulkan、gles、loader。
//! 一般用法：只有本 crate 内部引用，上层不碰。
//! 用在案例：暂无

pub mod gles;
pub mod loader;
pub mod vulkan;
