// USD 符合性待核：未过契约 §21 三闸
//! 是什么：geom23 的最底层 crate：数学、内存布局、类型化句柄、容器、编解码、时间、诊断、自研 JSON。
//! 参数和返回：无导出函数；对外是 15 个模块，全部为值类型与纯逻辑。
//! 一般用法：被 platform 及以上所有 crate 直接依赖，任何层都可以用。
//! 用在案例：暂无

#![forbid(unsafe_code)]

pub mod codec;
pub mod container;
pub mod diag;
pub mod dirty;
pub mod error;
pub mod id;
pub mod json;
pub mod math;
pub mod mem;
pub mod profile;
pub mod secure;
pub mod text;
pub mod time;
pub mod view;