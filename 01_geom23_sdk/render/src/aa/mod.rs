// USD 符合性待核：未过契约 §21 三闸
//! 是什么：抗锯齿入口：四种技术（MSAA / SSAA / TAA / FXAA）+ 档位策略 + 装配台。
//! 参数和返回：无导出函数；转发 msaa、ssaa、taa、fxaa、policy、stage。
//! 一般用法：**只吃最终像素缓冲**——先 `policy::plan_plain` 定档，再 `stage::AaStage` 串起来；
//!   相机抖动取 `AaStage::jitter_ndc`，整幅缓冲交 `AaStage::finish`。
//! 用在案例：3D 案例 左栏「抗锯齿」组（`case/gfx/aa.rs`）
//! 约束：本模块不认识后端（CPU / Vulkan / GLES），也不认识渲染器（光栅化 / 光线追踪）；
//!   四种技术全部是纯像素算子，因此同一份代码在两种渲染器 × 三档后端上逐像素一致。

pub mod fxaa;
pub mod msaa;
pub(crate) mod par;
pub mod policy;
pub mod ssaa;
pub mod stage;
pub mod taa;

pub use fxaa::{FxaaDesc, FxaaQuality};
pub use msaa::{MsaaDesc, Resolve};
pub use policy::{AaCaps, Level, Limit, Path, Plan, RebuildGate, Tech, plan, plan_plain, trim};
pub use ssaa::SsaaDesc;
pub use stage::{AaStage, fxaa_source_then_upscale};
pub use taa::{Invalidate, JitterSeq, TaaDesc, TaaHistory};
