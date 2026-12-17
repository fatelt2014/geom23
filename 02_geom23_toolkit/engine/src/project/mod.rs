// USD 符合性待核：未过契约 §21 三闸
//! 是什么：工程文档入口：新建、打开、保存、另存为。
//! 参数和返回：Project 的 new/open/save/save_as。
//! 一般用法：无路径时保存等价于另存为。
//! 用在案例：暂无

pub mod autosave;
pub mod budget;
pub mod doc;
pub mod format;
pub mod io;
pub mod migrate;
pub mod recent;