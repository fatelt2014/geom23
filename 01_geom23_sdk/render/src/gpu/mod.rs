// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GPU 视口入口。
//! 参数和返回：无导出函数；转发 viewport。
//! 一般用法：与软件视口并列，由案例按档选择其一。
//! 用在案例：3D 案例 的 GPU 档

pub mod viewport;

pub use viewport::{
    GPU_VIEWPORT_ID, GpuApi, GpuViewport, ImageKernel, TierChoice, default_tier, gles_ready,
    vulkan_ready,
};
