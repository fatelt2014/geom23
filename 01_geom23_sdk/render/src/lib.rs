// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染层：把上层的绘制意图翻译成命令，并管理视口、帧图与后处理。
//! 参数和返回：无导出函数；对外是 camera、graph、pass、target、soft、gpu、aa 等模块。
//! 一般用法：上层（2D、3D、界面）只依赖本 crate 的渲染器接口，不直接碰 GPU。
//! 用在案例：3D 案例

pub mod aa;
pub mod batch;
pub mod brdf;
pub mod camera;
pub mod gpu;
pub mod graph;
pub mod indirect;
pub mod light;
pub mod material;
pub mod mesh;
pub mod pbr;
pub mod pipeline;
pub mod pipeline_cache;
pub mod resource;
pub mod scene;
pub mod sky;
pub mod soft;
pub mod stats;
pub mod target;

pub use aa::policy::{AaCaps, Level as AaLevel, Path as AaPath, Plan as AaPlan, plan as aa_plan};
pub use camera::Camera;
pub use gpu::{
    GPU_VIEWPORT_ID, GpuApi, GpuViewport, ImageKernel, TierChoice, default_tier, gles_ready,
    vulkan_ready,
};
pub use graph::{CompiledGraph, FrameGraph, PassId, ResourceId};
pub use light::{
    Cylinder, Disk, Distant, Dome, INTENSITY_MAX, Light, Rect, Shaping, Sphere, environment_level,
};
pub use pipeline::{
    POINT_VIEWPORT_RENDERERS, RendererId, Renderers, SceneItem, SurfaceParams, ViewportRenderer,
};
pub use scene::{MapSlot, Material, Object, Prim, Scene, Sky, TextureId, Transform, UvTransform};
pub use soft::SoftViewport;
pub use stats::RenderStats;
// 渲染路径与执行者只有 `core::view` 一处定义；这里再导出一次方便 `render` 的消费者。
pub use geom23_core::view::{Driver, Fallback, Path};
pub mod graph_compile;
pub mod ibl;
pub mod post;
pub mod ssr;
