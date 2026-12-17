// USD 符合性待核：未过契约 §21 三闸
//! 是什么：滤镜入口与链式应用。
//! 参数和返回：Filter 枚举；FilterOp::apply(dst, region)；FilterChain 的 add。
//! 一般用法：按顺序应用，只处理 region 指定的区域。
//! 用在案例：暂无

pub mod blend;
pub mod blur;
pub mod color;
pub mod noise;
pub mod stylize;