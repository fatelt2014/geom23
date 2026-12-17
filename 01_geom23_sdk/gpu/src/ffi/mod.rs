// USD 符合性待核：未过契约 §21 三闸
//! 是什么：FFI 子层入口：手写声明加运行期加载。
//! 参数和返回：无导出函数；转发 vulkan、gles、loader。
//! 一般用法：只有本 crate 内部引用，上层不碰。
//! 用在案例：暂无

pub mod gles;
pub mod loader;
pub mod vulkan;