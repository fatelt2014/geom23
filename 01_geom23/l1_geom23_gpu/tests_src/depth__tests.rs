//! 本文件是 `01_geom23_sdk/gpu/src/depth.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/depth__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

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
