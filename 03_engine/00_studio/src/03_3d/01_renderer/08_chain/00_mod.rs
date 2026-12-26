// 代码风格鸿蒙化
// USD 未涉及：执行链档位只描述三维渲染器跑在哪条执行链上，不读写 USD。
//! 执行链档位：`CPU` / `Vulkan` / `GLES`（迁自 V2 `03_product/renderer/shelf/src/backend` 的三档口径）。
//!
//! # V3 落地口径（如实标注，不假装 GPU）
//!
//! - `Cpu`：`geom23_soft` CPU 基线（三台渲染器）；
//! - `Vulkan` / `GLES`：内置视口与光栅化走 SDK `geom23_gpu` 原生离屏场景管线
//!   （Vulkan SPIR-V / GLES ES 3.0，见 `renderer::gpu_exec`）；初始化或执行失败时回落 CPU 基线，
//!   面板「链上后端」与 `RenderStats::backend` 如实改写；
//! - 光线追踪的 Vulkan / GLES 链：原生 compute 执行体尚未接入（`shader/raytrace/raytrace_v2.spv`
//!   已随 SDK 迁入），当前按 CPU 渐进累积兜底并如实标注（缺口记在 `00_doc/AI协作/01_协作看板.md`）。
//!
//! 步骤名前缀 `Vulkan ` / `GLES ` 对原生 GPU 链同样生效（`renderer::chain::prefix_steps`）。
//!
//! 文件分工：
//! - `01_kind.rs`：枚举、解析、名称、兜底文案、步骤名前缀表（唯一实现；旧 `02_cpu / 03_vulkan / 04_gles`
//!   三个只放无引用常量的壳文件已删）。

#[path = "01_kind.rs"]
pub mod kind;

use crate::renderer::StepTime;

pub use kind::Chain;

/// 把一条链的步骤名统一加上链前缀（CPU 链保持原样；Vulkan / GLES 链前缀 `Vulkan ` / `GLES `）。
///
/// 步骤名是 `&'static str`（交 `step_log` 与面板「渲染步骤」），前缀表在 [`kind::prefixed_name`]。
pub fn prefix_steps(chain: Chain, steps: &mut [StepTime]) {
    if chain == Chain::Cpu {
        return;
    }
    for step in steps {
        step.name = match kind::prefixed_name(chain, step.name) {
            Some(name) => name,
            None => step.name,
        };
    }
}
