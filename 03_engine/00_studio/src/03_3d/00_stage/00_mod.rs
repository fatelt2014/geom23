// 代码风格鸿蒙化
// USD 未涉及：模块门控只再导出子模块；USD 写读在 `06_usd.rs`。
//! 三维舞台模块（迁自 V2 三维案例的声明口径）：把「几何 / 材质 / 灯 / 相机」写成声明值，
//! 引擎落成路径追踪场景出图，并可导出 USD。
//!
//! | 文件 | 内容 |
//! | --- | --- |
//! | `01_types.rs` | 声明值：`Vec3 / Color / Geom`（球 / 立方体 / 平面）/ `ModelKind`（外部模型格式）/ `Camera / Light / LightKind / Shaping / Preview / Surface / Displacement`（V2 `geom23_3d` / UsdLux 六种灯同形；坐标按 V3 契约 Y 上） |
//! | `02_sdr.rs` | 着色器定义 `*.sdr` 读取：`defs/` 定位、Sdr-lite 解析、按 id / 产物路径找定义 |
//! | `03_stage.rs` | 构造器 `Stage::new(root)` + `mesh().generate(..)` / `material(..)` / `light(..)` / `camera(..)`；句柄 `.material.bind(..)` / `.edit.translate(..)` / `.edit.rotate_y_samples(..)` / `.ops.subdivide(..)` / `.edit.look_at(..)`；`active_camera(..)` / `time_range(..)` |
//! | `04_model.rs` | `Stage::build() → Model`：校验声明、读 `.sdr` 折参数，得实体 / 材质 / 灯（UsdLux 六种灯 + shaping + 强度/曝光/漫反/镜面） / 相机 |
//! | `05_view.rs` | `StageRuntime`：`Model` + `renderer::Renderer`（光追 = 渐进累积 / 光栅 = CPU 软光栅，档位与参数由 `.renderer(..)` 声明）+ 轨道相机 `Orbit` + `step_render(extent, interactive, budget_ms)` / `render_converged(extent, samples)` 出 `ImageBuffer` |
//! | `06_usd.rs` | `to_usda(&Model)` / `write_usda(&Model, path)`：按 USD schema 导出 `.usda`（含贴图连接 / UsdLux 六种灯 / `xformOp:rotateXYZ` / 舞台时间范围）；`write_usda` 落盘时贴图随层拷到 `<层名>.textures/`，层内引用改相对本层 |
//! | `07_import.rs` | 外部模型导入装配：`Stage::import(kind, asset, extent)`——glTF 2.0 读盘（`geom23_io::gltf`）→ 包围盒中心到原点、最大边归一化（烘进顶点）→ 贴图按槽位派生 PNG 到 `geom23_cache/02_import_model/textures/`（金属粗糙打包图逐路拆件）→ 每件登记实体 + 材质 `PartNN`；返回 `Imported { fit, bottom_y, parts }` |
//!
//! 与 V2 的三处口径差（已写协作看板）：坐标轴按 V3 契约改 Y 上；渲染走 V3 的 CPU 路径追踪
//! （无 bloom 光晕、多灯按主光 + 附加平行光、半透按随机透明）；V2 `--emit-shader`（着色器语言
//! 产物生成）V3 还没有对应产品。

#[path = "03_stage.rs"]
pub mod builder;
#[path = "04_model.rs"]
pub mod model;
#[path = "02_sdr.rs"]
pub mod sdr;
#[path = "01_types.rs"]
pub mod types;
#[path = "06_usd.rs"]
pub mod usd;
#[path = "05_view.rs"]
pub mod view;
#[path = "07_import.rs"]
pub mod import;
#[path = "08_vec.rs"]
pub(crate) mod vec;

pub use builder::{CameraActor, Edit, LightActor, MaterialBind, MeshActor, Meshes, Stage};
pub use import::{Imported, DEFAULT_EXTENT, TEXTURE_CACHE_DIR};
pub use model::{CameraItem, Entity, LightItem, Material, MaterialTextures, Model};
pub use sdr::ShaderDef;
pub use types::{
    Camera, Color, Displacement, Geom, Light, LightKind, ModelKind, Preview, Shaping, Surface, Vec3,
};
pub use usd::{to_usda, write_usda};
pub use view::{Orbit, StageRuntime};

use std::path::PathBuf;

/// 仓库根：从当前目录逐级往上找同时含 `01_geom23` 与 `05_example` 的目录；找不到就用当前目录
/// （导出 / 出图 / 读 `defs/` 的相对路径都以它为准，免得从 `05_example` 或仓库根启动落点不一致）。
#[must_use]
pub fn repo_root() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            if ancestor.join("01_geom23").is_dir() && ancestor.join("05_example").is_dir() {
                return ancestor.to_path_buf();
            }
        }
        return cwd;
    }
    PathBuf::from(".")
}

/// 相对路径按 [`repo_root`] 解析；绝对路径原样返回。
#[must_use]
pub fn resolve_path(path: &str) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        repo_root().join(candidate)
    }
}
