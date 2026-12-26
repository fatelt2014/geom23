// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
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
//! let packed = vec![0.0f32; AnimEvalJob::inputFloats(1024)];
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

use crate::GpuError;
use crate::compute::{ComputeJob, groupsFor};
use crate::device::Device;
use crate::shader::COMPUTE_ANIM_EVAL_SPV;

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
  // - 作用：输入数组该有多少个 f32
  // - 参数：（usize，nodes：整数）
  // - 返回：（usize，整数结果）
  // - 常见使用方法：`anim_eval::inputFloats(nodes)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn inputFloats(nodes: usize) -> usize {
    HEADER + AXES * CHANNELS_PER_AXIS * nodes
  }

  // - 作用：输出数组该有多少个 f32
  // - 参数：（usize，nodes：整数）
  // - 返回：（usize，整数结果）
  // - 常见使用方法：`anim_eval::outputFloats(nodes)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn outputFloats(nodes: usize) -> usize {
    AXES * nodes
  }

  // - 作用：建作业
  // - 参数：（&Device，device：借用）；（usize，nodes：整数）
  // - 返回：（core::result::Result<Self, GpuError>，值结果）
  // - 常见使用方法：`anim_eval::new(device, nodes)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(device: &Device, nodes: usize) -> core::result::Result<Self, GpuError> {
    if nodes == 0 {
      return Err(GpuError::Unsupported("动画求值作业的节点数不能为 0"));
    }
    let words: Vec<u32> = COMPUTE_ANIM_EVAL_SPV
      .chunks_exact(4)
      .map(|word| u32::from_le_bytes(word.try_into().expect("4 字节")))
      .collect();
    let inputLen = (Self::inputFloats(nodes) * core::mem::size_of::<f32>()) as u64;
    let outputLen = (Self::outputFloats(nodes) * core::mem::size_of::<f32>()) as u64;
    let job = ComputeJob::new(device, &words, inputLen, outputLen, "main")?;
    Ok(Self { job, nodes })
  }

  // - 作用：nodes
  // - 参数：（&self，self：借用）
  // - 返回：（usize，整数结果）
  // - 常见使用方法：`anim_eval::nodes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn nodes(&self) -> usize {
    self.nodes
  }

  // - 作用：跑一次
  // - 参数：（&mut self，self：借用）；（&Device，device：借用）；（&[f32]，packed：借用）
  // - 返回：（core::result::Result<Vec<f32>, GpuError>，值结果）
  // - 常见使用方法：`anim_eval::run(self, device, packed)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn run(&mut self, device: &Device, packed: &[f32]) -> core::result::Result<Vec<f32>, GpuError> {
    let want = Self::inputFloats(self.nodes);
    if packed.len() != want {
      return Err(GpuError::Unsupported(
        "动画求值输入长度不符（头 2 个 + 12 条通道数组，按节点数算）",
      ));
    }
    // 尾块由内核自己早退（`i >= n`），这里照旧按 64 向上取整派发。
    let groups = groupsFor(self.nodes, LOCAL_SIZE);
    self.job.run(device, packed, groups)
  }

  // - 作用：释放整套计算资源
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`anim_eval::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self) {
    self.job.destroy();
  }
}

// - 作用：从 run 的输出里取某条轴
// - 参数：（&[f32]，pos：借用）；（usize，nodes：整数）；（usize，axis：整数）
// - 返回：（Option<&[f32]>，可选值结果）
// - 常见使用方法：`anim_eval::unpackAxis(pos, nodes, axis)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn unpackAxis(pos: &[f32], nodes: usize, axis: usize) -> Option<&[f32]> {
  if pos.len() != AXES * nodes || axis >= AXES {
    return None;
  }
  Some(&pos[axis * nodes..(axis + 1) * nodes])
}

#[cfg(test)]
#[path = "../tests_src/anim_eval__tests.rs"]
mod tests;
