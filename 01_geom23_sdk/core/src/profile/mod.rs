// USD 符合性待核：未过契约 §21 三闸
//! 是什么：剖析模块：关闭时零开销的作用域计时与计数器。
//! 参数和返回：无导出函数；转发 scope。
//! 一般用法：热点函数首行写一个作用域守卫，关闭时编译成空。
//! 用在案例：暂无

pub mod scope;

/// 供 [`macro_rules! scope`] 使用的入口（与模块同名，宏里不能直接写 `profile::scope`）。
pub fn start_scope(name: &'static str) -> Option<scope::ScopeGuard> {
    scope::scope(name)
}