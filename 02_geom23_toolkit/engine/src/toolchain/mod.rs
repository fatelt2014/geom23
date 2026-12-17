// USD 符合性待核：未过契约 §21 三闸
//! 是什么：工具链入口——材质与着色器作者工具、烘焙、检查、批处理、格式转换与脚本绑定。
//! 参数和返回：无导出函数；转发 material_graph、bake、inspect、batch、convert 五个子模块。
//! 一般用法：这些是编辑器级能力，离线或工具窗口里调；运行时主循环不依赖它们。
//! 用在案例：暂无

pub mod bake;
pub mod batch;
pub mod convert;
pub mod inspect;
pub mod material_graph;
