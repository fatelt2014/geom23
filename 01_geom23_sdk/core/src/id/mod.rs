// USD 符合性待核：未过契约 §21 三闸
//! 是什么：句柄与索引层：解决类型安全与删除后槽位复用导致的悬垂。
//! 参数和返回：无导出函数；转发 handle（类型化句柄）与 generational（代际表）。
//! 一般用法：GPU 资源、场景节点、图层一律用 Handle<T>，不用裸 u32。
//! 用在案例：暂无

pub mod generational;
pub mod handle;