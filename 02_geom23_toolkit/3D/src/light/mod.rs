// USD 符合性待核：未过契约 §21 三闸
//! 是什么：灯光辅助件（USD 语义见 `geom23_usd::light`，权威模型是六种灯 + `Shaping`）。
//! 参数和返回：`Sun` 角度换向 / 色温函数；`LampList`（界面用有上限列表，不是 USD 的 LampList）；`gizmo` 绘制。
//! 一般用法：USD规范要求：环境光只能是 `DomeLight`（禁止场景级 ambient 标量），聚光是任意灯上的 `Shaping`（没有独立 Spot 灯），
//!   灯沿局部 `−Z` 发射（规范 §10）；本模块不再提供 ambient/sun/point/area/spot 五类旧语义。
//! 用在案例：3D 案例

pub mod gizmo;
pub mod set;
pub mod sun;

pub use set::LampList;
