// USD 符合性待核：未过契约 §21 三闸
//! 是什么：插件体系入口：静态与动态双轨。
//! 参数和返回：无导出函数；转发 trait_def、registry、loader、abi、config、context、lifecycle、manifest、builtin。
//! 一般用法：一切功能都是插件，内核只留五项。
//! 用在案例：暂无

pub mod abi;
pub mod builtin;
pub mod config;
pub mod context;
pub mod cost;
pub mod lifecycle;
pub mod loader;
pub mod manifest;
pub mod registry;
pub mod trait_def;

pub use builtin::{missing_required, static_plugins, REQUIRED};
pub use context::{Caps, CommandQueue, Ctx, EditCommand};
pub use cost::{Contract, CostBudget, CostMetric, CostReading, CostViolation};
pub use lifecycle::{start_static, App, State};
pub use manifest::{api_compatible, Manifest, Order, PluginId, ENGINE_API};
pub use registry::{PointKind, Registry, RegistryError};
pub use trait_def::{Flow, Plugin, PluginError};