// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**模型库的展示样例**——材质库（`materials`）+ 程序化几何体生成器（`procedural`）
//!   拼出来的一份 USD 舞台，连同把它开成窗口的壳、键表、面板数据与 `main`，六个文件都住在本目录。
//!
//! 管什么：本目录是「用 `00_model` 的类型搭出来的东西」的唯一一处。
//! 不管什么：**类型**不在这里——`Material` / `Model` / `ModelStage` / `Shape` / `Preset` 归上一层（`../`）；
//!   材质数值归 `../materials.rs`，网格织法归 `../procedural.rs` 与 `02_geom23_toolkit/3D`，
//!   舞台真值与 `.usda` 读写归 `../stage.rs`。
//! 朝哪依赖：`showcase.rs` 只 `use` 本 crate 的段与 `geom23_*`；`shell.rs` 另接 `geom23_engine`；
//!   **谁都不许 `use` 本目录**——案例是叶子，被别的案例引用就成了第二份场景。
//!
//! | 文件 | 管什么 |
//! |---|---|
//! | `showcase.rs` | **场景真值**：一份 `ModelStage`（石膏地台 + 13 颗材质球 + 4 个形状），`items()` / `plan()` / 按路径取 |
//! | `raytrace.rs` | **第二档画面来源**：货架 `RaytraceV2`（GPU 路径追踪），把场景摊成 `pass::Input` 后整帧接管 |
//! | `keys.rs` | **键表**：`R` 复位一处写清，壳只认这张表（渲染器键 `1`–`6` 归货架 `shortcut`） |
//! | `ui.rs` | **面板数据**：「性能参数」一扇（`demo_ui::Perf` 的四组读数 + 底注），不画一个像素 |
//! | `shell.rs` | **窗口壳**：开窗、相机轨道、按键分发、每帧摊 `Plan`，末尾交账给性能参数面板 |
//! | `main.rs` | **入口**：一行 `run()` |
//!
//! 一般用法：`cargo run -p geom23-demo-light --bin geom23-library-showcase`
//! 用在案例：它自己就是独立的案例（`00_model/library/example/`），不引用任何别的案例。
//!
//! 性能参数面板：右上角那扇**不是本目录画的**——它复用 `demo_ui::Perf`（
//! 全库唯一模板），窗壳与排版归 `demo_ui`，本目录只给 `ui::spec` 的数据。
//! 导入 / 导出入口已从本案例去掉（舞台读写仍归 `00_model::ModelStage`，案例不摆入口）。

pub mod showcase;

mod keys;
mod raytrace;
mod shell;
pub mod ui;

pub use shell::{run, LibraryCase};
pub use showcase::Showcase;
