// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**属性动画 S1 的 GPU 求值通道**——把 `anim` 的十二条通道数组（偏置 / 幅度 /
//!   角速度 / 相位 × 三轴）一次 compute 派发算成三轴位置，回读给下游。
//!
//! 参数和返回：`AnimEvalJob::new(device, nodes)` 建作业；`run(device, &packed)` → 三轴位置
//!   （`x[n] · y[n] · z[n]` 拼在一起）；`input_len / output_len` 给打包方算长度。
//! 一般用法：
//! ```no_run
//! # fn f(device: &geom23_gpu::device::Device) -> Result<(), geom23_gpu::GpuError> {
//! use geom23_gpu::anim_eval::AnimEvalJob;
//! let mut job = AnimEvalJob::new(device, 1024)?;
//! let packed = vec![0.0f32; AnimEvalJob::input_floats(1024)];
//! let pos = job.run(device, &packed)?;
//! # Ok(()) }
//! ```
//! 用在：`gpu_probe --stage anim`（与 `geom23-anim` 的 CPU 求值逐元素比对）。
//!
//! ## 为什么它是「可选加速通道」而不是主路径
//!
//! `02` §12.8 纪律 2：每个阶段都要有 CPU 实现，GPU 通道是同一份数据的另一个求值后端，
//! 两条路必须能互换、同一 `t` 误差 < 1e-5。所以这里**不定义通道语义**——语义在
//! `geom23_anim`（`Wave` 的四条数组），本模块只认「打包好的 `f32` 数组」。
//!
//! 好处是依赖单向：`gpu` 不认识 `anim`，`anim` 不认识 `gpu`，两边都不必为了对方改包边界；
//! 打包与解包各有一个纯函数（`anim::AnimBank::pack_eval` / [`unpack_axis`]），中间只过数组。
//!
//! ## 什么时候更慢（所以要按开关而不是无条件开启）
//!
//! 每帧一次 `run` 是「写缓冲 → 派发 → 等 GPU → 读回」：两条屏障 + 一次齐等。
//! 节点少（万级以下）、或下游本来就在 GPU 上（GPU-driven）时，这条路径比 CPU 循环更慢——
//! 后者在 10 万节点上是 0.3 ms 量级，而一次往返的固定开销就有 0.2–0.5 ms。
//! 只有「节点多 + 下游要 CPU 侧结果（包围体、剔除、软光栅）」才划算。

use crate::compute::{groups_for, ComputeJob};
use crate::device::Device;
use crate::shader::COMPUTE_ANIM_EVAL_SPV;
use crate::GpuError;

/// 输入数组头部占几个 `f32`：`[t, n]`。
pub const HEADER: usize = 2;
/// 每条轴占几条通道数组：偏置 / 幅度 / 角速度 / 相位。
pub const CHANNELS_PER_AXIS: usize = 4;
/// 轴数。
pub const AXES: usize = 3;
/// 本地工作组大小（与 `anim_eval.spv` 的 `LocalSize` 必须一致）。
pub const LOCAL_SIZE: u32 = 64;

/// GPU 求值作业（持有一份 `ComputeJob`，尺寸固定，可逐帧复用）。
pub struct AnimEvalJob {
    job: ComputeJob,
    nodes: usize,
}

impl AnimEvalJob {
    /// 输入数组该有多少个 `f32`：头两个 + 12 条通道数组。
    pub fn input_floats(nodes: usize) -> usize {
        HEADER + AXES * CHANNELS_PER_AXIS * nodes
    }

    /// 输出数组该有多少个 `f32`：三条轴各 `nodes` 个。
    pub fn output_floats(nodes: usize) -> usize {
        AXES * nodes
    }


    /// 建作业：按 `nodes` 定死两条缓冲的尺寸（之后不许改，改就重建）。
    pub fn new(device: &Device, nodes: usize) -> core::result::Result<Self, GpuError> {
        if nodes == 0 {
            return Err(GpuError::Unsupported("动画求值作业的节点数不能为 0"));
        }
        let words: Vec<u32> = COMPUTE_ANIM_EVAL_SPV
            .chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().expect("4 字节")))
            .collect();
        let input_len = (Self::input_floats(nodes) * core::mem::size_of::<f32>()) as u64;
        let output_len = (Self::output_floats(nodes) * core::mem::size_of::<f32>()) as u64;
        let job = ComputeJob::new(device, &words, input_len, output_len, "main")?;
        Ok(Self { job, nodes })
    }

    pub fn nodes(&self) -> usize {
        self.nodes
    }

    /// 跑一次：`packed` 长度必须等于 [`Self::input_floats`]，返回三轴位置。
    pub fn run(&mut self, device: &Device, packed: &[f32]) -> core::result::Result<Vec<f32>, GpuError> {
        let want = Self::input_floats(self.nodes);
        if packed.len() != want {
            return Err(GpuError::Unsupported(
                "动画求值输入长度不符（头 2 个 + 12 条通道数组，按节点数算）",
            ));
        }
        // 尾块由内核自己早退（`i >= n`），这里照旧按 64 向上取整派发。
        let groups = groups_for(self.nodes, LOCAL_SIZE);
        self.job.run(device, packed, groups)
    }

    /// 释放整套计算资源。
    pub fn destroy(self) {
        self.job.destroy();
    }
}

/// 从 `run` 的输出里取某条轴的位置切片。
pub fn unpack_axis(pos: &[f32], nodes: usize, axis: usize) -> Option<&[f32]> {
    if pos.len() != AXES * nodes || axis >= AXES {
        return None;
    }
    Some(&pos[axis * nodes..(axis + 1) * nodes])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 输入长度公式：头 2 个 + 12 条通道数组，必须是整数关系（内核按元素号寻址）。
    /// 逐通道的起点公式只写在打包方（`geom23_anim::EvalPack::channel_offset`），
    /// 这里只管「总数对不对」——本模块不认识通道语义。
    #[test]
    fn input_length_covers_header_and_all_channels() {
        for nodes in [1usize, 7, 64, 65, 1000] {
            let want = HEADER + AXES * CHANNELS_PER_AXIS * nodes;
            assert_eq!(AnimEvalJob::input_floats(nodes), want);
            assert_eq!(AnimEvalJob::output_floats(nodes), AXES * nodes);
        }
    }

    /// 输出切片的边界：三轴刚好铺满，越界给 `None` 而不是 panic。
    #[test]
    fn unpack_axis_slices_are_exact() {
        let nodes = 3usize;
        let pos: Vec<f32> = (0..AnimEvalJob::output_floats(nodes)).map(|i| i as f32).collect();
        assert_eq!(unpack_axis(&pos, nodes, 0).unwrap(), &[0.0, 1.0, 2.0]);
        assert_eq!(unpack_axis(&pos, nodes, 1).unwrap(), &[3.0, 4.0, 5.0]);
        assert_eq!(unpack_axis(&pos, nodes, 2).unwrap(), &[6.0, 7.0, 8.0]);
        assert!(unpack_axis(&pos, nodes, 3).is_none(), "轴越界");
        assert!(unpack_axis(&pos[..5], nodes, 1).is_none(), "长度不符");
    }

    /// 内核的本地工作组大小与派发用的常数必须一致（不一致 = 少算或越界）。
    #[test]
    fn local_size_matches_the_dispatch_constant() {
        assert_eq!(LOCAL_SIZE, 64);
        assert_eq!(groups_for(1, LOCAL_SIZE), (1, 1, 1));
        assert_eq!(groups_for(65, LOCAL_SIZE), (2, 1, 1), "尾巴必须多派一组");
    }
}
