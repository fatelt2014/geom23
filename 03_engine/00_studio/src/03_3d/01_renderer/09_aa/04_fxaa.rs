// 代码风格鸿蒙化
// USD 未涉及：FXAA 是 3D 画面的屏幕空间后处理，不读写 USD 场景。
//! 3D 抗锯齿方案四：**FXAA（屏幕空间快速抗锯齿）**，算法已下沉 SDK [`geom23_image::fxaa`]。
//!
//! 引擎侧只读取 `02_antialias.rs` 集中配置的阈值 / 亚像素参数并转发；算法默认口径
//! 与配置表一致（`threshold = 0.06`、`subpixel = 0.75`）。只用于 3D 画面，UI 覆盖层在其后绘制。

use geom23_image::buffer::ImageBuffer;

use crate::renderer::antialias;

pub use geom23_image::fxaa::{apply_linear, apply_with_params, FxaaParams};

/// 对图像原地做 FXAA（参数取引擎抗锯齿配置表）。
pub fn apply(image: &mut ImageBuffer) {
    apply_with_params(
        image,
        &FxaaParams {
            threshold: antialias::FXAA_EDGE_THRESHOLD,
            subpixel: antialias::FXAA_SUBPIXEL_QUALITY,
        },
    );
}
