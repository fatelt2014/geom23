// USD 符合性待核：未过契约 §21 三闸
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
//! # 为什么一张就够
//! `Presenter` 每帧先 `fence.wait` 再录制，**同一时刻只有一帧在飞**，所以深度图不需要按
//! 交换链图像各备一份。等多帧并行时再改成 `Vec<DepthTarget>`，接口不变。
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

use crate::device::Device;
use crate::ffi::vulkan::{VkImageView, VK_IMAGE_ASPECT_DEPTH_BIT};
use crate::texture::{Texture, TextureView};
use crate::GpuError;

/// 一张深度附件（交换链尺寸、单样本、单层）。
pub(crate) struct DepthTarget {
    texture: Texture,
    view: TextureView,
}

impl DepthTarget {
    /// 是什么：建深度图像（格式/用途由 [`Texture::new_depth`] 固定）、再建一张 `DEPTH` 视图。
    /// 参数：`device` 逻辑设备；`extent` 像素尺寸（与交换链一致）。
    /// 返回：`Ok(DepthTarget)`；任何一步失败都把已建部分收回再报错。
    /// 用在哪：`ScenePass::build`（GPU 档）。
    pub(crate) fn create(device: &Device, extent: (u32, u32)) -> Result<Self, GpuError> {
        let texture = Texture::new_depth(device, extent)?;
        let view = match texture.view(device, VK_IMAGE_ASPECT_DEPTH_BIT, 1) {
            Ok(view) => view,
            Err(err) => {
                texture.destroy(device);
                return Err(err);
            }
        };
        Ok(Self { texture, view })
    }

    /// 图像视图（建帧缓冲时填进附件表）。
    pub(crate) fn view(&self) -> VkImageView {
        self.view.handle()
    }

    /// 逆创建顺序销毁：视图 → 图 → 内存。
    pub(crate) fn destroy(self, device: &Device) {
        self.view.destroy(device);
        self.texture.destroy(device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texture::Format;

    /// 深度图必须是 `RENDER_TARGET` 用途 + `DEPTH` aspect：这两条写反，
    /// `vkCreateImageView` 会报 `FORMAT_NOT_SUPPORTED`，读起来像「显卡不支持深度图」。
    #[test]
    fn depth_target_contract_is_machine_checkable() {
        assert!(Format::Depth32Float.is_depth());
        assert_eq!(Format::Depth32Float.vk_aspect(), VK_IMAGE_ASPECT_DEPTH_BIT);
        // D32 的 Vulkan 格式码是 126（规范枚举），不是「按顺序数出来的」。
        assert_eq!(Format::Depth32Float.vk_format(), 126);
    }

    /// 深度图不能当采样图以外的东西滥用：`TextureDesc::validate` 要求深度必须带 RENDER_TARGET。
    #[test]
    fn depth_desc_requires_render_target() {
        use crate::texture::{TextureDesc, TextureUsage};
        let desc = TextureDesc::new_2d(64, 64, Format::Depth32Float, TextureUsage::SAMPLED);
        assert!(desc.validate().is_err());
        let desc = TextureDesc::new_2d(64, 64, Format::Depth32Float, TextureUsage::RENDER_TARGET);
        assert!(desc.validate().is_ok());
        // 深度 + 采样（阴影图 / 只读深度）是合法组合，用途位可以叠加。
        let desc = TextureDesc::new_2d(
            64,
            64,
            Format::Depth32Float,
            TextureUsage::RENDER_TARGET.union(TextureUsage::SAMPLED),
        );
        assert!(desc.validate().is_ok());
    }
}
