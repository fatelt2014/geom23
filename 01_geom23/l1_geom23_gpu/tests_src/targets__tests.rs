//! 本文件是 `01_geom23_sdk/gpu/src/targets.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/targets__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use crate::ffi::vulkan::{
  VK_ATTACHMENT_LOAD_OP_CLEAR, VK_ATTACHMENT_LOAD_OP_DONT_CARE, VK_ATTACHMENT_STORE_OP_DONT_CARE,
  VK_ATTACHMENT_STORE_OP_STORE, VK_FORMAT_B8G8R8A8_UNORM, VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
  VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
};

/// deepseek发现问题-20161215：问题 1，颜色附件退回 `DONT_CARE` 时回读/上屏会读到未定义像素；
/// 解决方案：不加设备也能测——断言附件描述里颜色是 `STORE`、深度是 `DONT_CARE`。
/// 这条不建设备——附件描述是纯数据，改了就会被这条测出来（不需要本机有 Vulkan 驱动）。
#[test]
fn color_attachment_stores_for_readback_and_present() {
  for finalLayout in [VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL] {
    let color = super::colorAttachment(VK_FORMAT_B8G8R8A8_UNORM, finalLayout);
    assert_eq!(
      color.storeOp, VK_ATTACHMENT_STORE_OP_STORE,
      "颜色附件写 DONT_CARE 时 pass 退出后的像素内容未定义：回读会花屏、上屏会黑帧"
    );
    assert_eq!(color.loadOp, VK_ATTACHMENT_LOAD_OP_CLEAR, "颜色进入即清");
    assert_eq!(color.finalLayout, finalLayout, "退出布局由调用方给（上屏 / 回读）");
  }
  // 深度保持“不写回”：它没有读者，下一帧照样从 UNDEFINED 重清。
  let depth = super::depthAttachment();
  assert_eq!(depth.storeOp, VK_ATTACHMENT_STORE_OP_DONT_CARE);
  assert_eq!(depth.stencilLoadOp, VK_ATTACHMENT_LOAD_OP_DONT_CARE);
}
