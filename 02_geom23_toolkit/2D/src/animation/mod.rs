// USD 符合性待核：未过契约 §21 三闸
//! 是什么：二维动画入口：轨道、片段与求值。
//! 参数和返回：AnimTarget；PropertyClip2d；Clip2d；Animation2d::sample(frame) -> SampledPose2d。
//! 一般用法：只求值不改图元，结果交给绘制层。
//! 用在案例：暂无

pub mod property;