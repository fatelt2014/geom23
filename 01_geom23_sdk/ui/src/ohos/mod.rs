// USD 符合性待核：未过契约 §21 三闸
//! 是什么：OpenHarmony 后端入口：ArkUI 桥。
//! 参数和返回：无导出函数；转发 arkui_bridge 与 bind。
//! 一般用法：原生侧不重复实现控件，只做数据与回调。
//! 用在案例：暂无

pub mod arkui_bridge;
pub mod bind;
