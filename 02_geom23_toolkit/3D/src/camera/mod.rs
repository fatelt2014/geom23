// USD 符合性待核：未过契约 §21 三闸
//! 是什么：场景相机：变换、投影与控制器。
//! 参数和返回：Camera 的构造、view/proj、投影选择。
//! 一般用法：与 GPU 层矩阵工具区分，这里管场景语义。
//! 用在案例：3D 案例 的视角

pub mod controller;
pub mod nav;
pub mod projection;
