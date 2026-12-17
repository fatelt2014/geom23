// USD 符合性待核：未过契约 §21 三闸
//! `00_scene` —— 场景 crate 的门面（包名暂沿用 `geom23-demo-light`，改名待办）。
//!
//! 布局：灯光实现在 [`light`]（`01_light/`，来自原 `demo_light`）；帧动画在 `03_anim/`、天空环境在 `04_sky/`；
//! `00_model` / `02_camera` 仍是骨架。
//! 对外：`pub use light::*;` 保证 `use geom23_demo_light::Lighting;` 这类老路径照旧可用。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（场景树 §4 / 变换树 §5 / 可见性 §6 / 场景根 §13）。

#[path = "00_model/mod.rs"]
pub mod model;

#[path = "01_light/mod.rs"]
pub mod light;

/// 机位：eye / target / up → `geom23_render::Camera`，相机不进 `stamp`（`02_camera/`）。
#[path = "02_camera/mod.rs"]
pub mod camera;

#[path = "03_anim/mod.rs"]
pub mod anim;

#[path = "04_sky/mod.rs"]
pub mod sky;

/// 输入段：全仓唯一的鼠标 / 键盘事件维护点（`05_input/`）。事件只在它里面被 `match` 一次。
#[path = "05_input/mod.rs"]
pub mod input;

/// 选中集：唯一一处回答「现在选中了谁」（`06_select/`）。
///
/// 它只存 [`select::ObjId`]，不认种类——模型、灯、相机将来共用同一套「点中 → 选中 → 出把手」。
#[path = "06_select/mod.rs"]
pub mod select;

/// 把手层装配：选中集 + 锚点表 → 一帧的 `Handler`（`07_handle/`）。
///
/// 案例与壳都不写「包围盒 + 三轴箭头」这段拼装——它对所有案例、所有对象都一样。
#[path = "07_handle/mod.rs"]
pub mod handle;

/// 最小场景样例：白平面 + 白立方体，两个模型各带材质（`example/demo_mini/`）。
#[path = "example/demo_mini/mod.rs"]
pub mod demo_mini;

pub use light::*;