// USD 符合性待核：未过契约 §21 三闸
//! 是什么：界面层：把控件树翻译成绘制指令，并按平台选择后端（Windows 用 egui，鸿蒙用 ArkUI）。
//! 参数和返回：无导出函数；对外是 layout、paint、event、theme、animation、model、frame、widget 与三平台后端。
//! 一般用法：上层只构造界面描述、收集事件，不直接调后端。
//! 用在案例：panel_parameter 与 3D 案例 的面板

pub mod animation;
pub mod event;
pub mod frame;
pub mod layout;
pub mod model;
pub mod paint;
pub mod panel;
pub mod theme;
pub mod widget;

#[cfg(target_os = "windows")]
pub mod overlay;

#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(target_env = "ohos")]
pub mod ohos;
#[cfg(target_os = "windows")]
pub mod win;
