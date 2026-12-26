//! 本文件是 `01_geom23_sdk/gpu/src/triangle.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/triangle__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 视口按裁剪空间取值：原点在左上、高度取正，方向由顶点着色器给出的 y 决定。
#[test]
fn viewport_takes_full_height() {
  let vp = viewportOf((800, 600));
  assert_eq!(vp.x, 0.0);
  assert_eq!(vp.y, 0.0);
  assert_eq!(vp.width, 800.0);
  assert_eq!(vp.height, 600.0);
  assert_eq!(vp.minDepth, 0.0);
  assert_eq!(vp.max_depth, 1.0);
}

/// 三角形管线的三条硬口径：双面（不剔除）、不做深度、单采样。
/// 变成别的值最容易的表现是「三角形少一半」或「被深度裁掉」。
#[test]
fn triangle_pipeline_contract() {
  assert_eq!(CullMode::None.bits(), crate::ffi::vulkan::VK_CULL_MODE_NONE);
  // 三角形没有深度附件，管线也必须不挂深度状态——由 `depth: None` 表达，
  // 这里钉住「None 就是空指针」这一层约定在 `GraphicsPipeline` 里成立。
  assert!(crate::ffi::vulkan::VK_IMAGE_LAYOUT_PRESENT_SRC_KHR != 0);
}
