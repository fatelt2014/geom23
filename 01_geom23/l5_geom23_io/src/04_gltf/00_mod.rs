// 代码风格鸿蒙化
// USD 未涉及：外部模型（glTF 2.0）读入成中立网格与材质，不读写 USD。
//! 外部模型导入（`l5_geom23_io` 格式中枢的 glTF 2.0 读入面）：
//!
//! | 文件 | 内容 |
//! | --- | --- |
//! | `01_json.rs` | 最小 JSON 解析（glTF / GLB 的 JSON 块） |
//! | `02_gltf.rs` | glTF 2.0 导入：`.gltf`（外链 `.bin` / data URI）与 `.glb` 容器、节点层级、多 primitive、PBR 材质与贴图 |
//!
//! 坐标口径（V3 契约）：**+Y 上、右手、米**——glTF 本身即 Y-up，**不做轴交换**；
//! 唯一换算在导入边界做一次 UV 翻 V（glTF 的 v 向下 → USD `primvars:st` 的 v 向上）。
//! 贴图解码：JPG 走 `geom23_image::jpeg`（基线哈夫曼）、PNG 走 `geom23_image::png`；
//! 解码结果统一是 **RGBA8（sRGB 编码、未预乘）**，颜色/数据的区分由消费方按槽位决定。
//!
//! 边界：这里只回答「文件里有什么」（几何 + 材质 + 贴图像素），不做归一化缩放、不写盘、不碰场景。

#![allow(clippy::module_name_repetitions)]

#[path = "01_json.rs"]
pub mod json;

#[path = "02_gltf.rs"]
mod gltf;

pub use gltf::{load, GltfImage, GltfMaterial, GltfModel, GltfPart, GltfTextures};
