// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §12 出图（`RenderSettings`）。
//! 参数和返回：`camera`（`rel camera`）与 `resolution`（宽高比唯一来源）。
//! 一般用法：`resolution` 是宽高比唯一来源；冲突时按分辨率裁并记 `usd.warn.aspect.mismatch`（11.2）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§12、§11 条 11.2。

use crate::types::CameraId;

/// 默认出图分辨率。
pub const DEFAULT_RESOLUTION: (u32, u32) = (1920, 1080);

/// 出图设置。分辨率是宽高比的唯一来源（§12）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderSettings {
    /// 使用的相机。USD: `rel camera`。
    pub camera: Option<CameraId>,
    /// 像素分辨率 (宽, 高)。USD: `resolution`。
    pub resolution: (u32, u32),
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            camera: None,
            resolution: DEFAULT_RESOLUTION,
        }
    }
}

impl RenderSettings {
    /// 宽高比（宽 / 高）；高为 0 时返回 1。
    pub fn aspect(&self) -> f32 {
        if self.resolution.1 == 0 {
            1.0
        } else {
            self.resolution.0 as f32 / self.resolution.1 as f32
        }
    }
}
