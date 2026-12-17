// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染器 `geom23_render_raster`（光栅化系）的**门面**——三个大类（阴影贴图 / 光照贴图 /
//!   无阴影）一个插件。本文件只点名子模块与再导出，不写实现、不写参数表。
//! 参数和返回：`Raster`（渲染器代码在 `plugin`）；两个阴影大类各自的参数与缓存落在 `map` / `lightmap`。
//! 一般用法：登记在 `lib.rs::plugins()`，面板只切大类与小类，`Raster::frame` 负责把帧折到大类上。
//! 用在案例：3D 案例（「光栅化」渲染器）、tools/render-case（材质球阵）
//! 公式：`00_doc/00_必读/03_geom23 USD 规范.md`（本目录不写第二份公式）
//! 符号：`L` 指向光源（`11` §二）；承接面法线 `+Z`（`11` §一）
//! 核心思想：大类判据是**产物形态**（贴片 / 烘格 / 不生成阴影），不是参数；一个插件多个大类、
//!   各自一套缓存
//!
//! # 目录分区（三台渲染器的目录用同一套）
//!
//! | 文件 | 放什么 |
//! | --- | --- |
//! | `mod.rs` | 本文件：门面（说明 + 子模块声明 + 再导出），不写算法、不下参数 |
//! | `plugin.rs` | 渲染器代码：`Renderer` 契约的十一个方法、缓存与 `frame` |
//! | `params.rs` | 暴露参数：三个大类七个族的参数索引（族表在 `map` / `lightmap`） |
//! | `bind.rs` | 接入其他 demo：`ID` / `LABEL` / `plugin()` / `describe()` / `keys()` |
//! | `map.rs`、`lightmap.rs` | 每个大类一支算法，一族一份参数表与缓存（文件名 = 大类的产物形态） |

pub mod bind;
pub mod lightmap;
pub mod map;
pub mod params;
pub mod plugin;

pub use bind::{ID, LABEL};
pub use plugin::Raster;
