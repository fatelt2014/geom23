// USD 符合性待核：未过契约 §21 三闸
//! 是什么：引擎外壳：唯一允许依赖全部工具包的 crate，把 SDK 装配成可运行的运行时。
//! 参数和返回：无导出函数；对外是 app、config、runner、stats、renderer、plugin 等模块。
//! 一般用法：案例只依赖 engine，不直接依赖 render 与 ui。
//! 用在案例：全部案例

pub mod ai;
pub mod app;
pub mod collab;
pub mod cloud;
pub mod config;
pub mod edit;
pub mod export;
pub mod fault;
pub mod input;
/// 自绘控件门面：`03` 只依赖 `engine`，`ui` 的控件经这里露出（见 `widget` 模块文档）。
#[cfg(feature = "ui")]
pub mod widget;
pub mod layout;
pub mod loading;
pub mod notify;
pub mod overlay;
pub mod playback;
pub mod plugin;
pub mod project;
pub mod quality;
pub mod render_state;
#[cfg(feature = "render")]
pub mod renderer;
pub mod resource;
pub mod runner;
pub mod sequence;
pub mod scheduler;
pub mod secure;
pub mod settings;
pub mod stats;
pub mod tool;
pub mod toolchain;
