// USD 符合性待核：未过契约 §21 三闸
//! 是什么：三维工具包：几何、材质、灯光、相机、场景树、模型加载与渲染提交。
//! 参数和返回：无导出函数；对外是 geom、material、light、camera、scene、render、loader 等模块。
//! 一般用法：场景与视口相关功能从这里取，不自己维护顶点数组。
//! 用在案例：3D 案例
//!
//! 注意：**属性动画不在本 crate**。按通道分离的 SoA 存储、关键帧两种布局、静态动态分层、
//! 扁平变换缓冲与脏标记都在 `geom23-anim`（`01_geom23_sdk/anim`，`04_架构与依赖规则.md` §12.4）。
//! 本 crate 原来那四个只有注释的 `anim` 文件已删除，避免两处各说一套。

pub mod camera;
pub mod culling;
pub mod geom;
pub mod gizmo;
pub mod light;
pub mod loader;
pub mod material;
pub mod picking;
pub mod render;
pub mod scene;
pub mod stats;
pub mod visibility;

pub use camera::nav::{DollyNav, OrbitNav, PanNav};
pub use geom::edit::{
    Counts, ElemKind, FaceId, OpKind, OpSpec, OpStatus, Params, PolygonTopology, Sel, Sketch,
    OPS,
};
pub use geom::mesh::Mesh;
pub use geom::ops::{SphereCounts, SphereDesc, uv_sphere_with};
pub use geom::primitive::{cone, cube, cylinder, plane, pyramid, uv_sphere};
pub use geom::vertex::Vertex3D;
pub use picking::{pick_mesh, ray_through_pixel, MeshHit};
pub use render::outline::{normal_extrusion_hull, Coverage, OutlineHull, OutlineStyle};
