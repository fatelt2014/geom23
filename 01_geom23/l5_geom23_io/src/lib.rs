// 代码风格鸿蒙化
// USD 涉及：本层保留 USD 分派；本次只调整网格写出实现的归属。
//! `geom23_io`：io 层（`l5_`，家族最上层，`00_doc/00_契约.md` §8 §11）。
//!
//! # 定位
//!
//! 家族的进出口只在这里落地：**格式注册表 + 格式探测 + 资源定位/加载 + 各格式的
//! 实际读写分派**。上层（2d / 3d / editor / ui）只说「这个 `FormatId`、这段字节」，
//! 不自己判扩展名、不自己拼文件路径、不自己开文件。
//!
//! 网格 OBJ 的顶点 / 面序列化已下沉到 `geom23_mesh::io`；本层仍负责格式分派、
//! 路径、资产、登记以及 `NamedMesh` / `export_obj` / `export` 兼容 API。
//!
//! # 依赖口径
//!
//! | 层级 | crate | 用途 |
//! | --- | --- | --- |
//! | L0 | `geom23_contracts` | `FormatRegistry` / `FormatDescriptor` / `AssetStore` / `FileSystem` |
//! | L1 | `geom23_image` | PNG 编解码（`PngCodec` 已写实）、像素缓冲 |
//! | L1 | `geom23_mesh` | OBJ 几何序列化（`mesh_io` 保留对外 API 并委托） |
//! | L1 | `geom23_usd` | `.usda` 的读写（`parse_stage` / `write_stage` 已写实） |
//!
//! 本层**不**被任何下层依赖（`00_契约.md` §11：建包前不得被依赖，建包后也只允许
//! l5 自己依赖别人）。真正的编解码实现不在本层重复写一遍：图片归 `geom23_image`、
//! USD 归 `geom23_usd`、网格归 `geom23_mesh`，本层只做**分派 + 路径 + 登记**。
//!
//! # 目录
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `01_format` | 格式注册表、格式探测、标准格式清单 | [`format`] |
//! | `02_asset` | 资源定位 → 稳定键 → 加载状态（契约 `AssetStore`） | [`asset`] |
//! | `03_io` | 按格式分派到 image / usd / mesh / svg 的进出口 | [`image_io`] [`usd_io`] [`mesh_io`] [`svg_io`] |
//!
//! # 落地状态
//!
//! | 能力 | 状态 | 卡在哪一层 |
//! | --- | --- | --- |
//! | `FormatRegistry`（登记 / 查描述 / 探测 / 列清单） | 已通 | — |
//! | 标准格式清单（16 种 `FormatId` 的扩展名 / MIME / 魔数 / 方向） | 已通 | — |
//! | `AssetStore`（定位 → 稳定键 → 加载 → 变更） | 已通 | — |
//! | PNG 进出口 | 已通 | — |
//! | SVG 导出（`svg_io::write_svg`） | 已通 | 序列化仍归 `geom23_plot` + `geom23_svg`，本层只判格式并落盘 |
//! | JPG 解码（贴图读入） | 已通 | 基线哈夫曼解码在 `geom23_image::jpeg`（`PngCodec::decode` 分派）；JPEG 编码未做 |
//! | PSD 进出口 | 卡住 | 解层记录 / 编码未迁 |
//! | `.usda` 进出口 | 已通 | — |
//! | `.usdc` / `.usdz` 进出口 | 卡住 | `geom23_usd` 期五（二进制 / 打包层未做） |
//! | OBJ 导出 | 已通 | 几何写出已下沉 `geom23_mesh::io`，本层 `mesh_io` 委托并保留兼容 API |
//! | glTF 2.0 导入（`.gltf` / `.glb` → 中立 `Mesh` + 材质 + 贴图 RGBA8） | 已通 | `04_gltf/{01_json, 02_gltf}.rs`（`geom23_io::gltf::load`）；OBJ / FBX 导入未迁 |
//! | glTF / GLB / FBX / FIGMA 导出 | 卡住 | glTF/FBX 完整写出仍依赖 V2 材质、贴图、编码与文件输出模型；FIGMA 是 2D 向量格式 |
//!
//! ```text
//! // 后续给上层用的约定（八行提醒）
//! 1  判格式一律走 FormatRegistry::probe，不自己看扩展名
//! 2  开文件一律走 io（契约 FileSystem），上层不碰 std::fs
//! 3  未实现的格式返回 Unsupported 并写明卡在哪个 crate，不静默降级
//! 4  资源键只由 locator + 解析器版本决定，跨帧稳定
//! 5  图片编解码实现归 geom23_image，本层只分派
//! 6  USD 读写实现归 geom23_usd，本层只分派
//! 7  网格几何写出归 `geom23_mesh::io`；本层保留 `mesh_io` 分派、路径与兼容 API，不重复实现 OBJ 序列化
//! 8  本层是 l5，任何下层 crate 都不许依赖本层
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "01_format/01_registry.rs"]
pub mod format;

#[path = "02_asset/01_store.rs"]
pub mod asset;

#[path = "03_io/01_image_io.rs"]
pub mod image_io;

#[path = "03_io/02_usd_io.rs"]
pub mod usd_io;

#[path = "03_io/03_mesh_io.rs"]
pub mod mesh_io;
#[path = "03_io/04_sdr_io.rs"]
pub mod sdr_io;

#[path = "03_io/05_svg_io.rs"]
pub mod svg_io;

#[path = "04_gltf/00_mod.rs"]
pub mod gltf;

pub use asset::FsAssetStore;
pub use format::{default_descriptors, FormatTable};
