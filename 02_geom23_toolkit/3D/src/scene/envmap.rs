// USD 符合性待核：未过契约 §21 三闸
//! 是什么：环境贴图资源（骨架，只有签名注释，直接调用会编译失败）。
//! 参数和返回：`create_environment_map(desc) -> EnvMap`
//! 一般用法：USD 语义下环境照明只能是 `DomeLight`（`geom23_usd::LightKind::Dome` +
//! `LightParams::Dome { texture, color }`，§10 条 10.4），本模块只作为尚未实现的资源占位。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn create_environment_map(desc: EnvMapDesc) -> EnvMap
//!
//! 依据：《03_geom23 USD 规范》§10（10.4：禁止场景级 ambient 标量）；清单条目 `00_必读/09` A3 `CreateEnvironmentMap`。
