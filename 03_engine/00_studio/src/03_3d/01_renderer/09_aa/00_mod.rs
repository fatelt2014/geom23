// 代码风格鸿蒙化
// USD 未涉及：3D 抗锯齿四套方案与策略表只消费渲染目标 / 图像，不碰 USD。
//! 3D 抗锯齿目录（迁自 V2 `23_aa`）：四套独立方案 + 一份策略表。
//!
//! | 文件 | 方案 | 说明 |
//! | --- | --- | --- |
//! | `01_msaa.rs` | MSAA | 只在边缘像素做多子样本解析覆盖，内部保持 1× |
//! | `02_ssaa.rs` | SSAA | 入口转发 SDK `geom23_soft::ssaa`（2× box / 3× 4× tent 降采样） |
//! | **删除**（原 `03_taa.rs`） | TAA | 入口再导出 SDK `geom23_image::taa`（多帧历史混合 + Halton(2,3) 抖动），下方内联 `pub mod taa` |
//! | `04_fxaa.rs` | FXAA | 引擎配置适配层（阈值 / 亚像素），算法在 SDK `geom23_image::fxaa` |
//! | `05_policy.rs` | 策略表 | 质量档 × 技术选择 × 设备能力 → [`policy::AaPlan`] |
//!
//! 本目录只服务 **3D 图形**：2D 矢量走 `geom23_scene2d` 解析覆盖率光栅化；文字走
//! `geom23_scene2d::glyph` 覆盖率图集 + 线性覆盖混合，二者都不进 FXAA / TAA 流程。

#[path = "01_msaa.rs"]
pub mod msaa;
#[path = "02_ssaa.rs"]
pub mod ssaa;

/// TAA 入口（实现已下沉 SDK [`geom23_image::taa`]，路径 `aa::taa::*` 不变）。
pub mod taa {
    pub use geom23_image::taa::{halton, halton_jitter, history_mismatch, TaaState};
}

#[path = "04_fxaa.rs"]
pub mod fxaa;
#[path = "05_policy.rs"]
pub mod policy;

pub use policy::{AaCaps, AaPlan, MAX_MSAA_SAMPLES, MAX_SSAA_SCALE};
