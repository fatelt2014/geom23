// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**模型 IO 段**——USD / FBX / glTF 2.0 / OBJ 四格式的导入、导出与往返自检。
//! 参数和返回：全部在 [`io`]：`Format::{detect, ext, label, tag, filename}`、
//!   `import::{obj, gltf, fbx, usd}`、`export::{obj, gltf, fbx, usd}`、`export / export_file / import / import_file / round_trip`。
//! 一般用法：`use geom23_demo_model_io::io::{import_file, export_file, Format};`
//! 边界：本段只做「文件 ↔ `geom23_3d::loader::RawMesh`」，不碰场景装配、不出像素、不装灯。
//! 编解码实体住在 `geom23-3d::loader`（obj / gltf / fbx 含材质与基色贴图）；这里只留格式展示名与往返报告。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` 之外，见 `00_doc/00_必读/03_geom23 USD 规范.md`（模型六通道）与
//! `00_doc/00_必读/03_geom23 USD 规范.md`。

pub mod io;

/// 案例：**导入导出面板**（`example/model_io/`）——一扇窗、八颗按钮（导入 / 导出 × USD / FBX / glTF 2.0 / OBJ）。
///
/// 与 [`io`] 的分工：`io` 只做「文件 ↔ `RawMesh`」，一个像素都不画；这里只做「按钮 →
/// 调系统的文件夹选择框 → 让 `io` 落地 → 把结果折成一行状态」。
/// 案例目录里没有自己的 `lib.rs`，所以照 `00_doc/00_必读/10_新增案例规范.md` §二 的写法
/// 用 `#[path]` 挂进本 crate 的门面（与 `03_geom23_demo/usd` 同款）。
#[path = "example/model_io/mod.rs"]
pub mod model_io;