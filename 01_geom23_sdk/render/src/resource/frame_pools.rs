// USD 符合性待核：未过契约 §21 三闸
//! 是什么：一帧的三类 CPU 临时字节缓冲统一从这里取、帧末统一还——
//!   剔除/可见下标表（`u32` 索引）、间接绘制命令字节（20 B/条的 `DrawCommand`）、
//!   紧凑顶点上传字节（16 B/顶点）。
//! 参数和返回：[`FramePools::cull_indices`] / [`FramePools::command_bytes`] /
//!   [`FramePools::vertex_bytes`] 三个 [`BufferPool`]；[`FramePools::reuse_rate`] 给加权复用率，
//!   [`FramePools::stats`] 给三池读数（面板一行用）。
//! 一般用法：帧开始按本帧规模 `acquire`，帧末 `release`；池挂在长期存活的帧/视口对象上。
//! 用在：`pt-d-data` 的 660 帧循环（#21 生产口径取数）；GPU 视口与剔除路径的正式接线见
//!   `temporary_files/round3/G2_to_G1.md`（`render/src/gpu/viewport.rs`、`3D/src/culling.rs` 归组一/组三）。
//!
//! # 口径边界
//!
//! 本结构只池化 CPU 侧字节；GPU 端 `VkBuffer` 子分配归 `gpu::buffer::BufferArena`。
//! 剔除表的**生成算法**在 `3D/src/culling.rs`（组三），命令的**序列化**在
//! `render/src/indirect.rs`（组一）；这里只负责「复用同一块内存」，不重复实现剔除或命令布局。

use super::buffer_pool::{BufferPool, PoolStats};

/// 一帧的三类复用缓冲。
#[derive(Clone, Debug)]
pub struct FramePools {
    /// 剔除/可见块或实例下标表（`u32`，每元素 4 B）。
    pub cull_indices: BufferPool,
    /// 间接绘制命令字节流（`DrawCommand`，20 B/条）。
    pub command_bytes: BufferPool,
    /// 紧凑顶点上传字节（`Vertex3DCompact`，16 B/顶点）。
    pub vertex_bytes: BufferPool,
}

impl FramePools {
    /// 每池驻留槽上限（与 [`BufferPool::new`] 同语义）。
    pub fn new(max_slots: usize) -> Self {
        Self {
            cull_indices: BufferPool::new(max_slots),
            command_bytes: BufferPool::new(max_slots),
            vertex_bytes: BufferPool::new(max_slots),
        }
    }

    /// 三池合计的复用率：`总复用 / (总复用 + 总新分配)`；从未取用返回 0。
    pub fn reuse_rate(&self) -> f64 {
        let reuses = self.cull_indices.reuses()
            + self.command_bytes.reuses()
            + self.vertex_bytes.reuses();
        let allocs = self.cull_indices.allocs()
            + self.command_bytes.allocs()
            + self.vertex_bytes.allocs();
        let total = reuses + allocs;
        if total == 0 {
            return 0.0;
        }
        reuses as f64 / total as f64
    }

    /// 三池各自的槽数/容量/复用/分配读数。
    pub fn stats(&self) -> FramePoolStats {
        FramePoolStats {
            cull: self.cull_indices.stats(),
            commands: self.command_bytes.stats(),
            vertices: self.vertex_bytes.stats(),
        }
    }
}

/// 三池面板读数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FramePoolStats {
    pub cull: PoolStats,
    pub commands: PoolStats,
    pub vertices: PoolStats,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 稳态同规模帧：首帧分配，之后三池全部命中，复用率 >90%（#21 门禁口径）。
    #[test]
    fn steady_state_frames_reuse_all_three_pools() {
        let mut pools = FramePools::new(8);
        for _ in 0..600 {
            let cull = pools.cull_indices.acquire(245 * 4);
            let cmd = pools.command_bytes.acquire(245 * 20);
            let vert = pools.vertex_bytes.acquire(12_000_000 * 16);
            pools.cull_indices.release(cull);
            pools.command_bytes.release(cmd);
            pools.vertex_bytes.release(vert);
        }
        assert_eq!(pools.cull_indices.allocs(), 1);
        assert_eq!(pools.command_bytes.allocs(), 1);
        assert_eq!(pools.vertex_bytes.allocs(), 1);
        assert!(pools.reuse_rate() > 0.9, "复用率 {:.2}", pools.reuse_rate());
    }

    /// 规模变化（块数变了）时新规格另分配，旧规格槽不被顺手淘汰。
    #[test]
    fn size_change_keeps_old_slots() {
        let mut pools = FramePools::new(8);
        let a = pools.cull_indices.acquire(100 * 4);
        pools.cull_indices.release(a);
        let b = pools.cull_indices.acquire(300 * 4);
        assert_eq!(pools.cull_indices.allocs(), 2);
        pools.cull_indices.release(b);
        assert_eq!(pools.cull_indices.stats().slots, 2);
        let again = pools.cull_indices.acquire(100 * 4);
        assert_eq!(again.capacity(), 100 * 4);
        pools.cull_indices.release(again);
    }
}
