// USD 符合性待核：未过契约 §21 三闸
//! 是什么：资源缓存入口：按需创建、引用计数、可淘汰。
//! 参数和返回：[`buffer_pool`] 池化 CPU 侧临时字节缓冲（LFU、取用不淘汰）；
//!   [`frame_pools`] 把剔除下标表 / 命令字节 / 顶点字节三池合一；
//!   `texture_cache` 仍是骨架（材质未落地）。
//! 一般用法：上层按描述取资源，不直接管裸对象。
//! 用在：`pt-d-data` 660 帧循环（#21 生产口径取数）；GPU 视口与剔除路径的正式接线见
//!   `temporary_files/round3/G2_to_G1.md`。
//!
//! # 与 GPU 子分配的边界
//!
//! 这里只池化 **CPU 侧字节缓冲**（每帧的剔除表、命令字节、临时顶点数组）。
//! GPU 端 `VkBuffer` 的子分配归 `geom23-gpu` 的 `buffer::BufferArena`（区间账本、对齐、
//! 合并回收）；两套淘汰策略不合并，避免漂移。
//!
//! # 贴图缓存仍然空着，原因
//! `texture_cache`（同源贴图只上传一次、按引用计数与 LRU 淘汰）现在**没有消费者**：
//! 贴图上传链（`gpu::texture::Texture` + `Sampler` + `DescriptorSet::write_image`）是
//! P0-2 才补齐的，而消费它的材质/贴图系统还没落地（材质在 `toolkit` 仍是骨架）。
//! 先建等于建一个死壳，等材质系统接上来的那一轮再写。

pub mod buffer_pool;
pub mod frame_pools;
pub mod texture_cache;

pub use buffer_pool::{BufferPool, PoolStats, PooledBuf};
pub use frame_pools::{FramePoolStats, FramePools};
