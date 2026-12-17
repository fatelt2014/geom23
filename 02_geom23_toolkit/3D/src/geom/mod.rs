// USD 符合性待核：未过契约 §21 三闸
//! 是什么：几何表示入口：顶点、边、面、几何体、UV，以及**操作层**（`ops`：渲染容器上的算子）与
//!   **编辑层**（`edit`：草图 + 拓扑 + 选区 + 操作注册表），还有几何管线（焊接/分块/meshlet/LOD/压缩/流式）。
//! 参数和返回：无导出函数；转发 vertex、edge、face、mesh、uv、primitive、ops、edit、optimize、chunk、meshlet、lod、compress、stream、batch。
//! 一般用法：顶点是「面上的一角」，不是空间中的点；管线模块按「导入 → 优化 → 切块/切簇 → 建 LOD → 压缩落盘」顺序用。
//!   形状归 `primitive`，出图的变化归 `ops`（`plane(..).subdivide(16)`），**可编辑的拓扑改动归 `edit`**。
//!   **静态合批归 `batch`**：`bake(基础网格, 实例矩阵 + 桶键, 上限)` → 若干份可直接提交的大网格（带包围球）。
//!   两套视角只经 `Sketch::to_mesh` / `Sketch::from_mesh` 转换（见 `edit` 模块文档）。
//! 用在案例：`01` 的渲染器取 `mesh`/`vertex`；`optimize`/`lod` 被案例的对象级剔除调用；
//!   `03_geom23_demo/demo_editmod` 取 `edit`

pub mod batch;
pub mod chunk;
pub mod compress;
pub mod edge;
pub mod edit;
pub mod face;
pub mod lod;
pub mod mesh;
pub mod meshlet;
pub mod ops;
pub mod optimize;
pub mod primitive;
pub mod spatial;
pub mod stream;
pub mod uv;
pub mod vertex;
pub mod vertex_compact;

pub use batch::{bake, bake_into, BatchCaps, BatchKey, BakeStats, Batched};
pub use mesh::Mesh;
pub use meshlet::{Meshlet, build_default as build_meshlets};
pub use ops::sphere::{uv_sphere_with, SphereCounts, SphereDesc};
pub use primitive::{
    BASE_RINGS, BASE_SEGMENTS, BASE_SIDES, cone, cube, cylinder, plane, pyramid, uv_sphere,
};
pub use vertex::Vertex3D;
pub use vertex_compact::Vertex3DCompact;
pub mod skinned;
