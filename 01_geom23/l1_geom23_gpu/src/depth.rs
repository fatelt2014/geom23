// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：深度附件——一张 `D32_SFLOAT` 图像 + 它独占的显存 + 它的视图，三件一起。
//! 参数和返回：`DepthTarget::create` 建；`view` 交给帧缓冲；`destroy` 收。
//! 一般用法：场景 pass 建一份，所有交换链图像的帧缓冲共用同一张（一帧一帧串行，无需每图一张）。
//! 用在案例：`ScenePass`（GPU 档画真场景时用它取代「靠背面剔除」）。
//!
//! # 为什么需要它
//! 只有颜色附件时，多个物体之间**谁后提交谁盖谁**：远处先画、近处后画才对，一旦两个物体
//! 相交（或地面被球压着），画家排序也给不出正确结果——排序只对「互不穿插」的集合成立。
//! 上了深度测试以后，绘制顺序不再影响画面，这才是「几何正确」的来源。
//!
//! # 为什么按帧槽各一张
//! 深度图不按交换链图像分（同一帧只用一张交换链图），但多帧在飞时各槽的渲染通道会并发，
//! 所以 `Targets` 为每个帧槽建一张深度；帧首等本槽围栏后才清/用它，互不踩踏。
//!
//! # 布局
//! `initial_layout = UNDEFINED`、`load_op = CLEAR`：每帧整屏清一次，上一帧内容没有保留价值。
//! 这样不需要手工 `vkCmdPipelineBarrier`，渲染通道自己完成布局转换。
//!
//! 符号：深度方向是**反向 Z**——`compare_op = GREATER_OR_EQUAL`（值 6）、`clear = 0`（最远），
//! 「大 = 更近」（`11` §四）。与 CPU 软光栅的「`z <= depth` 就丢弃」同向，两档画面才可能
//! 逐像素对齐。**这里原来写的是「小值在前 + `LESS_OR_EQUAL` + `clear = 1.0`」**，与契约相反：
//! 照那一版配下去，远景会盖住近景，而 CPU 档同帧正确——六个案例就「各错各的」。
//! 同理 `VK_COMPARE_OP_GREATER_OR_EQUAL` 必须是 6，4 是 `GREATER`。
//!
//! # 本文件已经只剩「组合」
//! 「建图 + 选内存类型 + 绑定」那 130 行手抄逻辑已上收进 `texture::Texture`；
//! 这里只表达**本文件特有的一件事**：深度图必须是 `RENDER_TARGET` 用途、视图必须是 `DEPTH` aspect。

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{VK_IMAGE_ASPECT_DEPTH_BIT, VkImageView};
use crate::texture::{Texture, TextureView};

/// 一张深度附件（交换链尺寸、单样本、单层）。
pub(crate) struct DepthTarget {
  texture: Texture,
  view: TextureView,
}

impl DepthTarget {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（(u32, u32)，extent：值）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`depth::create(device, extent)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn create(device: &Device, extent: (u32, u32)) -> Result<Self, GpuError> {
    let texture = Texture::newDepth(device, extent)?;
    let view = match texture.view(device, VK_IMAGE_ASPECT_DEPTH_BIT, 1) {
      Ok(view) => view,
      Err(err) => {
        texture.destroy(device);
        return Err(err);
      }
    };
    Ok(Self { texture, view })
  }

  // - 作用：图像视图
  // - 参数：（&self，self：借用）
  // - 返回：（VkImageView，值结果）
  // - 常见使用方法：`depth::view(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn view(&self) -> VkImageView {
    self.view.handle()
  }

  // - 作用：逆创建顺序销毁
  // - 参数：（self，self：值）；（&Device，device：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`depth::destroy(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn destroy(self, device: &Device) {
    self.view.destroy(device);
    self.texture.destroy(device);
  }
}
